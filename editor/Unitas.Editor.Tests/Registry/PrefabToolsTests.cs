using System;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests
{
    public static class PrefabToolsTests
    {
        private const string ScriptGuid = "30000000000000000000000000000002";

        public static void Run()
        {
            RegistersPrefabAttachComponentWithLeastPrivilegeScope();
            HoldsTheAttachUntilApprovedAndAppliesIt();
            RejectRestoresTheOriginalPrefabBytes();
            RefusesAnUnresolvableScriptIdentifier();
        }

        private static void RegistersPrefabAttachComponentWithLeastPrivilegeScope()
        {
            using McpHost host = NewHost();
            ChangeSetStore store = new ChangeSetStore(host);
            PrefabTools.Register(host, store);

            Check.Equal("prefab: one prefab tool is registered", 1, host.ListTools().Count);
            Check.Equal("prefab: tool name is prefab.attach_component", "prefab.attach_component", host.ListTools()[0].Name);
            Check.That(
                "prefab: prefab.attach_component requires edit-content",
                Scope.EditContent == host.ListTools()[0].RequiredScope);
        }

        private static void HoldsTheAttachUntilApprovedAndAppliesIt()
        {
            string project = CreateProject("attach-held");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                PrefabTools.Register(host, store);
                Driver driver = new Driver();
                RegisterDriver(host, driver);
                string session = NewEditingSession(host);

                string prefabRelative = "Assets/Prefabs/Hero.prefab";
                string prefabFile = Path.Combine(project, "Assets", "Prefabs", "Hero.prefab");
                byte[] originalBytes = File.ReadAllBytes(prefabFile);
                int tempFilesBefore = CountTempCopies();

                JsonNode envelope = host.CallTool(
                    session,
                    "prefab.attach_component",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = prefabRelative,
                        ["scriptPath"] = "Assets/Gameplay/ShieldBooster.cs",
                        ["targetObjectName"] = "HeroRoot",
                        ["fields"] = new JsonObject
                        {
                            ["ShieldPoints"] = "120",
                        },
                    });

                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal("prefab: the held attach reports pending review", "pending-review", content["status"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the held attach names the prefab", prefabRelative, content["prefabPath"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the held attach names the script", "Assets/Gameplay/ShieldBooster.cs", content["scriptPath"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the held attach names the script guid", ScriptGuid, content["guid"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the held attach names the target object", "HeroRoot", content["objectPath"]?.GetValue<string>() ?? string.Empty);
                string changeId = content["changeId"]?.GetValue<string>() ?? string.Empty;
                Check.Equal("prefab: the held attach reports one change set", 1, store.All.Count);
                Check.Equal("prefab: the held change set records one operation", 1, store.All[0].Operations.Count);
                Check.Equal(
                    "prefab: the held operation names the prefab path",
                    prefabRelative,
                    store.All[0].Operations[0]["path"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "prefab: the held operation names the tool",
                    "prefab.attach_component",
                    store.All[0].Operations[0]["tool"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "prefab: the held operation is utf-8 text",
                    "utf-8",
                    store.All[0].Operations[0]["encoding"]?.GetValue<string>() ?? string.Empty);
                Check.That("prefab: the held attach leaves the prefab unchanged", ByteArraysEqual(originalBytes, File.ReadAllBytes(prefabFile)));
                Check.That("prefab: the held attach leaves no temp copy behind", CountTempCopies() <= tempFilesBefore);

                foreach (ChangeItem item in store.Get(changeId).Items)
                {
                    string itemId = item.Id;
                    Drive(host, session, driver, () => store.AcceptItem(changeId, itemId).ToValue());
                }

                Drive(host, session, driver, () => store.Approve(changeId).ToValue());

                string applied = File.ReadAllText(prefabFile);
                Check.That("prefab: the approved attach writes the component document", applied.Contains("--- !u!114 &", StringComparison.Ordinal));
                Check.That(
                    "prefab: the approved attach names the script guid",
                    applied.Contains("guid: " + ScriptGuid, StringComparison.Ordinal));
                Check.That(
                    "prefab: the approved attach writes the serialized field",
                    applied.Contains("ShieldPoints: 120", StringComparison.Ordinal));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RejectRestoresTheOriginalPrefabBytes()
        {
            string project = CreateProject("attach-reject");
            try
            {
                using McpHost host = new McpHost(new FixedClock(7_000), PersonCredential.FromToken("person-token"));
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                PrefabTools.Register(host, store);
                Driver driver = new Driver();
                RegisterDriver(host, driver);
                host.OpenProject(project);
                string session = NewEditingSession(host);

                string prefabFile = Path.Combine(project, "Assets", "Prefabs", "Hero.prefab");
                byte[] originalBytes = File.ReadAllBytes(prefabFile);

                JsonNode envelope = host.CallTool(
                    session,
                    "prefab.attach_component",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = "Assets/Prefabs/Hero.prefab",
                        ["scriptPath"] = "Assets/Gameplay/ShieldBooster.cs",
                    });
                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal("prefab: the auto-applied attach reports attached", "attached", content["status"]?.GetValue<string>() ?? string.Empty);
                Check.That("prefab: the auto-applied attach changed the prefab", !ByteArraysEqual(originalBytes, File.ReadAllBytes(prefabFile)));

                string changeId = content["changeId"]?.GetValue<string>() ?? string.Empty;
                Drive(host, session, driver, () => store.Reject(changeId, "revert attached component").ToValue());

                Check.That("prefab: the rejected attach restores the original bytes", ByteArraysEqual(originalBytes, File.ReadAllBytes(prefabFile)));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RefusesAnUnresolvableScriptIdentifier()
        {
            string project = CreateProject("attach-missing-script");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                PrefabTools.Register(host, store);
                string session = NewEditingSession(host);

                string prefabFile = Path.Combine(project, "Assets", "Prefabs", "Hero.prefab");
                byte[] originalBytes = File.ReadAllBytes(prefabFile);

                McpError? error = null;
                try
                {
                    host.CallTool(
                        session,
                        "prefab.attach_component",
                        new JsonObject
                        {
                            ["projectPath"] = project,
                            ["prefabPath"] = "Assets/Prefabs/Hero.prefab",
                            ["scriptPath"] = "Assets/Gameplay/Missing.cs",
                        });
                }
                catch (McpError failure)
                {
                    error = failure;
                }

                Check.That("prefab: an unresolvable script is a clean McpError", error is McpError.InvalidRequest);
                Check.That(
                    "prefab: the refusal names the missing script",
                    error != null && error.Message.Contains("Missing.cs", StringComparison.Ordinal));
                Check.Equal("prefab: the refused attach recorded no change set", 0, store.All.Count);
                Check.That("prefab: the refused attach leaves the prefab unchanged", ByteArraysEqual(originalBytes, File.ReadAllBytes(prefabFile)));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private sealed class Driver
        {
            public Func<ToolOutput>? Next;
        }

        private static void RegisterDriver(McpHost host, Driver driver)
        {
            host.RegisterTool(
                new ToolDefinition(
                    "test.drive",
                    "Synthetic driver that runs store calls inside a session",
                    new JsonObject
                    {
                        ["type"] = "object",
                    },
                    Scope.ReadProject),
                _ => driver.Next!());
        }

        private static void Drive(McpHost host, string session, Driver driver, Func<JsonObject> action)
        {
            driver.Next = () => ToolOutput.Untrusted("test://driver", action());
            host.CallTool(session, "test.drive", new JsonObject());
        }

        private static void UseAutoApplyPolicy(string project)
        {
            string directory = Path.Combine(project, ".unitas");
            Directory.CreateDirectory(directory);
            File.WriteAllText(
                Path.Combine(directory, "review-policy.json"),
                new ReviewPolicy(requireApproval: false, holdAgentWrites: false).ToValue().ToJsonString());
        }

        private static int CountTempCopies()
        {
            int count = 0;
            foreach (string file in Directory.GetFiles(Path.GetTempPath(), "unitas-prefab-*.prefab"))
            {
                count++;
            }

            return count;
        }

        private static bool ByteArraysEqual(byte[] left, byte[] right)
        {
            if (left.Length != right.Length)
            {
                return false;
            }

            for (int index = 0; index < left.Length; index++)
            {
                if (left[index] != right[index])
                {
                    return false;
                }
            }

            return true;
        }

        private static McpHost NewHost()
        {
            return new McpHost(new FixedClock(1_700_000_000_000L));
        }

        private static string NewEditingSession(McpHost host)
        {
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            host.GrantScope(session, Scope.ReadProject, GrantAuthority.Person);
            host.GrantScope(session, Scope.EditContent, GrantAuthority.Person);
            return session;
        }

        private static string CreateProject(string label)
        {
            string root = Path.Combine(
                Path.GetTempPath(),
                "unitas-u4-prefab-" + label + "-" + Guid.NewGuid().ToString("N"));
            string prefabsDir = Path.Combine(root, "Assets", "Prefabs");
            string gameplayDir = Path.Combine(root, "Assets", "Gameplay");
            Directory.CreateDirectory(prefabsDir);
            Directory.CreateDirectory(gameplayDir);

            File.WriteAllText(
                Path.Combine(prefabsDir, "Hero.prefab"),
                "%YAML 1.1\n"
                + "%TAG !u! tag:unity3d.com,2011:\n"
                + "--- !u!1 &2400000\n"
                + "GameObject:\n"
                + "  m_ObjectHideFlags: 0\n"
                + "  m_Component:\n"
                + "  - component: {fileID: 400000}\n"
                + "  m_Layer: 0\n"
                + "  m_Name: HeroRoot\n"
                + "  m_IsActive: 1\n"
                + "--- !u!4 &400000\n"
                + "Transform:\n"
                + "  m_ObjectHideFlags: 0\n"
                + "  m_GameObject: {fileID: 2400000}\n"
                + "  serializedVersion: 2\n"
                + "  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n"
                + "  m_LocalPosition: {x: 0, y: 0, z: 0}\n"
                + "  m_LocalScale: {x: 1, y: 1, z: 1}\n"
                + "  m_Children: []\n"
                + "  m_Father: {fileID: 0}\n");
            File.WriteAllText(
                Path.Combine(prefabsDir, "Hero.prefab.meta"),
                "fileFormatVersion: 2\nguid: 40000000000000000000000000000001\nNativeFormatImporter:\n  mainObjectFileID: 100100000\n");

            File.WriteAllText(
                Path.Combine(gameplayDir, "ShieldBooster.cs"),
                "using UnityEngine;\n"
                + "\n"
                + "namespace MyGame.Gameplay\n"
                + "{\n"
                + "    public class ShieldBooster : MonoBehaviour\n"
                + "    {\n"
                + "        public int ShieldPoints = 0;\n"
                + "    }\n"
                + "}\n");
            File.WriteAllText(
                Path.Combine(gameplayDir, "ShieldBooster.cs.meta"),
                "fileFormatVersion: 2\nguid: " + ScriptGuid + "\nMonoImporter:\n  serializedVersion: 2\n");
            return root;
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
