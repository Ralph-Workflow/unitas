using System;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests.Play
{
    public static class ScenarioIsolationTests
    {
        private const string ScenePath = "samples/marble-rush/Assets/Scenes/MarbleRush.unity";
        private const string ProjectScriptAssembly = "Assembly-CSharp";
        private const string CrashDiagnostic = "worker crashed before the scenario ran";

        public static void Run()
        {
            ScenarioRunsInAWorkerWithoutLoadingProjectCode();
            WorkerCrashFailsTheScenarioAndKeepsTheEditorUsable();
        }

        // The editor instance never loads or runs project code: the authoring
        // steps stay in the editor and the play document runs in a worker.
        private static void ScenarioRunsInAWorkerWithoutLoadingProjectCode()
        {
            using McpHost host = CreateScenarioHost(out string sessionId);
            bool loadedBefore = ProjectScriptAssemblyLoaded();

            string directory = Path.Combine(
                Path.GetTempPath(),
                "unitas-scenario-isolation-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(directory);
            try
            {
                JsonObject envelope = RunScenario(host, sessionId, WriteScenario(directory));
                JsonObject content = (JsonObject)envelope["content"]!;

                Check.Equal(
                    "scenario-isolation: the scenario passes in the worker",
                    true,
                    content["ok"]?.GetValue<bool>() ?? false);
                Check.Equal(
                    "scenario-isolation: the worker report carries the passed status",
                    "passed",
                    content["status"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "scenario-isolation: the editor owns the authoring steps",
                    "editor",
                    content["origin"]?["editor"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "scenario-isolation: the worker owns the play phase",
                    "worker",
                    content["origin"]?["play"]?.GetValue<string>() ?? string.Empty);

                int workerProcessId = ReadProcessId(content);
                Check.That(
                    "scenario-isolation: the play phase ran in another process",
                    workerProcessId != 0 && workerProcessId != Environment.ProcessId);
                Check.That(
                    "scenario-isolation: the scenario run did not load the project script assembly",
                    loadedBefore || !ProjectScriptAssemblyLoaded());

                JsonArray editorSteps = (JsonArray)content["editorSteps"]!;
                Check.That("scenario-isolation: the authoring step is reported", editorSteps.Count > 0);
                JsonObject step = (JsonObject)editorSteps[0]!;
                Check.Equal(
                    "scenario-isolation: the authoring step ran in the editor",
                    "editor",
                    step["origin"]?.GetValue<string>() ?? string.Empty);
                Check.That(
                    "scenario-isolation: the authoring step carries its wall time",
                    (step["duration_ms"]?.GetValue<double>() ?? -1.0) >= 0.0);
            }
            finally
            {
                Directory.Delete(directory, recursive: true);
            }
        }

        // A worker that dies during the play phase fails the scenario with the
        // worker's own diagnostics, and the editor instance stays alive.
        private static void WorkerCrashFailsTheScenarioAndKeepsTheEditorUsable()
        {
            using McpHost host = CreateScenarioHost(out string sessionId);

            string directory = Path.Combine(
                Path.GetTempPath(),
                "unitas-scenario-crash-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(directory);
            string? previousBinary = Environment.GetEnvironmentVariable(WorkerProcess.PlayerBinaryEnvVar);
            try
            {
                Environment.SetEnvironmentVariable(
                    WorkerProcess.PlayerBinaryEnvVar,
                    WriteCrashingPlayer(directory));

                string? failure = CaptureFailure(host, sessionId, WriteScenario(directory));
                Check.That("scenario-isolation: a crashed worker fails the scenario", failure != null);
                Check.That(
                    "scenario-isolation: the failure carries the worker diagnostics",
                    failure != null
                        && failure.Contains("worker stderr", StringComparison.Ordinal)
                        && failure.Contains(CrashDiagnostic, StringComparison.Ordinal));

                JsonObject status = (JsonObject)host.CallTool(
                    sessionId,
                    "project.status",
                    new JsonObject());
                Check.That(
                    "scenario-isolation: the editor keeps serving tools after the worker crashed",
                    status != null);
            }
            finally
            {
                Environment.SetEnvironmentVariable(WorkerProcess.PlayerBinaryEnvVar, previousBinary);
                Directory.Delete(directory, recursive: true);
            }
        }

        private static McpHost CreateScenarioHost(out string sessionId)
        {
            McpHost host = BuiltinDefaults.CreateHostWithDefaults(new FixedClock(1_700_000_000_000L));
            ScenarioTools.Register(host);
            string created = host.CreateSession(new SessionIdentity("agent-a", "cli", "person-1"));
            host.GrantScope(created, Scope.ExecuteProjectCode, GrantAuthority.Person);
            sessionId = created;
            return host;
        }

        private static JsonObject RunScenario(McpHost host, string sessionId, string scenarioPath)
        {
            return (JsonObject)host.CallTool(
                sessionId,
                "scenario.run",
                new JsonObject { ["scenarioPath"] = scenarioPath });
        }

        private static string? CaptureFailure(McpHost host, string sessionId, string scenarioPath)
        {
            try
            {
                RunScenario(host, sessionId, scenarioPath);
                return null;
            }
            catch (McpError error)
            {
                return error.Message;
            }
        }

        // The scenario names the scene by its absolute path, so the editor
        // rewrites it into the project relative form the worker opens.
        private static string WriteScenario(string directory)
        {
            JsonObject scenario = new JsonObject
            {
                ["name"] = "isolation-probe",
                ["steps"] = new JsonArray(
                    new JsonObject
                    {
                        ["editor_file_digest"] = new JsonObject
                        {
                            ["path"] = "Assets/Scenes/MarbleRush.unity",
                        },
                    },
                    new JsonObject
                    {
                        ["load_scene"] = new JsonObject
                        {
                            ["path"] = ResolveRepoPath(ScenePath),
                        },
                    },
                    new JsonObject
                    {
                        ["tick"] = new JsonObject
                        {
                            ["frames"] = 1,
                            ["delta_seconds"] = 0.02,
                        },
                    }),
                ["checkpoints"] = new JsonArray(
                    new JsonObject
                    {
                        ["id"] = "frame_count",
                        ["after_step"] = 2,
                        ["kind"] = "frame_count",
                        ["expected"] = 2,
                    }),
            };
            string path = Path.Combine(directory, "isolation.scenario.json");
            File.WriteAllText(path, scenario.ToJsonString());
            return path;
        }

        // The worker is the player binary, so a script that dies on startup
        // stands in for a worker that crashes during the play phase.
        private static string WriteCrashingPlayer(string directory)
        {
            string path = Path.Combine(directory, "crashing-player.sh");
            File.WriteAllText(
                path,
                "#!/bin/sh\necho \"" + CrashDiagnostic + "\" >&2\nexit 3\n");
            if (!OperatingSystem.IsWindows())
            {
                File.SetUnixFileMode(
                    path,
                    UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute);
            }

            return path;
        }

        private static bool ProjectScriptAssemblyLoaded()
        {
            foreach (var assembly in AppDomain.CurrentDomain.GetAssemblies())
            {
                if (string.Equals(
                        assembly.GetName().Name,
                        ProjectScriptAssembly,
                        StringComparison.Ordinal))
                {
                    return true;
                }
            }

            return false;
        }

        private static int ReadProcessId(JsonObject content)
        {
            if (content["worker"]?["process_id"] is JsonValue value
                && value.TryGetValue(out int processId))
            {
                return processId;
            }

            return 0;
        }

        private static string ResolveRepoPath(string relativePath)
        {
            DirectoryInfo? directory = new DirectoryInfo(Directory.GetCurrentDirectory());
            for (int depth = 0; depth < 12 && directory != null; depth++)
            {
                string candidate = Path.Combine(directory.FullName, relativePath);
                if (File.Exists(candidate))
                {
                    return candidate;
                }

                directory = directory.Parent;
            }

            throw new FileNotFoundException("path not found from current directory: " + relativePath);
        }
    }
}
