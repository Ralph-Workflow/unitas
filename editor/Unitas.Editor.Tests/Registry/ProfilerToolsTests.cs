using System;
using System.Collections.Generic;
using System.Text.Json.Nodes;
using Unitas.Bridge;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests
{
    /// <summary>
    /// The frame-profiler tools: the worker round trip over the play-session
    /// control protocol, the editor-instance round trip over the bridge's
    /// profiler wrapper, the frame wall time in the session state, and the
    /// scope refusal of a session that may not run project code.
    /// </summary>
    public static class ProfilerToolsTests
    {
        public static void Run()
        {
            EditorProfileReadRefusesBeforeACaptureStarts();
            WorkerProfileRoundTripReturnsCapturedFrames();
            EditorInstanceProfileRoundTripNamesItsCaptureContext();
            PlaySessionStateCarriesTheFrameWallTime();
            ProfileToolsRefuseASessionWithoutTheScope();
        }

        /// A read before the editor instance started a capture answers an
        /// honest error, the way the worker family refuses a read before its
        /// capture starts, instead of an empty frame list.
        private static void EditorProfileReadRefusesBeforeACaptureStarts()
        {
            using McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            using PlaySessionManager manager = new PlaySessionManager();
            BuiltinDefaults.RegisterAll(host, manager);
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

            bool refused = false;
            try
            {
                host.CallTool(session, "profile.read", new JsonObject());
            }
            catch (McpError.InvalidRequest invalid)
            {
                refused = invalid.Message.Contains("profile.start", StringComparison.Ordinal);
            }

            Check.That("profiler: profile.read refuses a read before a capture starts", refused);
        }

        /// The worker round trip runs on a real play worker, so it proves the
        /// control protocol's profile commands reach the runtime image the
        /// worker ticks.
        private static void WorkerProfileRoundTripReturnsCapturedFrames()
        {
            using McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            using PlaySessionManager manager = new PlaySessionManager();
            BuiltinDefaults.RegisterAll(host, manager);
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

            JsonObject enter = (JsonObject)host.CallTool(session, "play.enter", new JsonObject());
            string playSessionId = ((JsonObject)enter["content"]!)["playSessionId"]!.GetValue<string>();

            JsonObject start = (JsonObject)host.CallTool(
                session,
                "play.profile.start",
                new JsonObject { ["playSessionId"] = playSessionId });
            Check.That(
                "profiler: play.profile.start returns an untrusted envelope",
                UntrustedContent.IsEnvelope(start));
            Check.Equal(
                "profiler: play.profile.start names the capture context",
                "play-session:" + playSessionId,
                ((JsonObject)start["content"]!)["captureContext"]!.GetValue<string>());

            host.CallTool(
                session,
                "play.step",
                new JsonObject { ["playSessionId"] = playSessionId, ["frames"] = 3 });

            JsonObject stop = (JsonObject)host.CallTool(
                session,
                "play.profile.stop",
                new JsonObject { ["playSessionId"] = playSessionId });
            Check.That(
                "profiler: play.profile.stop returns an untrusted envelope",
                UntrustedContent.IsEnvelope(stop));

            JsonObject read = (JsonObject)host.CallTool(
                session,
                "play.profile.read",
                new JsonObject { ["playSessionId"] = playSessionId });
            Check.That(
                "profiler: play.profile.read returns an untrusted envelope",
                UntrustedContent.IsEnvelope(read));
            JsonObject readContent = (JsonObject)read["content"]!;
            JsonArray frames = (JsonArray)readContent["frames"]!;
            Check.That(
                "profiler: the worker capture holds the frames it ticked",
                frames.Count > 0);
            JsonObject firstFrame = (JsonObject)frames[0]!;
            Check.Equal(
                "profiler: the captured frame names itself",
                "Frame",
                firstFrame["name"]!.GetValue<string>());
            Check.That(
                "profiler: the captured frame carries its duration",
                firstFrame["durationNs"] is JsonValue);
            Check.That(
                "profiler: the captured frame carries its phases",
                (firstFrame["children"] as JsonArray)?.Count > 0);

            Check.That(
                "profiler: play.profile.read discloses the retention of its capture",
                readContent["truncated"] is JsonValue);
            Check.Equal(
                "profiler: play.profile.read says the capture is complete",
                false,
                readContent["truncated"]!.GetValue<bool>());
            Check.That(
                "profiler: play.profile.read answers the retained marker count",
                readContent["retainedNodes"]!.GetValue<long>() > 0);
            Check.That(
                "profiler: play.profile.read answers the measured time the capture dropped",
                readContent["droppedMs"]!.GetValue<double>() == 0.0);

            host.CallTool(
                session,
                "play.exit",
                new JsonObject { ["playSessionId"] = playSessionId });
        }

        /// The editor instance round trip runs against a live runtime image,
        /// so the capture it reads holds the frames that runtime ticked.
        private static void EditorInstanceProfileRoundTripNamesItsCaptureContext()
        {
            using McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            using PlaySessionManager manager = new PlaySessionManager();
            BuiltinDefaults.RegisterAll(host, manager);
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

            using BridgeHost runtime = new BridgeHost();
            runtime.Tick(0.02);

            JsonObject start = (JsonObject)host.CallTool(session, "profile.start", new JsonObject());
            Check.That(
                "profiler: profile.start returns an untrusted envelope",
                UntrustedContent.IsEnvelope(start));
            Check.Equal(
                "profiler: profile.start names the editor capture context",
                "editor-instance",
                ((JsonObject)start["content"]!)["captureContext"]!.GetValue<string>());

            runtime.Tick(0.02);

            JsonObject stop = (JsonObject)host.CallTool(session, "profile.stop", new JsonObject());
            Check.That(
                "profiler: profile.stop returns an untrusted envelope",
                UntrustedContent.IsEnvelope(stop));

            JsonObject read = (JsonObject)host.CallTool(session, "profile.read", new JsonObject());
            Check.That(
                "profiler: profile.read returns an untrusted envelope",
                UntrustedContent.IsEnvelope(read));
            JsonObject readContent = (JsonObject)read["content"]!;
            Check.Equal(
                "profiler: profile.read names the editor capture context",
                "editor-instance",
                readContent["captureContext"]!.GetValue<string>());
            Check.That(
                "profiler: profile.read answers a frame list",
                readContent["frames"] is JsonArray);
            Check.That(
                "profiler: profile.read answers the captured time",
                readContent["capturedMs"] is JsonValue);

            JsonArray frames = (JsonArray)readContent["frames"]!;
            Check.That(
                "profiler: the editor capture holds the frames it ticked",
                frames.Count > 0);
            JsonObject firstFrame = (JsonObject)frames[0]!;
            Check.Equal(
                "profiler: the captured frame names itself",
                "Frame",
                firstFrame["name"]!.GetValue<string>());
            Check.That(
                "profiler: the captured frame carries its phases",
                (firstFrame["children"] as JsonArray)?.Count > 0);

            Check.That(
                "profiler: profile.read discloses the retention of its capture",
                readContent["truncated"] is JsonValue);
            Check.Equal(
                "profiler: profile.read says the capture is complete",
                false,
                readContent["truncated"]!.GetValue<bool>());
            Check.That(
                "profiler: profile.read answers the retained marker count",
                readContent["retainedNodes"]!.GetValue<long>() > 0);
            Check.That(
                "profiler: profile.read answers the measured time the capture dropped",
                readContent["droppedMs"]!.GetValue<double>() == 0.0);

            runtime.Shutdown();
        }

        private static void PlaySessionStateCarriesTheFrameWallTime()
        {
            using McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            using PlaySessionManager manager = new PlaySessionManager();
            BuiltinDefaults.RegisterAll(host, manager);
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            host.GrantScope(session, Scope.ExecuteProjectCode, GrantAuthority.Person);

            JsonObject enter = (JsonObject)host.CallTool(session, "play.enter", new JsonObject());
            string playSessionId = ((JsonObject)enter["content"]!)["playSessionId"]!.GetValue<string>();
            host.CallTool(
                session,
                "play.step",
                new JsonObject { ["playSessionId"] = playSessionId, ["frames"] = 2 });

            JsonObject state = (JsonObject)host.CallTool(
                session,
                "play.state",
                new JsonObject { ["playSessionId"] = playSessionId });
            JsonObject stateContent = (JsonObject)state["content"]!;
            Check.That(
                "profiler: the play session state carries the frame wall time",
                stateContent["framesMs"] is JsonValue);

            host.CallTool(
                session,
                "play.exit",
                new JsonObject { ["playSessionId"] = playSessionId });
        }

        private static void ProfileToolsRefuseASessionWithoutTheScope()
        {
            using McpHost host = new McpHost(new FixedClock(1_700_000_000_000L));
            using PlaySessionManager manager = new PlaySessionManager();
            BuiltinDefaults.RegisterAll(host, manager);
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));

            bool refused = false;
            try
            {
                host.CallTool(session, "profile.start", new JsonObject());
            }
            catch (McpError.MissingScope missing)
            {
                refused = missing.Scope == Scope.ExecuteProjectCode;
            }

            Check.That("profiler: profile.start refuses a session without the scope", refused);

            bool playRefused = false;
            try
            {
                host.CallTool(session, "play.profile.read", new JsonObject());
            }
            catch (McpError.MissingScope missing)
            {
                playRefused = missing.Scope == Scope.ExecuteProjectCode;
            }

            Check.That("profiler: play.profile.read refuses a session without the scope", playRefused);
        }
    }
}
