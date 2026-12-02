using System.Text.Json;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests.Play
{
    public static class PlayStateCompilationTests
    {
        public static void Run()
        {
            WorkerScriptsHashBecomesTheStatePayloadScriptsHash();
            AbsentWorkerScriptsHashLeavesTheStatePayloadScriptsHashNull();
            NullWorkerScriptsHashLeavesTheStatePayloadScriptsHashNull();
        }

        private static void WorkerScriptsHashBecomesTheStatePayloadScriptsHash()
        {
            using StubWorker worker = new StubWorker(new JsonObject
            {
                ["state"] = PlaySession.StatePlaying,
                ["frames"] = 3,
                ["scripts_hash"] = "abc123",
            });
            using PlaySession session = NewSession(worker);

            JsonObject payload = session.QueryState();

            Check.Equal(
                "play_state_compilation: the worker scripts hash reaches the state payload",
                "abc123",
                payload["scriptsHash"]?.GetValue<string>() ?? string.Empty);
            Check.Equal(
                "play_state_compilation: the session carries the worker scripts hash",
                "abc123",
                session.ScriptsHash ?? string.Empty);
        }

        private static void AbsentWorkerScriptsHashLeavesTheStatePayloadScriptsHashNull()
        {
            using StubWorker worker = new StubWorker(new JsonObject
            {
                ["state"] = PlaySession.StatePlaying,
                ["frames"] = 3,
            });
            using PlaySession session = NewSession(worker);

            JsonObject payload = session.QueryState();

            Check.That(
                "play_state_compilation: a worker without the field leaves the payload scripts hash null",
                payload.ContainsKey("scriptsHash") && IsNullJson(payload["scriptsHash"]));
            Check.That(
                "play_state_compilation: a worker without the field leaves the session scripts hash null",
                session.ScriptsHash == null);
        }

        private static void NullWorkerScriptsHashLeavesTheStatePayloadScriptsHashNull()
        {
            using StubWorker worker = new StubWorker(new JsonObject
            {
                ["state"] = PlaySession.StatePlaying,
                ["frames"] = 3,
                ["scripts_hash"] = null,
            });
            using PlaySession session = NewSession(worker);

            JsonObject payload = session.QueryState();

            Check.That(
                "play_state_compilation: a null worker scripts hash leaves the payload scripts hash null",
                payload.ContainsKey("scriptsHash") && IsNullJson(payload["scriptsHash"]));
            Check.That(
                "play_state_compilation: a null worker scripts hash leaves the session scripts hash null",
                session.ScriptsHash == null);
        }

        private static PlaySession NewSession(IPlayWorker worker)
        {
            return new PlaySession(
                "play-session-1",
                "owner-session-1",
                "operation-1",
                worker);
        }

        private static bool IsNullJson(JsonNode? node)
        {
            return node is null || (node is JsonValue value && value.GetValueKind() == JsonValueKind.Null);
        }

        private sealed class StubWorker : IPlayWorker
        {
            private readonly JsonObject response;

            public StubWorker(JsonObject response)
            {
                this.response = response;
            }

            public bool HasExited => false;

            public int? ExitCode => null;

            public int? ProcessId => 4242;

            public JsonObject SendCommand(JsonObject command)
            {
                return (JsonObject)response.DeepClone();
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
