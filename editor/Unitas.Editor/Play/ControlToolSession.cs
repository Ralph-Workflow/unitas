using System;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public static class ControlToolSession
    {
        public static PlaySession Resolve(McpHost host, PlaySessionManager manager, JsonNode arguments)
        {
            string? playSessionId = OptionalString(arguments, "playSessionId");
            return manager.GetSession(playSessionId, host.CurrentSessionId);
        }

        public static string? OptionalString(JsonNode arguments, string propertyName)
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

        public static string RequireString(JsonNode arguments, string propertyName, string toolName)
        {
            string? text = OptionalString(arguments, propertyName);
            if (text == null)
            {
                throw new McpError.InvalidParams(toolName + " requires a '" + propertyName + "' argument");
            }

            return text;
        }

        public static double RequireNumber(JsonNode arguments, string propertyName, string toolName)
        {
            if (arguments is JsonObject obj
                && obj[propertyName] is JsonValue value
                && value.TryGetValue(out double number))
            {
                return number;
            }

            throw new McpError.InvalidParams(toolName + " requires a numeric '" + propertyName + "' argument");
        }

        public static double OptionalNumber(JsonNode arguments, string propertyName, double fallback, string toolName)
        {
            if (arguments is not JsonObject obj || obj[propertyName] is null)
            {
                return fallback;
            }

            return RequireNumber(arguments, propertyName, toolName);
        }

        public static long RequireInteger(JsonNode arguments, string propertyName, string toolName)
        {
            if (arguments is JsonObject obj
                && obj[propertyName] is JsonValue value
                && value.TryGetValue(out long number))
            {
                return number;
            }

            throw new McpError.InvalidParams(toolName + " requires an integer '" + propertyName + "' argument");
        }

        public static long OptionalInteger(JsonNode arguments, string propertyName, long fallback, string toolName)
        {
            if (arguments is not JsonObject obj || obj[propertyName] is null)
            {
                return fallback;
            }

            return RequireInteger(arguments, propertyName, toolName);
        }

        public static bool RequireBoolean(JsonNode arguments, string propertyName, string toolName)
        {
            if (arguments is JsonObject obj
                && obj[propertyName] is JsonValue value
                && value.TryGetValue(out bool flag))
            {
                return flag;
            }

            throw new McpError.InvalidParams(toolName + " requires a boolean '" + propertyName + "' argument");
        }

        public static double[] RequireNumberArray(JsonNode arguments, string propertyName, int length, string toolName)
        {
            if (arguments is JsonObject obj && obj[propertyName] is JsonArray array)
            {
                if (array.Count != length)
                {
                    throw new McpError.InvalidParams(
                        toolName + " requires a numeric '" + propertyName + "' array of " + length + " numbers, got " + array.Count);
                }

                double[] numbers = new double[length];
                for (int index = 0; index < length; index++)
                {
                    if (array[index] is JsonValue value && TryGetNumber(value, out double number))
                    {
                        numbers[index] = number;
                        continue;
                    }

                    throw new McpError.InvalidParams(toolName + " requires a numeric '" + propertyName + "' array");
                }

                return numbers;
            }

            throw new McpError.InvalidParams(toolName + " requires a numeric '" + propertyName + "' array");
        }

        // JsonValue.TryGetValue<double> only succeeds for double- or JSON-text-backed values,
        // and typed lookups match the exact backing type, so numeric values constructed
        // programmatically (int-, long-, float- or decimal-backed) need these conversions.
        private static bool TryGetNumber(JsonValue value, out double number)
        {
            if (value.TryGetValue(out number))
            {
                return true;
            }

            switch (value.TryGetValue(out object? boxed) ? boxed : null)
            {
                case int integer:
                    number = integer;
                    return true;
                case long longInteger:
                    number = longInteger;
                    return true;
                case short shortInteger:
                    number = shortInteger;
                    return true;
                case byte byteInteger:
                    number = byteInteger;
                    return true;
                case float single:
                    number = single;
                    return true;
                case decimal decimalNumber:
                    number = (double)decimalNumber;
                    return true;
                default:
                    return false;
            }
        }

        public static JsonObject Invoke(PlaySession session, string toolName, JsonObject arguments)
        {
            string? error;
            JsonObject payload = session.InvokeTool(toolName, arguments, out error);
            if (error != null)
            {
                throw new McpError.InvalidParams(error);
            }

            return payload;
        }
    }
}
