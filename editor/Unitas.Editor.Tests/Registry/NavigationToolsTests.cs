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
            SurfaceInfoToolReportsRetainedSurfaceStateThroughTheRunningSession();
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
            Check.That(
                "navigation: surface_info advertises the retained baked triangle count",
                definition.Description.Contains("retained baked triangle count", StringComparison.Ordinal));
        }

        private static void SurfaceInfoToolReportsRetainedSurfaceStateThroughTheRunningSession()
        {
            using McpHost host = BuiltinDefaults.CreateHostWithDefaults();
            using PlaySessionManager manager = new PlaySessionManager();
            PlayTools.Register(host, manager);
            NavigationTools.Register(host, manager);

            string sessionId = host.CreateSession(new SessionIdentity("agent-navigation-tools", "http", "person-1"));
            host.GrantScope(sessionId, Scope.ReadProject, GrantAuthority.Person);
            host.GrantScope(sessionId, Scope.ExecuteProjectCode, GrantAuthority.Person);

            JsonObject enterEnvelope = (JsonObject)host.CallTool(sessionId, "play.enter", new JsonObject());
            Check.That("navigation: play.enter returns an untrusted envelope", UntrustedContent.IsEnvelope(enterEnvelope));
            JsonObject entered = (JsonObject)enterEnvelope["content"]!;
            string playSessionId = entered["playSessionId"]!.GetValue<string>();

            JsonObject surfaceEnvelope = (JsonObject)host.CallTool(
                sessionId,
                NavigationTools.SurfaceInfoTool,
                new JsonObject
                {
                    ["playSessionId"] = playSessionId,
                });
            Check.That(
                "navigation: surface_info returns an untrusted envelope",
                UntrustedContent.IsEnvelope(surfaceEnvelope));
            JsonObject payload = (JsonObject)surfaceEnvelope["content"]!;

            Check.That("navigation: surface_info reports the surfaces array", payload["surfaces"] is JsonArray);
            Check.That(
                "navigation: surface_info reports the world navmesh triangle count",
                payload["navmesh_triangles"] is JsonValue);
            Check.That(
                "navigation: surface_info reports a non-negative navmesh triangle count",
                (payload["navmesh_triangles"]?.GetValue<long>() ?? -1L) >= 0L);

            JsonArray surfaces = (JsonArray)payload["surfaces"]!;
            foreach (JsonNode? entry in surfaces)
            {
                JsonObject surface = (JsonObject)entry!;
                Check.That("navigation: surface_info reports the surface entity", surface["entity"] is JsonValue);
                Check.That(
                    "navigation: surface_info reports the geometry source",
                    surface["geometry_source"] is JsonObject);
                Check.That("navigation: surface_info reports the build settings", surface["settings"] is JsonObject);
                Check.That(
                    "navigation: surface_info reports the retained baked triangle count",
                    surface["baked_triangles"] is JsonValue);
                Check.That(
                    "navigation: surface_info reports a non-negative baked triangle count",
                    (surface["baked_triangles"]?.GetValue<long>() ?? -1L) >= 0L);
                Check.That(
                    "navigation: surface_info reports the contributor entities",
                    surface["contributors"] is JsonArray);
                Check.That("navigation: surface_info reports the stale flag", surface["stale"] is JsonValue);
            }

            JsonObject repeatEnvelope = (JsonObject)host.CallTool(
                sessionId,
                NavigationTools.SurfaceInfoTool,
                new JsonObject
                {
                    ["playSessionId"] = playSessionId,
                });
            JsonObject repeat = (JsonObject)repeatEnvelope["content"]!;
            Check.That(
                "navigation: surface_info reads leave the reported navmesh triangle count unchanged",
                payload["navmesh_triangles"]?.GetValue<long>() == repeat["navmesh_triangles"]?.GetValue<long>());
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
