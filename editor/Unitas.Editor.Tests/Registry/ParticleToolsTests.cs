using System;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests.Registry
{
    public static class ParticleToolsTests
    {
        public static void Run()
        {
            StatisticsToolIsRegisteredWithReadScopeAndEntitySchema();
            SetEmissionToolIsRegisteredWithExecuteScopeAndEntityEnabledSchema();
        }

        private static void StatisticsToolIsRegisteredWithReadScopeAndEntitySchema()
        {
            using McpHost host = BuiltinDefaults.CreateHostWithDefaults();
            using PlaySessionManager manager = new PlaySessionManager();
            ParticleTools.Register(host, manager);

            ToolDefinition? definition = FindDefinition(host, ParticleTools.StatisticsTool);
            Check.That("particles: statistics tool is registered", definition != null);
            Check.Equal(
                "particles: statistics scope gate is ReadProject",
                Scopes.AsString(Scope.ReadProject),
                Scopes.AsString(definition!.RequiredScope));
            Check.That(
                "particles: statistics is classified read-only",
                definition.IsReversible && definition.EffectiveReversibility == "read-only");

            JsonObject schema = (JsonObject)definition.InputSchema;
            Check.That(
                "particles: statistics schema does not require entity",
                !SchemaRequires(schema, "entity"));
            Check.That(
                "particles: statistics schema declares entity as an integer",
                schema["properties"]?["entity"]?["type"]?.GetValue<string>() == "integer");
            Check.That(
                "particles: statistics schema declares playSessionId as a string",
                schema["properties"]?["playSessionId"]?["type"]?.GetValue<string>() == "string");
        }

        private static void SetEmissionToolIsRegisteredWithExecuteScopeAndEntityEnabledSchema()
        {
            using McpHost host = BuiltinDefaults.CreateHostWithDefaults();
            using PlaySessionManager manager = new PlaySessionManager();
            ParticleTools.Register(host, manager);

            ToolDefinition? definition = FindDefinition(host, ParticleTools.SetEmissionTool);
            Check.That("particles: set_emission tool is registered", definition != null);
            Check.Equal(
                "particles: set_emission scope gate is ExecuteProjectCode",
                Scopes.AsString(Scope.ExecuteProjectCode),
                Scopes.AsString(definition!.RequiredScope));
            Check.That(
                "particles: set_emission mutates only session state so it is classified reversible",
                definition.IsReversible && definition.EffectiveReversibility == "reversible");

            JsonObject schema = (JsonObject)definition.InputSchema;
            Check.That(
                "particles: set_emission schema requires entity",
                SchemaRequires(schema, "entity"));
            Check.That(
                "particles: set_emission schema requires enabled",
                SchemaRequires(schema, "enabled"));
            Check.That(
                "particles: set_emission schema declares entity as an integer",
                schema["properties"]?["entity"]?["type"]?.GetValue<string>() == "integer");
            Check.That(
                "particles: set_emission schema declares enabled as a boolean",
                schema["properties"]?["enabled"]?["type"]?.GetValue<string>() == "boolean");
            Check.That(
                "particles: set_emission schema declares playSessionId as a string",
                schema["properties"]?["playSessionId"]?["type"]?.GetValue<string>() == "string");
        }

        private static ToolDefinition? FindDefinition(McpHost host, string name)
        {
            foreach (ToolDefinition candidate in host.ListTools())
            {
                if (candidate.Name == name)
                {
                    return candidate;
                }
            }

            return null;
        }

        private static bool SchemaRequires(JsonObject schema, string property)
        {
            if (schema["required"] is not JsonArray required)
            {
                return false;
            }

            foreach (JsonNode? entry in required)
            {
                if (entry is JsonValue value && value.TryGetValue(out string? text)
                    && string.Equals(text, property, StringComparison.Ordinal))
                {
                    return true;
                }
            }

            return false;
        }
    }
}
