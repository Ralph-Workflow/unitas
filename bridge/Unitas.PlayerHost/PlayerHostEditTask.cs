using System;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Unitas.Bridge.Scripting;

namespace Unitas.PlayerHost
{
    // Producer side of the edit-task protocol: the worker executes a named
    // method from the user project inside its live world. The method is
    // resolved through the generated-glue registry the editor already uses,
    // so a request can only name a method the project registered itself.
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

        /// Runs the requested project method through the registry the
        /// generated glue fills. The contract is a parameterless static
        /// method marked [EditorCallableMethod], so a request that carries
        /// arguments is refused instead of silently dropped.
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

            if (argumentArray != null && argumentArray.Count > 0)
            {
                return Failure(
                    "invalid_request",
                    "execute_method runs the parameterless [EditorCallableMethod] contract; " +
                    $"the request carried {argumentArray.Count} argument(s)");
            }

            string reference = typeName + "." + methodName;
            bool found;
            object? returned;
            try
            {
                found = EditorMethodRegistry.TryInvoke(reference, out returned);
            }
            catch (Exception error)
            {
                return Failure("task_failed", Describe(error));
            }

            if (!found)
            {
                return Failure(
                    "task_failed",
                    $"method '{Truncate(reference)}' is not registered; the project method contract is a " +
                    "parameterless static method marked [EditorCallableMethod]");
            }

            JsonObject result = new JsonObject
            {
                ["type"] = typeName,
                ["method"] = methodName,
                ["returned"] = ReturnedNode(returned),
            };
            return Success(result);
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

        /// Reports the failure without its stack trace: the response carries a
        /// bounded diagnostic, never a trace of the worker internals.
        private static string Describe(Exception error)
        {
            return error.Message ?? string.Empty;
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
