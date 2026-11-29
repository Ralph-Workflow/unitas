using System;
using System.Collections.Generic;
using System.Globalization;
using System.Reflection;
using System.Runtime.Loader;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Unitas.PlayerHost
{
    // Producer side of the edit-task protocol: the worker executes a named
    // method from the user project's compiled assemblies inside its live
    // world. Types resolve only from the assemblies the worker loaded from
    // the project bundle, so a request can never name an assembly path.
    public static class PlayerHostEditTask
    {
        public const string ExecuteMethodKind = "execute_method";

        // Every text the response echoes is truncated, so the payload cannot
        // grow with the request and never carries an unbounded trace.
        private const int MaxTextLength = 256;
        private const int MaxReturnedTextLength = 1024;
        private const int MaxMessageLength = 512;

        /// Runs one edit task request and answers with the JSON response.
        /// The call never throws: a failure is reported as a structured
        /// error inside the response.
        public static byte[] Execute(string requestJson)
        {
            try
            {
                return ExecuteCore(requestJson);
            }
            catch (Exception error)
            {
                return Failure("task_failed", Describe(error));
            }
        }

        /// Builds a structured error response for a failure the caller
        /// caught before the task could answer.
        public static byte[] Failure(string kind, string message)
        {
            JsonObject payload = new JsonObject
            {
                ["ok"] = false,
                ["error"] = new JsonObject
                {
                    ["kind"] = kind,
                    ["message"] = Truncate(message, MaxMessageLength),
                },
            };
            return Encoding.UTF8.GetBytes(payload.ToJsonString());
        }

        private static byte[] ExecuteCore(string requestJson)
        {
            JsonObject? request;
            try
            {
                request = JsonNode.Parse(requestJson) as JsonObject;
            }
            catch (JsonException)
            {
                return Failure("invalid_request", "the edit task request is not valid JSON");
            }

            if (request == null)
            {
                return Failure("invalid_request", "the edit task request must be a JSON object");
            }

            string? kind = Text(request["kind"]);
            if (string.IsNullOrEmpty(kind))
            {
                return Failure("invalid_request", "the edit task request requires a 'kind'");
            }

            if (!string.Equals(kind, ExecuteMethodKind, StringComparison.Ordinal))
            {
                return Failure(
                    "unsupported_task",
                    $"edit task kind '{Truncate(kind)}' is not supported by the player worker");
            }

            if (request["args"] is not JsonObject args)
            {
                return Failure("invalid_request", "the edit task request requires an 'args' object");
            }

            return ExecuteMethod(args);
        }

        private static byte[] ExecuteMethod(JsonObject args)
        {
            string? typeName = Text(args["type"]);
            if (string.IsNullOrEmpty(typeName))
            {
                return Failure("invalid_request", "execute_method requires a 'type' name");
            }

            string? methodName = Text(args["method"]);
            if (string.IsNullOrEmpty(methodName))
            {
                return Failure("invalid_request", "execute_method requires a 'method' name");
            }

            JsonArray? argumentArray = args["arguments"] as JsonArray;
            if (args["arguments"] != null && argumentArray == null)
            {
                return Failure("invalid_request", "execute_method 'arguments' must be an array");
            }

            JsonArray arguments = argumentArray ?? new JsonArray();
            List<Assembly> assemblies = ProjectAssemblies();
            if (assemblies.Count == 0)
            {
                return Failure("task_failed", "the player worker has no project assemblies loaded");
            }

            Type? type = ResolveType(typeName, assemblies);
            if (type == null)
            {
                return Failure(
                    "task_failed",
                    $"type '{Truncate(typeName)}' was not found in the project assemblies");
            }

            MethodInfo[] candidates = MethodsNamed(type, methodName);
            if (candidates.Length == 0)
            {
                return Failure(
                    "task_failed",
                    $"type '{Truncate(typeName)}' has no method '{Truncate(methodName)}'");
            }

            MethodInfo? method = candidates.Length == 1
                ? candidates[0]
                : SelectOverload(candidates, arguments.Count);
            if (method == null)
            {
                return Failure(
                    "task_failed",
                    $"type '{Truncate(typeName)}' has {candidates.Length} overloads of " +
                    $"'{Truncate(methodName)}'; the request cannot name one");
            }

            if (!method.IsStatic)
            {
                return Failure(
                    "task_failed",
                    $"method '{Truncate(typeName)}.{Truncate(methodName)}' is an instance method; " +
                    "execute_method runs static methods");
            }

            ParameterInfo[] parameters = method.GetParameters();
            if (parameters.Length != arguments.Count)
            {
                return Failure(
                    "task_failed",
                    $"method '{Truncate(typeName)}.{Truncate(methodName)}' takes {parameters.Length} " +
                    $"arguments but the request carried {arguments.Count}");
            }

            object?[] converted = new object?[parameters.Length];
            for (int index = 0; index < parameters.Length; index++)
            {
                if (!TryConvertArgument(
                        arguments[index],
                        parameters[index].ParameterType,
                        out object? value,
                        out string? problem))
                {
                    return Failure("task_failed", problem ?? "the argument could not be converted");
                }

                converted[index] = value;
            }

            object? returned;
            try
            {
                returned = method.Invoke(null, converted);
            }
            catch (TargetInvocationException error)
            {
                return Failure("task_failed", Describe(error.InnerException ?? error));
            }
            catch (Exception error)
            {
                return Failure("task_failed", Describe(error));
            }

            JsonObject result = new JsonObject
            {
                ["type"] = type.FullName ?? type.Name,
                ["method"] = method.Name,
                ["returnedType"] = method.ReturnType.FullName ?? method.ReturnType.Name,
                ["returned"] = ReturnedNode(returned),
            };
            return Success(result);
        }

        /// Resolves a type from the project assemblies only. An assembly
        /// qualified name names one of them; nothing here can load an
        /// assembly the worker did not already load.
        private static Type? ResolveType(string name, List<Assembly> assemblies)
        {
            string typeName = name;
            string? assemblyName = null;
            int comma = name.IndexOf(',', StringComparison.Ordinal);
            if (comma >= 0)
            {
                typeName = name.Substring(0, comma).Trim();
                string remainder = name.Substring(comma + 1).Trim();
                int versionComma = remainder.IndexOf(',', StringComparison.Ordinal);
                assemblyName = (versionComma < 0 ? remainder : remainder.Substring(0, versionComma)).Trim();
            }

            if (typeName.Length == 0)
            {
                return null;
            }

            if (!string.IsNullOrEmpty(assemblyName))
            {
                foreach (Assembly assembly in assemblies)
                {
                    if (string.Equals(assembly.GetName().Name, assemblyName, StringComparison.OrdinalIgnoreCase))
                    {
                        return assembly.GetType(typeName, false);
                    }
                }

                return null;
            }

            foreach (Assembly assembly in assemblies)
            {
                Type? type = assembly.GetType(typeName, false);
                if (type != null)
                {
                    return type;
                }
            }

            return null;
        }

        private static MethodInfo[] MethodsNamed(Type type, string methodName)
        {
            List<MethodInfo> matches = new List<MethodInfo>();
            MethodInfo[] candidates = type.GetMethods(
                BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance | BindingFlags.FlattenHierarchy);
            foreach (MethodInfo candidate in candidates)
            {
                if (string.Equals(candidate.Name, methodName, StringComparison.Ordinal))
                {
                    matches.Add(candidate);
                }
            }

            return matches.ToArray();
        }

        private static MethodInfo? SelectOverload(MethodInfo[] candidates, int argumentCount)
        {
            MethodInfo? match = null;
            foreach (MethodInfo candidate in candidates)
            {
                if (candidate.GetParameters().Length != argumentCount)
                {
                    continue;
                }

                if (match != null)
                {
                    return null;
                }

                match = candidate;
            }

            return match;
        }

        /// The assemblies the worker loaded from the project bundle. They
        /// live in the collectible load context the player host owns.
        private static List<Assembly> ProjectAssemblies()
        {
            List<Assembly> assemblies = new List<Assembly>();
            AssemblyLoadContext? context =
                PlayerHostCore.CaptureLoadContextWeakReference()?.Target as AssemblyLoadContext;
            if (context == null)
            {
                return assemblies;
            }

            foreach (Assembly assembly in context.Assemblies)
            {
                assemblies.Add(assembly);
            }

            return assemblies;
        }

        private static bool TryConvertArgument(
            JsonNode? node,
            Type parameterType,
            out object? value,
            out string? problem)
        {
            value = null;
            problem = null;
            Type target = Nullable.GetUnderlyingType(parameterType) ?? parameterType;

            if (node == null || node.GetValueKind() == JsonValueKind.Null)
            {
                if (target.IsValueType && target == parameterType)
                {
                    problem = $"the argument type '{parameterType.Name}' does not accept null";
                    return false;
                }

                return true;
            }

            if (target == typeof(string))
            {
                value = node.GetValue<string>();
                return true;
            }

            if (target == typeof(object))
            {
                value = NaturalValue(node);
                return true;
            }

            if (target.IsEnum)
            {
                value = Enum.Parse(target, node.GetValue<string>(), true);
                return true;
            }

            if (target == typeof(bool))
            {
                value = node.GetValue<bool>();
                return true;
            }

            if (target == typeof(char))
            {
                string text = node.GetValue<string>();
                if (text.Length != 1)
                {
                    problem = "a character argument must be a one character string";
                    return false;
                }

                value = text[0];
                return true;
            }

            if (IsNumeric(target))
            {
                return TryConvertNumber(node, target, out value, out problem);
            }

            problem = $"the argument type '{parameterType.Name}' is not supported by execute_method";
            return false;
        }

        private static bool TryConvertNumber(JsonNode? node, Type target, out object? value, out string? problem)
        {
            value = null;
            problem = null;
            string raw = node?.ToJsonString() ?? string.Empty;
            try
            {
                if (raw.IndexOf('.', StringComparison.Ordinal) < 0
                    && raw.IndexOf('e', StringComparison.Ordinal) < 0
                    && raw.IndexOf('E', StringComparison.Ordinal) < 0)
                {
                    value = Convert.ChangeType(
                        long.Parse(raw, CultureInfo.InvariantCulture),
                        target,
                        CultureInfo.InvariantCulture);
                    return true;
                }

                value = Convert.ChangeType(
                    double.Parse(raw, CultureInfo.InvariantCulture),
                    target,
                    CultureInfo.InvariantCulture);
                return true;
            }
            catch (Exception error) when (
                error is FormatException || error is OverflowException || error is InvalidCastException)
            {
                problem = $"the argument '{Truncate(raw)}' does not fit the parameter type '{target.Name}'";
                return false;
            }
        }

        private static bool IsNumeric(Type type)
        {
            return type == typeof(byte) || type == typeof(sbyte)
                || type == typeof(short) || type == typeof(ushort)
                || type == typeof(int) || type == typeof(uint)
                || type == typeof(long) || type == typeof(ulong)
                || type == typeof(float) || type == typeof(double) || type == typeof(decimal);
        }

        private static object? NaturalValue(JsonNode? node)
        {
            if (node == null)
            {
                return null;
            }

            return node.GetValueKind() switch
            {
                JsonValueKind.True => true,
                JsonValueKind.False => false,
                JsonValueKind.String => node.GetValue<string>(),
                JsonValueKind.Number => node.GetValue<double>(),
                JsonValueKind.Null => null,
                _ => node.ToJsonString(),
            };
        }

        /// The returned value as JSON when it is a primitive; other objects
        /// are reported through their type name only, so a result can never
        /// grow the response without bound.
        private static JsonValue? ReturnedNode(object? value)
        {
            switch (value)
            {
                case null:
                    return null;
                case bool flag:
                    return JsonValue.Create(flag);
                case string text:
                    return JsonValue.Create(Truncate(text, MaxReturnedTextLength));
                case sbyte number:
                    return JsonValue.Create(number);
                case byte number:
                    return JsonValue.Create(number);
                case short number:
                    return JsonValue.Create(number);
                case ushort number:
                    return JsonValue.Create(number);
                case int number:
                    return JsonValue.Create(number);
                case uint number:
                    return JsonValue.Create(number);
                case long number:
                    return JsonValue.Create(number);
                case ulong number:
                    return JsonValue.Create(number);
                case float number:
                    return float.IsFinite(number) ? JsonValue.Create(number) : null;
                case double number:
                    return double.IsFinite(number) ? JsonValue.Create(number) : null;
                case decimal number:
                    return JsonValue.Create(number);
                case char character:
                    return JsonValue.Create(character.ToString());
                default:
                    return null;
            }
        }

        private static byte[] Success(JsonObject result)
        {
            JsonObject payload = new JsonObject
            {
                ["ok"] = true,
                ["result"] = result,
            };
            return Encoding.UTF8.GetBytes(payload.ToJsonString());
        }

        private static string? Text(JsonNode? node)
        {
            if (node == null)
            {
                return null;
            }

            try
            {
                return node.GetValue<string>();
            }
            catch (InvalidOperationException)
            {
                return null;
            }
            catch (FormatException)
            {
                return null;
            }
        }

        /// Names the failure without its stack trace: the response carries a
        /// bounded diagnostic, never a trace of the worker internals.
        private static string Describe(Exception error)
        {
            string message = error.Message ?? string.Empty;
            return $"{error.GetType().Name}: {message}";
        }

        private static string Truncate(string text, int limit = MaxTextLength)
        {
            if (text.Length <= limit)
            {
                return text;
            }

            return string.Concat(text.Substring(0, limit), "...");
        }
    }
}
