using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;
using Unitas.Editor.Shell;

namespace Unitas.Editor.Tests
{
    public static class ShellSceneBindingTests
    {
        private const string SampleSceneRelative = "samples/marble-rush/Assets/Scenes/MarbleRush.unity";
        private const string ShellSceneRelative = "editor/shell-project/Assets/Scenes/WorkspaceShell.unity";
        private const string ProjectSceneRelative = "Assets/Scenes/MarbleRush.unity";
        private const string EventsEnvironmentVariable = "UNITAS_SHELL_EVENTS";
        private const string CaptureEnvironmentVariable = "UNITAS_TEST_SHELL_CAPTURE";

        public static void Run()
        {
            InitShowsRealSceneObjectsNotFixedPalette();
            SelectingPlayerBallShowsRealComponentsAndProperties();
            ShellEditIsVisibleThroughMcpSessionAndUndoRedoRestore();
            InitWithoutScenesShowsEmptyWorkspaceWithoutCrash();
            NativeRunSelectsPlayerBallStepsPropertyAndCapturesWhenAbiPresent();
            ShellSceneDeclaresPlayPauseAndStepButtons();
            ShellRunAppendsEventsFromEnvironmentVariable();
        }

        private static void InitShowsRealSceneObjectsNotFixedPalette()
        {
            string project = CreateSampleProjectCopy("binding-init");
            try
            {
                using McpHost host = NewHostWithSceneTools();
                string session = NewShellSession(host);
                WorkspaceState state = new WorkspaceState();

                state.InitializeProject(host, session, project);

                Check.Equal(
                    "binding-init: workspace opens MarbleRush.unity",
                    ProjectSceneRelative,
                    state.ActiveScenePath);
                Check.That(
                    "binding-init: hierarchy entries come from the real scene and exceed one 12-row page",
                    state.HierarchyEntries.Count > WorkspaceState.MaxHierarchyRows);
                Check.That(
                    "binding-init: real scene object PlayerBall is among the hierarchy entries",
                    FindEntryByName(state, "PlayerBall") != null);
                Check.That(
                    "binding-init: first hierarchy row names the real first scene object",
                    state.HierarchyRows.Count > 0
                        && state.HierarchyRows[0].StartsWith("> Main Camera (", StringComparison.Ordinal));
                Check.Equal(
                    "binding-init: no hierarchy row shows the fixed palette placeholder text",
                    0,
                    CountPlaceholderRows(state.HierarchyRows, "Hierarchy "));
                Check.Equal(
                    "binding-init: no property row shows the fixed palette placeholder text",
                    0,
                    CountPlaceholderRows(state.PropertyRows, "Property "));
                Check.Equal("binding-init: inspector starts on the real Transform component", "[Transform]", state.PropertyRows.Count > 0 ? state.PropertyRows[0] : string.Empty);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void SelectingPlayerBallShowsRealComponentsAndProperties()
        {
            string project = CreateSampleProjectCopy("binding-playerball");
            try
            {
                using McpHost host = NewHostWithSceneTools();
                string session = NewShellSession(host);
                WorkspaceState state = new WorkspaceState();
                state.InitializeProject(host, session, project);

                WorkspaceHierarchyEntry? playerBall = FindEntryByName(state, "PlayerBall");
                Check.That("playerball: scene contains PlayerBall", playerBall != null);
                if (playerBall == null)
                {
                    return;
                }

                state.SelectById(host, session, playerBall.FileId.ToString(System.Globalization.CultureInfo.InvariantCulture));
                Check.Equal("playerball: selection name is PlayerBall", "PlayerBall", state.SelectedObjectName);
                Check.That(
                    "playerball: inspector summary reports the real active state and position",
                    state.InspectorSummary.Contains("PlayerBall [Active]", StringComparison.Ordinal)
                        && state.InspectorSummary.Contains("y: 0.5", StringComparison.Ordinal));
                Check.That(
                    "playerball: inspector holds the real component set from the scene file",
                    HasComponentType(state, "Transform")
                        && HasComponentType(state, "Rigidbody")
                        && HasComponentType(state, "SphereCollider")
                        && HasComponentType(state, "MeshRenderer")
                        && HasComponentType(state, "MonoBehaviour"));
                Check.That(
                    "playerball: property rows expose the real Rigidbody mass",
                    FindPropertyRowIndex(state, "m_Mass = 1") >= 0);
                Check.That(
                    "playerball: inspector exposes the real authored script property moveSpeed = 7.5",
                    HasComponentProperty(state, "MonoBehaviour", "moveSpeed", "7.5"));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void ShellEditIsVisibleThroughMcpSessionAndUndoRedoRestore()
        {
            string project = CreateSampleProjectCopy("binding-cross-session");
            try
            {
                using McpHost host = NewHostWithSceneTools();
                ShellHost shell = new ShellHost(host);
                shell.ApplyEvent(ShellEvent.Init(project));

                WorkspaceHierarchyEntry? playerBall = FindEntryByName(shell.State, "PlayerBall");
                Check.That("cross-session: scene contains PlayerBall", playerBall != null);
                if (playerBall == null)
                {
                    return;
                }

                string playerBallId = playerBall.FileId.ToString(System.Globalization.CultureInfo.InvariantCulture);
                shell.ApplyEvent(ShellEvent.SelectById(playerBallId));

                int massRowIndex = FindPropertyRowIndex(shell.State, "m_Mass = 1");
                Check.That("cross-session: PlayerBall exposes m_Mass = 1 in property rows", massRowIndex >= 0);
                shell.ApplyEvent(ShellEvent.SelectProperty(massRowIndex));
                shell.ApplyEvent(ShellEvent.StepProperty(1));
                Check.That(
                    "cross-session: shell step edits m_Mass to 2 in the shell rows",
                    shell.State.PropertyRows[massRowIndex].StartsWith("> m_Mass = 2", StringComparison.Ordinal));

                string mcpSession = NewMcpReadSession(host);
                Check.Equal(
                    "cross-session: MCP scene.inspect_object session sees the shell edit",
                    "2",
                    InspectComponentProperty(host, mcpSession, playerBall.FileId, "Rigidbody", "m_Mass"));

                shell.ApplyEvent(ShellEvent.InvokeCommand("editor.undo"));
                Check.Equal(
                    "cross-session: MCP scene.inspect_object session sees the undo restore",
                    "1",
                    InspectComponentProperty(host, mcpSession, playerBall.FileId, "Rigidbody", "m_Mass"));

                shell.ApplyEvent(ShellEvent.InvokeCommand("editor.redo"));
                Check.Equal(
                    "cross-session: MCP scene.inspect_object session sees the redo re-apply",
                    "2",
                    InspectComponentProperty(host, mcpSession, playerBall.FileId, "Rigidbody", "m_Mass"));

                shell.ApplyEvent(ShellEvent.InvokeCommand("editor.undo"));
                Check.Equal(
                    "cross-session: final undo leaves the scene at the authored value",
                    "1",
                    InspectComponentProperty(host, mcpSession, playerBall.FileId, "Rigidbody", "m_Mass"));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void InitWithoutScenesShowsEmptyWorkspaceWithoutCrash()
        {
            string project = Path.Combine(
                Path.GetTempPath(),
                "unitas-workspace-test-empty-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(project);
            try
            {
                using McpHost host = NewHostWithSceneTools();
                ShellHost shell = new ShellHost(host);

                string dtoJson = shell.HandleNativeEvent(ShellEvent.Init(project).ToJsonString());
                JsonObject? dto = JsonNode.Parse(dtoJson) as JsonObject;
                Check.That("empty-project: init event returns a JSON DTO without throwing", dto != null);
                Check.Equal("empty-project: hierarchy rows are empty", 0, shell.State.HierarchyRows.Count);
                Check.Equal("empty-project: hierarchy entries are empty", 0, shell.State.HierarchyEntries.Count);
                Check.Equal("empty-project: property rows are empty", 0, shell.State.PropertyRows.Count);
                Check.Equal("empty-project: inspector reports the empty scene", "No objects in scene", shell.State.InspectorSummary);

                shell.ApplyEvent(ShellEvent.SelectNext());
                shell.ApplyEvent(ShellEvent.SelectByIndex(0));
                shell.ApplyEvent(ShellEvent.StepProperty(1));
                shell.ApplyEvent(ShellEvent.ToggleActive());
                Check.Equal(
                    "empty-project: selection and edit events on an empty workspace stay empty without throwing",
                    0,
                    shell.State.HierarchyRows.Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void NativeRunSelectsPlayerBallStepsPropertyAndCapturesWhenAbiPresent()
        {
            if (!NativeLibraryLoader.TryOpen(null, out NativeLibraryLoader? loader, out _)
                || loader == null)
            {
                return;
            }

            string project = CreateSampleProjectCopy("binding-native");
            string? capturePath = Environment.GetEnvironmentVariable(CaptureEnvironmentVariable);
            if (string.IsNullOrWhiteSpace(capturePath))
            {
                capturePath = Path.Combine(project, "playerball-capture.bmp");
            }

            try
            {
                using McpHost host = NewHostWithSceneTools();
                ShellHost shell = new ShellHost(host);

                string session = NewShellSession(host);
                WorkspaceState probe = new WorkspaceState();
                probe.InitializeProject(host, session, project);
                WorkspaceHierarchyEntry? playerBall = FindEntryByName(probe, "PlayerBall");
                Check.That("native-binding: probe finds PlayerBall", playerBall != null);
                if (playerBall == null)
                {
                    return;
                }

                string playerBallId = playerBall.FileId.ToString(System.Globalization.CultureInfo.InvariantCulture);
                probe.SelectById(host, session, playerBallId);
                int massRowIndex = FindPropertyRowIndex(probe, "m_Mass = 1");
                Check.That("native-binding: probe finds the m_Mass row", massRowIndex >= 0);

                ShellRunOptions stepOptions = new ShellRunOptions
                {
                    TargetProjectPath = project,
                    Headless = true,
                    MaxFrames = 8,
                    Width = 640,
                    Height = 360,
                    CaptureOut = capturePath,
                };
                stepOptions.Events.Add(ShellEvent.SelectById(playerBallId));
                stepOptions.Events.Add(ShellEvent.SelectProperty(massRowIndex));
                stepOptions.Events.Add(ShellEvent.StepProperty(1));
                stepOptions.Events.Add(ShellEvent.Page(1));

                JsonObject stepResult;
                try
                {
                    stepResult = shell.Run(stepOptions);
                }
                catch (McpError.InvalidRequest error)
                    when (error.Message.Contains("unitas_editor_run_shell export is not available", StringComparison.Ordinal))
                {
                    return;
                }

                Check.Equal("native-binding: run reports ok=true", true, stepResult["ok"]?.GetValue<bool>() ?? false);
                Check.Equal(
                    "native-binding: lastWorkspaceState selects PlayerBall",
                    "PlayerBall",
                    stepResult["lastWorkspaceState"]?["selectedObjectName"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "native-binding: lastWorkspaceState shows the stepped m_Mass row",
                    "> m_Mass = 2",
                    (stepResult["lastWorkspaceState"]?["propertyRows"] as JsonArray)?[massRowIndex]?.GetValue<string>() ?? string.Empty);
                Check.That(
                    "native-binding: canvasTexts render the real PlayerBall hierarchy row on its page",
                    CanvasTextsContain(stepResult, "> PlayerBall ("));
                Check.That(
                    "native-binding: BMP capture file written to disk",
                    File.Exists(capturePath) && new FileInfo(capturePath).Length > 54);

                ShellRunOptions undoOptions = new ShellRunOptions
                {
                    TargetProjectPath = project,
                    Headless = true,
                    MaxFrames = 3,
                    Width = 640,
                    Height = 360,
                };
                undoOptions.Events.Add(ShellEvent.InvokeCommand("editor.undo"));

                JsonObject undoResult = shell.Run(undoOptions);
                Check.Equal(
                    "native-binding: editor.undo run restores m_Mass to 1",
                    "> m_Mass = 1",
                    (undoResult["lastWorkspaceState"]?["propertyRows"] as JsonArray)?[massRowIndex]?.GetValue<string>() ?? string.Empty);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void ShellRunAppendsEventsFromEnvironmentVariable()
        {
            string? previous = Environment.GetEnvironmentVariable(EventsEnvironmentVariable);
            try
            {
                Environment.SetEnvironmentVariable(
                    EventsEnvironmentVariable,
                    "[{\"type\":\"search.set\",\"query\":\"PlayerBall\"}]");
                IReadOnlyList<ShellEvent> parsed = ShellHost.ReadEnvironmentEvents();
                Check.Equal("env-events: one event is parsed from UNITAS_SHELL_EVENTS", 1, parsed.Count);
                Check.Equal("env-events: parsed event carries the search query", "PlayerBall", parsed[0].Query ?? string.Empty);

                Environment.SetEnvironmentVariable(EventsEnvironmentVariable, "not json");
                Check.Equal("env-events: malformed JSON yields no events", 0, ShellHost.ReadEnvironmentEvents().Count);

                Environment.SetEnvironmentVariable(EventsEnvironmentVariable, null);
                Check.Equal("env-events: unset variable yields no events", 0, ShellHost.ReadEnvironmentEvents().Count);

                if (!NativeLibraryLoader.TryOpen(null, out NativeLibraryLoader? loader, out _)
                    || loader == null)
                {
                    return;
                }

                string project = CreateSampleProjectCopy("binding-env-events");
                try
                {
                    Environment.SetEnvironmentVariable(
                        EventsEnvironmentVariable,
                        "[{\"type\":\"search.set\",\"query\":\"PlayerBall\"}]");
                    using McpHost host = NewHostWithSceneTools();
                    ShellHost shell = new ShellHost(host);
                    ShellRunOptions options = new ShellRunOptions
                    {
                        TargetProjectPath = project,
                        Headless = true,
                        MaxFrames = 4,
                        Width = 320,
                        Height = 180,
                    };

                    JsonObject result;
                    try
                    {
                        result = shell.Run(options);
                    }
                    catch (McpError.InvalidRequest error)
                        when (error.Message.Contains("unitas_editor_run_shell export is not available", StringComparison.Ordinal))
                    {
                        return;
                    }

                    Check.Equal(
                        "env-events: native run applies the environment event search query",
                        "PlayerBall",
                        result["lastWorkspaceState"]?["searchQuery"]?.GetValue<string>() ?? string.Empty);
                    Check.Equal(
                        "env-events: native run filters the hierarchy to the single PlayerBall row",
                        1,
                        result["lastWorkspaceState"]?["resultCount"]?.GetValue<int>() ?? -1);
                }
                finally
                {
                    DeleteDirectory(project);
                }
            }
            finally
            {
                Environment.SetEnvironmentVariable(EventsEnvironmentVariable, previous);
            }
        }

        private static void ShellSceneDeclaresPlayPauseAndStepButtons()
        {
            string scene = File.ReadAllText(ResolveShellScenePath());
            foreach (string buttonName in new[] { "PlayPauseButton", "PlayStepButton" })
            {
                string block = SceneGameObjectBlock(scene, buttonName);
                Check.That(
                    "shell-scene-play: shell scene declares " + buttonName,
                    block.Length > 0);
                Check.That(
                    "shell-scene-play: " + buttonName + " carries rect, image and button components",
                    CountOccurrences(block, "- component:") == 3);
            }
            Check.That(
                "shell-scene-play: shell scene labels the pause control",
                SceneGameObjectBlock(scene, "PlayPauseLabel").Length > 0
                    && scene.Contains("m_Text: Pause", StringComparison.Ordinal));
            Check.That(
                "shell-scene-play: shell scene labels the step control",
                SceneGameObjectBlock(scene, "PlayStepLabel").Length > 0
                    && scene.Contains("m_Text: Step", StringComparison.Ordinal));
        }

        private static string ResolveShellScenePath()
        {
            DirectoryInfo? directory = new DirectoryInfo(Directory.GetCurrentDirectory());
            for (int depth = 0; depth < 12 && directory != null; depth++)
            {
                string candidate = Path.Combine(directory.FullName, ShellSceneRelative);
                if (File.Exists(candidate))
                {
                    return candidate;
                }
                directory = directory.Parent;
            }
            throw new DirectoryNotFoundException("could not locate " + ShellSceneRelative);
        }
        private static string SceneGameObjectBlock(string scene, string objectName)
        {
            int nameIndex = scene.IndexOf("m_Name: " + objectName, StringComparison.Ordinal);
            if (nameIndex < 0)
            {
                return string.Empty;
            }
            int blockStart = scene.LastIndexOf("--- !u!1 &", nameIndex, StringComparison.Ordinal);
            if (blockStart < 0)
            {
                return string.Empty;
            }
            int blockEnd = scene.IndexOf("--- !u!", nameIndex, StringComparison.Ordinal);
            if (blockEnd < 0)
            {
                blockEnd = scene.Length;
            }
            return scene.Substring(blockStart, blockEnd - blockStart);
        }
        private static int CountOccurrences(string text, string needle)
        {
            int count = 0;
            int index = 0;
            while ((index = text.IndexOf(needle, index, StringComparison.Ordinal)) >= 0)
            {
                count++;
                index += needle.Length;
            }
            return count;
        }
        private static WorkspaceHierarchyEntry? FindEntryByName(WorkspaceState state, string name)
        {
            foreach (WorkspaceHierarchyEntry entry in state.HierarchyEntries)
            {
                if (string.Equals(entry.Name, name, StringComparison.Ordinal))
                {
                    return entry;
                }
            }

            return null;
        }

        private static bool HasComponentType(WorkspaceState state, string type)
        {
            foreach (WorkspaceComponentEntry component in state.InspectorComponents)
            {
                if (string.Equals(component.Type, type, StringComparison.Ordinal))
                {
                    return true;
                }
            }

            return false;
        }

        private static bool HasComponentProperty(WorkspaceState state, string type, string propertyName, string value)
        {
            foreach (WorkspaceComponentEntry component in state.InspectorComponents)
            {
                if (!string.Equals(component.Type, type, StringComparison.Ordinal))
                {
                    continue;
                }

                foreach (WorkspacePropertyEntry property in component.Properties)
                {
                    if (string.Equals(property.Name, propertyName, StringComparison.Ordinal)
                        && string.Equals(property.Value, value, StringComparison.Ordinal))
                    {
                        return true;
                    }
                }
            }

            return false;
        }

        private static int CountPlaceholderRows(IReadOnlyList<string> rows, string placeholderPrefix)
        {
            int count = 0;
            foreach (string row in rows)
            {
                string trimmed = row.TrimStart('>', ' ');
                if (trimmed.StartsWith(placeholderPrefix, StringComparison.Ordinal)
                    && trimmed.Length == placeholderPrefix.Length + 1
                    && char.IsDigit(trimmed[trimmed.Length - 1]))
                {
                    count++;
                }
            }

            return count;
        }

        private static int FindPropertyRowIndex(WorkspaceState state, string substring)
        {
            for (int i = 0; i < state.PropertyRows.Count; i++)
            {
                if (state.PropertyRows[i].Contains(substring, StringComparison.Ordinal))
                {
                    return i;
                }
            }

            return -1;
        }

        private static bool CanvasTextsContain(JsonObject result, string substring)
        {
            if (result["canvasTexts"] is not JsonArray texts)
            {
                return false;
            }

            foreach (JsonNode? node in texts)
            {
                if (node?.GetValue<string>()?.Contains(substring, StringComparison.Ordinal) == true)
                {
                    return true;
                }
            }

            return false;
        }

        private static string InspectComponentProperty(
            McpHost host,
            string session,
            long objectFileId,
            string componentType,
            string propertyName)
        {
            JsonNode envelope = host.CallTool(
                session,
                "scene.inspect_object",
                new JsonObject { ["fileId"] = objectFileId });
            JsonObject? content = envelope["content"] as JsonObject ?? envelope as JsonObject;
            if (content?["components"] is not JsonArray components)
            {
                return string.Empty;
            }

            foreach (JsonNode? componentNode in components)
            {
                if (componentNode is not JsonObject component
                    || !string.Equals(component["type"]?.GetValue<string>(), componentType, StringComparison.Ordinal)
                    || component["properties"] is not JsonArray properties)
                {
                    continue;
                }

                foreach (JsonNode? propertyNode in properties)
                {
                    if (propertyNode is JsonObject property
                        && string.Equals(property["name"]?.GetValue<string>(), propertyName, StringComparison.Ordinal))
                    {
                        return property["value"]?.GetValue<string>() ?? string.Empty;
                    }
                }
            }

            return string.Empty;
        }

        private static McpHost NewHostWithSceneTools()
        {
            McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            BuiltinDefaults.Register(host);
            ChangeSetStore store = new ChangeSetStore(host);
            SceneTools.Register(host, store);
            return host;
        }

        private static string NewShellSession(McpHost host)
        {
            string session = host.CreateSession(
                new SessionIdentity(
                    ShellHost.ShellAgentName,
                    ShellHost.ShellClientName,
                    ShellHost.ShellAuthorizedBy));
            host.GrantScope(session, Scope.ReadProject, GrantAuthority.Person);
            host.GrantScope(session, Scope.EditContent, GrantAuthority.Person);
            return session;
        }

        private static string NewMcpReadSession(McpHost host)
        {
            string session = host.CreateSession(
                new SessionIdentity("mcp-agent", "mcp-cli", "person-local"));
            host.GrantScope(session, Scope.ReadProject, GrantAuthority.Person);
            return session;
        }

        private static string CreateSampleProjectCopy(string label)
        {
            string root = Path.Combine(
                Path.GetTempPath(),
                "unitas-workspace-test-" + label + "-" + Guid.NewGuid().ToString("N"));
            string scenes = Path.Combine(root, "Assets", "Scenes");
            Directory.CreateDirectory(scenes);
            File.Copy(ResolveSampleScenePath(), Path.Combine(scenes, "MarbleRush.unity"));
            UseAutoApplyPolicyForPreReviewGateShellExpectations(root);
            return root;
        }

        private static void UseAutoApplyPolicyForPreReviewGateShellExpectations(string project)
        {
            string directory = Path.Combine(project, ".unitas");
            Directory.CreateDirectory(directory);
            File.WriteAllText(
                Path.Combine(directory, "review-policy.json"),
                new ReviewPolicy(requireApproval: false, holdAgentWrites: false).ToValue().ToJsonString());
        }

        private static string ResolveSampleScenePath()
        {
            DirectoryInfo? directory = new DirectoryInfo(Directory.GetCurrentDirectory());
            for (int depth = 0; depth < 12 && directory != null; depth++)
            {
                string candidate = Path.Combine(directory.FullName, SampleSceneRelative);
                if (File.Exists(candidate))
                {
                    return candidate;
                }

                directory = directory.Parent;
            }

            throw new DirectoryNotFoundException("could not locate " + SampleSceneRelative);
        }

        private static void DeleteDirectory(string directory)
        {
            if (Directory.Exists(directory))
            {
                Directory.Delete(directory, true);
            }
        }
    }
}
