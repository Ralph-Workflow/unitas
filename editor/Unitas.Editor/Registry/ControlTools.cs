using System;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public static class ControlTools
    {
        public const string SessionInfoTool = "session.info";
        public const string SessionOrigin = "unitas://play/session";

        public static void Register(McpHost host, PlaySessionManager sessionManager)
        {
            ArgumentNullException.ThrowIfNull(host);
            ArgumentNullException.ThrowIfNull(sessionManager);

            host.RegisterTool(
                new ToolDefinition(
                    SessionInfoTool,
                    "Report the running play session frame count, run state, and frame delta",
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
                arguments => HandleSessionInfo(host, sessionManager, arguments));
        }

        private static ToolOutput HandleSessionInfo(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ResolveSession(host, manager, arguments);
            string? error;
            JsonObject payload = session.InvokeTool(SessionInfoTool, null, out error);
            if (error != null)
            {
                throw new McpError.InvalidParams(error);
            }

            return ToolOutput.Untrusted(SessionOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static PlaySession ResolveSession(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            string? playSessionId = ExtractOptionalString(arguments, "playSessionId");
            return manager.GetSession(playSessionId, host.CurrentSessionId);
        }

        private static string? ExtractOptionalString(JsonNode arguments, string propertyName)
        {
            if (arguments is JsonObject obj
                && obj[propertyName] is JsonValue value
                && value.TryGetValue(out string? text)
                && !string.IsNullOrWhiteSpace(text))
            {
                return text;
            }

            return null;
        }
    }
}
