using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.Loader;
using System.Text.Json.Nodes;
using Unitas.Bridge.Scripting;
using Unitas.Editor.Mcp;
using Unitas.Scripting;
using UnityEngine;

namespace Unitas.Editor.Tests
{
    // Probe method the worker resolves through the compile-time registry, the
    // way the generated glue registers an [EditorCallableMethod] script method.
    // The counter records every in-process invocation: project code runs in a
    // worker, so the editor process must never run it.
    public static class ExecuteMethodProbe
    {
        private static int invocations;

        [EditorCallableMethod]
        public static string Ping()
        {
            invocations++;
            return "pong";
        }

        public static int Invocations => invocations;

        public static void ResetInvocations()
        {
            invocations = 0;
        }
    }

    public static class ExecuteMethodToolsTests
    {
        private const string ProbeTypeName = "Unitas.Editor.Tests.ExecuteMethodProbe";
        private const string ProbeMethodName = ProbeTypeName + ".Ping";

        public static void Run()
        {
            ToolIsRegisteredWithExecuteProjectCodeScopeAndMethodSchema();
            MapsAWorkerOutcomeOntoTheToolEnvelope();
            MapsAnUnsupportedTaskOntoAToolFailure();
            MapsATaskFailureOntoAToolFailure();
            MapsAnInvalidRequestOntoAToolFailure();
            ReportsNoWorkerAvailableAsItsOwnOutcome();
            ReportsAWorkerThatCannotStartAsNoWorkerAvailable();
            TheEditorProcessNeverLoadsOrRunsProjectCode();
            TheEditorNeverAsksForTheProjectScriptAssembly();
            RefusesCallerWithoutExecuteProjectCodeScope();
            RecordsAnAuditEntryForTheInvocation();
            DiscoversEditorCallableMethodsAndEmitsGlueRegistration();
            TheLiveHostRegistersTheExecuteMethodTool();
        }

        private static void ToolIsRegisteredWithExecuteProjectCodeScopeAndMethodSchema()
        {
            using RecordingWorker worker = new RecordingWorker();
            using EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker);
            using McpHost host = CreateHost(manager, grantExecuteProjectCode: false, out _);
            ToolDefinition? definition = null;
            foreach (ToolDefinition candidate in host.ListTools())
            {
                if (candidate.Name == "editor.execute_method")
                {
                    definition = candidate;
                    break;
                }
            }

            Check.That("execute-method: tool is registered", definition != null);
            Check.Equal(
                "execute-method: scope gate is ExecuteProjectCode",
                Scopes.AsString(Scope.ExecuteProjectCode),
                Scopes.AsString(definition!.RequiredScope));
            JsonObject schema = (JsonObject)definition.InputSchema;
            Check.Equal("execute-method: schema requires method", "method", schema["required"]![0]!.GetValue<string>());
            Check.That(
                "execute-method: schema declares method as string",
                schema["properties"]?["method"]?["type"]?.GetValue<string>() == "string");
            Check.That(
                "execute-method: schema declares projectPath as string",
                schema["properties"]?["projectPath"]?["type"]?.GetValue<string>() == "string");
            Check.That(
                "execute-method: description names the EditorCallableMethod annotation",
                definition.Description.Contains("EditorCallableMethod", StringComparison.Ordinal));
        }

        // The worker owns the execution: its answer becomes the tool payload.
        private static void MapsAWorkerOutcomeOntoTheToolEnvelope()
        {
            string project = CreateProject("worker-outcome");
            try
            {
                using RecordingWorker worker = new RecordingWorker();
                worker.EnqueueResponse(SuccessResponse("pong"));
                using EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker);
                using McpHost host = CreateHost(manager, grantExecuteProjectCode: true, out string sessionId);

                JsonObject envelope = CallExecuteMethod(host, sessionId, project, ProbeMethodName);

                Check.That("execute-method: the result is an untrusted envelope", UntrustedContent.IsEnvelope(envelope));
                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal("execute-method: ok is true", true, content["ok"]?.GetValue<bool>() ?? false);
                Check.Equal(
                    "execute-method: the requested method is reported",
                    ProbeMethodName,
                    content["method"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "execute-method: the declaring type is reported",
                    ProbeTypeName,
                    content["declaringType"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "execute-method: the worker result is returned",
                    "pong",
                    content["result"]?.GetValue<string>() ?? string.Empty);

                JsonObject sent = worker.LastCommand!;
                Check.Equal(
                    "execute-method: the task kind is execute_method",
                    "execute_method",
                    Text(sent["task"]));
                Check.Equal(
                    "execute-method: the worker receives the declaring type",
                    ProbeTypeName,
                    Text(sent["args"]?["type"]));
                Check.Equal(
                    "execute-method: the worker receives the method name",
                    "Ping",
                    Text(sent["args"]?["method"]));
                Check.Equal(
                    "execute-method: the worker receives the project root",
                    project,
                    Text(sent["project"]?["root"]));
                Check.That(
                    "execute-method: the task worker is released after the task",
                    worker.Disposed);
            }
            finally
            {
                Directory.Delete(project, recursive: true);
            }
        }

        private static void MapsAnUnsupportedTaskOntoAToolFailure()
        {
            string project = CreateProject("unsupported-task");
            try
            {
                using RecordingWorker worker = new RecordingWorker();
                worker.EnqueueResponse(FailureResponse(
                    EditTaskFailure.KindUnsupportedTask,
                    "the worker cannot execute execute_method"));
                using EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker);
                using McpHost host = CreateHost(manager, grantExecuteProjectCode: true, out string sessionId);

                string? failure = CaptureFailure(host, sessionId, project, ProbeMethodName);

                Check.That(
                    "execute-method: an unsupported task is a structured refusal",
                    failure != null && failure.Contains("not supported by the worker", StringComparison.Ordinal));
                Check.That(
                    "execute-method: the unsupported task message survives",
                    failure != null
                    && failure.Contains("the worker cannot execute execute_method", StringComparison.Ordinal));
            }
            finally
            {
                Directory.Delete(project, recursive: true);
            }
        }

        private static void MapsATaskFailureOntoAToolFailure()
        {
            string project = CreateProject("task-failed");
            try
            {
                using RecordingWorker worker = new RecordingWorker();
                worker.EnqueueResponse(FailureResponse(
                    EditTaskFailure.KindTaskFailed,
                    "method '" + ProbeMethodName
                    + "' is not registered; the project method contract is a parameterless static method"
                    + " marked [EditorCallableMethod]"));
                using EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker);
                using McpHost host = CreateHost(manager, grantExecuteProjectCode: true, out string sessionId);

                string? failure = CaptureFailure(host, sessionId, project, ProbeMethodName);

                Check.That(
                    "execute-method: a failed task is a structured refusal",
                    failure != null && failure.Contains("failed in the worker", StringComparison.Ordinal));
                Check.That(
                    "execute-method: the task failure names the method contract",
                    failure != null && failure.Contains("EditorCallableMethod", StringComparison.Ordinal));
            }
            finally
            {
                Directory.Delete(project, recursive: true);
            }
        }

        private static void MapsAnInvalidRequestOntoAToolFailure()
        {
            string project = CreateProject("invalid-request");
            try
            {
                using RecordingWorker worker = new RecordingWorker();
                worker.EnqueueResponse(FailureResponse(
                    EditTaskFailure.KindInvalidRequest,
                    "execute_method requires a 'type' name"));
                using EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker);
                using McpHost host = CreateHost(manager, grantExecuteProjectCode: true, out string sessionId);

                string? failure = CaptureFailure(host, sessionId, project, ProbeMethodName);

                Check.That(
                    "execute-method: an invalid request is a structured refusal",
                    failure != null
                    && failure.Contains("sent an invalid request to the worker", StringComparison.Ordinal));
                Check.That(
                    "execute-method: the invalid request message survives",
                    failure != null
                    && failure.Contains("execute_method requires a 'type' name", StringComparison.Ordinal));
            }
            finally
            {
                Directory.Delete(project, recursive: true);
            }
        }

        // No worker is its own outcome, not a task failure: the task did not
        // run at all.
        private static void ReportsNoWorkerAvailableAsItsOwnOutcome()
        {
            string project = CreateProject("worker-unavailable");
            try
            {
                using RecordingWorker worker = new RecordingWorker();
                worker.EnqueueResponse(FailureResponse(
                    EditTaskFailure.KindWorkerUnavailable,
                    "edit task 'execute_method' needs a live player worker"));
                using EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker);
                using McpHost host = CreateHost(manager, grantExecuteProjectCode: true, out string sessionId);

                string? failure = CaptureFailure(host, sessionId, project, ProbeMethodName);

                Check.That(
                    "execute-method: a missing worker is a distinct outcome",
                    failure != null && failure.Contains("no worker available", StringComparison.Ordinal));
                Check.That(
                    "execute-method: a missing worker is not a task failure",
                    failure == null || !failure.Contains("failed in the worker", StringComparison.Ordinal));
                Check.That(
                    "execute-method: the missing worker message survives",
                    failure != null
                    && failure.Contains("needs a live player worker", StringComparison.Ordinal));
            }
            finally
            {
                Directory.Delete(project, recursive: true);
            }
        }

        // A worker that cannot start leaves the task undone, and the editor
        // says so instead of running the method in its own process.
        private static void ReportsAWorkerThatCannotStartAsNoWorkerAvailable()
        {
            string project = CreateProject("worker-cannot-start");
            try
            {
                using McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
                using EditTaskWorkerManager manager = new EditTaskWorkerManager(
                    _ => throw new McpError.InvalidRequest("play session ended: worker process exited"));
                ExecuteMethodTools.Register(host, manager);
                string sessionId = host.CreateSession(new SessionIdentity("agent-a", "cli", "person-1"));
                host.GrantScope(sessionId, Scope.ExecuteProjectCode, GrantAuthority.Person);

                string? failure = CaptureFailure(host, sessionId, project, ProbeMethodName);

                Check.That(
                    "execute-method: a worker that cannot start is a distinct outcome",
                    failure != null && failure.Contains("no worker available", StringComparison.Ordinal));
                Check.That(
                    "execute-method: the worker start failure survives",
                    failure != null && failure.Contains("worker process exited", StringComparison.Ordinal));
            }
            finally
            {
                Directory.Delete(project, recursive: true);
            }
        }

        // Project code runs in a worker. The editor process must not load the
        // project script assembly into a load context and must not run the
        // method itself.
        private static void TheEditorProcessNeverLoadsOrRunsProjectCode()
        {
            string project = CreateProjectWithProbeAssembly("no-in-process-load");
            string assemblyPath = Path.Combine(
                project,
                "Library",
                "UnitasScriptAssemblies",
                "Assembly-CSharp.dll");
            ExecuteMethodProbe.ResetInvocations();
            EditorMethodRegistry.Clear();
            EditorMethodRegistry.Register(ProbeMethodName, () => ExecuteMethodProbe.Ping());
            try
            {
                using RecordingWorker worker = new RecordingWorker();
                worker.EnqueueResponse(SuccessResponse("pong"));
                worker.EnqueueResponse(SuccessResponse("pong"));
                using EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker);
                using McpHost host = CreateHost(manager, grantExecuteProjectCode: true, out string sessionId);

                // The first call warms the tool path; the measured call is the
                // second one, so a lazy framework load is not mistaken for a
                // project assembly load.
                CallExecuteMethod(host, sessionId, project, ProbeMethodName);
                int assembliesBefore = AssemblyLoadContext.Default.Assemblies.Count();
                CallExecuteMethod(host, sessionId, project, ProbeMethodName);

                Check.That(
                    "execute-method: the editor process loads no project script assembly",
                    !IsAssemblyLoadedFrom(assemblyPath));
                Check.Equal(
                    "execute-method: the editor process loads no assembly for the task",
                    assembliesBefore,
                    AssemblyLoadContext.Default.Assemblies.Count());
                Check.Equal(
                    "execute-method: the editor process runs no project code",
                    0,
                    ExecuteMethodProbe.Invocations);
            }
            finally
            {
                Directory.Delete(project, recursive: true);
            }
        }

        // The editor never asks for the project's compiled script assembly: the
        // worker owns the project code, so a project without one still runs.
        private static void TheEditorNeverAsksForTheProjectScriptAssembly()
        {
            string project = CreateProject("no-script-assembly");
            try
            {
                using RecordingWorker worker = new RecordingWorker();
                worker.EnqueueResponse(SuccessResponse("pong"));
                using EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker);
                using McpHost host = CreateHost(manager, grantExecuteProjectCode: true, out string sessionId);

                JsonObject envelope = CallExecuteMethod(host, sessionId, project, ProbeMethodName);

                Check.That(
                    "execute-method: a project without a script assembly still runs the task",
                    UntrustedContent.IsEnvelope(envelope));
            }
            finally
            {
                Directory.Delete(project, recursive: true);
            }
        }

        private static void RefusesCallerWithoutExecuteProjectCodeScope()
        {
            string project = CreateProject("unscoped");
            try
            {
                using RecordingWorker worker = new RecordingWorker();
                worker.EnqueueResponse(SuccessResponse("pong"));
                using EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker);
                using McpHost host = CreateHost(manager, grantExecuteProjectCode: false, out string sessionId);

                string? failure = CaptureFailure(host, sessionId, project, ProbeMethodName);

                Check.That(
                    "execute-method: caller without ExecuteProjectCode is refused",
                    failure != null && failure.Contains("scope", StringComparison.OrdinalIgnoreCase));
            }
            finally
            {
                Directory.Delete(project, recursive: true);
            }
        }

        private static void RecordsAnAuditEntryForTheInvocation()
        {
            string project = CreateProject("audit");
            try
            {
                using RecordingWorker worker = new RecordingWorker();
                worker.EnqueueResponse(SuccessResponse("pong"));
                using EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker);
                using McpHost host = CreateHost(manager, grantExecuteProjectCode: true, out string sessionId);

                CallExecuteMethod(host, sessionId, project, ProbeMethodName);

                AuditRecord? record = null;
                foreach (AuditRecord candidate in host.Audit.Records)
                {
                    if (candidate.TargetKind == AuditTargetKind.Tool
                        && candidate.Target == "editor.execute_method")
                    {
                        record = candidate;
                        break;
                    }
                }

                Check.That("execute-method: invocation is audited", record != null);
                Check.That(
                    "execute-method: audit outcome is allowed",
                    record!.Outcome is AuditOutcome.Allowed);
            }
            finally
            {
                Directory.Delete(project, recursive: true);
            }
        }

        private static void DiscoversEditorCallableMethodsAndEmitsGlueRegistration()
        {
            string directory = Path.Combine(
                Path.GetTempPath(),
                "unitas-execute-method-discovery-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(directory);
            try
            {
                string sourcePath = Path.Combine(directory, "EditorScript.cs");
                File.WriteAllText(
                    sourcePath,
                    "namespace Sample.Editor\n"
                    + "{\n"
                    + "    public static class BuildScript\n"
                    + "    {\n"
                    + "        [EditorCallableMethod]\n"
                    + "        public static void PerformBuild() { }\n"
                    + "\n"
                    + "        [EditorCallableMethod]\n"
                    + "        public static string Describe() { return \"build\"; }\n"
                    + "    }\n"
                    + "}\n");

                List<EditorCallableMethodBinding> discovered =
                    ScriptAnalyzerAndGlueGenerator.DiscoverEditorCallableMethodsForAssembly(
                        new[] { sourcePath },
                        new HashSet<string>(StringComparer.Ordinal));
                Check.Equal("execute-method: two marked methods are discovered", 2, discovered.Count);
                Check.Equal(
                    "execute-method: the void method is discovered",
                    "Sample.Editor.BuildScript.PerformBuild",
                    discovered[0].FullTypeName + "." + discovered[0].MethodName);
                Check.That(
                    "execute-method: the void method is marked as void",
                    discovered[0].ReturnsVoid);
                Check.That(
                    "execute-method: the value method is marked as returning a value",
                    !discovered[1].ReturnsVoid);

                string glueSource = ScriptAnalyzerAndGlueGenerator.GenerateGlueSource(
                    Array.Empty<ScriptGuidBinding>(),
                    Array.Empty<SerializableTypeBinding>(),
                    Array.Empty<RuntimeInitializeMethodBinding>(),
                    discovered);
                Check.That(
                    "execute-method: the glue registers the marked method",
                    glueSource.Contains(
                        "EditorMethodRegistry.Register(\n                \"Sample.Editor.BuildScript.PerformBuild\"",
                        StringComparison.Ordinal));
            }
            finally
            {
                Directory.Delete(directory, recursive: true);
            }
        }

        private static void TheLiveHostRegistersTheExecuteMethodTool()
        {
            using McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            using PlaySessionManager playSessions = new PlaySessionManager();
            BuiltinDefaults.RegisterAll(host, playSessions);

            ToolDefinition? definition = null;
            foreach (ToolDefinition candidate in host.ListTools())
            {
                if (candidate.Name == "editor.execute_method")
                {
                    definition = candidate;
                    break;
                }
            }

            Check.That("execute-method: the live host registers the tool", definition != null);
            Check.Equal(
                "execute-method: the live host gates the tool with execute-project-code",
                Scopes.AsString(Scope.ExecuteProjectCode),
                Scopes.AsString(definition!.RequiredScope));
        }

        private static McpHost CreateHost(
            EditTaskWorkerManager manager,
            bool grantExecuteProjectCode,
            out string sessionId)
        {
            McpHost host = BuiltinDefaults.CreateHostWithDefaults(new FixedClock(1_700_000_000_000L));
            ExecuteMethodTools.Register(host, manager);
            string created = host.CreateSession(new SessionIdentity("agent-a", "cli", "person-1"));
            if (grantExecuteProjectCode)
            {
                host.GrantScope(created, Scope.ExecuteProjectCode, GrantAuthority.Person);
            }

            sessionId = created;
            return host;
        }

        private static JsonObject SuccessResponse(string returned)
        {
            return new JsonObject
            {
                ["ok"] = true,
                ["result"] = new JsonObject
                {
                    ["type"] = ProbeTypeName,
                    ["method"] = "Ping",
                    ["returned"] = returned,
                },
            };
        }

        private static JsonObject FailureResponse(string kind, string message)
        {
            return new JsonObject
            {
                ["ok"] = false,
                ["error"] = new JsonObject
                {
                    ["kind"] = kind,
                    ["message"] = message,
                },
            };
        }

        private static string CreateProject(string name)
        {
            string project = Path.Combine(
                Path.GetTempPath(),
                "unitas-execute-method-" + name + "-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(project);
            return project;
        }

        private static string CreateProjectWithProbeAssembly(string name)
        {
            string project = CreateProject(name);
            string assemblyDirectory = Path.Combine(project, "Library", "UnitasScriptAssemblies");
            Directory.CreateDirectory(assemblyDirectory);
            File.Copy(
                typeof(ExecuteMethodProbe).Assembly.Location,
                Path.Combine(assemblyDirectory, "Assembly-CSharp.dll"),
                overwrite: true);
            return project;
        }

        private static bool IsAssemblyLoadedFrom(string path)
        {
            string full = Path.GetFullPath(path);
            return AssemblyLoadContext.Default.Assemblies.Any(
                assembly => !assembly.IsDynamic
                    && string.Equals(assembly.Location, full, StringComparison.Ordinal));
        }

        private static JsonObject CallExecuteMethod(McpHost host, string sessionId, string project, string method)
        {
            return (JsonObject)host.CallTool(
                sessionId,
                "editor.execute_method",
                new JsonObject
                {
                    ["projectPath"] = project,
                    ["method"] = method,
                });
        }

        private static string? CaptureFailure(McpHost host, string sessionId, string project, string method)
        {
            try
            {
                CallExecuteMethod(host, sessionId, project, method);
                return null;
            }
            catch (McpError error)
            {
                return error.Message;
            }
        }

        private static string Text(JsonNode? node)
        {
            return node is JsonValue value && value.TryGetValue(out string? text)
                ? text
                : node?.ToJsonString() ?? string.Empty;
        }

        // The recording worker answers the edit-task protocol without a
        // process, so the tool's mapping of a worker outcome is what the test
        // observes.
        private sealed class RecordingWorker : IPlayWorker
        {
            private readonly Queue<JsonObject> responses = new Queue<JsonObject>();

            public JsonObject? LastCommand { get; private set; }

            public bool Disposed { get; private set; }

            public bool HasExited => false;

            public int? ExitCode => null;

            public int? ProcessId => 4242;

            public void EnqueueResponse(JsonObject response)
            {
                responses.Enqueue(response);
            }

            public JsonObject SendCommand(JsonObject command)
            {
                LastCommand = command;
                if (responses.Count == 0)
                {
                    throw new McpError.InvalidRequest(
                        "play session ended: worker process exited (test queue empty)");
                }

                return responses.Dequeue();
            }

            public void Kill()
            {
            }

            public void Dispose()
            {
                Disposed = true;
            }
        }
    }
}
