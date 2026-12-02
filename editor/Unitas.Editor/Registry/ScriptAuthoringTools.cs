using System;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Scripting;

namespace Unitas.Editor.Mcp
{
    // Script and assembly-definition authoring: create, update, rename and
    // delete a .cs / .asmdef / .asmref file under Assets/ together with its
    // Unity .meta sidecar. Every touched file is its own change-set
    // operation, so each one is revertible on its own.
    public static class ScriptAuthoringTools
    {
        public const string WriteOrigin = "unitas://scripts/write";
        public const string RenameOrigin = "unitas://scripts/rename";
        public const string DeleteOrigin = "unitas://scripts/delete";

        private const string WriteToolName = "scripts.write";
        private const string RenameToolName = "scripts.rename";
        private const string DeleteToolName = "scripts.delete";
        private const string AssetsPrefix = "Assets/";
        private const string MetaExtension = ".meta";
        private const string TempPrefix = "unitas-script-";
        private const int GuidHexLength = 32;

        public static void Register(McpHost host, ChangeSetStore store)
        {
            ArgumentNullException.ThrowIfNull(host);
            ArgumentNullException.ThrowIfNull(store);

            host.RegisterTool(
                new ToolDefinition(
                    WriteToolName,
                    "Create or update a C# script, assembly definition or assembly reference under Assets/, write its Unity .meta file, and record the edit in the agent change set",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["projectPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["path"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["text"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["guid"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                        },
                        ["required"] = new JsonArray("path", "text"),
                    },
                    Scope.EditScripts),
                arguments => HandleWrite(host, store, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    RenameToolName,
                    "Rename a C# script, assembly definition or assembly reference under Assets/ while preserving its Unity .meta guid, and record both files in the agent change set",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["projectPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["fromPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["toPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                        },
                        ["required"] = new JsonArray("fromPath", "toPath"),
                    },
                    Scope.EditScripts),
                arguments => HandleRename(host, store, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    DeleteToolName,
                    "Delete a C# script, assembly definition or assembly reference under Assets/ with its Unity .meta sidecar, and record both files in the agent change set",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["projectPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["path"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                        },
                        ["required"] = new JsonArray("path"),
                    },
                    Scope.EditScripts),
                arguments => HandleDelete(host, store, arguments));

            store.RegisterApplier(WriteToolName, operation => ApplyHeldOperation(host, WriteToolName, operation));
            store.RegisterApplier(RenameToolName, operation => ApplyHeldOperation(host, RenameToolName, operation));
            store.RegisterApplier(DeleteToolName, operation => ApplyHeldOperation(host, DeleteToolName, operation));
        }

        private static ToolOutput HandleWrite(McpHost host, ChangeSetStore store, JsonNode arguments)
        {
            string root = ProjectAccess.ResolveRoot(host, arguments, WriteToolName);
            string relativePath = ValidateScriptPath(root, arguments, "path", WriteToolName);
            string sessionId = host.CurrentSessionId
                ?? throw new McpError.InvalidRequest(WriteToolName + " requires an active MCP session");

            host.RequireScope(sessionId, Scope.EditScripts);
            store.EnsureAgentWritesAllowed(WriteToolName, arguments);

            string text = RequireText(arguments, relativePath, WriteToolName);
            string? explicitGuid = ResolveExplicitGuid(arguments, relativePath, WriteToolName);

            string targetFile = ProjectAccess.ResolveFile(root, relativePath, WriteToolName);
            string metaRelativePath = relativePath + MetaExtension;
            string metaFile = targetFile + MetaExtension;

            string guid = explicitGuid ?? ReadMetaGuid(metaFile);
            (string source, string meta, string producedGuid, string importer) = ProduceScriptPair(
                relativePath,
                text,
                string.IsNullOrEmpty(guid) ? null : guid);

            string beforeSource = File.Exists(targetFile) ? ReadTextFile(targetFile) : string.Empty;
            string beforeMeta = File.Exists(metaFile) ? ReadTextFile(metaFile) : string.Empty;

            JsonObject scriptOperation = BuildOperation(WriteToolName, relativePath, beforeSource, source, arguments);
            JsonObject metaOperation = BuildOperation(WriteToolName, metaRelativePath, beforeMeta, meta, arguments);

            string author = host.GetSessionIdentity(sessionId).Agent;
            ChangeSet set = store.Hold(author, scriptOperation);
            store.AddOperation(set, metaOperation);

            bool staged = store.PolicyForArguments(arguments).RequireApproval;

            JsonObject payload = new JsonObject
            {
                ["status"] = staged ? "pending-review" : "written",
                ["path"] = relativePath,
                ["metaPath"] = metaRelativePath,
                ["guid"] = producedGuid,
                ["importer"] = importer,
                ["changeId"] = set.Id,
                ["changeSet"] = set.ToValue(),
            };
            return ToolOutput.Untrusted(WriteOrigin, payload).WithAffectedIdentities(set.Id);
        }

        private static ToolOutput HandleRename(McpHost host, ChangeSetStore store, JsonNode arguments)
        {
            string root = ProjectAccess.ResolveRoot(host, arguments, RenameToolName);
            string fromPath = ValidateScriptPath(root, arguments, "fromPath", RenameToolName);
            string toPath = ValidateScriptPath(root, arguments, "toPath", RenameToolName);
            string sessionId = host.CurrentSessionId
                ?? throw new McpError.InvalidRequest(RenameToolName + " requires an active MCP session");

            host.RequireScope(sessionId, Scope.EditScripts);
            store.EnsureAgentWritesAllowed(RenameToolName, arguments);

            if (string.Equals(fromPath, toPath, StringComparison.Ordinal))
            {
                throw new McpError.InvalidRequest(
                    RenameToolName + " failed for '" + fromPath + "': the rename target is the source path");
            }

            string fromFile = ProjectAccess.ResolveFile(root, fromPath, RenameToolName);
            if (!File.Exists(fromFile))
            {
                throw new McpError.InvalidRequest(
                    RenameToolName + " failed for '" + fromPath + "': the file does not exist");
            }

            string toFile = ProjectAccess.ResolveFile(root, toPath, RenameToolName);
            if (File.Exists(toFile))
            {
                throw new McpError.InvalidRequest(
                    RenameToolName + " failed for '" + toPath + "': the rename target already exists");
            }

            string fromMetaFile = fromFile + MetaExtension;
            string source = ReadTextFile(fromFile);
            string oldMeta = File.Exists(fromMetaFile) ? ReadTextFile(fromMetaFile) : string.Empty;
            string oldGuid = ReadMetaGuid(fromMetaFile);

            (string newSource, string newMeta, string newGuid, string importer) = ProduceScriptPair(
                toPath,
                source,
                string.IsNullOrEmpty(oldGuid) ? null : oldGuid);

            if (!string.IsNullOrEmpty(oldGuid) && !string.Equals(oldGuid, newGuid, StringComparison.Ordinal))
            {
                throw new McpError.InvalidRequest(
                    RenameToolName + " failed for '" + fromPath + "': the renamed meta did not preserve the guid " + oldGuid);
            }

            JsonObject createScript = BuildOperation(RenameToolName, toPath, string.Empty, newSource, arguments);
            JsonObject createMeta = BuildOperation(RenameToolName, toPath + MetaExtension, string.Empty, newMeta, arguments);
            JsonObject deleteScript = BuildOperation(RenameToolName, fromPath, source, string.Empty, arguments);
            JsonObject deleteMeta = BuildOperation(RenameToolName, fromPath + MetaExtension, oldMeta, string.Empty, arguments);

            string author = host.GetSessionIdentity(sessionId).Agent;
            ChangeSet set = store.Hold(author, createScript);
            store.AddOperation(set, createMeta);
            store.AddOperation(set, deleteScript);
            store.AddOperation(set, deleteMeta);

            bool staged = store.PolicyForArguments(arguments).RequireApproval;

            JsonObject payload = new JsonObject
            {
                ["status"] = staged ? "pending-review" : "written",
                ["fromPath"] = fromPath,
                ["toPath"] = toPath,
                ["metaPath"] = toPath + MetaExtension,
                ["guid"] = newGuid,
                ["importer"] = importer,
                ["changeId"] = set.Id,
                ["changeSet"] = set.ToValue(),
            };
            return ToolOutput.Untrusted(RenameOrigin, payload).WithAffectedIdentities(set.Id);
        }

        private static ToolOutput HandleDelete(McpHost host, ChangeSetStore store, JsonNode arguments)
        {
            string root = ProjectAccess.ResolveRoot(host, arguments, DeleteToolName);
            string relativePath = ValidateScriptPath(root, arguments, "path", DeleteToolName);
            string sessionId = host.CurrentSessionId
                ?? throw new McpError.InvalidRequest(DeleteToolName + " requires an active MCP session");

            host.RequireScope(sessionId, Scope.EditScripts);
            store.EnsureAgentWritesAllowed(DeleteToolName, arguments);

            string targetFile = ProjectAccess.ResolveFile(root, relativePath, DeleteToolName);
            if (!File.Exists(targetFile))
            {
                throw new McpError.InvalidRequest(
                    DeleteToolName + " failed for '" + relativePath + "': the file does not exist");
            }

            string metaFile = targetFile + MetaExtension;
            string source = ReadTextFile(targetFile);
            string meta = File.Exists(metaFile) ? ReadTextFile(metaFile) : string.Empty;

            JsonObject fileOperation = BuildOperation(DeleteToolName, relativePath, source, string.Empty, arguments);
            JsonObject metaOperation = BuildOperation(DeleteToolName, relativePath + MetaExtension, meta, string.Empty, arguments);

            string author = host.GetSessionIdentity(sessionId).Agent;
            ChangeSet set = store.Hold(author, fileOperation);
            store.AddOperation(set, metaOperation);

            bool staged = store.PolicyForArguments(arguments).RequireApproval;

            JsonObject payload = new JsonObject
            {
                ["status"] = staged ? "pending-review" : "written",
                ["path"] = relativePath,
                ["metaPath"] = relativePath + MetaExtension,
                ["changeId"] = set.Id,
                ["changeSet"] = set.ToValue(),
            };
            return ToolOutput.Untrusted(DeleteOrigin, payload).WithAffectedIdentities(set.Id);
        }

        // The bridge writes the script and its MonoImporter meta straight into
        // the project, so the pair is produced in a throwaway project root and
        // only the resulting text reaches the change set. The project tree
        // stays byte-identical until the set is applied.
        private static (string Source, string Meta, string Guid, string Importer) ProduceScriptPair(
            string relativePath,
            string source,
            string? explicitGuid)
        {
            string tempRoot = Path.Combine(Path.GetTempPath(), TempPrefix + Guid.NewGuid().ToString("N"));
            try
            {
                Directory.CreateDirectory(tempRoot);
                ScriptAuthoringResult result = CodeLoop.AddOrUpdateScript(tempRoot, relativePath, source, explicitGuid);
                string producedSource = ReadTextFile(result.ScriptPath);
                string producedMeta = ReadTextFile(result.MetaPath);
                string guid = ReadMetaGuid(result.MetaPath);
                if (IsAssemblyDefinitionPath(relativePath))
                {
                    (string importerName, string metaContent) = AssetTools.BuildMetaContent(relativePath, guid);
                    return (producedSource, metaContent, guid, importerName);
                }

                return (producedSource, producedMeta, guid, "MonoImporter");
            }
            catch (Exception error) when (
                error is IOException || error is UnauthorizedAccessException || error is ArgumentException)
            {
                throw new McpError.InvalidRequest("failed to author '" + relativePath + "': " + error.Message);
            }
            finally
            {
                TryDeleteDirectory(tempRoot);
            }
        }

        private static JsonObject BuildOperation(
            string toolName,
            string relativePath,
            string before,
            string after,
            JsonNode arguments)
        {
            JsonObject operation = new JsonObject
            {
                ["tool"] = toolName,
                ["path"] = relativePath,
                ["encoding"] = "utf-8",
                ["before"] = before,
                ["after"] = after,
            };
            string? requestedProject = ProjectAccess.OptionalString(arguments, "projectPath");
            if (requestedProject != null)
            {
                operation["projectPath"] = requestedProject;
            }

            return operation;
        }

        private static JsonObject ApplyHeldOperation(McpHost host, string toolName, JsonObject operation)
        {
            string root = ProjectAccess.ResolveRoot(host, operation, toolName);
            if (operation["path"] is not JsonValue pathValue
                || !pathValue.TryGetValue(out string? relative)
                || string.IsNullOrWhiteSpace(relative))
            {
                throw new McpError.InvalidParams(toolName + " recorded an operation without a path");
            }

            if (operation["after"] is not JsonValue afterValue || !afterValue.TryGetValue(out string? after))
            {
                throw new McpError.InvalidParams(toolName + " recorded an operation without its after text");
            }

            string targetFile = ProjectAccess.ResolveFile(root, relative, toolName);
            if (after.Length == 0)
            {
                DeleteFile(targetFile);
                return operation;
            }

            WriteTextFile(targetFile, after);
            return operation;
        }

        private static string ValidateScriptPath(string root, JsonNode arguments, string propertyName, string toolName)
        {
            string? rawPath = ProjectAccess.OptionalString(arguments, propertyName);
            if (string.IsNullOrWhiteSpace(rawPath))
            {
                throw new McpError.InvalidParams(toolName + " requires a non-empty '" + propertyName + "' argument");
            }

            string trimmed = rawPath!.Trim();
            if (Path.IsPathRooted(trimmed) || trimmed.StartsWith('/') || trimmed.StartsWith('\\'))
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed for '" + rawPath + "': path must be project-relative under Assets/, not an absolute path");
            }

            string normalized = trimmed.Replace('\\', '/');
            string[] segments = normalized.Split('/');
            foreach (string segment in segments)
            {
                if (segment.Length == 0 || string.Equals(segment, ".", StringComparison.Ordinal) || string.Equals(segment, "..", StringComparison.Ordinal))
                {
                    throw new McpError.InvalidRequest(
                        toolName + " failed for '" + rawPath + "': path must not contain empty, '.', or '..' traversal segments");
                }
            }

            if (!normalized.StartsWith(AssetsPrefix, StringComparison.Ordinal) || normalized.Length <= AssetsPrefix.Length)
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed for '" + rawPath + "': path must reside inside Assets/");
            }

            if (normalized.EndsWith(MetaExtension, StringComparison.OrdinalIgnoreCase))
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed for '" + rawPath + "': target path must name a script rather than a .meta sidecar");
            }

            if (!IsScriptFilePath(normalized))
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed for '" + rawPath + "': path must name a .cs, .asmdef or .asmref file");
            }

            string assetsRoot = Path.GetFullPath(Path.Combine(root, "Assets"));
            string candidate = ProjectAccess.ResolveFile(root, normalized, toolName);
            if (!AuditStore.IsPathInsideDirectory(candidate, assetsRoot)
                || string.Equals(
                    Path.TrimEndingDirectorySeparator(candidate),
                    Path.TrimEndingDirectorySeparator(assetsRoot),
                    StringComparison.Ordinal))
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed for '" + rawPath + "': path escapes Assets/");
            }

            return normalized;
        }

        private static bool IsScriptFilePath(string relativePath)
        {
            string extension = Path.GetExtension(relativePath);
            return string.Equals(extension, ".cs", StringComparison.OrdinalIgnoreCase)
                || IsAssemblyDefinitionPath(relativePath);
        }

        private static bool IsAssemblyDefinitionPath(string relativePath)
        {
            string extension = Path.GetExtension(relativePath);
            return string.Equals(extension, ".asmdef", StringComparison.OrdinalIgnoreCase)
                || string.Equals(extension, ".asmref", StringComparison.OrdinalIgnoreCase);
        }

        private static string RequireText(JsonNode arguments, string relativePath, string toolName)
        {
            if (arguments is not JsonObject obj
                || obj["text"] is not JsonValue textValue
                || !textValue.TryGetValue(out string? text)
                || text == null)
            {
                throw new McpError.InvalidParams(
                    toolName + " failed for '" + relativePath + "': 'text' must be a UTF-8 string");
            }

            return text;
        }

        private static string? ResolveExplicitGuid(JsonNode arguments, string relativePath, string toolName)
        {
            if (arguments is not JsonObject obj || !obj.ContainsKey("guid") || obj["guid"] == null)
            {
                return null;
            }

            if (obj["guid"] is not JsonValue guidValue
                || !guidValue.TryGetValue(out string? explicitGuid)
                || string.IsNullOrWhiteSpace(explicitGuid))
            {
                throw new McpError.InvalidParams(
                    toolName + " failed for '" + relativePath + "': 'guid' must be a 32-character lowercase hexadecimal string");
            }

            string candidate = explicitGuid.Trim();
            if (!IsValidLowerHexGuid(candidate))
            {
                throw new McpError.InvalidParams(
                    toolName + " failed for '" + relativePath + "': invalid guid '" + candidate + "' (expected 32 lowercase hexadecimal characters)");
            }

            return candidate;
        }

        private static string ReadMetaGuid(string metaFile)
        {
            if (!File.Exists(metaFile))
            {
                return string.Empty;
            }

            string guid = AssemblyDiscovery.TryReadGuidFromMetaFile(metaFile);
            return IsValidLowerHexGuid(guid) ? guid : string.Empty;
        }

        private static bool IsValidLowerHexGuid(string guid)
        {
            if (guid.Length != GuidHexLength)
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

        private static string ReadTextFile(string path)
        {
            try
            {
                return File.ReadAllText(path);
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                throw new McpError.Io(error);
            }
        }

        private static void WriteTextFile(string targetFile, string content)
        {
            try
            {
                string? directory = Path.GetDirectoryName(targetFile);
                if (!string.IsNullOrEmpty(directory))
                {
                    Directory.CreateDirectory(directory);
                }

                File.WriteAllText(targetFile, content);
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                throw new McpError.Io(error);
            }
        }

        private static void DeleteFile(string targetFile)
        {
            try
            {
                if (File.Exists(targetFile))
                {
                    File.Delete(targetFile);
                }
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                throw new McpError.Io(error);
            }
        }

        private static void TryDeleteDirectory(string directory)
        {
            try
            {
                if (Directory.Exists(directory))
                {
                    Directory.Delete(directory, true);
                }
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
            }
        }
    }
}
