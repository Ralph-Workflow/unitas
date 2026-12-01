using System;
using System.Collections.Generic;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests.Registry
{
    public static class NavigationToolsTests
    {
        public static void Run()
        {
            FindPathToolIsRegisteredWithReadScopeAndStartGoalSchema();
            AgentStateToolIsRegisteredWithReadScopeAndEntitySchema();
            SurfaceInfoToolIsRegisteredWithReadScopeAndNoRequiredArguments();
        }

        private static void FindPathToolIsRegisteredWithReadScopeAndStartGoalSchema()
        {
            using McpHost host = BuiltinDefaults.CreateHostWithDefaults();
            using PlaySessionManager manager = new PlaySessionManager();
            NavigationTools.Register(host, manager);

            ToolDefinition? definition = FindDefinition(host, NavigationTools.FindPathTool);
            Check.That("navigation: find_path tool is registered", definition != null);
            Check.Equal(
                "navigation: find_path scope gate is ReadProject",
                Scopes.AsString(Scope.ReadProject),
                Scopes.AsString(definition!.RequiredScope));

            JsonObject schema = (JsonObject)definition.InputSchema;
            Check.That(
                "navigation: find_path schema requires start",
                SchemaRequires(schema, "start"));
            Check.That(
                "navigation: find_path schema requires goal",
                SchemaRequires(schema, "goal"));
            Check.That(
                "navigation: find_path schema declares start as an array",
                schema["properties"]?["start"]?["type"]?.GetValue<string>() == "array");
            Check.That(
                "navigation: find_path schema declares goal as an array",
                schema["properties"]?["goal"]?["type"]?.GetValue<string>() == "array");
            Check.That(
                "navigation: find_path schema declares playSessionId as a string",
                schema["properties"]?["playSessionId"]?["type"]?.GetValue<string>() == "string");
        }

        private static void AgentStateToolIsRegisteredWithReadScopeAndEntitySchema()
        {
            using McpHost host = BuiltinDefaults.CreateHostWithDefaults();
            using PlaySessionManager manager = new PlaySessionManager();
            NavigationTools.Register(host, manager);

            ToolDefinition? definition = FindDefinition(host, NavigationTools.AgentStateTool);
            Check.That("navigation: agent_state tool is registered", definition != null);
            Check.Equal(
                "navigation: agent_state scope gate is ReadProject",
                Scopes.AsString(Scope.ReadProject),
                Scopes.AsString(definition!.RequiredScope));

            JsonObject schema = (JsonObject)definition.InputSchema;
            Check.That(
                "navigation: agent_state schema requires entity",
                SchemaRequires(schema, "entity"));
            Check.That(
                "navigation: agent_state schema declares entity as an integer",
                schema["properties"]?["entity"]?["type"]?.GetValue<string>() == "integer");
            Check.That(
                "navigation: agent_state schema declares playSessionId as a string",
                schema["properties"]?["playSessionId"]?["type"]?.GetValue<string>() == "string");
        }

        private static void SurfaceInfoToolIsRegisteredWithReadScopeAndNoRequiredArguments()
        {
            using McpHost host = BuiltinDefaults.CreateHostWithDefaults();
            using PlaySessionManager manager = new PlaySessionManager();
            NavigationTools.Register(host, manager);

            ToolDefinition? definition = FindDefinition(host, NavigationTools.SurfaceInfoTool);
            Check.That("navigation: surface_info tool is registered", definition != null);
            Check.Equal(
                "navigation: surface_info scope gate is ReadProject",
                Scopes.AsString(Scope.ReadProject),
                Scopes.AsString(definition!.RequiredScope));

            JsonObject schema = (JsonObject)definition.InputSchema;
            Check.That(
                "navigation: surface_info schema declares playSessionId as a string",
                schema["properties"]?["playSessionId"]?["type"]?.GetValue<string>() == "string");
            Check.That(
                "navigation: surface_info schema requires no arguments",
                schema["required"] is null);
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
