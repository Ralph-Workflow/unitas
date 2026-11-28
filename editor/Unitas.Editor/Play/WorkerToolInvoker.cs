using System;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public static class WorkerToolInvoker
    {
        public const string ToolInvokeCommand = "tool_invoke";
        public const string ToolsDescribeCommand = "tools_describe";

        public static JsonObject Invoke(
            PlaySession session,
            string toolName,
            JsonNode? arguments,
            out string? error)
        {
            ArgumentNullException.ThrowIfNull(session);
            if (string.IsNullOrWhiteSpace(toolName))
            {
                throw new ArgumentException("tool name is required", nameof(toolName));
            }

            JsonObject command = new JsonObject
            {
                ["cmd"] = ToolInvokeCommand,
                ["name"] = toolName,
                ["arguments"] = arguments?.DeepClone() ?? new JsonObject(),
            };

            JsonObject response;
            try
            {
                response = session.Worker.SendCommand(command);
            }
            catch (Exception exception)
            {
                error = exception.Message;
                return new JsonObject
                {
                    ["ok"] = false,
                    ["error"] = exception.Message,
                };
            }

            if (response["ok"] is JsonValue okValue && okValue.TryGetValue(out bool ok) && !ok)
            {
                error = ReadError(response);
                return response;
            }

            error = null;
            if (response["result"] is JsonObject result)
            {
                return result;
            }

            return new JsonObject
            {
                ["ok"] = true,
                ["result"] = response["result"]?.DeepClone(),
            };
        }

        public static JsonArray DescribeTools(PlaySession session)
        {
            ArgumentNullException.ThrowIfNull(session);

            JsonObject response;
            try
            {
                response = session.Worker.SendCommand(new JsonObject
                {
                    ["cmd"] = ToolsDescribeCommand,
                });
            }
            catch (Exception exception)
            {
                throw new McpError.InvalidRequest("tool description failed: " + exception.Message);
            }

            if (response["tools"] is JsonArray tools)
            {
                return tools;
            }

            throw new McpError.InvalidRequest("tool description did not report a tool list");
        }

        private static string ReadError(JsonObject response)
        {
            if (response["error"] is JsonValue value && value.TryGetValue(out string? text))
            {
                return text;
            }

            return "tool invocation failed";
        }
    }
}
