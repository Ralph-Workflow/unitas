using System;
using System.Collections.Generic;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests.Registry
{
    public static class ControlToolSeamTests
    {
        public static void ControlToolsReachTheRunningSessionThroughTheEditorHost()
        {
            using McpHost host = BuiltinDefaults.CreateHostWithDefaults();
            using PlaySessionManager manager = new PlaySessionManager();
            PlayTools.Register(host, manager);
            ControlTools.Register(host, manager);
            PhysicsTools.Register(host, manager);
            Physics2DTools.Register(host, manager);
            AnimationTools.Register(host, manager);

            string sessionId = host.CreateSession(new SessionIdentity("agent-control-tools", "http", "person-1"));
            host.GrantScope(sessionId, Scope.ReadProject, GrantAuthority.Person);
            host.GrantScope(sessionId, Scope.ExecuteProjectCode, GrantAuthority.Person);

            List<string> toolNames = new List<string>();
            foreach (ToolDefinition definition in host.ListTools())
            {
                toolNames.Add(definition.Name);
            }

            Check.That(
                "control_tool_seam: the editor host exposes session.info",
                toolNames.Contains("session.info"));
            Check.That(
                "control_tool_seam: the editor host exposes physics.raycast",
                toolNames.Contains("physics.raycast"));
            Check.That(
                "control_tool_seam: the editor host exposes physics.world_state",
                toolNames.Contains("physics.world_state"));
            Check.That(
                "control_tool_seam: the editor host exposes physics.simulate",
                toolNames.Contains("physics.simulate"));
            Check.That(
                "control_tool_seam: the editor host exposes physics2d.raycast",
                toolNames.Contains("physics2d.raycast"));
            Check.That(
                "control_tool_seam: the editor host exposes animator.get_state",
                toolNames.Contains("animator.get_state"));
            Check.That(
                "control_tool_seam: the editor host exposes animator.set_parameter",
                toolNames.Contains("animator.set_parameter"));

            JsonObject enterEnvelope = (JsonObject)host.CallTool(sessionId, "play.enter", new JsonObject());
            Check.That(
                "control_tool_seam: play.enter returns an untrusted envelope",
                UntrustedContent.IsEnvelope(enterEnvelope));

            JsonObject content = (JsonObject)enterEnvelope["content"]!;
            string playSessionId = content["playSessionId"]!.GetValue<string>();

            JsonObject infoEnvelope = (JsonObject)host.CallTool(
                sessionId,
                "session.info",
                new JsonObject { ["playSessionId"] = playSessionId });
            Check.That(
                "control_tool_seam: session.info returns an untrusted envelope",
                UntrustedContent.IsEnvelope(infoEnvelope));
            JsonObject info = (JsonObject)infoEnvelope["content"]!;
            Check.That(
                "control_tool_seam: session.info reports the frame count",
                info["frames"] is not null);
            Check.That(
                "control_tool_seam: session.info reports the run state",
                info["state"] is not null);
            Check.That(
                "control_tool_seam: session.info reports the frame delta",
                info["delta_seconds"] is not null);

            JsonObject worldEnvelope = (JsonObject)host.CallTool(
                sessionId,
                "physics.world_state",
                new JsonObject { ["playSessionId"] = playSessionId });
            Check.That(
                "control_tool_seam: physics.world_state returns an untrusted envelope",
                UntrustedContent.IsEnvelope(worldEnvelope));
        }

        public static void NumberArrayArgumentsAreValidated()
        {
            JsonObject accept = new JsonObject
            {
                ["origin"] = new JsonArray(0, 3),
            };
            double[] parsed = ControlToolSession.RequireNumberArray(accept, "origin", 2, "physics2d.raycast");
            Check.That(
                "control_tool_arguments: a numeric array of the required length is accepted",
                parsed.Length == 2 && parsed[0] == 0.0 && parsed[1] == 3.0);

            JsonObject fromText = (JsonObject)JsonNode.Parse("{\"origin\": [0, 3.5]}")!;
            double[] parsedFromText = ControlToolSession.RequireNumberArray(fromText, "origin", 2, "physics2d.raycast");
            Check.That(
                "control_tool_arguments: a numeric array parsed from scenario JSON text is accepted",
                parsedFromText.Length == 2 && parsedFromText[0] == 0.0 && parsedFromText[1] == 3.5);

            JsonObject wrongLength = new JsonObject
            {
                ["origin"] = new JsonArray(0, 3, 0),
            };
            string lengthMessage = CaptureInvalidParams(
                () => ControlToolSession.RequireNumberArray(wrongLength, "origin", 2, "physics2d.raycast"));
            Check.That(
                "control_tool_arguments: an array of the wrong length is rejected and names the expected length",
                lengthMessage.Contains("requires a numeric 'origin' array", StringComparison.Ordinal)
                    && lengthMessage.Contains("of 2 numbers", StringComparison.Ordinal));

            JsonObject nonNumeric = new JsonObject
            {
                ["origin"] = new JsonArray("left", "up"),
            };
            string elementMessage = CaptureInvalidParams(
                () => ControlToolSession.RequireNumberArray(nonNumeric, "origin", 2, "physics2d.raycast"));
            Check.That(
                "control_tool_arguments: a non-numeric array is rejected",
                elementMessage.Contains("requires a numeric 'origin' array", StringComparison.Ordinal));

            JsonObject notAnArray = new JsonObject
            {
                ["origin"] = 3,
            };
            string shapeMessage = CaptureInvalidParams(
                () => ControlToolSession.RequireNumberArray(notAnArray, "origin", 2, "physics2d.raycast"));
            Check.That(
                "control_tool_arguments: a non-array value is rejected",
                shapeMessage.Contains("requires a numeric 'origin' array", StringComparison.Ordinal));
        }

        private static string CaptureInvalidParams(Action invoke)
        {
            try
            {
                invoke();
            }
            catch (McpError.InvalidParams error)
            {
                return error.Message;
            }

            return string.Empty;
        }
    }
}
