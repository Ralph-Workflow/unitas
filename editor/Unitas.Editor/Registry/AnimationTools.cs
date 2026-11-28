using System;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public static class AnimationTools
    {
        public const string GetStateTool = "animator.get_state";
        public const string SetParameterTool = "animator.set_parameter";
        public const string SessionOrigin = "unitas://play/session";

        public static void Register(McpHost host, PlaySessionManager sessionManager)
        {
            ArgumentNullException.ThrowIfNull(host);
            ArgumentNullException.ThrowIfNull(sessionManager);

            host.RegisterTool(
                new ToolDefinition(
                    GetStateTool,
                    "Read animator state, normalized time, and parameter snapshot from the running session",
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
                arguments => HandleGetState(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    SetParameterTool,
                    "Set a float, int, bool, or trigger parameter on a running animator",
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
                            ["name"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["type"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["value"] = new JsonObject
                            {
                                ["type"] = new JsonArray("number", "integer", "boolean"),
                            },
                        },
                        ["required"] = new JsonArray("entity", "name", "type"),
                    },
                    Scope.ExecuteProjectCode),
                arguments => HandleSetParameter(host, sessionManager, arguments));
        }

        private static ToolOutput HandleGetState(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            JsonObject request = new JsonObject();
            if (arguments is JsonObject obj && obj["entity"] is not null)
            {
                request["entity"] = ControlToolSession.RequireInteger(arguments, "entity", GetStateTool);
            }

            JsonObject payload = ControlToolSession.Invoke(session, GetStateTool, request);
            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandleSetParameter(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            long entity = ControlToolSession.RequireInteger(arguments, "entity", SetParameterTool);
            string name = ControlToolSession.RequireString(arguments, "name", SetParameterTool);
            string type = ControlToolSession.RequireString(arguments, "type", SetParameterTool);

            JsonObject request = new JsonObject
            {
                ["entity"] = entity,
                ["name"] = name,
                ["type"] = type,
            };

            if (type == "trigger")
            {
                if (arguments is JsonObject obj && obj["value"] is not null)
                {
                    throw new McpError.InvalidParams(SetParameterTool + " does not take a value for a trigger");
                }
            }
            else if (type == "float")
            {
                request["value"] = ControlToolSession.RequireNumber(arguments, "value", SetParameterTool);
            }
            else if (type == "int")
            {
                request["value"] = ControlToolSession.RequireInteger(arguments, "value", SetParameterTool);
            }
            else if (type == "bool")
            {
                request["value"] = ControlToolSession.RequireBoolean(arguments, "value", SetParameterTool);
            }
            else
            {
                throw new McpError.InvalidParams(SetParameterTool + " requires a 'type' of float, int, bool, or trigger");
            }

            JsonObject payload = ControlToolSession.Invoke(session, SetParameterTool, request);
            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }
    }
}
