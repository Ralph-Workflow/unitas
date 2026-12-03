using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;
using Unitas.Editor.Shell;

namespace Unitas.Editor.Tests
{
    public static class DiagnosticsToolsTests
    {
        private const string ToolName = "diagnostics.list";
        private const string CompileToolName = "scripts.compile";
        private const string BrokenScriptPath = "Assets/Scripts/Broken.cs";

        public static void Run()
        {
            TheManagedToolIsRegisteredWithoutANativeLibrary();
            TheNativeHandlerIsWrappedAfterTheNativeRegistration();
            AManagedRegistrationBeforeTheNativeOneAbortsTheNativeRegistration();
            TheToolKeepsTheReadProjectScope();
            TheFiltersNarrowTheMergedEntries();
            TheStoreEvictsTheOldestEntriesPastItsCapacity();
            ACompileFindingLandsInTheStore();
            ACrashTailLineLandsInTheStore();
            EveryMergedEntryCarriesThePathField();
            OneCompileFindingIsObservedThroughTheThreeFrontEnds();
        }

        private static void TheManagedToolIsRegisteredWithoutANativeLibrary()
        {
            using McpHost host = NewHost();
            DiagnosticsTools.Register(host);

            ToolDefinition? definition = FindTool(host, ToolName);
            Check.That("diagnostics: the managed tool is registered without a native library", definition != null);
            Check.That(
                "diagnostics: the managed tool keeps the read-project scope",
                definition != null && definition.RequiredScope == Scope.ReadProject);
            Check.That(
                "diagnostics: the managed tool declares the filter arguments",
                definition != null
                    && definition.InputSchema["properties"]?["severity"] != null
                    && definition.InputSchema["properties"]?["category"] != null
                    && definition.InputSchema["properties"]?["pathPrefix"] != null);

            host.Diagnostics.Ingest(
                "error",
                ScriptTools.CompileCategory,
                BrokenScriptPath,
                "CS0029: cannot convert string to int",
                ScriptTools.CompileOrigin);
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            JsonNode envelope = host.CallTool(session, ToolName, new JsonObject());

            Check.That("diagnostics: the managed tool returns an untrusted envelope", UntrustedContent.IsEnvelope(envelope));
            Check.Equal(
                "diagnostics: the managed tool reports its own origin",
                DiagnosticsTools.Origin,
                envelope["origin"]?.GetValue<string>() ?? string.Empty);
            JsonArray? entries = envelope["content"]?["diagnostics"] as JsonArray;
            Check.Equal("diagnostics: the managed tool returns the store entry", 1, entries?.Count ?? 0);
            Check.Equal(
                "diagnostics: the managed entry carries the ingested path",
                BrokenScriptPath,
                entries?[0]?["path"]?.GetValue<string>() ?? string.Empty);
        }

        private static void TheNativeHandlerIsWrappedAfterTheNativeRegistration()
        {
            using McpHost host = NewHost();
            NativeLoadOutcome outcome = host.TryRegisterNativeLibrary();
            Check.That("diagnostics: the native library loads for the wrap check", outcome.IsLoaded);
            if (!outcome.IsLoaded)
            {
                return;
            }

            ToolHandler? nativeHandler = host.FindToolHandler(ToolName);
            Check.That("diagnostics: the native library registers the diagnostics handler", nativeHandler != null);
            string nativeDescription = FindTool(host, ToolName)?.Description ?? string.Empty;

            DiagnosticsTools.Register(host);

            ToolHandler? wrappedHandler = host.FindToolHandler(ToolName);
            Check.That(
                "diagnostics: the wrap replaces the native handler",
                wrappedHandler != null && !ReferenceEquals(wrappedHandler, nativeHandler));
            ToolDefinition? wrappedDefinition = FindTool(host, ToolName);
            Check.Equal(
                "diagnostics: the wrap keeps the native tool definition",
                nativeDescription,
                wrappedDefinition?.Description ?? string.Empty);
            Check.That(
                "diagnostics: the wrap keeps the native input schema",
                wrappedDefinition != null
                    && wrappedDefinition.InputSchema["properties"]?["trustStorePath"] != null);
            Check.That(
                "diagnostics: the wrap keeps the read-project scope",
                wrappedDefinition != null && wrappedDefinition.RequiredScope == Scope.ReadProject);

            host.Diagnostics.Ingest(
                "error",
                ScriptTools.CompileCategory,
                BrokenScriptPath,
                "CS0029: cannot convert string to int",
                ScriptTools.CompileOrigin);
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            JsonNode envelope = host.CallTool(
                session,
                ToolName,
                new JsonObject { ["projectPath"] = SampleProjectPath() });

            Check.That("diagnostics: the wrapped tool returns an untrusted envelope", UntrustedContent.IsEnvelope(envelope));
            JsonArray? entries = envelope["content"]?["diagnostics"] as JsonArray;
            Check.That(
                "diagnostics: the wrapped tool merges the native entries with the store",
                (entries?.Count ?? 0) > 1);
            Check.That(
                "diagnostics: the wrapped tool keeps the store entry",
                ShowsCompileFinding(envelope));
        }

        private static void AManagedRegistrationBeforeTheNativeOneAbortsTheNativeRegistration()
        {
            using McpHost host = NewHost();
            DiagnosticsTools.Register(host);
            NativeLoadOutcome outcome = host.TryRegisterNativeLibrary();

            Check.That(
                "diagnostics: a managed registration before the native one fails the native load",
                outcome.IsLoadFailed);
            Check.That(
                "diagnostics: the native tools named before the wrapped one survive",
                FindTool(host, "accessibility.inspect") != null);
            Check.That(
                "diagnostics: the native tools named after the wrapped one are dropped",
                FindTool(host, "engine.abi_status") == null);
        }

        private static void TheToolKeepsTheReadProjectScope()
        {
            using McpHost host = NewHost();
            DiagnosticsTools.Register(host);

            Check.That(
                "diagnostics: the tool requires the read-project scope",
                FindTool(host, ToolName)?.RequiredScope == Scope.ReadProject);

            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            host.RegisterTool(
                new ToolDefinition(
                    "diagnostics.scope_probe",
                    "Probe the host scope gate",
                    new JsonObject { ["type"] = "object" },
                    Scope.Build),
                arguments => ToolOutput.Untrusted("test://diagnostics/scope-probe", new JsonObject()));
            McpError? refused = Catch(() => host.CallTool(
                session,
                "diagnostics.scope_probe",
                new JsonObject()));
            Check.That(
                "diagnostics: the host refuses a session without the scope a tool requires",
                refused is McpError.MissingScope);
            Check.That(
                "diagnostics: the scope refusal is audited",
                HasRefusedCall(host, "diagnostics.scope_probe"));

            McpError? unknown = Catch(() => host.CallTool(
                "session-without-the-scope",
                ToolName,
                new JsonObject()));
            Check.That(
                "diagnostics: a session the authorizer does not know is refused",
                unknown != null);
            Check.That(
                "diagnostics: the refusal names the unknown session",
                unknown != null
                    && unknown.Message.Contains("session-without-the-scope", StringComparison.Ordinal));
        }

        private static void TheFiltersNarrowTheMergedEntries()
        {
            using McpHost host = NewHost();
            DiagnosticsTools.Register(host);
            host.Diagnostics.Ingest(
                "error",
                ScriptTools.CompileCategory,
                BrokenScriptPath,
                "CS0029: cannot convert string to int",
                ScriptTools.CompileOrigin);
            host.Diagnostics.Ingest(
                "warning",
                "trust",
                "Packages/com.unity.burst/package.json",
                "the package is blocked until the project is trusted",
                DiagnosticsTools.Origin);
            host.Diagnostics.Ingest(
                "error",
                PlaySession.CrashCategory,
                string.Empty,
                "unity player crashed: NullReferenceException in Spawner.Update",
                PlaySession.CrashOrigin);
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));

            JsonNode all = host.CallTool(session, ToolName, new JsonObject());
            Check.Equal("diagnostics: the unfiltered call returns every entry", 3, CountEntries(all));

            JsonNode errors = host.CallTool(session, ToolName, new JsonObject { ["severity"] = "error" });
            Check.Equal("diagnostics: the severity filter narrows the entries", 2, CountEntries(errors));

            JsonNode compile = host.CallTool(session, ToolName, new JsonObject { ["category"] = "compile" });
            Check.Equal("diagnostics: the category filter narrows the entries", 1, CountEntries(compile));
            Check.That(
                "diagnostics: the category filter keeps the compile entry",
                ShowsCompileFinding(compile));

            JsonNode prefixed = host.CallTool(session, ToolName, new JsonObject { ["pathPrefix"] = "Assets/" });
            Check.Equal("diagnostics: the path prefix filter narrows the entries", 1, CountEntries(prefixed));
            Check.That(
                "diagnostics: the path prefix filter keeps the matching entry",
                ShowsCompileFinding(prefixed));

            JsonNode other = host.CallTool(session, ToolName, new JsonObject { ["pathPrefix"] = "Packages/" });
            Check.Equal("diagnostics: the path prefix filter drops the other entries", 1, CountEntries(other));
        }

        private static void TheStoreEvictsTheOldestEntriesPastItsCapacity()
        {
            Check.Equal(
                "diagnostics: the default store capacity is 256",
                256,
                DiagnosticsStore.DefaultCapacity);
            DiagnosticsStore store = new DiagnosticsStore(new FixedClock(1_700_000_000_000L), 2);
            store.Ingest("error", ScriptTools.CompileCategory, "Assets/First.cs", "first", ScriptTools.CompileOrigin);
            store.Ingest("error", ScriptTools.CompileCategory, "Assets/Second.cs", "second", ScriptTools.CompileOrigin);
            store.Ingest("error", ScriptTools.CompileCategory, "Assets/Third.cs", "third", ScriptTools.CompileOrigin);

            Check.Equal("diagnostics: the store keeps its capacity", 2, store.Count);
            IReadOnlyList<DiagnosticEntry> entries = store.Snapshot();
            Check.Equal("diagnostics: the store evicts the oldest entry", "Assets/Second.cs", entries[0].Path);
            Check.Equal("diagnostics: the store keeps the newest entry", "Assets/Third.cs", entries[1].Path);

            using McpHost host = NewHost();
            Check.Equal(
                "diagnostics: the host store uses the default capacity",
                256,
                host.Diagnostics.Capacity);
        }

        private static void ACompileFindingLandsInTheStore()
        {
            string project = CreateBrokenProject();
            try
            {
                using McpHost host = NewHost();
                ScriptTools.Register(host);
                DiagnosticsTools.Register(host);
                string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.EditScripts, GrantAuthority.Person);

                JsonNode envelope = host.CallTool(
                    session,
                    CompileToolName,
                    new JsonObject { ["projectPath"] = project });
                Check.That(
                    "diagnostics: the compile reports the broken script",
                    (envelope["content"]?["errorCount"]?.GetValue<int>() ?? 0) > 0);

                IReadOnlyList<DiagnosticEntry> entries = host.Diagnostics.Snapshot();
                DiagnosticEntry? finding = FindCompileFinding(entries);
                Check.That("diagnostics: the compile finding lands in the store", finding != null);
                if (finding == null)
                {
                    return;
                }

                Check.Equal(
                    "diagnostics: the compile finding keeps the compile category",
                    ScriptTools.CompileCategory,
                    finding.Category);
                Check.Equal(
                    "diagnostics: the compile finding keeps the compile origin",
                    ScriptTools.CompileOrigin,
                    finding.Origin);
                Check.Equal(
                    "diagnostics: the compile finding names the broken script",
                    BrokenScriptPath,
                    finding.Path);
                Check.That(
                    "diagnostics: the compile finding keeps the compiler severity",
                    string.Equals(finding.Severity, "error", StringComparison.OrdinalIgnoreCase));
                Check.Equal(
                    "diagnostics: the compile finding keeps the compiler message",
                    CompileMessage(envelope),
                    finding.Message);
                Check.That(
                    "diagnostics: the compile finding names the compiler identifier",
                    CompileIdentifier(envelope).StartsWith("CS", StringComparison.Ordinal));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void ACrashTailLineLandsInTheStore()
        {
            using McpHost host = NewHost();
            using PlaySessionManager manager = new PlaySessionManager(_ => new CrashingWorker());
            manager.AttachDiagnostics(host.Diagnostics);
            PlaySession session = manager.StartSession("agent-1", "operation-1");
            JsonObject state = session.QueryState();

            Check.That(
                "diagnostics: the crashed session reports the crash",
                state["crashed"]?.GetValue<bool>() ?? false);
            IReadOnlyList<DiagnosticEntry> entries = host.Diagnostics.Snapshot();
            Check.That("diagnostics: the crash tail lands in the store", entries.Count > 0);
            DiagnosticEntry? crash = entries[0];
            Check.Equal(
                "diagnostics: the crash entry keeps the play category",
                PlaySession.CrashCategory,
                crash.Category);
            Check.Equal(
                "diagnostics: the crash entry keeps the crash origin",
                PlaySession.CrashOrigin,
                crash.Origin);
            Check.Equal(
                "diagnostics: the crash entry carries the worker error severity",
                "error",
                crash.Severity);
            Check.That(
                "diagnostics: the crash entry carries the worker error line",
                crash.Message.Contains("NullReferenceException", StringComparison.Ordinal));
        }

        private static void EveryMergedEntryCarriesThePathField()
        {
            using McpHost host = NewHost();
            NativeLoadOutcome outcome = host.TryRegisterNativeLibrary();
            Check.That("diagnostics: the native library loads for the path contract", outcome.IsLoaded);
            if (!outcome.IsLoaded)
            {
                return;
            }

            DiagnosticsTools.Register(host);
            host.Diagnostics.Ingest(
                "error",
                ScriptTools.CompileCategory,
                BrokenScriptPath,
                "CS0029: cannot convert string to int",
                ScriptTools.CompileOrigin);
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            JsonNode envelope = host.CallTool(
                session,
                ToolName,
                new JsonObject { ["projectPath"] = SampleProjectPath() });

            JsonArray? entries = envelope["content"]?["diagnostics"] as JsonArray;
            Check.That("diagnostics: the merged payload carries entries", (entries?.Count ?? 0) > 0);

            bool everyEntryHasPath = true;
            bool nativePathMirrorsLocation = true;
            int nativeEntries = 0;
            foreach (JsonNode? entry in entries ?? new JsonArray())
            {
                string? path = entry?["path"]?.GetValue<string>();
                if (path == null)
                {
                    everyEntryHasPath = false;
                }

                string? location = entry?["location"]?.GetValue<string>();
                if (location != null)
                {
                    nativeEntries++;
                    if (!string.Equals(path, location, StringComparison.Ordinal))
                    {
                        nativePathMirrorsLocation = false;
                    }
                }
            }

            Check.That("diagnostics: every merged entry carries a path field", everyEntryHasPath);
            Check.That("diagnostics: the native entries carry a path", nativeEntries > 0);
            Check.That("diagnostics: the native path mirrors the native location", nativePathMirrorsLocation);
            Check.That(
                "diagnostics: the store entry keeps its path beside the native entries",
                ShowsCompileFinding(envelope));
        }

        private static void OneCompileFindingIsObservedThroughTheThreeFrontEnds()
        {
            string project = CreateBrokenProject();
            try
            {
                using McpHost host = NewHost();
                using PlaySessionManager playSessions = new PlaySessionManager();
                BuiltinDefaults.RegisterAll(host, playSessions);
                Check.That(
                    "diagnostics: the live host registers the unified tool",
                    FindTool(host, ToolName) != null);
                Check.That(
                    "diagnostics: the live host keeps every native tool",
                    FindTool(host, "accessibility.inspect") != null
                        && FindTool(host, "engine.abi_status") != null);
                string nativeProject = SampleProjectPath();

                string session = host.CreateSession(new SessionIdentity("agent-mcp", "stdio", "stdio-local"));
                host.GrantScope(session, Scope.EditScripts, GrantAuthority.Person);
                JsonNode compile = host.CallTool(
                    session,
                    CompileToolName,
                    new JsonObject { ["projectPath"] = project });
                Check.That(
                    "diagnostics: the compile reports the broken script",
                    (compile["content"]?["errorCount"]?.GetValue<int>() ?? 0) > 0);

                JsonNode mcp = host.CallTool(
                    session,
                    ToolName,
                    new JsonObject { ["projectPath"] = nativeProject });
                Check.That(
                    "diagnostics: the MCP transport path shows the compile finding",
                    ShowsCompileFinding(mcp));

                ShellHost shell = new ShellHost(host);
                shell.ApplyEvent(ShellEvent.InvokeCommand(
                    ToolName,
                    new JsonObject { ["projectPath"] = nativeProject }));
                Check.That(
                    "diagnostics: the shell command seam reaches the unified tool",
                    HasAllowedCall(host, shell.SessionId, ToolName));
                JsonNode shellView = host.CallTool(
                    shell.SessionId,
                    ToolName,
                    new JsonObject { ["projectPath"] = nativeProject });
                Check.That(
                    "diagnostics: the shell seam shows the same compile finding",
                    ShowsCompileFinding(shellView));

                CliResult cli = HeadlessCli.Execute(
                    host,
                    new[] { "-batchmode", "-quit", "-projectPath", project });
                Check.Equal("diagnostics: the CLI seam opens the project", CliExitCode.Success, cli.ExitCode);
                string cliSession = SessionOfCall(host, "project.status");
                Check.That(
                    "diagnostics: the CLI seam records its own project call",
                    cliSession.Length > 0);
                Check.That(
                    "diagnostics: the CLI seam call comes from the headless CLI agent",
                    IsCliSession(host, cliSession));
                JsonNode cliView = host.CallTool(
                    cliSession,
                    ToolName,
                    new JsonObject { ["projectPath"] = nativeProject });
                Check.That(
                    "diagnostics: the CLI seam shows the same compile finding",
                    ShowsCompileFinding(cliView));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static string CompileMessage(JsonNode compileEnvelope)
        {
            if (compileEnvelope["content"]?["diagnostics"] is not JsonArray diagnostics)
            {
                return string.Empty;
            }

            foreach (JsonNode? diagnostic in diagnostics)
            {
                if (diagnostic?["file"]?.GetValue<string>() == BrokenScriptPath)
                {
                    return diagnostic?["message"]?.GetValue<string>() ?? string.Empty;
                }
            }

            return string.Empty;
        }

        private static string CompileIdentifier(JsonNode compileEnvelope)
        {
            if (compileEnvelope["content"]?["diagnostics"] is not JsonArray diagnostics)
            {
                return string.Empty;
            }

            foreach (JsonNode? diagnostic in diagnostics)
            {
                if (diagnostic?["file"]?.GetValue<string>() == BrokenScriptPath)
                {
                    return diagnostic?["identifier"]?.GetValue<string>() ?? string.Empty;
                }
            }

            return string.Empty;
        }

        private static bool ShowsCompileFinding(JsonNode envelope)
        {
            if (envelope["content"]?["diagnostics"] is not JsonArray entries)
            {
                return false;
            }

            foreach (JsonNode? entry in entries)
            {
                if (entry?["category"]?.GetValue<string>() == ScriptTools.CompileCategory
                    && entry?["path"]?.GetValue<string>() == BrokenScriptPath)
                {
                    return true;
                }
            }

            return false;
        }

        private static DiagnosticEntry? FindCompileFinding(IReadOnlyList<DiagnosticEntry> entries)
        {
            foreach (DiagnosticEntry entry in entries)
            {
                if (entry.Category == ScriptTools.CompileCategory
                    && entry.Path == BrokenScriptPath)
                {
                    return entry;
                }
            }

            return null;
        }

        private static int CountEntries(JsonNode envelope)
        {
            return envelope["content"]?["diagnostics"] is JsonArray entries ? entries.Count : 0;
        }

        private static bool HasAllowedCall(McpHost host, string sessionId, string target)
        {
            foreach (AuditRecord record in host.Audit.Records)
            {
                if (record.SessionId == sessionId
                    && record.Target == target
                    && record.TargetKind == AuditTargetKind.Tool
                    && record.Outcome.StatusString == "allowed")
                {
                    return true;
                }
            }

            return false;
        }

        private static bool HasRefusedCall(McpHost host, string target)
        {
            foreach (AuditRecord record in host.Audit.Records)
            {
                if (record.Target == target
                    && record.TargetKind == AuditTargetKind.Tool
                    && record.Outcome.StatusString == "refused-missing-scope")
                {
                    return true;
                }
            }

            return false;
        }

        private static string SessionOfCall(McpHost host, string target)
        {
            foreach (AuditRecord record in host.Audit.Records)
            {
                if (record.Target == target && record.TargetKind == AuditTargetKind.Tool)
                {
                    return record.SessionId;
                }
            }

            return string.Empty;
        }

        private static bool IsCliSession(McpHost host, string sessionId)
        {
            foreach (AuditRecord record in host.Audit.Records)
            {
                if (record.SessionId == sessionId)
                {
                    return string.Equals(
                        record.Identity.Agent,
                        HeadlessCli.CliAgentName,
                        StringComparison.Ordinal);
                }
            }

            return false;
        }

        private static ToolDefinition? FindTool(McpHost host, string name)
        {
            IReadOnlyList<ToolDefinition> tools = host.ListTools();
            foreach (ToolDefinition candidate in tools)
            {
                if (candidate.Name == name)
                {
                    return candidate;
                }
            }

            return null;
        }

        private static McpError? Catch(Action action)
        {
            try
            {
                action();
                return null;
            }
            catch (McpError error)
            {
                return error;
            }
        }

        private static McpHost NewHost()
        {
            return new McpHost(new FixedClock(1_700_000_000_000L));
        }

        private static string SampleProjectPath()
        {
            return Path.Combine(ResolveRepoRoot(), "samples", "marble-rush");
        }

        private static string ResolveRepoRoot()
        {
            DirectoryInfo? directory = new DirectoryInfo(AppContext.BaseDirectory);
            for (int depth = 0; depth < 12 && directory != null; depth++)
            {
                if (Directory.Exists(Path.Combine(directory.FullName, "samples", "marble-rush")))
                {
                    return directory.FullName;
                }

                directory = directory.Parent;
            }

            throw new DirectoryNotFoundException("repo root not found from the test binary");
        }

        private static string CreateBrokenProject()
        {
            string root = Path.Combine(
                Path.GetTempPath(),
                "unitas-diagnostics-" + Guid.NewGuid().ToString("N"));
            string scripts = Path.Combine(root, "Assets", "Scripts");
            Directory.CreateDirectory(scripts);
            File.WriteAllText(
                Path.Combine(scripts, "Fixture.Runtime.asmdef"),
                "{\n  \"name\": \"Fixture.Runtime\"\n}\n");
            File.WriteAllText(
                Path.Combine(scripts, "Broken.cs"),
                "namespace Fixture\n{\n    public class Broken\n    {\n        public int Value = \"not an int\";\n    }\n}\n");
            return root;
        }

        private static void DeleteDirectory(string directory)
        {
            if (Directory.Exists(directory))
            {
                Directory.Delete(directory, true);
            }
        }

        /// <summary>
        /// A worker that dies right after it started and keeps the error
        /// output it wrote before it died.
        /// </summary>
        private sealed class CrashingWorker : IPlayWorker, IPlayWorkerErrorLog
        {
            private bool crashed;

            public bool HasExited => crashed;

            public int? ExitCode => crashed ? 3 : null;

            public int? ProcessId => null;

            public IReadOnlyList<string> LastErrorLines { get; } = new List<string>
            {
                "unity player crashed: NullReferenceException in Spawner.Update",
                "at Spawner.Update() in Assets/Scripts/Spawner.cs:line 42",
            };

            public JsonObject SendCommand(JsonObject command)
            {
                crashed = true;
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
                crashed = true;
            }

            public void Dispose()
            {
            }
        }
    }
}
