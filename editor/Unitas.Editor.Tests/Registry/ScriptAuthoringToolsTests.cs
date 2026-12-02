using System;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests
{
    public static class ScriptAuthoringToolsTests
    {
        public static void Run()
        {
            RegistersTheScriptToolsWithTheEditScriptsScope();
            WritesAScriptWithAMonoImporterMetaAndAStableGuid();
            WritesAnAssemblyDefinitionWithTheAssemblyDefinitionImporterMeta();
            RenamesAScriptAndPreservesItsGuid();
            DeleteOfAMissingPathIsACleanError();
            HeldWritesLeaveTheProjectUntouchedUntilApproved();
        }

        private static void RegistersTheScriptToolsWithTheEditScriptsScope()
        {
            using McpHost host = NewHost();
            ChangeSetStore store = new ChangeSetStore(host);
            ScriptAuthoringTools.Register(host, store);

            Check.Equal("scripts: three script tools are registered", 3, host.ListTools().Count);
            Check.Equal("scripts: scripts.write is registered", "scripts.write", ToolName(host, "scripts.write"));
            Check.Equal("scripts: scripts.rename is registered", "scripts.rename", ToolName(host, "scripts.rename"));
            Check.Equal("scripts: scripts.delete is registered", "scripts.delete", ToolName(host, "scripts.delete"));
            Check.That(
                "scripts: scripts.write requires edit-scripts",
                Scope.EditScripts == FindTool(host, "scripts.write").RequiredScope);
            Check.That(
                "scripts: scripts.rename requires edit-scripts",
                Scope.EditScripts == FindTool(host, "scripts.rename").RequiredScope);
            Check.That(
                "scripts: scripts.delete requires edit-scripts",
                Scope.EditScripts == FindTool(host, "scripts.delete").RequiredScope);
        }

        private static void WritesAScriptWithAMonoImporterMetaAndAStableGuid()
        {
            string project = CreateProject("script-write");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                ScriptAuthoringTools.Register(host, store);
                string session = NewEditingSession(host);

                const string source = "public sealed class Foo\n{\n}\n";
                JsonNode envelope = host.CallTool(
                    session,
                    "scripts.write",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = "Assets/Scripts/Foo.cs",
                        ["text"] = source,
                    });
                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal("scripts: the write reports written", "written", content["status"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("scripts: the write reports the path", "Assets/Scripts/Foo.cs", content["path"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "scripts: the write reports the meta path",
                    "Assets/Scripts/Foo.cs.meta",
                    content["metaPath"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("scripts: the write reports the MonoImporter", "MonoImporter", content["importer"]?.GetValue<string>() ?? string.Empty);
                string guid = content["guid"]?.GetValue<string>() ?? string.Empty;
                Check.That("scripts: the write reports a 32 hex guid", IsValidLowerHexGuid(guid));

                string scriptFile = Path.Combine(project, "Assets", "Scripts", "Foo.cs");
                string metaFile = scriptFile + ".meta";
                Check.That("scripts: the script is written", File.Exists(scriptFile));
                Check.That("scripts: the meta is written", File.Exists(metaFile));
                Check.Equal("scripts: the script holds the source", source, File.ReadAllText(scriptFile));
                string metaText = File.ReadAllText(metaFile);
                Check.That("scripts: the meta names the MonoImporter", metaText.Contains("MonoImporter:\n", StringComparison.Ordinal));
                Check.That("scripts: the meta names the guid", metaText.Contains("guid: " + guid + "\n", StringComparison.Ordinal));

                JsonNode updated = host.CallTool(
                    session,
                    "scripts.write",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = "Assets/Scripts/Foo.cs",
                        ["text"] = "public sealed class Foo\n{\n    public int Value;\n}\n",
                    });
                Check.Equal(
                    "scripts: the update keeps the guid",
                    guid,
                    updated["content"]?["guid"]?.GetValue<string>() ?? string.Empty);
                Check.That(
                    "scripts: the update keeps the meta guid",
                    File.ReadAllText(metaFile).Contains("guid: " + guid + "\n", StringComparison.Ordinal));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void WritesAnAssemblyDefinitionWithTheAssemblyDefinitionImporterMeta()
        {
            string project = CreateProject("asmdef-write");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                ScriptAuthoringTools.Register(host, store);
                string session = NewEditingSession(host);

                const string asmdef = "{\n    \"name\": \"Game.Gameplay\"\n}\n";
                JsonNode envelope = host.CallTool(
                    session,
                    "scripts.write",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = "Assets/Scripts/Game.Gameplay.asmdef",
                        ["text"] = asmdef,
                    });
                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal(
                    "scripts: the asmdef write reports the AssemblyDefinitionImporter",
                    "AssemblyDefinitionImporter",
                    content["importer"]?.GetValue<string>() ?? string.Empty);

                string metaFile = Path.Combine(project, "Assets", "Scripts", "Game.Gameplay.asmdef.meta");
                Check.That("scripts: the asmdef meta is written", File.Exists(metaFile));
                string metaText = File.ReadAllText(metaFile);
                Check.That(
                    "scripts: the asmdef meta names the AssemblyDefinitionImporter",
                    metaText.Contains("AssemblyDefinitionImporter:\n", StringComparison.Ordinal));
                string guid = content["guid"]?.GetValue<string>() ?? string.Empty;
                Check.That(
                    "scripts: the asmdef meta names the guid",
                    metaText.Contains("guid: " + guid + "\n", StringComparison.Ordinal));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RenamesAScriptAndPreservesItsGuid()
        {
            string project = CreateProject("script-rename");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                ScriptAuthoringTools.Register(host, store);
                string session = NewEditingSession(host);

                const string source = "public sealed class Old\n{\n}\n";
                host.CallTool(
                    session,
                    "scripts.write",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = "Assets/Scripts/Old.cs",
                        ["text"] = source,
                    });
                string oldMetaFile = Path.Combine(project, "Assets", "Scripts", "Old.cs.meta");
                string oldGuid = ReadGuid(oldMetaFile);

                JsonNode envelope = host.CallTool(
                    session,
                    "scripts.rename",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fromPath"] = "Assets/Scripts/Old.cs",
                        ["toPath"] = "Assets/Scripts/New.cs",
                    });
                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal(
                    "scripts: the rename reports the source path",
                    "Assets/Scripts/Old.cs",
                    content["fromPath"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "scripts: the rename reports the target path",
                    "Assets/Scripts/New.cs",
                    content["toPath"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "scripts: the rename reports the new meta path",
                    "Assets/Scripts/New.cs.meta",
                    content["metaPath"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "scripts: the rename reports the preserved guid",
                    oldGuid,
                    content["guid"]?.GetValue<string>() ?? string.Empty);

                string newFile = Path.Combine(project, "Assets", "Scripts", "New.cs");
                string newMetaFile = newFile + ".meta";
                Check.That("scripts: the renamed script exists", File.Exists(newFile));
                Check.That("scripts: the renamed meta exists", File.Exists(newMetaFile));
                Check.That("scripts: the old script is gone", !File.Exists(Path.Combine(project, "Assets", "Scripts", "Old.cs")));
                Check.That("scripts: the old meta is gone", !File.Exists(oldMetaFile));
                Check.Equal("scripts: the renamed script keeps its source", source, File.ReadAllText(newFile));
                Check.Equal(
                    "scripts: the renamed meta keeps the guid byte for byte",
                    oldGuid,
                    ReadGuid(newMetaFile));

                string changeId = content["changeId"]?.GetValue<string>() ?? string.Empty;
                Check.Equal("scripts: the rename records four operations", 4, store.Get(changeId).Operations.Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void DeleteOfAMissingPathIsACleanError()
        {
            string project = CreateProject("script-delete-missing");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                ScriptAuthoringTools.Register(host, store);
                string session = NewEditingSession(host);

                McpError? error = null;
                try
                {
                    host.CallTool(
                        session,
                        "scripts.delete",
                        new JsonObject
                        {
                            ["projectPath"] = project,
                            ["path"] = "Assets/Scripts/Missing.cs",
                        });
                }
                catch (McpError failure)
                {
                    error = failure;
                }

                Check.That("scripts: deleting a missing script is a clean error", error is McpError.InvalidRequest);
                Check.That(
                    "scripts: the delete error names the missing path",
                    error != null && error.Message.Contains("Assets/Scripts/Missing.cs", StringComparison.Ordinal));
                Check.Equal("scripts: the failed delete staged no change set", 0, store.All.Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void HeldWritesLeaveTheProjectUntouchedUntilApproved()
        {
            string project = CreateProject("script-held");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                ScriptAuthoringTools.Register(host, store);
                Driver driver = new Driver();
                RegisterDriver(host, driver);
                string session = NewEditingSession(host);

                const string source = "public sealed class Staged\n{\n}\n";
                JsonNode envelope = host.CallTool(
                    session,
                    "scripts.write",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = "Assets/Scripts/Staged.cs",
                        ["text"] = source,
                    });
                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal(
                    "scripts: the staged write reports pending review",
                    "pending-review",
                    content["status"]?.GetValue<string>() ?? string.Empty);
                string changeId = content["changeId"]?.GetValue<string>() ?? string.Empty;
                string scriptFile = Path.Combine(project, "Assets", "Scripts", "Staged.cs");
                string metaFile = scriptFile + ".meta";
                Check.That("scripts: the staged write leaves the script absent", !File.Exists(scriptFile));
                Check.That("scripts: the staged write leaves the meta absent", !File.Exists(metaFile));
                Check.Equal("scripts: the staged write holds one pending change set", 1, store.Pending.Count);

                ChangeSet set = store.Get(changeId);
                foreach (ChangeItem item in set.Items)
                {
                    string itemId = item.Id;
                    Drive(host, session, driver, () => store.AcceptItem(changeId, itemId).ToValue());
                }

                Drive(host, session, driver, () => store.Approve(changeId).ToValue());

                Check.That("scripts: the approved write writes the script", File.Exists(scriptFile));
                Check.That("scripts: the approved write writes the meta", File.Exists(metaFile));
                Check.Equal("scripts: the approved write holds the source", source, File.ReadAllText(scriptFile));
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

        private static ToolDefinition FindTool(McpHost host, string name)
        {
            foreach (ToolDefinition tool in host.ListTools())
            {
                if (string.Equals(tool.Name, name, StringComparison.Ordinal))
                {
                    return tool;
                }
            }

            throw new InvalidOperationException("unknown tool " + name);
        }

        private static string ToolName(McpHost host, string name)
        {
            return FindTool(host, name).Name;
        }

        private static string ReadGuid(string metaFile)
        {
            foreach (string line in File.ReadAllLines(metaFile))
            {
                string trimmed = line.Trim();
                if (trimmed.StartsWith("guid:", StringComparison.Ordinal))
                {
                    return trimmed.Substring("guid:".Length).Trim();
                }
            }

            return string.Empty;
        }

        private static void UseAutoApplyPolicy(string project)
        {
            WriteReviewPolicy(project, new ReviewPolicy(requireApproval: false, holdAgentWrites: false));
        }

        private static void WriteReviewPolicy(string project, ReviewPolicy policy)
        {
            string directory = Path.Combine(project, ".unitas");
            Directory.CreateDirectory(directory);
            File.WriteAllText(Path.Combine(directory, "review-policy.json"), policy.ToValue().ToJsonString());
        }

        private static bool IsValidLowerHexGuid(string guid)
        {
            if (guid.Length != 32)
            {
                return false;
            }

            foreach (char ch in guid)
            {
                bool isDigit = ch >= '0' && ch <= '9';
                bool isLowerHex = ch >= 'a' && ch <= 'f';
                if (!isDigit && !isLowerHex)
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
            host.GrantScope(session, Scope.EditScripts, GrantAuthority.Person);
            return session;
        }

        private static string CreateProject(string label)
        {
            string root = Path.Combine(
                Path.GetTempPath(),
                "unitas-u1-scripts-" + label + "-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(Path.Combine(root, "Assets"));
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
