using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Scripting;

namespace Unitas.Editor.Mcp
{
    public static class PrefabTools
    {
        public const string AttachOrigin = "unitas://prefab/attach";

        private const string ToolName = "prefab.attach_component";
        private const string MetaExtension = ".meta";
        private const string TempPrefix = "unitas-prefab-";

        public static void Register(McpHost host, ChangeSetStore store)
        {
            ArgumentNullException.ThrowIfNull(host);
            ArgumentNullException.ThrowIfNull(store);

            host.RegisterTool(
                new ToolDefinition(
                    ToolName,
                    "Attach a script component to a prefab GameObject and record the edit in the agent change set",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["projectPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["prefabPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["scriptPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["targetObjectName"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["fields"] = new JsonObject
                            {
                                ["type"] = "object",
                            },
                        },
                        ["required"] = new JsonArray("prefabPath", "scriptPath"),
                    },
                    Scope.EditContent),
                arguments => HandleAttach(host, store, arguments));

            store.RegisterApplier(ToolName, operation => ApplyHeldAttach(host, operation));
        }

        private static ToolOutput HandleAttach(McpHost host, ChangeSetStore store, JsonNode arguments)
        {
            string root = ProjectAccess.ResolveRoot(host, arguments, ToolName);
            string prefabRelativePath = ValidateAndNormalizePrefabPath(root, arguments);
            string scriptArgument = RequireScriptArgument(arguments);
            string? targetObjectName = ProjectAccess.OptionalString(arguments, "targetObjectName");
            IReadOnlyDictionary<string, string>? fields = ReadSerializedFields(arguments);

            string sessionId = host.CurrentSessionId
                ?? throw new McpError.InvalidRequest(ToolName + " requires an active MCP session");
            host.RequireScope(sessionId, Scope.EditContent);
            store.EnsureAgentWritesAllowed(ToolName, arguments);

            string prefabFile = ProjectAccess.ResolveFile(root, prefabRelativePath, ToolName);
            if (!File.Exists(prefabFile))
            {
                throw new McpError.InvalidRequest(
                    ToolName + " failed for '" + prefabRelativePath + "': the prefab file does not exist");
            }

            string before = ReadTextFile(prefabFile);
            string after;
            PrefabComponentAttachment attachment;
            string tempFile = Path.Combine(
                Path.GetTempPath(),
                TempPrefix + Guid.NewGuid().ToString("N") + ".prefab");
            try
            {
                // The bridge writes the prefab in place: run it against a temp
                // copy so the project stays byte-identical until approval.
                File.Copy(prefabFile, tempFile);
                attachment = AttachToTempCopy(root, tempFile, scriptArgument, targetObjectName, fields);
                after = ReadTextFile(tempFile);
            }
            finally
            {
                TryDelete(tempFile);
            }

            JsonObject operation = new JsonObject
            {
                ["tool"] = ToolName,
                ["path"] = prefabRelativePath,
                ["encoding"] = "utf-8",
                ["before"] = before,
                ["after"] = after,
            };
            string? requestedProject = ProjectAccess.OptionalString(arguments, "projectPath");
            if (requestedProject != null)
            {
                operation["projectPath"] = requestedProject;
            }

            string author = host.GetSessionIdentity(sessionId).Agent;
            ChangeSet set = store.Hold(author, operation);
            bool staged = store.PolicyForArguments(arguments).RequireApproval;

            JsonObject payload = new JsonObject
            {
                ["status"] = staged ? "pending-review" : "attached",
                ["prefabPath"] = prefabRelativePath,
                ["scriptPath"] = RelativeScriptPath(root, attachment.ScriptPath),
                ["guid"] = attachment.ScriptGuid,
                ["objectPath"] = attachment.ObjectPath,
                ["changeId"] = set.Id,
                ["changeSet"] = set.ToValue(),
            };
            return ToolOutput.Untrusted(AttachOrigin, payload).WithAffectedIdentities(set.Id);
        }

        private static PrefabComponentAttachment AttachToTempCopy(
            string root,
            string tempFile,
            string scriptArgument,
            string? targetObjectName,
            IReadOnlyDictionary<string, string>? fields)
        {
            try
            {
                return CodeLoop.AttachComponentToPrefab(
                    root,
                    tempFile,
                    scriptArgument,
                    targetObjectName,
                    fields);
            }
            catch (McpError)
            {
                throw;
            }
            catch (InvalidOperationException error)
            {
                throw new McpError.InvalidRequest(ToolName + " failed: " + error.Message);
            }
            catch (FileNotFoundException error)
            {
                throw new McpError.InvalidRequest(ToolName + " failed: " + error.Message);
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                throw new McpError.Io(error);
            }
        }

        private static string ValidateAndNormalizePrefabPath(string root, JsonNode arguments)
        {
            string? rawPath = ProjectAccess.OptionalString(arguments, "prefabPath");
            if (string.IsNullOrWhiteSpace(rawPath))
            {
                throw new McpError.InvalidParams(ToolName + " requires a non-empty 'prefabPath' argument");
            }

            string trimmed = rawPath!.Trim();
            if (Path.IsPathRooted(trimmed) || trimmed.StartsWith('/') || trimmed.StartsWith('\\'))
            {
                throw new McpError.InvalidRequest(
                    ToolName + " failed for '" + rawPath + "': path must be project-relative, not an absolute path");
            }

            string normalized = trimmed.Replace('\\', '/');
            string[] segments = normalized.Split('/');
            foreach (string segment in segments)
            {
                if (segment.Length == 0 || string.Equals(segment, ".", StringComparison.Ordinal) || string.Equals(segment, "..", StringComparison.Ordinal))
                {
                    throw new McpError.InvalidRequest(
                        ToolName + " failed for '" + rawPath + "': path must not contain empty, '.', or '..' traversal segments");
                }
            }

            if (normalized.EndsWith(MetaExtension, StringComparison.OrdinalIgnoreCase))
            {
                throw new McpError.InvalidRequest(
                    ToolName + " failed for '" + rawPath + "': target path must name a prefab file rather than a .meta sidecar");
            }

            // ResolveFile refuses every path that leaves the project root.
            ProjectAccess.ResolveFile(root, normalized, ToolName);
            return normalized;
        }

        private static string RequireScriptArgument(JsonNode arguments)
        {
            string? scriptPath = ProjectAccess.OptionalString(arguments, "scriptPath");
            if (string.IsNullOrWhiteSpace(scriptPath))
            {
                throw new McpError.InvalidParams(ToolName + " requires a non-empty 'scriptPath' argument");
            }

            return scriptPath!.Trim();
        }

        private static Dictionary<string, string>? ReadSerializedFields(JsonNode arguments)
        {
            if (arguments is not JsonObject obj || !obj.ContainsKey("fields") || obj["fields"] == null)
            {
                return null;
            }

            if (obj["fields"] is not JsonObject fieldsObject)
            {
                throw new McpError.InvalidParams(ToolName + " requires 'fields' to be an object of serialized field values");
            }

            Dictionary<string, string> fields = new Dictionary<string, string>(StringComparer.Ordinal);
            foreach (KeyValuePair<string, JsonNode?> entry in fieldsObject)
            {
                if (string.IsNullOrWhiteSpace(entry.Key))
                {
                    continue;
                }

                fields[entry.Key.Trim()] = ReadFieldValue(entry.Key, entry.Value);
            }

            return fields;
        }

        private static string ReadFieldValue(string key, JsonNode? value)
        {
            if (value is JsonValue jsonValue)
            {
                if (jsonValue.TryGetValue(out string? text))
                {
                    return text ?? string.Empty;
                }

                if (jsonValue.TryGetValue(out double number))
                {
                    return number.ToString("R", CultureInfo.InvariantCulture);
                }

                if (jsonValue.TryGetValue(out bool flag))
                {
                    return flag ? "true" : "false";
                }
            }

            throw new McpError.InvalidParams(
                ToolName + " requires serialized field '" + key + "' to be a string, number, or boolean");
        }

        private static string RelativeScriptPath(string root, string scriptPath)
        {
            if (string.IsNullOrWhiteSpace(scriptPath))
            {
                return scriptPath;
            }

            try
            {
                string full = Path.GetFullPath(scriptPath);
                string fullRoot = Path.GetFullPath(root);
                if (full.StartsWith(fullRoot + Path.DirectorySeparatorChar, StringComparison.Ordinal))
                {
                    return full.Substring(fullRoot.Length + 1).Replace(Path.DirectorySeparatorChar, '/');
                }

                return scriptPath;
            }
            catch (Exception error) when (error is ArgumentException || error is NotSupportedException)
            {
                return scriptPath;
            }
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

        private static void TryDelete(string path)
        {
            try
            {
                if (File.Exists(path))
                {
                    File.Delete(path);
                }
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
            }
        }

        private static JsonObject ApplyHeldAttach(McpHost host, JsonObject operation)
        {
            string root = ProjectAccess.ResolveRoot(host, operation, ToolName);
            if (operation["path"] is not JsonValue pathValue
                || !pathValue.TryGetValue(out string? relative)
                || string.IsNullOrWhiteSpace(relative))
            {
                throw new McpError.InvalidParams(ToolName + " recorded an operation without a path");
            }

            if (operation["after"] is not JsonValue afterValue || !afterValue.TryGetValue(out string? after))
            {
                throw new McpError.InvalidParams(ToolName + " recorded an operation without its after text");
            }

            string targetFile = ProjectAccess.ResolveFile(root, relative, ToolName);
            try
            {
                string? directory = Path.GetDirectoryName(targetFile);
                if (!string.IsNullOrEmpty(directory))
                {
                    Directory.CreateDirectory(directory);
                }

                File.WriteAllText(targetFile, after);
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                throw new McpError.Io(error);
            }

            return operation;
        }
    }
}
