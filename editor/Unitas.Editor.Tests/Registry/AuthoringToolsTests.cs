using System;
using System.IO;
using System.Text.Json.Nodes;
using System.Threading;
using System.Threading.Tasks;
using Unitas.Benchmark;
using Unitas.Editor.Mcp;
using Unitas.Scripting;
using UnityEditor;

namespace Unitas.Editor.Tests
{
    public static class AuthoringToolsTests
    {
        public static void Run()
        {
            RegistersAuthoringToolsWithLeastPrivilegeScopes();
            ListReadWriteRoundTripRecordsAChangeSet();
            WriteOutsideTheProjectIsRefused();
            WriteRequiresTheEditScopes();
            WriteFileUnderTheDefaultPolicyStagesUntilApproved();
            WriteFileUnderHoldAgentWritesIsRefused();
            CompileReportsScriptDiagnostics();
            DiagnoseReportsStructuredDiagnostics();
            DiagnoseReportsASoundProject();
            TestRunReturnsAPassFailSummary();
            TestRunSurvivesThreadPoolNativeMetaScan();
            BenchmarkClientBoundsARequestAndNamesADeadEditor();
            ScenarioRunSurvivesThreadPoolRuntimeCreate();
            HeadlessCliRunTestsIsSupported();
            TheCommandPaletteListsTheRegisteredCommands();
            TheCommandPaletteRunsACommand();
            PlayModeRestoresTheEditTimeSceneState();
        }

        private static void RegistersAuthoringToolsWithLeastPrivilegeScopes()
        {
            using McpHost host = NewHost();
            ChangeSetStore store = new ChangeSetStore(host);
            ProjectTools.Register(host, store);
            ScriptTools.Register(host);
            TestTools.Register(host);

            Check.Equal(
                "authoring: three project tools and three pipeline tools are registered",
                6,
                host.ListTools().Count);
            Check.That(
                "authoring: project.list requires read-project",
                Scope.ReadProject == ScopeOf(host, "project.list"));
            Check.That(
                "authoring: project.read_file requires read-project",
                Scope.ReadProject == ScopeOf(host, "project.read_file"));
            Check.That(
                "authoring: project.write_file requires edit-content",
                Scope.EditContent == ScopeOf(host, "project.write_file"));
            Check.That(
                "authoring: scripts.compile requires edit-scripts",
                Scope.EditScripts == ScopeOf(host, "scripts.compile"));
            Check.That(
                "authoring: scripts.diagnose requires edit-scripts",
                Scope.EditScripts == ScopeOf(host, "scripts.diagnose"));
            Check.That(
                "authoring: tests.run requires execute-project-code",
                Scope.ExecuteProjectCode == ScopeOf(host, "tests.run"));
        }

        private static void ListReadWriteRoundTripRecordsAChangeSet()
        {
            string project = CreateProject("roundtrip", false);
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicyForLegacyEagerExpectations(project);
                ProjectTools.Register(host, store);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.EditContent, GrantAuthority.Person);

                JsonNode listEnvelope = host.CallTool(
                    session,
                    "project.list",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                    });
                JsonArray? entries = listEnvelope["content"]?["entries"] as JsonArray;
                Check.That("authoring: project.list returns entries", (entries?.Count ?? 0) > 0);

                JsonNode writeEnvelope = host.CallTool(
                    session,
                    "project.write_file",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = "Assets/Notes.md",
                        ["content"] = "first draft\n",
                    });
                Check.Equal(
                    "authoring: the write reports applied",
                    "applied",
                    writeEnvelope["content"]?["status"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "authoring: the write reaches the project file",
                    "first draft\n",
                    File.ReadAllText(Path.Combine(project, "Assets", "Notes.md")));

                JsonNode readEnvelope = host.CallTool(
                    session,
                    "project.read_file",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = "Assets/Notes.md",
                    });
                Check.Equal(
                    "authoring: the read returns the written text",
                    "first draft\n",
                    readEnvelope["content"]?["content"]?.GetValue<string>() ?? string.Empty);

                Check.Equal(
                    "authoring: the write recorded one change set",
                    1,
                    store.All.Count);
                JsonObject? operation = store.All[0].Operations[0];
                Check.Equal(
                    "authoring: the change set names the written path",
                    "Assets/Notes.md",
                    operation?["path"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "authoring: the change set keeps the text before the write",
                    string.Empty,
                    operation?["before"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "authoring: the change set keeps the text after the write",
                    "first draft\n",
                    operation?["after"]?.GetValue<string>() ?? string.Empty);

                host.CallTool(
                    session,
                    "project.write_file",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = "Assets/Notes.md",
                        ["content"] = "second draft\n",
                    });
                Check.Equal(
                    "authoring: the second write records the previous text",
                    "first draft\n",
                    store.All[1].Operations[0]?["before"]?.GetValue<string>() ?? string.Empty);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void WriteOutsideTheProjectIsRefused()
        {
            string project = CreateProject("escape", false);
            string outside = Path.Combine(Path.GetDirectoryName(project) ?? project, "escaped.txt");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                ProjectTools.Register(host, store);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.EditContent, GrantAuthority.Person);
                host.GrantScope(session, Scope.EditScripts, GrantAuthority.Person);

                McpError? error = null;
                try
                {
                    host.CallTool(
                        session,
                        "project.write_file",
                        new JsonObject
                        {
                            ["projectPath"] = project,
                            ["path"] = "../escaped.txt",
                            ["content"] = "escaped\n",
                        });
                }
                catch (McpError failure)
                {
                    error = failure;
                }

                Check.That(
                    "authoring: a write outside the project is refused",
                    error is McpError.InvalidRequest);
                Check.That(
                    "authoring: the refused write created no file outside the project",
                    !File.Exists(outside));
                Check.Equal(
                    "authoring: the refused write recorded no change set",
                    0,
                    store.All.Count);
            }
            finally
            {
                DeleteDirectory(project);
                if (File.Exists(outside))
                {
                    File.Delete(outside);
                }
            }
        }

        private static void WriteRequiresTheEditScopes()
        {
            string project = CreateProject("scopes", false);
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                ProjectTools.Register(host, store);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));

                McpError? readOnly = null;
                try
                {
                    host.CallTool(
                        session,
                        "project.write_file",
                        new JsonObject
                        {
                            ["projectPath"] = project,
                            ["path"] = "Assets/Notes.md",
                            ["content"] = "text\n",
                        });
                }
                catch (McpError failure)
                {
                    readOnly = failure;
                }

                Check.That(
                    "authoring: a write without edit-content is refused",
                    readOnly is McpError.MissingScope);
                Check.That(
                    "authoring: the refusal names the edit-content scope",
                    readOnly != null && readOnly.Message.Contains("edit-content", StringComparison.Ordinal));

                host.GrantScope(session, Scope.EditContent, GrantAuthority.Person);
                McpError? scriptOnly = null;
                try
                {
                    host.CallTool(
                        session,
                        "project.write_file",
                        new JsonObject
                        {
                            ["projectPath"] = project,
                            ["path"] = "Assets/Scripts/Extra.cs",
                            ["content"] = "public class Extra { }\n",
                        });
                }
                catch (McpError failure)
                {
                    scriptOnly = failure;
                }

                Check.That(
                    "authoring: a script write without edit-scripts is refused",
                    scriptOnly is McpError.MissingScope);
                Check.That(
                    "authoring: the script refusal names the edit-scripts scope",
                    scriptOnly != null && scriptOnly.Message.Contains("edit-scripts", StringComparison.Ordinal));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void WriteFileUnderTheDefaultPolicyStagesUntilApproved()
        {
            string project = CreateProject("staged-write", false);
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                ProjectTools.Register(host, store);
                Driver driver = new Driver();
                RegisterDriver(host, driver);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.EditContent, GrantAuthority.Person);
                host.GrantScope(session, Scope.ReadProject, GrantAuthority.Person);

                JsonNode envelope = host.CallTool(
                    session,
                    "project.write_file",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = "Assets/Staged.md",
                        ["content"] = "staged draft\n",
                    });
                Check.Equal(
                    "authoring: the staged write reports pending review",
                    "pending-review",
                    envelope["content"]?["status"]?.GetValue<string>() ?? string.Empty);
                string changeId = envelope["content"]?["changeId"]?.GetValue<string>() ?? string.Empty;
                string target = Path.Combine(project, "Assets", "Staged.md");
                Check.That(
                    "authoring: the staged write leaves the file absent",
                    !File.Exists(target));
                Check.Equal(
                    "authoring: the staged write holds one pending change set",
                    1,
                    store.Pending.Count);

                string itemId = store.Get(changeId).Items[0].Id;
                Drive(host, session, driver, () => store.AcceptItem(changeId, itemId).ToValue());
                Drive(host, session, driver, () => store.Approve(changeId).ToValue());
                Check.Equal(
                    "authoring: the approved write reaches the project file",
                    "staged draft\n",
                    File.ReadAllText(target));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void WriteFileUnderHoldAgentWritesIsRefused()
        {
            string project = CreateProject("held-writes", false);
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                ProjectTools.Register(host, store);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.EditContent, GrantAuthority.Person);
                UseHoldAgentWritesPolicy(project);

                McpError? error = null;
                try
                {
                    host.CallTool(
                        session,
                        "project.write_file",
                        new JsonObject
                        {
                            ["projectPath"] = project,
                            ["path"] = "Assets/Held.md",
                            ["content"] = "held\n",
                        });
                }
                catch (McpError failure)
                {
                    error = failure;
                }

                Check.That(
                    "authoring: holdAgentWrites refuses the write",
                    error is McpError.InvalidRequest);
                Check.That(
                    "authoring: the hold refusal names changes.policy.set",
                    error != null && error.Message.Contains("changes.policy.set", StringComparison.Ordinal));
                Check.That(
                    "authoring: the refused write created no file",
                    !File.Exists(Path.Combine(project, "Assets", "Held.md")));
                Check.Equal(
                    "authoring: the refused write staged no change set",
                    0,
                    store.Pending.Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private sealed class Driver
        {
            public Func<ToolOutput>? Next;
        }

        private static void RegisterDriver(McpHost host, Driver driver)
        {
            host.RegisterTool(
                new ToolDefinition(
                    "test.drive",
                    "Synthetic driver that runs store calls inside a session",
                    new JsonObject
                    {
                        ["type"] = "object",
                    },
                    Scope.ReadProject),
                _ => driver.Next!());
        }

        private static void Drive(McpHost host, string session, Driver driver, Func<JsonObject> action)
        {
            driver.Next = () => ToolOutput.Untrusted("test://driver", action());
            host.CallTool(session, "test.drive", new JsonObject());
        }

        private static void UseAutoApplyPolicyForLegacyEagerExpectations(string project)
        {
            WriteReviewPolicy(project, new ReviewPolicy(requireApproval: false, holdAgentWrites: false));
        }

        private static void UseHoldAgentWritesPolicy(string project)
        {
            WriteReviewPolicy(project, new ReviewPolicy(requireApproval: true, holdAgentWrites: true));
        }

        private static void WriteReviewPolicy(string project, ReviewPolicy policy)
        {
            string directory = Path.Combine(project, ".unitas");
            Directory.CreateDirectory(directory);
            File.WriteAllText(Path.Combine(directory, "review-policy.json"), policy.ToValue().ToJsonString());
        }

        private static void CompileReportsScriptDiagnostics()
        {
            string project = CreateProject("compile", true);
            try
            {
                using McpHost host = NewHost();
                ScriptTools.Register(host);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.EditScripts, GrantAuthority.Person);

                JsonNode envelope = host.CallTool(
                    session,
                    "scripts.compile",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                    });
                Check.Equal(
                    "authoring: the compile reports failure",
                    false,
                    envelope["content"]?["ok"]?.GetValue<bool>() ?? true);
                JsonArray? diagnostics = envelope["content"]?["diagnostics"] as JsonArray;
                Check.That(
                    "authoring: the compile reports a diagnostic",
                    (diagnostics?.Count ?? 0) > 0);
                string identifier = diagnostics?[0]?["identifier"]?.GetValue<string>() ?? string.Empty;
                Check.That(
                    "authoring: the diagnostic carries a compiler identifier",
                    identifier.StartsWith("CS", StringComparison.Ordinal));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void DiagnoseReportsStructuredDiagnostics()
        {
            string project = CreateProject("diagnose", false);
            try
            {
                File.WriteAllText(
                    Path.Combine(project, "Assets", "Scripts", "Missing.cs"),
                    "namespace Fixture\n{\n    public class Missing\n    {\n        public int Value => MissingMember;\n    }\n}\n");

                using McpHost host = NewHost();
                ScriptTools.Register(host);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.EditScripts, GrantAuthority.Person);

                JsonNode envelope = host.CallTool(
                    session,
                    "scripts.diagnose",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                    });
                Check.That(
                    "authoring: the diagnose returns an untrusted envelope",
                    UntrustedContent.IsEnvelope(envelope));
                Check.Equal(
                    "authoring: the diagnose origin",
                    "unitas://scripts/diagnose",
                    envelope["origin"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "authoring: the diagnose reports failure",
                    false,
                    envelope["content"]?["succeeded"]?.GetValue<bool>() ?? true);
                Check.That(
                    "authoring: the diagnose counts the error",
                    (envelope["content"]?["errorCount"]?.GetValue<int>() ?? 0) > 0);

                JsonArray? diagnostics = envelope["content"]?["diagnostics"] as JsonArray;
                Check.That(
                    "authoring: the diagnose reports a diagnostic",
                    (diagnostics?.Count ?? 0) > 0);

                string file = string.Empty;
                string message = string.Empty;
                string identifier = string.Empty;
                string severity = string.Empty;
                int line = 0;
                foreach (JsonNode? entry in diagnostics ?? new JsonArray())
                {
                    string candidate = entry?["file"]?.GetValue<string>() ?? string.Empty;
                    if (!candidate.EndsWith("Assets/Scripts/Missing.cs", StringComparison.Ordinal))
                    {
                        continue;
                    }

                    file = candidate;
                    message = entry?["message"]?.GetValue<string>() ?? string.Empty;
                    identifier = entry?["identifier"]?.GetValue<string>() ?? string.Empty;
                    severity = entry?["severity"]?.GetValue<string>() ?? string.Empty;
                    line = entry?["line"]?.GetValue<int>() ?? 0;
                    break;
                }

                Check.Equal(
                    "authoring: the diagnose names the broken file",
                    "Assets/Scripts/Missing.cs",
                    file);
                Check.That(
                    "authoring: the diagnose names the broken member",
                    message.Contains("MissingMember", StringComparison.Ordinal));
                Check.That(
                    "authoring: the diagnose carries a compiler identifier",
                    identifier.StartsWith("CS", StringComparison.Ordinal));
                Check.Equal(
                    "authoring: the diagnose reports the diagnostic as an error",
                    "error",
                    severity);
                Check.That(
                    "authoring: the diagnose reports the diagnostic line",
                    line > 0);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void DiagnoseReportsASoundProject()
        {
            string project = CreateProject("diagnose-sound", false);
            try
            {
                using McpHost host = NewHost();
                ScriptTools.Register(host);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.EditScripts, GrantAuthority.Person);

                JsonNode envelope = host.CallTool(
                    session,
                    "scripts.diagnose",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                    });
                Check.Equal(
                    "authoring: the diagnose reports success",
                    true,
                    envelope["content"]?["succeeded"]?.GetValue<bool>() ?? false);
                Check.Equal(
                    "authoring: the diagnose counts no error",
                    0,
                    envelope["content"]?["errorCount"]?.GetValue<int>() ?? -1);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void TestRunReturnsAPassFailSummary()
        {
            string project = CreateProject("tests", false);
            try
            {
                using McpHost host = NewHost();
                TestTools.Register(host);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

                JsonNode envelope = host.CallTool(
                    session,
                    "tests.run",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["testPlatform"] = "EditMode",
                    });
                Check.Equal(
                    "authoring: the test run passes",
                    true,
                    envelope["content"]?["ok"]?.GetValue<bool>() ?? false);
                Check.Equal(
                    "authoring: the test run counts the passing test",
                    1,
                    envelope["content"]?["passed"]?.GetValue<int>() ?? 0);
                Check.Equal(
                    "authoring: the test run counts no failure",
                    0,
                    envelope["content"]?["failed"]?.GetValue<int>() ?? -1);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void TestRunSurvivesThreadPoolNativeMetaScan()
        {
            string project = CreateProject("tests-pool", false);
            try
            {
                using McpHost host = NewHost();
                TestTools.Register(host);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

                Exception? error = null;
                JsonNode? envelope = null;
                using ManualResetEventSlim done = new ManualResetEventSlim(false);
                ThreadPool.QueueUserWorkItem(_ =>
                {
                    try
                    {
                        envelope = host.CallTool(
                            session,
                            "tests.run",
                            new JsonObject
                            {
                                ["projectPath"] = project,
                                ["testPlatform"] = "EditMode",
                            });
                    }
                    catch (Exception thrown)
                    {
                        error = thrown;
                    }
                    finally
                    {
                        done.Set();
                    }
                });

                Check.That(
                    "authoring: the thread-pool tests.run signals completion",
                    done.Wait(TimeSpan.FromMinutes(2)));
                Check.That(
                    "authoring: the thread-pool tests.run does not throw",
                    error == null);
                Check.Equal(
                    "authoring: the thread-pool tests.run passes",
                    true,
                    envelope?["content"]?["ok"]?.GetValue<bool>() ?? false);
                Check.Equal(
                    "authoring: the thread-pool tests.run counts the passing test",
                    1,
                    envelope?["content"]?["passed"]?.GetValue<int>() ?? 0);

                JsonNode followUp = host.CallTool(
                    session,
                    "tests.run",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["testPlatform"] = "EditMode",
                    });
                Check.Equal(
                    "authoring: the host still serves tests.run after the thread-pool run",
                    true,
                    followUp["content"]?["ok"]?.GetValue<bool>() ?? false);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void BenchmarkClientBoundsARequestAndNamesADeadEditor()
        {
            TaskCompletionSource<bool> unanswered = new TaskCompletionSource<bool>();
            Check.Equal(
                "authoring: the benchmark client gives up on an unanswered request",
                false,
                McpSession.AwaitsReplyAsync(unanswered.Task, TimeSpan.FromMilliseconds(50)).GetAwaiter().GetResult());
            Check.Equal(
                "authoring: the benchmark client accepts an answered request",
                true,
                McpSession.AwaitsReplyAsync(Task.CompletedTask, TimeSpan.FromMilliseconds(50)).GetAwaiter().GetResult());
            Check.That(
                "authoring: the benchmark client names a killed editor host",
                McpSession.DescribeEditorExit(137).Contains("signal 9", StringComparison.Ordinal));
            Check.That(
                "authoring: the benchmark client names an exited editor host",
                McpSession.DescribeEditorExit(0).Contains("code 0", StringComparison.Ordinal));
        }

        private static void ScenarioRunSurvivesThreadPoolRuntimeCreate()
        {
            string projectRoot = ResolveRepoDirectory("samples/marble-rush");
            ScriptCompilationResult compiled = ScriptCompilation.CompileProject(
                projectRoot,
                new ScriptCompilationOptions());
            Check.That(
                "authoring: the sample project scripts compile for the thread-pool scenario.run",
                compiled.Succeeded);

            string directory = Path.Combine(
                Path.GetTempPath(),
                "unitas-u1-scenario-pool-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(directory);
            try
            {
                string scenarioPath = WriteMinimalScenario(directory, projectRoot);
                using McpHost host = NewHost();
                ScenarioTools.Register(host);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

                Exception? error = null;
                JsonNode? envelope = null;
                using ManualResetEventSlim done = new ManualResetEventSlim(false);
                ThreadPool.QueueUserWorkItem(_ =>
                {
                    try
                    {
                        envelope = host.CallTool(
                            session,
                            "scenario.run",
                            new JsonObject
                            {
                                ["scenarioPath"] = scenarioPath,
                                ["projectPath"] = projectRoot,
                            });
                    }
                    catch (Exception thrown)
                    {
                        error = thrown;
                    }
                    finally
                    {
                        done.Set();
                    }
                });

                Check.That(
                    "authoring: the thread-pool scenario.run signals completion",
                    done.Wait(TimeSpan.FromMinutes(2)));
                Check.That(
                    "authoring: the thread-pool scenario.run does not throw",
                    error == null);
                Check.Equal(
                    "authoring: the thread-pool scenario.run passes",
                    true,
                    envelope?["content"]?["ok"]?.GetValue<bool>() ?? false);

                JsonNode followUp = host.CallTool(
                    session,
                    "scenario.run",
                    new JsonObject
                    {
                        ["scenarioPath"] = scenarioPath,
                        ["projectPath"] = projectRoot,
                    });
                Check.Equal(
                    "authoring: the host still serves scenario.run after the thread-pool run",
                    true,
                    followUp["content"]?["ok"]?.GetValue<bool>() ?? false);
            }
            finally
            {
                DeleteDirectory(directory);
            }
        }

        private static string WriteMinimalScenario(string directory, string projectRoot)
        {
            string scenePath = Path.Combine(projectRoot, "Assets", "Scenes", "MarbleRush.unity");
            JsonObject scenario = new JsonObject
            {
                ["name"] = "thread-pool-runtime-create",
                ["scene"] = scenePath,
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
            string path = Path.Combine(directory, "thread-pool.scenario.json");
            File.WriteAllText(path, scenario.ToJsonString());
            return path;
        }

        private static string ResolveRepoDirectory(string relativePath)
        {
            DirectoryInfo? directory = new DirectoryInfo(Directory.GetCurrentDirectory());
            for (int depth = 0; depth < 12 && directory != null; depth++)
            {
                string candidate = Path.Combine(directory.FullName, relativePath);
                if (Directory.Exists(candidate))
                {
                    return candidate;
                }

                directory = directory.Parent;
            }

            throw new InvalidOperationException("directory not found: " + relativePath);
        }

        private static void HeadlessCliRunTestsIsSupported()
        {
            string project = CreateProject("cli", false);
            string stateRoot = Path.Combine(Path.GetTempPath(), "unitas-u1-state-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(stateRoot);
            string? previousStateDir = Environment.GetEnvironmentVariable(AuditStore.StateDirectoryEnvironmentVariable);
            try
            {
                Environment.SetEnvironmentVariable(AuditStore.StateDirectoryEnvironmentVariable, stateRoot);
                string[] args =
                {
                    "-batchmode",
                    "-nographics",
                    "-quit",
                    "-projectPath",
                    project,
                    "-runTests",
                    "-testPlatform",
                    "EditMode",
                };
                using McpHost host = BuiltinDefaults.CreateStartupHost(args);
                CliResult result = HeadlessCli.Execute(host, args);
                Check.Equal(
                    "authoring: the command line runs the project tests",
                    CliExitCode.Success,
                    result.ExitCode);
                Check.Equal(
                    "authoring: the command line reports the tests operation as supported",
                    "succeeded",
                    result.Operations.Count > 1 ? result.Operations[1].Outcome : string.Empty);
            }
            finally
            {
                Environment.SetEnvironmentVariable(AuditStore.StateDirectoryEnvironmentVariable, previousStateDir);
                DeleteDirectory(project);
                DeleteDirectory(stateRoot);
            }
        }

        private static void TheCommandPaletteListsTheRegisteredCommands()
        {
            using McpHost host = NewHost();
            ChangeSetStore store = new ChangeSetStore(host);
            SceneTools.Register(host, store);
            CommandPaletteTools.Register(host);
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            host.GrantScope(session, Scope.ReadProject, GrantAuthority.Person);

            MenuItem.ClearRegisteredCommands();
            try
            {
                MenuItem.RegisterCommand("Tools/Export Report", () => { });

                JsonNode palette = host.CallTool(session, "editor.commands", new JsonObject());
                JsonArray? commands = palette["content"]?["commands"] as JsonArray;
                Check.That("authoring: the palette lists the commands", (commands?.Count ?? 0) > 0);

                bool foundTool = false;
                bool foundMenuCommand = false;
                bool unavailable = false;
                string disabledReason = string.Empty;
                foreach (JsonNode? entry in commands ?? new JsonArray())
                {
                    string id = entry?["id"]?.GetValue<string>() ?? string.Empty;
                    if (string.Equals(id, "scene.open", StringComparison.Ordinal))
                    {
                        foundTool = true;
                    }

                    if (string.Equals(entry?["menuPath"]?.GetValue<string>(), "Tools/Export Report", StringComparison.Ordinal))
                    {
                        foundMenuCommand = true;
                    }

                    if (string.Equals(id, "scene.set_property", StringComparison.Ordinal))
                    {
                        unavailable = entry?["available"]?.GetValue<bool>() == false;
                        disabledReason = entry?["disabledReason"]?.GetValue<string>() ?? string.Empty;
                    }
                }

                Check.That("authoring: the palette lists the commands of the tool registry", foundTool);
                Check.That("authoring: the palette lists the menu commands of the project", foundMenuCommand);
                Check.That("authoring: the palette marks a command the session may not run as unavailable", unavailable);
                Check.That(
                    "authoring: the palette names the reason a command is unavailable",
                    disabledReason.Contains("edit-content", StringComparison.Ordinal));
            }
            finally
            {
                MenuItem.ClearRegisteredCommands();
            }
        }

        private static void TheCommandPaletteRunsACommand()
        {
            using McpHost host = NewHost();
            CommandPaletteTools.Register(host);
            host.RegisterTool(
                new ToolDefinition(
                    "test.echo",
                    "Echo the value it is given",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject(),
                    },
                    Scope.ReadProject),
                arguments => ToolOutput.Untrusted(
                    "unitas://test/echo",
                    new JsonObject
                    {
                        ["echoed"] = arguments["value"]?.GetValue<string>() ?? string.Empty,
                    }));
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            host.GrantScope(session, Scope.ReadProject, GrantAuthority.Person);
            host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

            JsonNode invoked = host.CallTool(
                session,
                "editor.invoke_command",
                new JsonObject
                {
                    ["command"] = "test.echo",
                    ["arguments"] = new JsonObject
                    {
                        ["value"] = "hello",
                    },
                });
            Check.Equal(
                "authoring: the palette runs the command it names",
                "hello",
                invoked["content"]?["result"]?["content"]?["echoed"]?.GetValue<string>() ?? string.Empty);

            MenuItem.ClearRegisteredCommands();
            try
            {
                bool ran = false;
                MenuItem.RegisterCommand("Tools/Export Report", () => { ran = true; });
                JsonNode menuInvoked = host.CallTool(
                    session,
                    "editor.invoke_command",
                    new JsonObject
                    {
                        ["command"] = "Tools/Export Report",
                    });
                Check.Equal(
                    "authoring: the palette reports the menu command it ran",
                    "Tools/Export Report",
                    menuInvoked["content"]?["menuPath"]?.GetValue<string>() ?? string.Empty);
                Check.That("authoring: the menu command ran", ran);
            }
            finally
            {
                MenuItem.ClearRegisteredCommands();
            }

            McpError? refused = null;
            try
            {
                host.CallTool(
                    session,
                    "editor.invoke_command",
                    new JsonObject
                    {
                        ["command"] = "test.does_not_exist",
                    });
            }
            catch (McpError failure)
            {
                refused = failure;
            }

            Check.That("authoring: the palette refuses an unknown command", refused != null);
        }

        private static void PlayModeRestoresTheEditTimeSceneState()
        {
            string project = CreateProjectWithSampleScene("playmode");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicyForLegacyEagerExpectations(project);
                SceneTools.Register(host, store);
                host.OpenProject(project);
                using StubWorker worker = new StubWorker();
                using PlaySessionManager manager = new PlaySessionManager(_ => worker);
                PlayTools.Register(host, manager);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.ReadProject, GrantAuthority.Person);
                host.GrantScope(session, Scope.EditContent, GrantAuthority.Person);
                host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

                host.CallTool(
                    session,
                    "scene.open",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = "Assets/Scenes/MarbleRush.unity",
                    });
                host.CallTool(
                    session,
                    "scene.set_property",
                    new JsonObject
                    {
                        ["fileId"] = 1000000092L,
                        ["path"] = "m_LocalPosition.x",
                        ["value"] = "2.25",
                    });

                JsonNode entered = host.CallTool(session, "play.enter", new JsonObject());
                Check.Equal(
                    "authoring: entering play mode captures the edit-time state",
                    "captured",
                    entered["content"]?["editState"]?["status"]?.GetValue<string>() ?? string.Empty);

                host.CallTool(
                    session,
                    "play.set_runtime_property",
                    new JsonObject
                    {
                        ["fileId"] = 1000000092L,
                        ["path"] = "m_LocalPosition.x",
                        ["value"] = "99",
                    });
                Check.Equal(
                    "authoring: the runtime change is in the scene while play mode runs",
                    "{x: 99, y: 0.75, z: 3}",
                    PositionOf(host, session, 1000000091L));

                JsonNode exited = host.CallTool(session, "play.exit", new JsonObject());
                Check.Equal(
                    "authoring: leaving play mode restores the edit-time state",
                    "restored",
                    exited["content"]?["editState"]?["status"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "authoring: the runtime change is gone after play mode",
                    "{x: 2.25, y: 0.75, z: 3}",
                    PositionOf(host, session, 1000000091L));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static string PositionOf(McpHost host, string session, long fileId)
        {
            JsonNode inspected = host.CallTool(
                session,
                "scene.inspect_object",
                new JsonObject
                {
                    ["fileId"] = fileId,
                });
            return inspected["content"]?["position"]?.GetValue<string>() ?? string.Empty;
        }

        private sealed class StubWorker : IPlayWorker
        {
            public bool HasExited => false;

            public int? ExitCode => null;

            public int? ProcessId => null;

            public JsonObject SendCommand(JsonObject command)
            {
                return new JsonObject
                {
                    ["state"] = PlaySession.StatePlaying,
                    ["frames"] = 0,
                    ["delta_seconds"] = 1.0 / 60.0,
                    ["random_seed"] = 1,
                };
            }

            public void Kill()
            {
            }

            public void Dispose()
            {
            }
        }

        private static McpHost NewHost()
        {
            return new McpHost(new FixedClock(1_700_000_000_000L));
        }

        private static Scope ScopeOf(McpHost host, string name)
        {
            foreach (ToolDefinition definition in host.ListTools())
            {
                if (string.Equals(definition.Name, name, StringComparison.Ordinal))
                {
                    return definition.RequiredScope;
                }
            }

            throw new InvalidOperationException("tool is not registered: " + name);
        }

        private static string CreateProject(string label, bool broken)
        {
            string root = Path.Combine(
                Path.GetTempPath(),
                "unitas-u1-" + label + "-" + Guid.NewGuid().ToString("N"));
            string runtimeDirectory = Path.Combine(root, "Assets", "Scripts");
            string testDirectory = Path.Combine(root, "Assets", "Tests", "EditMode");
            Directory.CreateDirectory(runtimeDirectory);
            Directory.CreateDirectory(testDirectory);

            File.WriteAllText(
                Path.Combine(runtimeDirectory, "Fixture.Runtime.asmdef"),
                "{\n  \"name\": \"Fixture.Runtime\"\n}\n");
            File.WriteAllText(
                Path.Combine(runtimeDirectory, "Score.cs"),
                "namespace Fixture\n{\n    public static class Score\n    {\n        public static int Add(int a, int b) => a + b;\n    }\n}\n");
            File.WriteAllText(
                Path.Combine(testDirectory, "Fixture.Tests.EditMode.asmdef"),
                "{\n  \"name\": \"Fixture.Tests.EditMode\",\n  \"references\": [ \"Fixture.Runtime\" ],\n  \"includePlatforms\": [ \"Editor\" ],\n  \"defineConstraints\": [ \"UNITY_INCLUDE_TESTS\" ]\n}\n");
            File.WriteAllText(
                Path.Combine(testDirectory, "ScoreTests.cs"),
                "using NUnit.Framework;\nusing Fixture;\nnamespace Fixture.Tests\n{\n    public class ScoreTests\n    {\n        [Test]\n        public void Adds()\n        {\n            Assert.AreEqual(3, Score.Add(1, 2));\n        }\n    }\n}\n");

            if (broken)
            {
                File.WriteAllText(
                    Path.Combine(runtimeDirectory, "Broken.cs"),
                    "namespace Fixture\n{\n    public class Broken\n    {\n        public int Value = \"not an int\";\n    }\n}\n");
            }

            return root;
        }

        private static void DeleteDirectory(string directory)
        {
            if (Directory.Exists(directory))
            {
                Directory.Delete(directory, true);
            }
        }

        private static string CreateProjectWithSampleScene(string label)
        {
            string root = Path.Combine(
                Path.GetTempPath(),
                "unitas-u3-" + label + "-" + Guid.NewGuid().ToString("N"));
            string scenes = Path.Combine(root, "Assets", "Scenes");
            Directory.CreateDirectory(scenes);
            File.Copy(
                Path.Combine(ResolveRepoRoot(), "samples", "marble-rush", "Assets", "Scenes", "MarbleRush.unity"),
                Path.Combine(scenes, "MarbleRush.unity"));
            return root;
        }

        private static string ResolveRepoRoot()
        {
            DirectoryInfo? directory = new DirectoryInfo(Directory.GetCurrentDirectory());
            for (int depth = 0; depth < 12 && directory != null; depth++)
            {
                if (Directory.Exists(Path.Combine(directory.FullName, "samples", "marble-rush")))
                {
                    return directory.FullName;
                }

                directory = directory.Parent;
            }

            throw new DirectoryNotFoundException("repo root not found from current directory");
        }
    }
}
