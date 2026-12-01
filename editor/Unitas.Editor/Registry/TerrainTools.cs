using System;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public static class TerrainTools
    {
        public const string GetHeightsTool = "terrain.get_heights";
        public const string SetHeightsTool = "terrain.set_heights";
        public const string InfoTool = "terrain.info";
        public const string RenderInfoTool = "terrain.render_info";
        public const string SessionOrigin = "unitas://play/session";

        public static void Register(McpHost host, PlaySessionManager sessionManager)
        {
            ArgumentNullException.ThrowIfNull(host);
            ArgumentNullException.ThrowIfNull(sessionManager);

            host.RegisterTool(
                new ToolDefinition(
                    GetHeightsTool,
                    "Read the height grid or a sampled row from a terrain in the running session",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["playSessionId"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["entity"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                            ["x_base"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                            ["y_base"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                            ["width"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                            ["height"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                        },
                        ["required"] = new JsonArray("entity"),
                    },
                    Scope.ReadProject),
                arguments => HandleGetHeights(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    SetHeightsTool,
                    "Mutate terrain heights in the running session through the dirty-marking path",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["playSessionId"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["entity"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                            ["x_base"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                            ["y_base"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                            ["heights"] = new JsonObject
                            {
                                ["type"] = "array",
                            },
                        },
                        ["required"] = new JsonArray("entity", "x_base", "y_base", "heights"),
                    },
                    Scope.ExecuteProjectCode),
                arguments => HandleSetHeights(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    InfoTool,
                    "Report terrain size, heightmap resolution, and layer count in the running session",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["playSessionId"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["entity"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                        },
                    },
                    Scope.ReadProject),
                arguments => HandleInfo(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    RenderInfoTool,
                    "Report terrain render mesh stats in the running session: resolution, size, revision, vertices, indices, and rendered flag",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["playSessionId"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["entity"] = new JsonObject
                            {
                                ["type"] = "integer",
                            },
                        },
                        ["required"] = new JsonArray("entity"),
                    },
                    Scope.ReadProject),
                arguments => HandleRenderInfo(host, sessionManager, arguments));
        }

        private static ToolOutput HandleGetHeights(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            long entity = ControlToolSession.RequireInteger(arguments, "entity", GetHeightsTool);

            JsonObject request = new JsonObject
            {
                ["entity"] = entity,
            };
            ForwardOptionalInteger(arguments, request, "x_base", GetHeightsTool);
            ForwardOptionalInteger(arguments, request, "y_base", GetHeightsTool);
            ForwardOptionalInteger(arguments, request, "width", GetHeightsTool);
            ForwardOptionalInteger(arguments, request, "height", GetHeightsTool);

            JsonObject payload = ControlToolSession.Invoke(session, GetHeightsTool, request);
            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandleSetHeights(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            long entity = ControlToolSession.RequireInteger(arguments, "entity", SetHeightsTool);
            long xBase = ControlToolSession.RequireInteger(arguments, "x_base", SetHeightsTool);
            long yBase = ControlToolSession.RequireInteger(arguments, "y_base", SetHeightsTool);
            JsonArray heights = RequireHeightGrid(arguments, SetHeightsTool);

            JsonObject payload = ControlToolSession.Invoke(session, SetHeightsTool, new JsonObject
            {
                ["entity"] = entity,
                ["x_base"] = xBase,
                ["y_base"] = yBase,
                ["heights"] = (JsonArray)heights.DeepClone(),
            });
            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandleInfo(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            JsonObject request = new JsonObject();
            if (arguments is JsonObject obj && obj["entity"] is not null)
            {
                request["entity"] = ControlToolSession.RequireInteger(arguments, "entity", InfoTool);
            }

            JsonObject payload = ControlToolSession.Invoke(session, InfoTool, request);
            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandleRenderInfo(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            long entity = ControlToolSession.RequireInteger(arguments, "entity", RenderInfoTool);

            JsonObject payload = ControlToolSession.Invoke(session, RenderInfoTool, new JsonObject
            {
                ["entity"] = entity,
            });
            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static void ForwardOptionalInteger(
            JsonNode arguments,
            JsonObject request,
            string propertyName,
            string toolName)
        {
            if (arguments is JsonObject obj && obj[propertyName] is not null)
            {
                request[propertyName] = ControlToolSession.RequireInteger(arguments, propertyName, toolName);
            }
        }

        private static JsonArray RequireHeightGrid(JsonNode arguments, string toolName)
        {
            if (arguments is JsonObject obj
                && obj["heights"] is JsonArray rows
                && rows.Count > 0
                && IsNumericGrid(rows))
            {
                return rows;
            }

            throw new McpError.InvalidParams(toolName + " requires a 2D numeric 'heights' array");
        }

        private static bool IsNumericGrid(JsonArray rows)
        {
            foreach (JsonNode? row in rows)
            {
                if (row is not JsonArray rowValues || rowValues.Count == 0)
                {
                    return false;
                }

                foreach (JsonNode? cell in rowValues)
                {
                    if (cell is not JsonValue value || !value.TryGetValue(out double _))
                    {
                        return false;
                    }
                }
            }

            return true;
        }
    }
}
