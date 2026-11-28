using System;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public static class ParticleTools
    {
        public const string StatisticsTool = "particles.statistics";
        public const string SetEmissionTool = "particles.set_emission";
        public const string SessionOrigin = "unitas://play/session";

        public static void Register(McpHost host, PlaySessionManager sessionManager)
        {
            ArgumentNullException.ThrowIfNull(host);
            ArgumentNullException.ThrowIfNull(sessionManager);

            host.RegisterTool(
                new ToolDefinition(
                    StatisticsTool,
                    "Report per-particle-system alive count, emission enabled, and seed from the running session",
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
                arguments => HandleStatistics(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    SetEmissionTool,
                    "Enable or disable emission on a running particle system",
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
                            ["enabled"] = new JsonObject
                            {
                                ["type"] = "boolean",
                            },
                        },
                        ["required"] = new JsonArray("entity", "enabled"),
                    },
                    Scope.ExecuteProjectCode),
                arguments => HandleSetEmission(host, sessionManager, arguments));
        }

        private static ToolOutput HandleStatistics(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            JsonObject request = new JsonObject();
            if (arguments is JsonObject obj && obj["entity"] is not null)
            {
                request["entity"] = ControlToolSession.RequireInteger(arguments, "entity", StatisticsTool);
            }

            JsonObject payload = ControlToolSession.Invoke(session, StatisticsTool, request);
            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandleSetEmission(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ControlToolSession.Resolve(host, manager, arguments);
            long entity = ControlToolSession.RequireInteger(arguments, "entity", SetEmissionTool);
            bool enabled = ControlToolSession.RequireBoolean(arguments, "enabled", SetEmissionTool);

            JsonObject payload = ControlToolSession.Invoke(session, SetEmissionTool, new JsonObject
            {
                ["entity"] = entity,
                ["enabled"] = enabled,
            });

            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }
    }
}
