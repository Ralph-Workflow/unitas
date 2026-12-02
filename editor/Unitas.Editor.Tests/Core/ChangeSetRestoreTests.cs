using System;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests.Core
{
    public static class ChangeSetRestoreTests
    {
        private const string Base64Prefix = "base64:";

        public static void Run()
        {
            DeleteRestoreBringsTheDeletedFileBack();
            RenameRestoreBringsTheOldPairBackAndRemovesTheNewPair();
            CreateRestoreRemovesTheCreatedFile();
            WriteRestoreBringsTheOriginalContentBack();
            UnrestorablePathIsReported();
            OperationProjectPathResolvesAgainstThatProject();
        }

        private static void DeleteRestoreBringsTheDeletedFileBack()
        {
            string project = CreateProject("restore-delete");
            try
            {
                string original = "original bytes\n";
                File.WriteAllText(Path.Combine(project, "Assets", "Gone.txt"), original);
                using McpHost host = NewHost(project, out string agentSession);
                _ = NewStore(host);
                string personSession = NewPersonSession(host);
                host.CallTool(
                    agentSession,
                    "test.file",
                    new JsonObject
                    {
                        ["operations"] = new JsonArray(
                            FileOperation("Assets/Gone.txt", original, string.Empty, project)),
                    });
                Check.That(
                    "delete: the delete removed the file",
                    !File.Exists(Path.Combine(project, "Assets", "Gone.txt")));
                JsonObject report = RejectChangeSet(host, personSession, "cs-1");
                Check.Equal("delete: the restore report counts the file", 1, report["restoredCount"]!.GetValue<int>());
                Check.Equal(
                    "delete: nothing is unrestored",
                    0,
                    ((JsonArray)report["unrestoredPaths"]!).Count);
                Check.That(
                    "delete: the file is back",
                    File.Exists(Path.Combine(project, "Assets", "Gone.txt")));
                Check.Equal(
                    "delete: the file holds its original bytes",
                    original,
                    File.ReadAllText(Path.Combine(project, "Assets", "Gone.txt")));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RenameRestoreBringsTheOldPairBackAndRemovesTheNewPair()
        {
            string project = CreateProject("restore-rename");
            try
            {
                string oldContent = "old asset\n";
                string oldMeta = "old meta\n";
                string newContent = "new asset\n";
                string newMeta = "new meta\n";
                File.WriteAllText(Path.Combine(project, "Assets", "Old.txt"), oldContent);
                File.WriteAllText(Path.Combine(project, "Assets", "Old.txt.meta"), oldMeta);
                using McpHost host = NewHost(project, out string agentSession);
                _ = NewStore(host);
                string personSession = NewPersonSession(host);
                host.CallTool(
                    agentSession,
                    "test.file",
                    new JsonObject
                    {
                        ["operations"] = new JsonArray(
                            FileOperation("Assets/New.txt", string.Empty, newContent, project),
                            FileOperation("Assets/New.txt.meta", string.Empty, newMeta, project),
                            FileOperation("Assets/Old.txt", oldContent, string.Empty, project),
                            FileOperation("Assets/Old.txt.meta", oldMeta, string.Empty, project)),
                    });
                Check.That(
                    "rename: the new pair exists",
                    File.Exists(Path.Combine(project, "Assets", "New.txt"))
                        && File.Exists(Path.Combine(project, "Assets", "New.txt.meta")));
                Check.That(
                    "rename: the old pair is gone",
                    !File.Exists(Path.Combine(project, "Assets", "Old.txt"))
                        && !File.Exists(Path.Combine(project, "Assets", "Old.txt.meta")));
                JsonObject report = RejectChangeSet(host, personSession, "cs-1");
                Check.Equal(
                    "rename: the restore report counts the four operations",
                    4,
                    report["restoredCount"]!.GetValue<int>());
                Check.Equal(
                    "rename: the old file holds its original bytes",
                    oldContent,
                    File.ReadAllText(Path.Combine(project, "Assets", "Old.txt")));
                Check.Equal(
                    "rename: the old meta holds its original bytes",
                    oldMeta,
                    File.ReadAllText(Path.Combine(project, "Assets", "Old.txt.meta")));
                Check.That(
                    "rename: the new file is gone",
                    !File.Exists(Path.Combine(project, "Assets", "New.txt")));
                Check.That(
                    "rename: the new meta is gone",
                    !File.Exists(Path.Combine(project, "Assets", "New.txt.meta")));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void CreateRestoreRemovesTheCreatedFile()
        {
            string project = CreateProject("restore-create");
            try
            {
                using McpHost host = NewHost(project, out string agentSession);
                _ = NewStore(host);
                string personSession = NewPersonSession(host);
                host.CallTool(
                    agentSession,
                    "test.file",
                    new JsonObject
                    {
                        ["operations"] = new JsonArray(
                            FileOperation("Assets/Added.txt", string.Empty, "added\n", project)),
                    });
                Check.That(
                    "create: the file was created",
                    File.Exists(Path.Combine(project, "Assets", "Added.txt")));
                JsonObject report = RejectChangeSet(host, personSession, "cs-1");
                Check.Equal("create: the restore report counts the file", 1, report["restoredCount"]!.GetValue<int>());
                Check.That(
                    "create: the created file is removed",
                    !File.Exists(Path.Combine(project, "Assets", "Added.txt")));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void WriteRestoreBringsTheOriginalContentBack()
        {
            string project = CreateProject("restore-write");
            try
            {
                File.WriteAllText(Path.Combine(project, "Assets", "Existing.txt"), "original\n");
                using McpHost host = NewHost(project, out string agentSession);
                _ = NewStore(host);
                string personSession = NewPersonSession(host);
                host.CallTool(
                    agentSession,
                    "test.file",
                    new JsonObject
                    {
                        ["operations"] = new JsonArray(
                            FileOperation("Assets/Existing.txt", "original\n", "changed\n", project)),
                    });
                Check.Equal(
                    "write: the write changed the file",
                    "changed\n",
                    File.ReadAllText(Path.Combine(project, "Assets", "Existing.txt")));
                JsonObject report = RejectChangeSet(host, personSession, "cs-1");
                Check.Equal("write: the restore report counts the file", 1, report["restoredCount"]!.GetValue<int>());
                Check.Equal(
                    "write: the original content is restored",
                    "original\n",
                    File.ReadAllText(Path.Combine(project, "Assets", "Existing.txt")));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void UnrestorablePathIsReported()
        {
            string project = CreateProject("restore-unrestored");
            try
            {
                using McpHost host = NewHost(project, out string agentSession);
                _ = NewStore(host);
                string personSession = NewPersonSession(host);
                host.CallTool(
                    agentSession,
                    "test.file",
                    new JsonObject
                    {
                        ["operations"] = new JsonArray(
                            FileOperation("../outside/Evil.txt", "recorded\n", string.Empty, project)),
                    });
                JsonObject report = RejectChangeSet(host, personSession, "cs-1");
                Check.Equal("unrestored: nothing is restored", 0, report["restoredCount"]!.GetValue<int>());
                JsonArray unrestored = (JsonArray)report["unrestoredPaths"]!;
                Check.Equal("unrestored: the path is reported", 1, unrestored.Count);
                Check.Equal(
                    "unrestored: the report names the path",
                    "../outside/Evil.txt",
                    unrestored[0]!.GetValue<string>());
                Check.That(
                    "unrestored: nothing was written outside the project",
                    !File.Exists(Path.Combine(project, "..", "outside", "Evil.txt")));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void OperationProjectPathResolvesAgainstThatProject()
        {
            string project = CreateProject("restore-project-path");
            try
            {
                string sub = Path.Combine(project, "Sub");
                Directory.CreateDirectory(Path.Combine(sub, "Assets"));
                File.WriteAllText(Path.Combine(sub, "Assets", "Sub.txt"), "sub bytes\n");
                using McpHost host = NewHost(project, out string agentSession);
                _ = NewStore(host);
                string personSession = NewPersonSession(host);
                host.CallTool(
                    agentSession,
                    "test.file",
                    new JsonObject
                    {
                        ["operations"] = new JsonArray(
                            FileOperation("Assets/Sub.txt", "sub bytes\n", string.Empty, sub)),
                    });
                Check.That(
                    "project path: the delete removed the file",
                    !File.Exists(Path.Combine(sub, "Assets", "Sub.txt")));
                JsonObject report = RejectChangeSet(host, personSession, "cs-1");
                Check.Equal(
                    "project path: the restore report counts the file",
                    1,
                    report["restoredCount"]!.GetValue<int>());
                Check.Equal(
                    "project path: the file is back in its own project",
                    "sub bytes\n",
                    File.ReadAllText(Path.Combine(sub, "Assets", "Sub.txt")));
                Check.That(
                    "project path: the file is not written into the host project",
                    !File.Exists(Path.Combine(project, "Assets", "Sub.txt")));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static JsonObject FileOperation(string path, string before, string after, string projectPath)
        {
            return new JsonObject
            {
                ["tool"] = "test.file",
                ["path"] = path,
                ["before"] = before,
                ["after"] = after,
                ["projectPath"] = projectPath,
            };
        }

        private static McpHost NewHost(string project, out string agentSession)
        {
            McpHost host = new McpHost(new FixedClock(9_000), PersonCredential.FromToken("person-token"));
            host.OpenProject(project);
            UseAutoApplyPolicy(project);
            agentSession = host.CreateSession(new SessionIdentity("agent-a", "stdio", "person-1"));
            host.GrantScope(agentSession, Scope.EditContent, GrantAuthority.Person);
            return host;
        }

        private static ChangeSetStore NewStore(McpHost host)
        {
            ChangeSetStore store = new ChangeSetStore(host);
            ChangeReviewTools.Register(host, store);
            host.RegisterTool(
                new ToolDefinition(
                    "test.file",
                    "Synthetic file mutation held under the review policy",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["operations"] = new JsonObject
                            {
                                ["type"] = "array",
                            },
                        },
                    },
                    Scope.EditContent),
                arguments => HoldFileOperations(host, store, arguments));
            store.RegisterApplier("test.file", operation => ApplyFileOperation(operation));
            return store;
        }

        private static string NewPersonSession(McpHost host)
        {
            return host.CreateSession(new SessionIdentity("person-ui", "http", "person-1"));
        }

        private static ToolOutput HoldFileOperations(McpHost host, ChangeSetStore store, JsonNode arguments)
        {
            if (arguments["operations"] is not JsonArray operations)
            {
                throw new McpError.InvalidRequest("the file mutator needs an array of operations");
            }

            string sessionId = host.CurrentSessionId
                ?? throw new McpError.InvalidRequest("the file mutator needs an active MCP session");
            string agent = host.GetSessionIdentity(sessionId).Agent;
            ChangeSet? set = null;
            foreach (JsonNode? node in operations)
            {
                if (node is not JsonObject operation)
                {
                    throw new McpError.InvalidRequest("every held file operation must be a JSON object");
                }

                if (set == null)
                {
                    set = store.Hold(agent, operation);
                }
                else
                {
                    store.AddOperation(set, operation);
                }
            }

            return ToolOutput.Untrusted("unitas://test/file", new JsonObject { ["status"] = "held" });
        }

        private static JsonObject ApplyFileOperation(JsonObject operation)
        {
            string relative = operation["path"]!.GetValue<string>();
            string after = operation["after"]!.GetValue<string>();
            string root = operation["projectPath"]!.GetValue<string>();
            string target = Path.Combine(root, relative);
            if (after.Length == 0)
            {
                if (File.Exists(target))
                {
                    File.Delete(target);
                }

                return new JsonObject();
            }

            string? directory = Path.GetDirectoryName(target);
            if (!string.IsNullOrEmpty(directory))
            {
                Directory.CreateDirectory(directory);
            }

            if (after.StartsWith(Base64Prefix, StringComparison.Ordinal))
            {
                File.WriteAllBytes(target, Convert.FromBase64String(after.Substring(Base64Prefix.Length)));
            }
            else
            {
                File.WriteAllText(target, after);
            }

            return new JsonObject();
        }

        private static JsonObject RejectChangeSet(McpHost host, string personSession, string id)
        {
            JsonObject payload = ContentOf(host.CallTool(
                personSession,
                "changes.reject",
                new JsonObject
                {
                    ["id"] = id,
                    ["reason"] = "not wanted",
                    ["personCredential"] = "person-token",
                }));
            return (JsonObject)payload["restore"]!;
        }

        private static JsonObject ContentOf(JsonNode envelope)
        {
            return (JsonObject)((JsonObject)envelope)["content"]!;
        }

        private static void UseAutoApplyPolicy(string project)
        {
            string directory = Path.Combine(project, ".unitas");
            Directory.CreateDirectory(directory);
            File.WriteAllText(
                Path.Combine(directory, "review-policy.json"),
                new ReviewPolicy(requireApproval: false, holdAgentWrites: false).ToValue().ToJsonString());
        }

        private static string CreateProject(string label)
        {
            string root = Path.Combine(
                Path.GetTempPath(),
                "unitas-u2-" + label + "-" + Guid.NewGuid().ToString("N"));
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
