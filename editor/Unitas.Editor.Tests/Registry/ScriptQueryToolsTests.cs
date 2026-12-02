using System;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests
{
    public static class ScriptQueryToolsTests
    {
        private const string ScriptGuid = "0123456789abcdef0123456789abcdef";

        public static void Run()
        {
            RegistersBothToolsWithReadProjectScope();
            QuerySymbolsReturnsTypeMembersAndSerializedFields();
            FindUsagesReturnsPrefabUsageWithObjectPath();
            QueryThatMatchesNothingReturnsEmptyPayload();
            QueryToolsCreateNoChangeSet();
        }

        private static void RegistersBothToolsWithReadProjectScope()
        {
            using McpHost host = NewHost();
            ScriptQueryTools.Register(host);

            ToolDefinition? symbols = FindTool(host, ScriptQueryTools.QuerySymbolsTool);
            ToolDefinition? usages = FindTool(host, ScriptQueryTools.FindUsagesTool);
            Check.That("script-query: scripts.query_symbols is registered", symbols != null);
            Check.That("script-query: scripts.find_usages is registered", usages != null);
            Check.Equal(
                "script-query: scripts.query_symbols requires read-project",
                Scopes.AsString(Scope.ReadProject),
                Scopes.AsString(symbols!.RequiredScope));
            Check.Equal(
                "script-query: scripts.find_usages requires read-project",
                Scopes.AsString(Scope.ReadProject),
                Scopes.AsString(usages!.RequiredScope));

            JsonObject schema = (JsonObject)symbols.InputSchema;
            Check.That(
                "script-query: scripts.query_symbols requires query",
                schema["required"] is JsonArray required
                    && required.Count == 1
                    && string.Equals(required[0]?.GetValue<string>(), "query", StringComparison.Ordinal));
            Check.That(
                "script-query: scripts.query_symbols declares query as a string",
                schema["properties"]?["query"]?["type"]?.GetValue<string>() == "string");
            Check.That(
                "script-query: scripts.query_symbols declares path as a string",
                schema["properties"]?["path"]?["type"]?.GetValue<string>() == "string");
        }

        private static void QuerySymbolsReturnsTypeMembersAndSerializedFields()
        {
            string project = CreateProject("symbols");
            try
            {
                using McpHost host = NewHost();
                ScriptQueryTools.Register(host);
                string session = NewReadingSession(host);

                JsonNode envelope = host.CallTool(
                    session,
                    ScriptQueryTools.QuerySymbolsTool,
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["query"] = "PlayerController",
                    });

                Check.That("script-query: symbols payload is an untrusted envelope", UntrustedContent.IsEnvelope(envelope));
                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal(
                    "script-query: symbols type filter is the query",
                    "PlayerController",
                    content["typeFilter"]?.GetValue<string>() ?? string.Empty);

                JsonArray types = (JsonArray)content["types"]!;
                Check.Equal("script-query: symbols returns one type", 1, types.Count);
                JsonObject type = (JsonObject)types[0]!;
                Check.Equal(
                    "script-query: symbols type full name is Game.PlayerController",
                    "Game.PlayerController",
                    type["fullName"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "script-query: symbols type base type is UnityEngine.MonoBehaviour",
                    "UnityEngine.MonoBehaviour",
                    type["baseType"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "script-query: symbols type is a MonoBehaviour",
                    true,
                    type["isMonoBehaviour"]?.GetValue<bool>() ?? false);

                JsonArray members = (JsonArray)type["members"]!;
                Check.That("script-query: symbols type has members", members.Count >= 1);
                Check.That(
                    "script-query: symbols member carries a signature",
                    FindMemberSignature(members, "ComputeHealth")
                        ?.Contains("ComputeHealth", StringComparison.Ordinal) ?? false);

                JsonArray fields = (JsonArray)type["serializedFields"]!;
                Check.That(
                    "script-query: symbols type serializes Health",
                    FindFieldName(fields, "Health") != null);
                Check.That(
                    "script-query: symbols type serializes PlayerName",
                    FindFieldName(fields, "PlayerName") != null);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void FindUsagesReturnsPrefabUsageWithObjectPath()
        {
            string project = CreateProject("usages");
            try
            {
                using McpHost host = NewHost();
                ScriptQueryTools.Register(host);
                string session = NewReadingSession(host);

                JsonNode envelope = host.CallTool(
                    session,
                    ScriptQueryTools.FindUsagesTool,
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["query"] = "PlayerController",
                    });

                Check.That("script-query: usages payload is an untrusted envelope", UntrustedContent.IsEnvelope(envelope));
                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal(
                    "script-query: usages resolves the script guid",
                    ScriptGuid,
                    content["scriptGuid"]?.GetValue<string>() ?? string.Empty);

                JsonArray usages = (JsonArray)content["usages"]!;
                Check.Equal("script-query: usages finds one usage", 1, usages.Count);
                Check.Equal(
                    "script-query: usages counts the usage",
                    1,
                    content["usageCount"]?.GetValue<int>() ?? 0);

                JsonObject usage = (JsonObject)usages[0]!;
                Check.Equal(
                    "script-query: usage asset path is Assets/Prefabs/Hero.prefab",
                    "Assets/Prefabs/Hero.prefab",
                    usage["relativeAssetPath"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "script-query: usage asset kind is prefab",
                    "prefab",
                    usage["assetKind"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "script-query: usage object path is HeroRoot",
                    "HeroRoot",
                    usage["objectPath"]?.GetValue<string>() ?? string.Empty);

                JsonObject fields = (JsonObject)usage["serializedFields"]!;
                Check.Equal(
                    "script-query: usage carries the serialized Health value",
                    "42",
                    fields["Health"]?.GetValue<string>() ?? string.Empty);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void QueryThatMatchesNothingReturnsEmptyPayload()
        {
            string project = CreateProject("empty");
            try
            {
                using McpHost host = NewHost();
                ScriptQueryTools.Register(host);
                string session = NewReadingSession(host);

                JsonNode symbols = host.CallTool(
                    session,
                    ScriptQueryTools.QuerySymbolsTool,
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["query"] = "NoSuchTypeAnywhere",
                    });
                JsonObject symbolContent = (JsonObject)symbols["content"]!;
                Check.Equal(
                    "script-query: unmatched symbol query returns no types",
                    0,
                    ((JsonArray)symbolContent["types"]!).Count);

                JsonNode usages = host.CallTool(
                    session,
                    ScriptQueryTools.FindUsagesTool,
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["query"] = "NoSuchTypeAnywhere",
                    });
                JsonObject usageContent = (JsonObject)usages["content"]!;
                Check.Equal(
                    "script-query: unmatched usage query returns no usages",
                    0,
                    ((JsonArray)usageContent["usages"]!).Count);
                Check.Equal(
                    "script-query: unmatched usage query counts zero usages",
                    0,
                    usageContent["usageCount"]?.GetValue<int>() ?? -1);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void QueryToolsCreateNoChangeSet()
        {
            string project = CreateProject("readonly");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                ScriptQueryTools.Register(host);
                string session = NewReadingSession(host);

                host.CallTool(
                    session,
                    ScriptQueryTools.QuerySymbolsTool,
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["query"] = "PlayerController",
                    });
                host.CallTool(
                    session,
                    ScriptQueryTools.FindUsagesTool,
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["query"] = "PlayerController",
                    });

                Check.Equal("script-query: the query tools create no change set", 0, store.All.Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static string? FindMemberSignature(JsonArray members, string name)
        {
            foreach (JsonNode? node in members)
            {
                JsonObject member = (JsonObject)node!;
                if (string.Equals(member["name"]?.GetValue<string>(), name, StringComparison.Ordinal))
                {
                    return member["signature"]?.GetValue<string>();
                }
            }

            return null;
        }

        private static string? FindFieldName(JsonArray fields, string name)
        {
            foreach (JsonNode? node in fields)
            {
                JsonObject field = (JsonObject)node!;
                if (string.Equals(field["name"]?.GetValue<string>(), name, StringComparison.Ordinal))
                {
                    return field["name"]?.GetValue<string>();
                }
            }

            return null;
        }

        private static ToolDefinition? FindTool(McpHost host, string name)
        {
            foreach (ToolDefinition candidate in host.ListTools())
            {
                if (string.Equals(candidate.Name, name, StringComparison.Ordinal))
                {
                    return candidate;
                }
            }

            return null;
        }

        private static McpHost NewHost()
        {
            return new McpHost(new SystemClock());
        }

        private static string NewReadingSession(McpHost host)
        {
            string sessionId = host.CreateSession(new SessionIdentity("agent-script-query", "http", "person-1"));
            host.GrantScope(sessionId, Scope.ReadProject, GrantAuthority.Person);
            return sessionId;
        }

        private static string CreateProject(string label)
        {
            string root = Path.Combine(
                Path.GetTempPath(),
                "unitas-u3-scriptquery-" + label + "-" + Guid.NewGuid().ToString("N"));
            string scripts = Path.Combine(root, "Assets", "Scripts");
            string prefabs = Path.Combine(root, "Assets", "Prefabs");
            Directory.CreateDirectory(scripts);
            Directory.CreateDirectory(prefabs);

            File.WriteAllText(Path.Combine(scripts, "PlayerController.cs"), ScriptSource());
            File.WriteAllText(
                Path.Combine(scripts, "PlayerController.cs.meta"),
                "fileFormatVersion: 2\nguid: " + ScriptGuid + "\nMonoImporter:\n  serializedVersion: 2\n");
            File.WriteAllText(Path.Combine(prefabs, "Hero.prefab"), PrefabYaml());

            return root;
        }

        private static string ScriptSource()
        {
            return
                "using UnityEngine;\n"
                + "\n"
                + "namespace Game\n"
                + "{\n"
                + "    public class PlayerController : MonoBehaviour\n"
                + "    {\n"
                + "        public int Health = 100;\n"
                + "        private float Speed = 2.5f;\n"
                + "        [SerializeField]\n"
                + "        private string PlayerName = \"hero\";\n"
                + "\n"
                + "        public int ComputeHealth(int bonus)\n"
                + "        {\n"
                + "            return Health + bonus;\n"
                + "        }\n"
                + "    }\n"
                + "}\n";
        }

        private static string PrefabYaml()
        {
            return
                "%YAML 1.1\n"
                + "%TAG !u! tag:unity3d.com,2011:\n"
                + "--- !u!1 &100000\n"
                + "GameObject:\n"
                + "  m_ObjectHideFlags: 0\n"
                + "  m_CorrespondingSourceObject: {fileID: 0}\n"
                + "  m_PrefabInstance: {fileID: 0}\n"
                + "  m_PrefabAsset: {fileID: 0}\n"
                + "  serializedVersion: 6\n"
                + "  m_Component:\n"
                + "  - component: {fileID: 400000}\n"
                + "  - component: {fileID: 500000}\n"
                + "  m_Layer: 0\n"
                + "  m_Name: HeroRoot\n"
                + "  m_TagString: Untagged\n"
                + "  m_Icon: {fileID: 0}\n"
                + "  m_NavMeshLayer: 0\n"
                + "  m_StaticEditorFlags: 0\n"
                + "  m_IsActive: 1\n"
                + "--- !u!4 &400000\n"
                + "Transform:\n"
                + "  m_ObjectHideFlags: 0\n"
                + "  m_CorrespondingSourceObject: {fileID: 0}\n"
                + "  m_PrefabInstance: {fileID: 0}\n"
                + "  m_PrefabAsset: {fileID: 0}\n"
                + "  m_GameObject: {fileID: 100000}\n"
                + "  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n"
                + "  m_LocalPosition: {x: 0, y: 0, z: 0}\n"
                + "  m_LocalScale: {x: 1, y: 1, z: 1}\n"
                + "  m_Children: []\n"
                + "  m_Father: {fileID: 0}\n"
                + "--- !u!114 &500000\n"
                + "MonoBehaviour:\n"
                + "  m_ObjectHideFlags: 0\n"
                + "  m_CorrespondingSourceObject: {fileID: 0}\n"
                + "  m_PrefabInstance: {fileID: 0}\n"
                + "  m_PrefabAsset: {fileID: 0}\n"
                + "  m_GameObject: {fileID: 100000}\n"
                + "  m_Enabled: 1\n"
                + "  m_EditorHideFlags: 0\n"
                + "  m_Script: {fileID: 11500000, guid: " + ScriptGuid + ", type: 3}\n"
                + "  m_Name:\n"
                + "  m_EditorClassIdentifier:\n"
                + "  Health: 42\n"
                + "  Speed: 3.5\n"
                + "  PlayerName: Hero\n";
        }

        private static void DeleteDirectory(string directory)
        {
            if (Directory.Exists(directory))
            {
                Directory.Delete(directory, true);
            }
        }
    }
}
