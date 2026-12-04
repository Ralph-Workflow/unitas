using System;
using System.Globalization;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;
using Unitas.Scripting;

namespace Unitas.Editor.Tests.Play
{
    public static class ScenarioToolsTests
    {
        // The sample's acceptance scenarios for the current twelve-pickup
        // arena; the older collect_all_pickups/restart_recovery documents
        // still describe the pre-marble-rush four-pickup route.
        private const string CollectScenario = "samples/marble-rush/Scenarios/collect_all.json";
        private const string RestartScenario = "samples/marble-rush/Scenarios/retry_clean.json";
        private const string ScenePath = "samples/marble-rush/Assets/Scenes/MarbleRush.unity";

        public static void Run()
        {
            Time("CliArgsParsesRunScenarioOption", CliArgsParsesRunScenarioOption);
            Time("EnsureSampleProjectScriptsCompiled", EnsureSampleProjectScriptsCompiled);
            Time("RegisteredToolRunsCollectAllPickupsWithAllCheckpointsPassed", RegisteredToolRunsCollectAllPickupsWithAllCheckpointsPassed);
            Time("RegisteredToolRunsRestartRecoveryWithExpectedObservations", RegisteredToolRunsRestartRecoveryWithExpectedObservations);
            Time("RegisteredToolRunsPerfAssertCheckpoint", RegisteredToolRunsPerfAssertCheckpoint);
            Time("RegisteredToolReportsMissingScenarioFileAsMcpError", RegisteredToolReportsMissingScenarioFileAsMcpError);
            Time("SubstituteCreatedFileIdReplacesAndRequiresCreate", SubstituteCreatedFileIdReplacesAndRequiresCreate);
            Time("HeadlessCliMapsScenarioOutcomeToExitCodes", HeadlessCliMapsScenarioOutcomeToExitCodes);
            Time("CreateEditorStepBindsTheDestroyStepToTheAppliedFileId", CreateEditorStepBindsTheDestroyStepToTheAppliedFileId);
            Time("PlayWorkerPathFormSurvivesDocumentOnlyRejection", PlayWorkerPathFormSurvivesDocumentOnlyRejection);
            Time("RegisteredToolRunsBonusPickupAcceptanceWithoutInvalidRequest", RegisteredToolRunsBonusPickupAcceptanceWithoutInvalidRequest);
        }

        // TEMP-INSTRUMENTATION
        private static void Time(string name, Action action)
        {
            System.Diagnostics.Stopwatch watch = System.Diagnostics.Stopwatch.StartNew();
            action();
            watch.Stop();
            System.Console.WriteLine("TIMING " + name + " " + watch.Elapsed.TotalSeconds.ToString("F2", CultureInfo.InvariantCulture));
        }

        private static void CliArgsParsesRunScenarioOption()
        {
            CliArgs parsed = CliArgs.Parse(
                new[] { "-batchmode", "-runScenario", "samples/marble-rush/Scenarios/collect_all.json" });
            Check.Equal(
                "cli-args: runScenario parsed",
                "samples/marble-rush/Scenarios/collect_all.json",
                parsed.RunScenario ?? string.Empty);
            Check.Equal("cli-args: zero unrecognized arguments with -runScenario", 0, parsed.UnrecognizedArguments.Count);
            Check.Equal("cli-args: zero missing values with -runScenario", 0, parsed.MissingValueArguments.Count);

            CliArgs missing = CliArgs.Parse(new[] { "-runScenario" });
            Check.Equal("cli-args: -runScenario without value reports a missing value", 1, missing.MissingValueArguments.Count);
            Check.Equal("cli-args: missing option name is -runScenario", "-runScenario", missing.MissingValueArguments[0]);
        }

        // The scenarios drive the real marble-rush project, so the editor can
        // only load its scripts when the project is compiled. The compiled
        // output is rebuilt from the current sources because a compile state
        // left behind by another lane can name an assembly as current while
        // the file on disk still comes from older sources.
        private static void EnsureSampleProjectScriptsCompiled()
        {
            string projectRoot = ResolveRepoDirectory("samples/marble-rush");
            ScriptCompilationResult result = ScriptCompilation.CompileProject(
                projectRoot,
                new ScriptCompilationOptions());
            Check.That("scenario-run: the sample project scripts compile", result.Succeeded);
        }

        private static void RegisteredToolRunsCollectAllPickupsWithAllCheckpointsPassed()
        {
            using McpHost host = CreateScenarioHost(out string sessionId);
            JsonObject envelope = RunScenario(host, sessionId, CollectScenario);

            Check.That("scenario-run: collect envelope is untrusted", UntrustedContent.IsEnvelope(envelope));
            JsonObject content = (JsonObject)envelope["content"]!;
            Check.Equal("scenario-run: collect ok is true", true, content["ok"]?.GetValue<bool>() ?? false);
            Check.Equal("scenario-run: collect status is passed", "passed", content["status"]?.GetValue<string>() ?? string.Empty);
            Check.Equal("scenario-run: collect setup ok", true, content["setup"]?["ok"]?.GetValue<bool>() ?? false);

            JsonArray checkpoints = (JsonArray)content["checkpoints"]!;
            Check.Equal("scenario-run: collect reports 5 checkpoints", 5, checkpoints.Count);
            int passed = 0;
            foreach (JsonNode? node in checkpoints)
            {
                JsonObject checkpoint = (JsonObject)node!;
                if (string.Equals(
                        checkpoint["status"]?.GetValue<string>(),
                        "passed",
                        StringComparison.Ordinal))
                {
                    passed++;
                }
            }

            Check.Equal("scenario-run: collect all 5 checkpoints passed", 5, passed);
            JsonObject totalFrames = FindCheckpoint(content, "frame_count_sanity");
            Check.Equal(
                "scenario-run: collect total frames observed",
                "443",
                totalFrames["observed"]?.GetValue<string>() ?? string.Empty);
            Check.That("scenario-run: collect result carries an operation handle", envelope["operationId"] != null);
            string operationId = envelope["operationId"]!.GetValue<string>();
            Check.Equal(
                "scenario-run: collect operation is completed",
                "completed",
                host.GetOperation(operationId).State.StatusString);
        }

        private static void RegisteredToolRunsRestartRecoveryWithExpectedObservations()
        {
            using McpHost host = CreateScenarioHost(out string sessionId);
            JsonObject envelope = RunScenario(host, sessionId, RestartScenario);

            JsonObject content = (JsonObject)envelope["content"]!;
            Check.Equal("scenario-run: restart ok is true", true, content["ok"]?.GetValue<bool>() ?? false);
            Check.Equal("scenario-run: restart status is passed", "passed", content["status"]?.GetValue<string>() ?? string.Empty);

            JsonObject restarted = FindCheckpoint(content, "player_back_at_start");
            double[] observed = ParseVector(restarted["observed"]?.GetValue<string>() ?? string.Empty);
            Check.That("scenario-run: restart lands on start x", Math.Abs(observed[0]) < 0.001);
            Check.That("scenario-run: restart lands on start y", Math.Abs(observed[1] - 0.5) < 0.001);
            Check.That("scenario-run: restart lands on start z", Math.Abs(observed[2]) < 0.001);

            Check.Equal("scenario-run: restart total frames observed", 170, TotalFrames(content));

            JsonObject retryLog = FindCheckpoint(content, "retry_contract_log");
            Check.Equal(
                "scenario-run: restart retry log checkpoint passed",
                "passed",
                retryLog["status"]?.GetValue<string>() ?? string.Empty);
        }

        private static void RegisteredToolRunsPerfAssertCheckpoint()
        {
            using McpHost host = CreateScenarioHost(out string sessionId);
            string directory = Path.Combine(
                Path.GetTempPath(),
                "unitas-scenario-perf-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(directory);
            try
            {
                JsonObject passingEnvelope = RunScenario(host, sessionId, WritePerfScenario(directory, "perf-passing", 100000.0));
                JsonObject passing = (JsonObject)passingEnvelope["content"]!;
                Check.Equal(
                    "scenario-run: perf scenario status is passed",
                    "passed",
                    passing["status"]?.GetValue<string>() ?? string.Empty);

                JsonArray steps = (JsonArray)passing["steps"]!;
                Check.That("scenario-run: perf scenario reports steps", steps.Count > 0);
                if (steps.Count > 0)
                {
                    JsonObject step = (JsonObject)steps[0]!;
                    double frameMs = step["frame_ms"]?.GetValue<double>() ?? -1.0;
                    Check.That("scenario-run: perf scenario step carries frame_ms", frameMs >= 0.0);
                }

                JsonObject passingCheckpoint = FindCheckpoint(passing, "frame_budget");
                Check.Equal(
                    "scenario-run: perf checkpoint passed",
                    "passed",
                    passingCheckpoint["status"]?.GetValue<string>() ?? string.Empty);
                Check.That(
                    "scenario-run: perf checkpoint states the expected ceiling",
                    (passingCheckpoint["expected"]?.GetValue<string>() ?? string.Empty).Contains("max_frame_ms", StringComparison.Ordinal));
                Check.That(
                    "scenario-run: perf checkpoint states the observed wall time",
                    (passingCheckpoint["observed"]?.GetValue<string>() ?? string.Empty).Contains("ms", StringComparison.Ordinal));

                JsonObject failingEnvelope = RunScenario(host, sessionId, WritePerfScenario(directory, "perf-failing", 0.0001));
                JsonObject failing = (JsonObject)failingEnvelope["content"]!;
                Check.Equal(
                    "scenario-run: perf scenario with a tight ceiling fails",
                    "failed",
                    failing["status"]?.GetValue<string>() ?? string.Empty);
                JsonObject failingCheckpoint = FindCheckpoint(failing, "frame_budget");
                Check.Equal(
                    "scenario-run: perf checkpoint with a tight ceiling fails",
                    "failed",
                    failingCheckpoint["status"]?.GetValue<string>() ?? string.Empty);
                Check.That(
                    "scenario-run: perf failure states the reason",
                    (failingCheckpoint["reason"]?.GetValue<string>() ?? string.Empty).Length > 0);
            }
            finally
            {
                Directory.Delete(directory, recursive: true);
            }
        }

        private static void RegisteredToolReportsMissingScenarioFileAsMcpError()
        {
            using McpHost host = CreateScenarioHost(out string sessionId);
            bool reported = false;
            try
            {
                host.CallTool(
                    sessionId,
                    "scenario.run",
                    new JsonObject { ["scenarioPath"] = "samples/marble-rush/Scenarios/no_such.scenario.json" });
            }
            catch (McpError.InvalidRequest)
            {
                reported = true;
            }

            Check.That("scenario-run: missing scenario file is a reported tool error", reported);
        }

        // The play worker's path form is the durable scenario mode: an older
        // control protocol rejects an inline document with bare "invalid
        // request", which is the failure the agent-authoring benchmark saw.
        // The editor must stage the prepared play document and name it by path.
        private static void PlayWorkerPathFormSurvivesDocumentOnlyRejection()
        {
            string directory = Path.Combine(
                Path.GetTempPath(),
                "unitas-scenario-path-form-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(directory);
            string? previousBinary = Environment.GetEnvironmentVariable(WorkerProcess.PlayerBinaryEnvVar);
            try
            {
                Environment.SetEnvironmentVariable(
                    WorkerProcess.PlayerBinaryEnvVar,
                    WritePathOnlyPlayer(directory));
                using McpHost host = CreateScenarioHost(out string sessionId);
                string failure = string.Empty;
                JsonObject? envelope = null;
                try
                {
                    envelope = RunScenario(host, sessionId, WritePassingScenario(directory));
                }
                catch (Exception error)
                {
                    failure = error.Message;
                }

                Check.That(
                    failure.Length == 0
                        ? "scenario-run: path-form worker accepts the staged play document"
                        : "scenario-run: path-form worker accepts the staged play document: " + failure,
                    failure.Length == 0 && envelope != null);
                if (envelope == null)
                {
                    return;
                }

                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal(
                    "scenario-run: path-form worker report is passed",
                    "passed",
                    content["status"]?.GetValue<string>() ?? string.Empty);
                Check.That(
                    "scenario-run: path-form mode does not surface invalid request",
                    !(content["error"]?.GetValue<string>() ?? string.Empty)
                        .Contains("invalid request", StringComparison.Ordinal));
            }
            finally
            {
                Environment.SetEnvironmentVariable(WorkerProcess.PlayerBinaryEnvVar, previousBinary);
                Directory.Delete(directory, recursive: true);
            }
        }

        // The agent-authoring acceptance document is the named scenario.run
        // mode the benchmark drives: it must reach the worker and return a
        // structured report instead of failing the play worker as invalid request.
        private static void RegisteredToolRunsBonusPickupAcceptanceWithoutInvalidRequest()
        {
            using McpHost host = CreateScenarioHost(out string sessionId);
            string projectRoot = ResolveRepoDirectory("samples/marble-rush");
            string failure = string.Empty;
            JsonObject? envelope = null;
            try
            {
                envelope = (JsonObject)host.CallTool(
                    sessionId,
                    "scenario.run",
                    new JsonObject
                    {
                        ["scenarioPath"] =
                            "Benchmarks/agent-authoring/bonus-pickup/acceptance.scenario.json",
                        ["projectPath"] = projectRoot,
                    });
            }
            catch (Exception error)
            {
                failure = error.Message;
            }

            Check.That(
                failure.Length == 0
                    ? "scenario-run: bonus-pickup acceptance reaches the play worker"
                    : "scenario-run: bonus-pickup acceptance reaches the play worker: " + failure,
                failure.Length == 0 && envelope != null);
            if (envelope == null)
            {
                return;
            }

            Check.That(
                "scenario-run: bonus-pickup acceptance does not fail as invalid request",
                !failure.Contains("invalid request", StringComparison.Ordinal));
            JsonObject content = (JsonObject)envelope["content"]!;
            Check.That(
                "scenario-run: bonus-pickup acceptance returns a scenario report",
                content["status"] != null);
            Check.That(
                "scenario-run: bonus-pickup acceptance reports checkpoints",
                content["checkpoints"] is JsonArray checkpoints && checkpoints.Count == 3);
        }

        private static void SubstituteCreatedFileIdReplacesAndRequiresCreate()
        {
            JsonObject arguments = new JsonObject
            {
                ["fileId"] = "$create.fileId",
                ["other"] = "untouched",
            };
            bool required = false;
            try
            {
                ScenarioTools.SubstituteCreatedFileId(arguments, null, "scene.destroy_object");
            }
            catch (McpError.InvalidParams)
            {
                required = true;
            }

            Check.That(
                "scenario-edit: a create reference without a create step is a params error",
                required);

            ScenarioTools.SubstituteCreatedFileId(arguments, JsonValue.Create(1000000604L), "scene.destroy_object");
            Check.Equal(
                "scenario-edit: the create reference resolves to the applied file id",
                "1000000604",
                arguments["fileId"]?.ToJsonString() ?? string.Empty);
            Check.Equal(
                "scenario-edit: other arguments survive the substitution",
                "untouched",
                arguments["other"]?.GetValue<string>() ?? string.Empty);
        }

        // A create step answers with an enveloped tool result, so the fileID it
        // applied lives in the content of that envelope; the destroy step that
        // follows has to receive that applied id.
        private static void CreateEditorStepBindsTheDestroyStepToTheAppliedFileId()
        {
            string directory = Path.Combine(
                Path.GetTempPath(),
                "unitas-scenario-create-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(directory);
            try
            {
                using McpHost host = CreateSceneScenarioHost(out string sessionId);
                string failure = string.Empty;
                JsonObject? envelope = null;
                try
                {
                    envelope = RunScenario(host, sessionId, WriteCreateDestroyScenario(directory));
                }
                catch (Exception error)
                {
                    failure = error.Message;
                }

                Check.That(
                    failure.Length == 0
                        ? "scenario-edit: the create and destroy editor steps run"
                        : "scenario-edit: the create and destroy editor steps run: " + failure,
                    failure.Length == 0 && envelope != null);
                if (envelope == null)
                {
                    return;
                }

                JsonArray editorSteps = (JsonArray)envelope["content"]!["editorSteps"]!;
                JsonNode createPayload = StepFor(editorSteps, "scene.create_object")["payload"]!;
                Check.That(
                    "scenario-edit: the create step answers with an enveloped payload",
                    UntrustedContent.IsEnvelope(createPayload));
                long createdFileId = createPayload["content"]?["fileId"]?.GetValue<long>() ?? 0;
                Check.That(
                    "scenario-edit: the create step reports the applied file id in its content",
                    createdFileId != 0);

                JsonNode destroyPayload = StepFor(editorSteps, "scene.destroy_object")["payload"]!;
                long destroyedFileId = destroyPayload["content"]?["fileId"]?.GetValue<long>() ?? 0;
                Check.Equal(
                    "scenario-edit: the destroy step receives the created file id",
                    createdFileId.ToString(CultureInfo.InvariantCulture),
                    destroyedFileId.ToString(CultureInfo.InvariantCulture));
            }
            finally
            {
                Directory.Delete(directory, recursive: true);
            }
        }

        private static void HeadlessCliMapsScenarioOutcomeToExitCodes()
        {
            string tempProject = Path.Combine(
                Path.GetTempPath(),
                "unitas-scenario-cli-test-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempProject);
            try
            {
                using McpHost host = BuiltinDefaults.CreateHostWithDefaults(new FixedClock(1_700_000_000_000L));
                ScenarioTools.Register(host);

                string passingScenario = WritePassingScenario(tempProject);
                CliResult success = HeadlessCli.Execute(
                    host,
                    new[]
                    {
                        "-batchmode",
                        "-nographics",
                        "-quit",
                        "-projectPath",
                        tempProject,
                        "-runScenario",
                        passingScenario,
                    });
                Check.Equal("scenario-cli: passing scenario exits 0", CliExitCode.Success, success.ExitCode);
                Check.Equal("scenario-cli: exit status name is Success", "Success", success.ExitStatusName);
                Check.Equal("scenario-cli: project.open and scenario.run operations recorded", 2, success.Operations.Count);
                Check.Equal(
                    "scenario-cli: scenario.run operation succeeded",
                    "succeeded",
                    success.Operations[1].Outcome);

                string failingScenario = WriteFailingScenario(tempProject);
                CliResult failure = HeadlessCli.Execute(
                    host,
                    new[]
                    {
                        "-batchmode",
                        "-quit",
                        "-projectPath",
                        tempProject,
                        "-runScenario",
                        failingScenario,
                    });
                Check.Equal(
                    "scenario-cli: failing scenario exits TestOrScenarioFailed (6)",
                    CliExitCode.TestOrScenarioFailed,
                    failure.ExitCode);
                Check.Equal(
                    "scenario-cli: failing exit status name is TestOrScenarioFailed",
                    "TestOrScenarioFailed",
                    failure.ExitStatusName);
            }
            finally
            {
                Directory.Delete(tempProject, recursive: true);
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

        // The editor steps of a scenario call the authoring tools, so the host
        // that runs them carries the scene tools as well.
        private static McpHost CreateSceneScenarioHost(out string sessionId)
        {
            McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            ScenarioTools.Register(host);
            ChangeSetStore store = new ChangeSetStore(host);
            SceneTools.Register(host, store);
            string created = host.CreateSession(new SessionIdentity("agent-a", "cli", "person-1"));
            host.GrantScope(created, Scope.ReadProject, GrantAuthority.Person);
            host.GrantScope(created, Scope.EditContent, GrantAuthority.Person);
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

        private static double[] ParseVector(string formatted)
        {
            string trimmed = formatted.Trim('(', ')');
            string[] parts = trimmed.Split(',');
            double[] values = new double[parts.Length];
            for (int index = 0; index < parts.Length; index++)
            {
                values[index] = double.Parse(parts[index].Trim(), CultureInfo.InvariantCulture);
            }

            return values;
        }

        private static JsonObject FindCheckpoint(JsonObject content, string id)
        {
            JsonArray checkpoints = (JsonArray)content["checkpoints"]!;
            foreach (JsonNode? node in checkpoints)
            {
                JsonObject checkpoint = (JsonObject)node!;
                if (string.Equals(checkpoint["id"]?.GetValue<string>(), id, StringComparison.Ordinal))
                {
                    return checkpoint;
                }
            }

            throw new InvalidOperationException("checkpoint not found: " + id);
        }

        private static int TotalFrames(JsonObject content)
        {
            JsonArray steps = (JsonArray)content["steps"]!;
            JsonObject last = (JsonObject)steps[steps.Count - 1]!;
            return last["frame_end"]?.GetValue<int>() ?? 0;
        }

        private static string WritePassingScenario(string directory)
        {
            JsonObject scenario = new JsonObject
            {
                ["name"] = "passing-checkpoint",
                ["scene"] = ResolveRepoPath(ScenePath),
                ["steps"] = new JsonArray(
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
                        ["id"] = "single-frame-count",
                        ["after_step"] = 1,
                        ["kind"] = "frame_count",
                        ["expected"] = 1,
                    }),
            };
            string path = Path.Combine(directory, "passing.scenario.json");
            File.WriteAllText(path, scenario.ToJsonString());
            return path;
        }

        private static string WritePerfScenario(string directory, string name, double maxFrameMs)
        {
            JsonObject scenario = new JsonObject
            {
                ["name"] = name,
                ["scene"] = ResolveRepoPath(ScenePath),
                ["steps"] = new JsonArray(
                    new JsonObject
                    {
                        ["tick"] = new JsonObject
                        {
                            ["frames"] = 4,
                            ["delta_seconds"] = 0.02,
                        },
                    }),
                ["checkpoints"] = new JsonArray(
                    new JsonObject
                    {
                        ["id"] = "frame_budget",
                        ["after_step"] = 1,
                        ["kind"] = "perf_assert",
                        ["max_frame_ms"] = maxFrameMs,
                    }),
            };
            string path = Path.Combine(directory, name + ".scenario.json");
            File.WriteAllText(path, scenario.ToJsonString());
            return path;
        }

        private static string WriteCreateDestroyScenario(string directory)
        {
            JsonObject scenario = new JsonObject
            {
                ["name"] = "create-destroy-round-trip",
                ["scene"] = ResolveRepoPath(ScenePath),
                ["steps"] = new JsonArray(
                    new JsonObject
                    {
                        ["editor_tool"] = new JsonObject
                        {
                            ["tool"] = "scene.open",
                            ["arguments"] = new JsonObject
                            {
                                ["path"] = "Assets/Scenes/MarbleRush.unity",
                            },
                        },
                    },
                    new JsonObject
                    {
                        ["editor_tool"] = new JsonObject
                        {
                            ["tool"] = "scene.create_object",
                            ["arguments"] = new JsonObject
                            {
                                ["name"] = "ScenarioCreatedProbe",
                            },
                        },
                    },
                    new JsonObject
                    {
                        ["editor_tool"] = new JsonObject
                        {
                            ["tool"] = "scene.destroy_object",
                            ["arguments"] = new JsonObject
                            {
                                ["fileId"] = "$create.fileId",
                            },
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
            };
            string path = Path.Combine(directory, "create-destroy.scenario.json");
            File.WriteAllText(path, scenario.ToJsonString());
            return path;
        }

        private static JsonObject StepFor(JsonArray editorSteps, string tool)
        {
            foreach (JsonNode? node in editorSteps)
            {
                JsonObject step = (JsonObject)node!;
                if (string.Equals(step["tool"]?.GetValue<string>(), tool, StringComparison.Ordinal))
                {
                    return step;
                }
            }

            throw new InvalidOperationException("editor step not found: " + tool);
        }

        private static string WriteFailingScenario(string directory)
        {
            JsonObject scenario = new JsonObject
            {
                ["name"] = "failing-checkpoint",
                ["scene"] = ResolveRepoPath(ScenePath),
                ["steps"] = new JsonArray(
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
                        ["id"] = "impossible-frame-count",
                        ["after_step"] = 1,
                        ["kind"] = "frame_count",
                        ["expected"] = 9999,
                    }),
            };
            string path = Path.Combine(directory, "failing.scenario.json");
            File.WriteAllText(path, scenario.ToJsonString());
            return path;
        }

        // A worker that speaks only the path form of the scenario command: an
        // inline document is the pre-isolation protocol rejection the benchmark
        // recorded as bare "invalid request".
        private static string WritePathOnlyPlayer(string directory)
        {
            string path = Path.Combine(directory, "path-only-player.py");
            File.WriteAllText(
                path,
                "#!/usr/bin/python3\n"
                + "import json, os, sys\n"
                + "for raw in sys.stdin:\n"
                + "    line = raw.strip()\n"
                + "    if not line:\n"
                + "        continue\n"
                + "    request = json.loads(line)\n"
                + "    if 'document' in request:\n"
                + "        print(json.dumps({'ok': False, 'error': 'invalid request'}), flush=True)\n"
                + "        continue\n"
                + "    scenario_path = request.get('path')\n"
                + "    if not isinstance(scenario_path, str) or not os.path.isfile(scenario_path):\n"
                + "        print(json.dumps({'ok': False, 'error': 'invalid request'}), flush=True)\n"
                + "        continue\n"
                + "    with open(scenario_path, encoding='utf-8') as handle:\n"
                + "        document = json.load(handle)\n"
                + "    report = {\n"
                + "        'scenario': document.get('name', 'path-only'),\n"
                + "        'status': 'passed',\n"
                + "        'setup': {'ok': True, 'scene': None, 'error': None},\n"
                + "        'steps': [],\n"
                + "        'checkpoints': [],\n"
                + "        'messages': [],\n"
                + "        'captures': [],\n"
                + "        'repeatable': None,\n"
                + "    }\n"
                + "    print(json.dumps({'ok': True, 'report': report}), flush=True)\n");
            if (!OperatingSystem.IsWindows())
            {
                File.SetUnixFileMode(
                    path,
                    UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute);
            }

            return path;
        }

        private static string ResolveRepoPath(string relativePath)
        {
            return ResolveFromWorkingDirectory(relativePath, File.Exists, "path");
        }

        private static string ResolveRepoDirectory(string relativePath)
        {
            return ResolveFromWorkingDirectory(relativePath, Directory.Exists, "directory");
        }

        private static string ResolveFromWorkingDirectory(
            string relativePath,
            Func<string, bool> exists,
            string kind)
        {
            DirectoryInfo? directory = new DirectoryInfo(Directory.GetCurrentDirectory());
            for (int depth = 0; depth < 12 && directory != null; depth++)
            {
                string candidate = Path.Combine(directory.FullName, relativePath);
                if (exists(candidate))
                {
                    return candidate;
                }

                directory = directory.Parent;
            }

            throw new FileNotFoundException(kind + " not found from current directory: " + relativePath);
        }
    }
}
