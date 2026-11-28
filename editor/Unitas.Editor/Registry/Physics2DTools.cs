using System;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public static class Physics2DTools
    {
        public const string RaycastTool = "physics2d.raycast";
        public const string WorldStateTool = "physics2d.world_state";
        public const string SimulateTool = "physics2d.simulate";
        public const string SessionOrigin = "unitas://play/session";

        public static void Register(McpHost host, PlaySessionManager sessionManager)
        {
            ArgumentNullException.ThrowIfNull(host);
            ArgumentNullException.ThrowIfNull(sessionManager);

            host.RegisterTool(
                new ToolDefinition(
                    RaycastTool,
                    "Cast a ray against the running 2D physics world",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["playSessionId"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["origin"] = new JsonObject
                            {
                                ["type"] = "array",
                            },
                            ["direction"] = new JsonObject
                            {
                                ["type"] = "array",
                            },
                            ["max_distance"] = new JsonObject
                            {
                                ["type"] = "number",
                            },
                            ["layer_mask"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                        },
                        ["required"] = new JsonArray("origin", "direction"),
                    },
                    Scope.ReadProject),
                arguments => HandleRaycast(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    WorldStateTool,
                    "Report the running 2D physics world body, collider, and gravity state",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["playSessionId"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                        },
                    },
                    Scope.ReadProject),
                arguments => HandleWorldState(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    SimulateTool,
                    "Advance the running 2D physics world by a number of fixed steps",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["playSessionId"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["steps"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                            ["delta_seconds"] = new JsonObject
                            {
                                ["type"] = "number",
                            },
                        },
                    },
                    Scope.ExecuteProjectCode),
                arguments => HandleSimulate(host, sessionManager, arguments));
        }

        private static ToolOutput HandleRaycast(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            double[] origin = ControlToolSession.RequireNumberArray(arguments, "origin", 2, RaycastTool);
            double[] direction = ControlToolSession.RequireNumberArray(arguments, "direction", 2, RaycastTool);
            double maxDistance = ControlToolSession.OptionalNumber(arguments, "max_distance", 1000.0, RaycastTool);
            long layerMask = ControlToolSession.OptionalInteger(arguments, "layer_mask", -1L, RaycastTool);

            JsonObject payload = ControlToolSession.Invoke(session, RaycastTool, new JsonObject
            {
                ["origin"] = ToJsonArray(origin),
                ["direction"] = ToJsonArray(direction),
                ["max_distance"] = maxDistance,
                ["layer_mask"] = layerMask,
            });

            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandleWorldState(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            JsonObject payload = ControlToolSession.Invoke(session, WorldStateTool, new JsonObject());
            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandleSimulate(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            long steps = ControlToolSession.OptionalInteger(arguments, "steps", 1L, SimulateTool);

            JsonObject request = new JsonObject
            {
                ["steps"] = steps,
            };
            if (arguments is JsonObject obj && obj["delta_seconds"] is not null)
            {
                request["delta_seconds"] = ControlToolSession.RequireNumber(arguments, "delta_seconds", SimulateTool);
            }

            JsonObject payload = ControlToolSession.Invoke(session, SimulateTool, request);
            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static JsonArray ToJsonArray(double[] values)
        {
            JsonArray array = new JsonArray();
            foreach (double value in values)
            {
                array.Add(value);
            }

            return array;
        }
    }
}
