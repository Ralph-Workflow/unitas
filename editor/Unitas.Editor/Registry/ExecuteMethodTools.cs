using System;
using System.IO;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public static class ExecuteMethodTools
    {
        public const string ExecuteMethodOrigin = "unitas://editor/execute_method";

        // The edit-task kind the player worker runs. Project code executes in
        // the worker, never in the editor process.
        private const string ExecuteMethodTask = "execute_method";

        public static void Register(McpHost host, EditTaskWorkerManager editTaskWorkers)
        {
            ArgumentNullException.ThrowIfNull(host);
            ArgumentNullException.ThrowIfNull(editTaskWorkers);

            // The host owns the worker manager, so every worker it started is
            // released when the host goes away.
            host.OwnResource(editTaskWorkers);
            host.RegisterTool(
                new ToolDefinition(
                    "editor.execute_method",
                    "Run a parameterless static method marked [EditorCallableMethod] in the open project's compiled script assembly in a project worker and return its result; name the method by its fully qualified name, such as 'Namespace.Type.MethodName'",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["projectPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["method"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                        },
                        ["required"] = new JsonArray("method"),
                    },
                    Scope.ExecuteProjectCode),
                arguments => HandleExecuteMethod(host, editTaskWorkers, arguments));
        }

        private static ToolOutput HandleExecuteMethod(
            McpHost host,
            EditTaskWorkerManager editTaskWorkers,
            JsonNode arguments)
        {
            string root = ProjectAccess.ResolveRoot(host, arguments, "editor.execute_method");
            string methodReference = ProjectAccess.OptionalString(arguments, "method")
                ?? throw new McpError.InvalidParams(
                    "editor.execute_method requires a non-empty 'method' argument naming Type.Method");

            string typeName;
            string methodName;
            SplitMethodReference(methodReference, out typeName, out methodName);

            EditTaskOutcome outcome;
            try
            {
                outcome = editTaskWorkers.ExecuteTask(
                    ExecuteMethodTask,
                    ProjectNameOf(root),
                    root,
                    new JsonObject
                    {
                        ["type"] = typeName,
                        ["method"] = methodName,
                    });
            }
            catch (McpError error)
            {
                // No worker answered, so the task did not run. The editor never
                // runs project code itself, so the refusal names that.
                throw NoWorkerAvailable(error.Message);
            }

            if (!outcome.Succeeded)
            {
                throw TaskFailure(outcome.Failure!);
            }

            JsonObject result = outcome.Result!;
            JsonObject payload = new JsonObject
            {
                ["ok"] = true,
                ["method"] = methodReference,
                ["declaringType"] = Text(result["type"]) ?? typeName,
                ["result"] = result["returned"]?.DeepClone(),
            };
            return ToolOutput.Untrusted(ExecuteMethodOrigin, payload);
        }

        // The worker names the project in its own diagnostics; the project
        // folder is the name the editor knows.
        private static string ProjectNameOf(string root)
        {
            string trimmed = root.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
            string name = Path.GetFileName(trimmed);
            return string.IsNullOrWhiteSpace(name) ? "project" : name;
        }

        // The worker resolves a method by its declaring type and its method
        // name, so the reference is split at its last dot.
        private static void SplitMethodReference(
            string methodReference,
            out string typeName,
            out string methodName)
        {
            int split = methodReference.LastIndexOf('.');
            if (split <= 0 || split == methodReference.Length - 1)
            {
                throw new McpError.InvalidParams(
                    "editor.execute_method requires a fully qualified method name such as 'Namespace.Type.MethodName'");
            }

            typeName = methodReference.Substring(0, split);
            methodName = methodReference.Substring(split + 1);
        }

        // Every structured worker failure keeps its own outcome, so a caller
        // can tell an unsupported task from a failed one and from a missing
        // worker.
        private static McpError TaskFailure(EditTaskFailure failure)
        {
            switch (failure.Kind)
            {
                case EditTaskFailure.KindUnsupportedTask:
                    return new McpError.InvalidRequest(
                        "editor.execute_method is not supported by the worker: " + failure.Message);
                case EditTaskFailure.KindInvalidRequest:
                    return new McpError.InvalidParams(
                        "editor.execute_method sent an invalid request to the worker: " + failure.Message);
                case EditTaskFailure.KindWorkerUnavailable:
                    return NoWorkerAvailable(failure.Message);
                case EditTaskFailure.KindTaskFailed:
                    return new McpError.InvalidRequest(
                        "editor.execute_method failed in the worker: " + failure.Message);
                default:
                    return new McpError.InvalidRequest(
                        "editor.execute_method failed in the worker (" + failure.Kind + "): " + failure.Message);
            }
        }

        // No worker means the task did not run. The editor never runs project
        // code itself, so it never falls back to an in-process execution.
        private static McpError.InvalidRequest NoWorkerAvailable(string message)
        {
            return new McpError.InvalidRequest(
                "editor.execute_method has no worker available: " + message
                + "; project code runs in a worker, so stage a worker bundle and retry");
        }

        private static string? Text(JsonNode? node)
        {
            return node is JsonValue value && value.TryGetValue(out string? text)
                ? text
                : null;
        }
    }
}
