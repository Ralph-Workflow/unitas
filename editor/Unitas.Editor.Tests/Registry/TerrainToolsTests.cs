using System;
using System.Collections.Generic;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests.Registry
{
    public static class TerrainToolsTests
    {
        public static void Run()
        {
            RegistersTerrainToolsWithTheExpectedScopes();
            DeclaresTheTerrainToolInputSchemas();
            ClassifiesTerrainSetHeightsAsReversible();
        }

        private static void RegistersTerrainToolsWithTheExpectedScopes()
        {
            using McpHost host = NewHost();
            using PlaySessionManager manager = new PlaySessionManager();
            TerrainTools.Register(host, manager);

            ToolDefinition? getHeights = FindTool(host, "terrain.get_heights");
            ToolDefinition? setHeights = FindTool(host, "terrain.set_heights");
            ToolDefinition? info = FindTool(host, "terrain.info");
            ToolDefinition? renderInfo = FindTool(host, "terrain.render_info");
            Check.That("terrain: terrain.get_heights is registered", getHeights != null);
            Check.That("terrain: terrain.set_heights is registered", setHeights != null);
            Check.That("terrain: terrain.info is registered", info != null);
            Check.That("terrain: terrain.render_info is registered", renderInfo != null);
            Check.That(
                "terrain: terrain.get_heights requires ReadProject",
                getHeights != null && getHeights.RequiredScope == Scope.ReadProject);
            Check.That(
                "terrain: terrain.set_heights requires ExecuteProjectCode",
                setHeights != null && setHeights.RequiredScope == Scope.ExecuteProjectCode);
            Check.That(
                "terrain: terrain.info requires ReadProject",
                info != null && info.RequiredScope == Scope.ReadProject);
            Check.That(
                "terrain: terrain.render_info requires ReadProject",
                renderInfo != null && renderInfo.RequiredScope == Scope.ReadProject);
        }

        private static void DeclaresTheTerrainToolInputSchemas()
        {
            using McpHost host = NewHost();
            using PlaySessionManager manager = new PlaySessionManager();
            TerrainTools.Register(host, manager);

            ToolDefinition? getHeights = FindTool(host, "terrain.get_heights");
            Check.That(
                "terrain: terrain.get_heights schema declares entity",
                getHeights != null && getHeights.InputSchema["properties"]?["entity"] != null);
            Check.That(
                "terrain: terrain.get_heights schema declares x_base",
                getHeights != null && getHeights.InputSchema["properties"]?["x_base"] != null);
            Check.That(
                "terrain: terrain.get_heights schema declares y_base",
                getHeights != null && getHeights.InputSchema["properties"]?["y_base"] != null);
            Check.That(
                "terrain: terrain.get_heights schema declares width",
                getHeights != null && getHeights.InputSchema["properties"]?["width"] != null);
            Check.That(
                "terrain: terrain.get_heights schema declares height",
                getHeights != null && getHeights.InputSchema["properties"]?["height"] != null);
            Check.That(
                "terrain: terrain.get_heights requires entity",
                getHeights != null && SchemaRequires(getHeights.InputSchema, "entity"));

            ToolDefinition? setHeights = FindTool(host, "terrain.set_heights");
            Check.That(
                "terrain: terrain.set_heights schema declares heights",
                setHeights != null && setHeights.InputSchema["properties"]?["heights"] != null);
            foreach (string field in new[] { "entity", "x_base", "y_base", "heights" })
            {
                Check.That(
                    "terrain: terrain.set_heights requires " + field,
                    setHeights != null && SchemaRequires(setHeights.InputSchema, field));
            }

            ToolDefinition? info = FindTool(host, "terrain.info");
            Check.That(
                "terrain: terrain.info schema declares entity",
                info != null && info.InputSchema["properties"]?["entity"] != null);
            Check.That(
                "terrain: terrain.info keeps entity optional",
                info != null && !SchemaRequires(info.InputSchema, "entity"));

            ToolDefinition? renderInfo = FindTool(host, "terrain.render_info");
            Check.That(
                "terrain: terrain.render_info schema declares entity",
                renderInfo != null && renderInfo.InputSchema["properties"]?["entity"] != null);
            Check.That(
                "terrain: terrain.render_info requires entity",
                renderInfo != null && SchemaRequires(renderInfo.InputSchema, "entity"));
        }

        private static void ClassifiesTerrainSetHeightsAsReversible()
        {
            using McpHost host = NewHost();
            using PlaySessionManager manager = new PlaySessionManager();
            TerrainTools.Register(host, manager);

            ToolDefinition? getHeights = FindTool(host, "terrain.get_heights");
            ToolDefinition? setHeights = FindTool(host, "terrain.set_heights");
            ToolDefinition? info = FindTool(host, "terrain.info");
            ToolDefinition? renderInfo = FindTool(host, "terrain.render_info");
            Check.That(
                "terrain: terrain.get_heights is classified read-only",
                getHeights != null && getHeights.EffectiveReversibility == "read-only");
            Check.That(
                "terrain: terrain.set_heights is classified reversible",
                setHeights != null && setHeights.EffectiveReversibility == "reversible");
            Check.That(
                "terrain: terrain.set_heights is not on the irreversible list",
                setHeights != null && setHeights.IsReversible);
            Check.That(
                "terrain: terrain.info is classified read-only",
                info != null && info.EffectiveReversibility == "read-only");
            Check.That(
                "terrain: terrain.render_info is classified read-only",
                renderInfo != null && renderInfo.EffectiveReversibility == "read-only");
        }

        private static bool SchemaRequires(JsonNode schema, string field)
        {
            if (schema["required"] is not JsonArray required)
            {
                return false;
            }

            foreach (JsonNode? node in required)
            {
                if (node is JsonValue value
                    && value.TryGetValue(out string? name)
                    && name == field)
                {
                    return true;
                }
            }

            return false;
        }

        private static ToolDefinition? FindTool(McpHost host, string name)
        {
            IReadOnlyList<ToolDefinition> tools = host.ListTools();
            foreach (ToolDefinition candidate in tools)
            {
                if (candidate.Name == name)
                {
                    return candidate;
                }
            }

            return null;
        }

        private static McpHost NewHost()
        {
            return new McpHost(new FixedClock(1_700_000_000_000L));
        }
    }
}
