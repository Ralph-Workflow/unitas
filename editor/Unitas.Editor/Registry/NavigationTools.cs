using System;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public static class NavigationTools
    {
        public const string FindPathTool = "navigation.find_path";
        public const string AgentStateTool = "navigation.agent_state";
        public const string SurfaceInfoTool = "navigation.surface_info";
        public const string SessionOrigin = "unitas://play/session";

        public static void Register(McpHost host, PlaySessionManager sessionManager)
        {
            ArgumentNullException.ThrowIfNull(host);
            ArgumentNullException.ThrowIfNull(sessionManager);

            host.RegisterTool(
                new ToolDefinition(
                    FindPathTool,
                    "Find a NavMesh path between two world positions in the running session",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["playSessionId"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["start"] = new JsonObject
                            {
                                ["type"] = "array",
                            },
                            ["goal"] = new JsonObject
                            {
                                ["type"] = "array",
                            },
                        },
                        ["required"] = new JsonArray("start", "goal"),
                    },
                    Scope.ReadProject),
                arguments => HandleFindPath(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    AgentStateTool,
                    "Report a running NavMesh agent position, navmesh grounding, destination, and next position",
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
                arguments => HandleAgentState(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    SurfaceInfoTool,
                    "Report the baked navmesh surfaces of the running session: geometry source, build settings, retained baked triangle count, contributor entities, and staleness",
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
                arguments => HandleSurfaceInfo(host, sessionManager, arguments));
        }

        private static ToolOutput HandleFindPath(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            double[] start = ControlToolSession.RequireNumberArray(arguments, "start", 3, FindPathTool);
            double[] goal = ControlToolSession.RequireNumberArray(arguments, "goal", 3, FindPathTool);

            JsonObject payload = ControlToolSession.Invoke(session, FindPathTool, new JsonObject
            {
                ["start"] = ToJsonArray(start),
                ["goal"] = ToJsonArray(goal),
            });

            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandleAgentState(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            long entity = ControlToolSession.RequireInteger(arguments, "entity", AgentStateTool);

            JsonObject payload = ControlToolSession.Invoke(session, AgentStateTool, new JsonObject
            {
                ["entity"] = entity,
            });

            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandleSurfaceInfo(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            JsonObject payload = ControlToolSession.Invoke(session, SurfaceInfoTool, new JsonObject());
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
