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
    }
}
