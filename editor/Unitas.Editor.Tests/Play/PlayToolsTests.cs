using System;
using System.Collections.Generic;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;
using Unitas.Editor.Shell;

namespace Unitas.Editor.Tests.Play
{
    public static class PlayToolsTests
    {
        private const string ToggleToolId = "play.toggle";

        public static void Run()
        {
            ToolRegistryListsPlayToggle();
            ToggleWhileStoppedEntersPlayMode();
            ToggleWhilePlayingExitsPlayMode();
            ShellDispatchesToggleThroughTheRegisteredTool();
        }

        private static void ToolRegistryListsPlayToggle()
        {
            using McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            BuiltinDefaults.Register(host);
            using PlaySessionManager manager = new PlaySessionManager(_ => new StubWorker());
            PlayTools.Register(host, manager);

            bool listed = false;
            foreach (ToolDefinition definition in host.ListTools())
            {
                if (string.Equals(definition.Name, ToggleToolId, StringComparison.Ordinal))
                {
                    listed = true;
                }
            }

            Check.That("play_tools: the registry lists the play.toggle tool", listed);
        }

        private static void ToggleWhileStoppedEntersPlayMode()
        {
            using McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            BuiltinDefaults.Register(host);
            using StubWorker worker = new StubWorker();
            using PlaySessionManager manager = new PlaySessionManager(_ => worker);
            PlayTools.Register(host, manager);

            string session = host.CreateSession(
                new SessionIdentity("play-toggle-agent", "stdio", "stdio-local"));
            host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

            JsonObject content = ToggleContent(host, session);
            Check.Equal(
                "play_tools: play.toggle while stopped enters play mode",
                PlaySession.StatePlaying,
                content["state"]?.GetValue<string>() ?? string.Empty);
            Check.That(
                "play_tools: play.toggle while stopped returns a play session id",
                !string.IsNullOrWhiteSpace(content["playSessionId"]?.GetValue<string>()));
        }

        private static void ToggleWhilePlayingExitsPlayMode()
        {
            using McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            BuiltinDefaults.Register(host);
            using StubWorker worker = new StubWorker();
            using PlaySessionManager manager = new PlaySessionManager(_ => worker);
            PlayTools.Register(host, manager);

            string session = host.CreateSession(
                new SessionIdentity("play-toggle-agent", "stdio", "stdio-local"));
            host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

            JsonObject entered = ToggleContent(host, session);
            Check.Equal(
                "play_tools: play.toggle while stopped enters play mode",
                PlaySession.StatePlaying,
                entered["state"]?.GetValue<string>() ?? string.Empty);

            JsonObject exited = ToggleContent(host, session);
            Check.Equal(
                "play_tools: play.toggle while playing exits play mode",
                PlaySession.StateStopped,
                exited["state"]?.GetValue<string>() ?? string.Empty);
        }

        private static void ShellDispatchesToggleThroughTheRegisteredTool()
        {
            using McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            BuiltinDefaults.Register(host);
            List<string> called = new List<string>();
            host.RegisterTool(
                new ToolDefinition(
                    ToggleToolId,
                    "test toggle",
                    new JsonObject
                    {
                        ["type"] = "object",
                    },
                    Scope.ExecuteProjectCode),
                arguments =>
                {
                    called.Add(ToggleToolId);
                    return ToolOutput.Untrusted(
                        PlayTools.PlaySessionOrigin,
                        new JsonObject
                        {
                            ["state"] = PlaySession.StatePlaying,
                        });
                });

            string session = host.CreateSession(
                new SessionIdentity("play-toggle-shell", "shell-ui", "person-local"));
            host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

            WorkspaceState state = new WorkspaceState();
            ShellPlay play = new ShellPlay(host, session, state);
            play.Toggle();

            Check.That(
                "play_tools: the shell calls the registered play.toggle tool",
                called.Contains(ToggleToolId));
            Check.Equal(
                "play_tools: the shell follows the state the tool reports",
                ShellPlay.StatePlaying,
                play.PlayState);
        }

        private static JsonObject ToggleContent(McpHost host, string sessionId)
        {
            JsonNode envelope = host.CallTool(sessionId, ToggleToolId, new JsonObject());
            return (JsonObject)envelope["content"]!;
        }

        private sealed class StubWorker : IPlayWorker
        {
            private string currentState = PlaySession.StatePaused;

            public bool HasExited => false;

            public int? ExitCode => null;

            public int? ProcessId => 4242;

            public JsonObject SendCommand(JsonObject command)
            {
                string cmd = command["cmd"]?.GetValue<string>() ?? "state";
                if (string.Equals(cmd, "play", StringComparison.Ordinal))
                {
                    currentState = PlaySession.StatePlaying;
                }
                else if (string.Equals(cmd, "pause", StringComparison.Ordinal))
                {
                    currentState = PlaySession.StatePaused;
                }
                else if (string.Equals(cmd, "stop", StringComparison.Ordinal))
                {
                    currentState = PlaySession.StateStopped;
                }

                return new JsonObject
                {
                    ["state"] = currentState,
                    ["frames"] = 0,
                    ["delta_seconds"] = 1.0 / 60.0,
                    ["random_seed"] = 12345UL,
                };
            }

            public void Kill()
            {
            }

            public void Dispose()
            {
            }
        }
    }
}
