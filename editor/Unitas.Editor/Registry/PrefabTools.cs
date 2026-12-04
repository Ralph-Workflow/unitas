using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Editor.Scene;
using Unitas.Scripting;

namespace Unitas.Editor.Mcp
{
    public static class PrefabTools
    {
        public const string AttachOrigin = "unitas://prefab/attach";
        public const string InstanceOrigin = "unitas://prefab/instance";

        private const string ToolName = "prefab.attach_component";
        private const string InstantiateTool = "prefab.instantiate";
        private const string ListTool = "prefab.overrides.list";
        private const string RevertTool = "prefab.overrides.revert";
        private const string ApplyTool = "prefab.apply";
        private const string MetaExtension = ".meta";
        private const string TempPrefix = "unitas-prefab-";
        private const string PrefabExtension = ".prefab";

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

            host.RegisterTool(
                new ToolDefinition(
                    InstantiateTool,
                    "Place a prefab into the open scene as a prefab instance and record the edit in the agent change set",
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
                                ["description"] = "The project-relative path of the prefab asset to place.",
                            },
                            ["parentFileId"] = new JsonObject
                            {
                                ["type"] = "integer",
                                ["description"] = "The file id of the object the instance hangs under; zero places it at the scene root.",
                            },
                            ["name"] = new JsonObject
                            {
                                ["type"] = "string",
                                ["description"] = "The name of the instance; the prefab name when it is not given.",
                            },
                            ["position"] = new JsonObject
                            {
                                ["type"] = "array",
                                ["items"] = new JsonObject
                                {
                                    ["type"] = "number",
                                },
                                ["description"] = "The local position of the instance as three numbers.",
                            },
                            ["expected_revision"] = new JsonObject
                            {
                                ["type"] = "integer",
                                ["description"] = "The revision the edit was based on. A stale revision returns a conflict and changes nothing.",
                            },
                        },
                        ["required"] = new JsonArray("prefabPath"),
                    },
                    Scope.EditContent),
                arguments => HandleInstantiate(host, store, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    ListTool,
                    "Report the overrides a prefab instance holds over its source, with the source value and the instance value",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["projectPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["fileId"] = new JsonObject
                            {
                                ["type"] = "integer",
                                ["description"] = "The file id of the prefab instance.",
                            },
                        },
                        ["required"] = new JsonArray("fileId"),
                    },
                    Scope.ReadProject),
                arguments => HandleList(host, store, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    RevertTool,
                    "Remove selected overrides from a prefab instance and record the edit in the agent change set",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["projectPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["fileId"] = new JsonObject
                            {
                                ["type"] = "integer",
                                ["description"] = "The file id of the prefab instance.",
                            },
                            ["paths"] = new JsonObject
                            {
                                ["type"] = "array",
                                ["items"] = new JsonObject
                                {
                                    ["type"] = "string",
                                },
                                ["description"] = "The override paths to revert; every override when it is not given.",
                            },
                            ["expected_revision"] = new JsonObject
                            {
                                ["type"] = "integer",
                                ["description"] = "The revision the edit was based on. A stale revision returns a conflict and changes nothing.",
                            },
                        },
                        ["required"] = new JsonArray("fileId"),
                    },
                    Scope.EditContent),
                arguments => HandleRevert(host, store, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    ApplyTool,
                    "Write the selected overrides of a prefab instance into its source prefab and record the edit in the agent change set",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["projectPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["fileId"] = new JsonObject
                            {
                                ["type"] = "integer",
                                ["description"] = "The file id of the prefab instance.",
                            },
                            ["paths"] = new JsonObject
                            {
                                ["type"] = "array",
                                ["items"] = new JsonObject
                                {
                                    ["type"] = "string",
                                },
                                ["description"] = "The override paths to apply; every override when it is not given.",
                            },
                            ["expected_revision"] = new JsonObject
                            {
                                ["type"] = "integer",
                                ["description"] = "The revision the edit was based on. A stale revision returns a conflict and changes nothing.",
                            },
                        },
                        ["required"] = new JsonArray("fileId"),
                    },
                    Scope.EditContent),
                arguments => HandleApply(host, store, arguments));

            store.RegisterApplier(ToolName, operation => ApplyHeldAttach(host, operation));
            store.RegisterApplier(InstantiateTool, operation => ApplyHeldInstantiate(host, operation));
            store.RegisterApplier(RevertTool, operation => ApplyHeldRevert(host, operation));
            store.RegisterApplier(ApplyTool, operation => ApplyHeldApply(host, operation));

            store.RegisterRestorer(InstantiateTool, operation => RestoreHeldScene(operation, InstantiateTool));
            store.RegisterRestorer(RevertTool, operation => RestoreHeldScene(operation, RevertTool));
            store.RegisterRestorer(ApplyTool, operation => RestoreHeldScene(operation, ApplyTool));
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

        private static ToolOutput HandleInstantiate(McpHost host, ChangeSetStore store, JsonNode arguments)
        {
            string root = ProjectAccess.ResolveRoot(host, arguments, InstantiateTool);
            string prefabRelativePath = RequirePrefabPath(arguments, InstantiateTool);
            string prefabFile = ProjectAccess.ResolveFile(root, prefabRelativePath, InstantiateTool);
            if (!File.Exists(prefabFile))
            {
                throw new McpError.InvalidRequest(
                    InstantiateTool + " failed for '" + prefabRelativePath
                        + "': the prefab does not exist, so the instance would be a broken relationship to a missing source");
            }

            string assetsDirectory = Path.GetFullPath(Path.Combine(root, "Assets"));
            if (Directory.Exists(assetsDirectory)
                && !Path.GetFullPath(prefabFile).StartsWith(
                    assetsDirectory + Path.DirectorySeparatorChar, StringComparison.Ordinal))
            {
                throw new McpError.InvalidRequest(
                    InstantiateTool + " failed for '" + prefabRelativePath
                        + "': the prefab is outside the project's Assets folder, so the instance would be a broken relationship to a source the engine cannot resolve");
            }

            store.EnsureAgentWritesAllowed(InstantiateTool, arguments);
            OpenSceneView scene = CurrentScene(host, root, arguments, InstantiateTool);
            ToolOutput? refusal = RefusalFor(scene, arguments, InstantiateTool);
            if (refusal != null)
            {
                return refusal;
            }

            PrefabSource source = ReadPrefabSource(prefabRelativePath, prefabFile, InstantiateTool);
            long parentFileId = OptionalLong(arguments, "parentFileId");
            long parentTransformFileId = parentFileId == 0
                ? 0
                : TransformFileIdOf(scene.Document, parentFileId, InstantiateTool);
            string? name = ProjectAccess.OptionalString(arguments, "name");
            double[]? position = ReadPosition(arguments, InstantiateTool);

            string sceneText = scene.Document.Save();
            long firstFileId = NextFreeFileId(sceneText);
            PrefabInstanceSet instance = PrefabInstanceBuilder.Build(
                source.Documents,
                source.Guid,
                source.MainObjectFileId,
                firstFileId + source.Documents.Count,
                firstFileId,
                parentTransformFileId,
                name,
                position);

            JsonObject operation = new JsonObject
            {
                ["tool"] = InstantiateTool,
                ["scene"] = scene.RelativePath,
                ["sceneFile"] = scene.FullPath,
                ["prefabPath"] = prefabRelativePath,
                ["fileId"] = instance.InstanceFileId,
                ["gameObjectFileId"] = instance.RootGameObjectFileId,
                ["name"] = name ?? string.Empty,
                ["parentFileId"] = parentFileId,
                ["positionX"] = PositionText(position, 0),
                ["positionY"] = PositionText(position, 1),
                ["positionZ"] = PositionText(position, 2),
                ["before"] = string.Empty,
                ["after"] = name ?? string.Empty,
            };
            ChangeSet set = HoldChange(host, store, operation, InstantiateTool, arguments);
            if (store.PolicyForArguments(arguments).RequireApproval)
            {
                return ToolOutput.Untrusted(InstanceOrigin, PendingPayload(scene, set, new JsonObject
                {
                    ["fileId"] = instance.InstanceFileId,
                    ["gameObjectFileId"] = instance.RootGameObjectFileId,
                    ["prefabPath"] = prefabRelativePath,
                })).WithAffectedIdentities(set.Id);
            }

            JsonObject payload = new JsonObject
            {
                ["status"] = "applied",
                ["scene"] = scene.RelativePath,
                ["fileId"] = instance.InstanceFileId,
                ["gameObjectFileId"] = instance.RootGameObjectFileId,
                ["prefabPath"] = prefabRelativePath,
                ["sourceGuid"] = source.Guid,
                ["name"] = name ?? string.Empty,
                ["parentFileId"] = parentFileId,
                ["changeId"] = set.Id,
                ["changeSet"] = set.ToValue(),
                ["revision"] = scene.Revision,
            };
            return ToolOutput.Untrusted(InstanceOrigin, payload).WithAffectedIdentities(set.Id);
        }

        private static ToolOutput HandleList(McpHost host, ChangeSetStore store, JsonNode arguments)
        {
            string root = ProjectAccess.ResolveRoot(host, arguments, ListTool);
            OpenSceneView scene = CurrentScene(host, root, arguments, ListTool);
            long fileId = RequireLong(arguments, "fileId", ListTool);

            string sceneText = scene.Document.Save();
            PrefabInstanceDocument instance = RequireInstance(sceneText, fileId, ListTool);
            string sourcePath = RequireSourcePrefab(root, instance.SourceGuid, ListTool);
            string sourceText = ReadTextFile(ProjectAccess.ResolveFile(root, sourcePath, ListTool));

            JsonArray entries = new JsonArray();
            foreach (PrefabOverride entry in PrefabOverrideDiff.Compute(instance, sceneText, sourceText))
            {
                entries.Add(new JsonObject
                {
                    ["kind"] = KindName(entry.Kind),
                    ["path"] = entry.Path,
                    ["targetFileId"] = entry.TargetFileId,
                    ["propertyPath"] = entry.PropertyPath,
                    ["sourceValue"] = entry.SourceValue,
                    ["instanceValue"] = entry.InstanceValue,
                });
            }

            JsonObject payload = new JsonObject
            {
                ["status"] = "ok",
                ["scene"] = scene.RelativePath,
                ["fileId"] = fileId,
                ["sourcePrefab"] = sourcePath,
                ["sourceGuid"] = instance.SourceGuid,
                ["overrides"] = entries,
                ["overrideCount"] = entries.Count,
            };
            return ToolOutput.Untrusted(InstanceOrigin, payload);
        }

        private static ToolOutput HandleRevert(McpHost host, ChangeSetStore store, JsonNode arguments)
        {
            string root = ProjectAccess.ResolveRoot(host, arguments, RevertTool);
            store.EnsureAgentWritesAllowed(RevertTool, arguments);
            OpenSceneView scene = CurrentScene(host, root, arguments, RevertTool);
            ToolOutput? refusal = RefusalFor(scene, arguments, RevertTool);
            if (refusal != null)
            {
                return refusal;
            }

            long fileId = RequireLong(arguments, "fileId", RevertTool);
            string[]? paths = ReadPaths(arguments, RevertTool);
            string sceneText = scene.Document.Save();
            PrefabInstanceDocument instance = RequireInstance(sceneText, fileId, RevertTool);
            string sourcePath = RequireSourcePrefab(root, instance.SourceGuid, RevertTool);
            string sourceText = ReadTextFile(ProjectAccess.ResolveFile(root, sourcePath, RevertTool));
            IReadOnlyList<PrefabOverride> selected = Select(
                PrefabOverrideDiff.Compute(instance, sceneText, sourceText),
                paths);
            if (selected.Count == 0)
            {
                throw new McpError.InvalidRequest(RevertTool + " found no override to revert for " + fileId);
            }

            JsonObject operation = new JsonObject
            {
                ["tool"] = RevertTool,
                ["scene"] = scene.RelativePath,
                ["sceneFile"] = scene.FullPath,
                ["fileId"] = fileId,
                ["sourcePrefab"] = sourcePath,
                ["paths"] = PathsValue(paths),
                ["before"] = DescribeOverrides(selected),
                ["after"] = string.Empty,
            };
            ChangeSet set = HoldChange(host, store, operation, RevertTool, arguments);
            if (store.PolicyForArguments(arguments).RequireApproval)
            {
                return ToolOutput.Untrusted(InstanceOrigin, PendingPayload(scene, set, new JsonObject
                {
                    ["fileId"] = fileId,
                    ["revertedPaths"] = PathValues(selected),
                })).WithAffectedIdentities(set.Id);
            }

            JsonObject payload = new JsonObject
            {
                ["status"] = "applied",
                ["scene"] = scene.RelativePath,
                ["fileId"] = fileId,
                ["sourcePrefab"] = sourcePath,
                ["revertedPaths"] = PathValues(selected),
                ["changeId"] = set.Id,
                ["changeSet"] = set.ToValue(),
                ["revision"] = scene.Revision,
            };
            return ToolOutput.Untrusted(InstanceOrigin, payload).WithAffectedIdentities(set.Id);
        }

        private static ToolOutput HandleApply(McpHost host, ChangeSetStore store, JsonNode arguments)
        {
            string root = ProjectAccess.ResolveRoot(host, arguments, ApplyTool);
            store.EnsureAgentWritesAllowed(ApplyTool, arguments);
            OpenSceneView scene = CurrentScene(host, root, arguments, ApplyTool);
            ToolOutput? refusal = RefusalFor(scene, arguments, ApplyTool);
            if (refusal != null)
            {
                return refusal;
            }

            long fileId = RequireLong(arguments, "fileId", ApplyTool);
            string[]? paths = ReadPaths(arguments, ApplyTool);
            string sceneText = scene.Document.Save();
            PrefabInstanceDocument instance = RequireInstance(sceneText, fileId, ApplyTool);
            string sourcePath = RequireSourcePrefab(root, instance.SourceGuid, ApplyTool);
            string sourceFile = ProjectAccess.ResolveFile(root, sourcePath, ApplyTool);
            string sourceText = ReadTextFile(sourceFile);
            IReadOnlyList<PrefabOverride> selected = Select(
                PrefabOverrideDiff.Compute(instance, sceneText, sourceText),
                paths);
            if (selected.Count == 0)
            {
                throw new McpError.InvalidRequest(ApplyTool + " found no override to apply for " + fileId);
            }

            string after = ApplyToSource(sourceText, sourceFile, selected);
            JsonObject operation = new JsonObject
            {
                ["tool"] = ApplyTool,
                ["scene"] = scene.RelativePath,
                ["sceneFile"] = scene.FullPath,
                ["fileId"] = fileId,
                ["sourcePrefab"] = sourcePath,
                ["path"] = sourcePath,
                ["encoding"] = "utf-8",
                ["paths"] = PathsValue(paths),
                ["before"] = sourceText,
                ["after"] = after,
            };
            ChangeSet set = HoldChange(host, store, operation, ApplyTool, arguments);
            if (store.PolicyForArguments(arguments).RequireApproval)
            {
                return ToolOutput.Untrusted(InstanceOrigin, PendingPayload(scene, set, new JsonObject
                {
                    ["fileId"] = fileId,
                    ["sourcePrefab"] = sourcePath,
                    ["appliedPaths"] = PathValues(selected),
                })).WithAffectedIdentities(set.Id);
            }

            JsonObject payload = new JsonObject
            {
                ["status"] = "applied",
                ["scene"] = scene.RelativePath,
                ["fileId"] = fileId,
                ["sourcePrefab"] = sourcePath,
                ["appliedPaths"] = PathValues(selected),
                ["siblingInstances"] = "the source prefab " + sourcePath
                    + " changed; the other instances of it observe the change on next load",
                ["changeId"] = set.Id,
                ["changeSet"] = set.ToValue(),
                ["revision"] = scene.Revision,
            };
            return ToolOutput.Untrusted(InstanceOrigin, payload).WithAffectedIdentities(set.Id);
        }

        // The held instantiate lands the document set in the scene the editor has open.
        private static JsonObject ApplyHeldInstantiate(McpHost host, JsonObject operation)
        {
            string root = ProjectAccess.ResolveRoot(host, operation, InstantiateTool);
            string relative = RecordedText(operation, "scene", InstantiateTool);
            string fullPath = RecordedText(operation, "sceneFile", InstantiateTool);
            SceneDocument document = OpenDocument(fullPath, InstantiateTool);
            string prefabRelativePath = RecordedText(operation, "prefabPath", InstantiateTool);
            PrefabSource source = ReadPrefabSource(
                prefabRelativePath,
                ProjectAccess.ResolveFile(root, prefabRelativePath, InstantiateTool),
                InstantiateTool);

            long parentFileId = RecordedLong(operation, "parentFileId", InstantiateTool);
            long parentTransformFileId = parentFileId == 0
                ? 0
                : TransformFileIdOf(document, parentFileId, InstantiateTool);
            string? name = RecordedOptionalText(operation, "name");
            double[]? position = RecordedPosition(operation);

            string sceneText = document.Save();
            long instanceFileId = RecordedLong(operation, "fileId", InstantiateTool);
            RefuseTakenFileIds(sceneText, instanceFileId - source.Documents.Count, instanceFileId);

            PrefabInstanceSet instance = PrefabInstanceBuilder.Build(
                source.Documents,
                source.Guid,
                source.MainObjectFileId,
                instanceFileId,
                instanceFileId - source.Documents.Count,
                parentTransformFileId,
                name,
                position);
            string after = PrefabOverrideDiff.AppendDocument(sceneText, instance.Text);
            document.Restore(after);
            operation["sceneBefore"] = sceneText;
            operation["sceneAfter"] = after;
            RecordPrefabEdit(fullPath, sceneText, after, operation, InstantiateTool, null);
            return new JsonObject();
        }

        private static void RefuseTakenFileIds(string sceneText, long firstObjectFileId, long instanceFileId)
        {
            IReadOnlyList<PrefabDocument> sceneDocuments = PrefabOverrideDiff.Split(sceneText);
            List<string> taken = new List<string>();
            for (long candidate = firstObjectFileId; candidate <= instanceFileId; candidate++)
            {
                if (PrefabOverrideDiff.Find(sceneDocuments, candidate) != null)
                {
                    taken.Add(candidate.ToString(CultureInfo.InvariantCulture));
                }
            }

            if (taken.Count == 0)
            {
                return;
            }

            throw new McpError.InvalidRequest(
                InstantiateTool + " cannot place the instance: the file id " + string.Join(", ", taken)
                    + (taken.Count == 1 ? " is" : " are") + " taken since the change was held");
        }

        // The held revert removes the selected overrides from the instance documents.
        private static JsonObject ApplyHeldRevert(McpHost host, JsonObject operation)
        {
            string root = ProjectAccess.ResolveRoot(host, operation, RevertTool);
            string fullPath = RecordedText(operation, "sceneFile", RevertTool);
            SceneDocument document = OpenDocument(fullPath, RevertTool);
            string sourcePath = RecordedText(operation, "sourcePrefab", RevertTool);
            string sourceText = ReadTextFile(ProjectAccess.ResolveFile(root, sourcePath, RevertTool));
            long fileId = RecordedLong(operation, "fileId", RevertTool);
            string before = document.Save();
            RevertOverrides(document, fileId, RecordedPaths(operation), sourceText);
            string after = document.Save();
            operation["sceneBefore"] = before;
            operation["sceneAfter"] = after;
            RecordPrefabEdit(fullPath, before, after, operation, RevertTool, null);
            return new JsonObject();
        }

        // The held apply writes the source prefab and clears the applied overrides on the instance.
        private static JsonObject ApplyHeldApply(McpHost host, JsonObject operation)
        {
            string root = ProjectAccess.ResolveRoot(host, operation, ApplyTool);
            string fullPath = RecordedText(operation, "sceneFile", ApplyTool);
            SceneDocument document = OpenDocument(fullPath, ApplyTool);
            string sourcePath = RecordedText(operation, "sourcePrefab", ApplyTool);
            string sourceFile = ProjectAccess.ResolveFile(root, sourcePath, ApplyTool);
            long fileId = RecordedLong(operation, "fileId", ApplyTool);

            string sceneText = document.Save();
            PrefabInstanceDocument instance = RequireInstance(sceneText, fileId, ApplyTool);
            string sourceText = ReadTextFile(sourceFile);
            IReadOnlyList<PrefabOverride> selected = Select(
                PrefabOverrideDiff.Compute(instance, sceneText, sourceText),
                RecordedPaths(operation));
            if (selected.Count == 0)
            {
                throw new McpError.InvalidRequest(ApplyTool + " found no override to apply for " + fileId);
            }

            string after = ApplyToSource(sourceText, sourceFile, selected);
            WriteTextFile(sourceFile, after);
            operation["before"] = sourceText;
            operation["after"] = after;
            ClearOverrides(document, fileId, selected);
            string sceneAfter = document.Save();
            operation["sceneBefore"] = sceneText;
            operation["sceneAfter"] = sceneAfter;
            RecordPrefabEdit(
                fullPath,
                sceneText,
                sceneAfter,
                operation,
                ApplyTool,
                new SceneFileEdit(sourceFile, sourceText, after));
            return new JsonObject();
        }

        // The prefab edit lands in the undo history of the open scene and advances
        // its revision, so the editor undoes it like any other scene edit.
        private static void RecordPrefabEdit(
            string fullPath,
            string before,
            string after,
            JsonObject operation,
            string toolName,
            SceneFileEdit? fileEdit)
        {
            SceneOp forward = SceneOp.SetProperty(0, string.Empty, string.Empty).WithSnapshot(after);
            SceneOp inverse = SceneOp.SetProperty(0, string.Empty, string.Empty).WithSnapshot(before);
            if (fileEdit != null)
            {
                forward = forward.WithFileEdit(fileEdit);
                inverse = inverse.WithFileEdit(fileEdit.Flipped());
            }

            if (!SceneTools.RecordSceneEdit(
                    fullPath,
                    forward,
                    inverse,
                    RecordedOptionalText(operation, "actor"),
                    RecordedOptionalText(operation, "sessionId"),
                    toolName))
            {
                throw new McpError.InvalidRequest(
                    toolName + " cannot record the edit: the scene is not open in the editor");
            }
        }

        private static string RestoreHeldScene(JsonObject operation, string toolName)
        {
            string fullPath = RecordedText(operation, "sceneFile", toolName);
            string scenePath = RecordedText(operation, "scene", toolName);
            string before = RecordedOptionalText(operation, "sceneBefore");
            string after = RecordedOptionalText(operation, "sceneAfter");
            if (before.Length == 0 || after.Length == 0)
            {
                return string.Empty;
            }

            SceneDocument document = OpenDocument(fullPath, toolName);
            string current = document.Save();
            if (current == before)
            {
                return scenePath;
            }

            if (current != after)
            {
                throw new McpError.InvalidRequest(
                    toolName + " cannot restore the scene: the scene changed since the change landed");
            }

            try
            {
                document.Restore(before);
            }
            catch (SceneParseException error)
            {
                throw new McpError.InvalidRequest(
                    toolName + " cannot restore the scene: " + error.Message);
            }

            RestoreSceneFile(fullPath, before, after);
            return scenePath;
        }

        private static void RestoreSceneFile(string fullPath, string before, string after)
        {
            if (!File.Exists(fullPath))
            {
                return;
            }

            if (ReadTextFile(fullPath) == after)
            {
                WriteTextFile(fullPath, before);
            }
        }

        private static JsonArray RevertOverrides(SceneDocument document, long fileId, string[]? paths, string sourceText)
        {
            string sceneText = document.Save();
            PrefabInstanceDocument instance = RequireInstance(sceneText, fileId, RevertTool);
            IReadOnlyList<PrefabOverride> selected = Select(
                PrefabOverrideDiff.Compute(instance, sceneText, sourceText),
                paths);
            if (selected.Count == 0)
            {
                throw new McpError.InvalidRequest(RevertTool + " found no override to revert for " + fileId);
            }

            foreach (PrefabOverride entry in selected)
            {
                if (entry.Kind == PrefabOverrideKind.Property)
                {
                    RestoreInstanceValue(document, sceneText, entry);
                }
            }

            RemoveOverrides(instance, selected);
            string text = document.Save();
            foreach (PrefabOverride entry in selected)
            {
                if (entry.Kind == PrefabOverrideKind.AddedComponent)
                {
                    text = RemoveComponentDocument(text, entry.AddedFileId);
                }
                else if (entry.Kind == PrefabOverrideKind.AddedChild)
                {
                    text = RemoveObjectDocuments(text, entry.AddedFileId);
                }
            }

            document.Restore(PrefabOverrideDiff.ReplaceDocument(text, fileId, instance.Render()));
            return PathValues(selected);
        }

        private static void ClearOverrides(SceneDocument document, long fileId, IReadOnlyList<PrefabOverride> selected)
        {
            string sceneText = document.Save();
            PrefabInstanceDocument instance = RequireInstance(sceneText, fileId, ApplyTool);
            RemoveOverrides(instance, selected);
            document.Restore(PrefabOverrideDiff.ReplaceDocument(document.Save(), fileId, instance.Render()));
        }

        private static void RemoveOverrides(PrefabInstanceDocument instance, IReadOnlyList<PrefabOverride> selected)
        {
            foreach (PrefabOverride entry in selected)
            {
                switch (entry.Kind)
                {
                    case PrefabOverrideKind.Property:
                        instance.Modifications.RemoveAll(modification =>
                            modification.TargetFileId == entry.TargetFileId
                            && string.Equals(modification.PropertyPath, entry.PropertyPath, StringComparison.Ordinal));
                        break;
                    case PrefabOverrideKind.RemovedSourceComponent:
                        instance.RemovedComponents.RemoveAll(reference => reference.FileId == entry.TargetFileId);
                        break;
                    case PrefabOverrideKind.RemovedSourceChild:
                        instance.RemovedGameObjects.RemoveAll(reference => reference.FileId == entry.TargetFileId);
                        break;
                    case PrefabOverrideKind.AddedComponent:
                        instance.AddedComponents.RemoveAll(added => added.AddedFileId == entry.AddedFileId);
                        break;
                    case PrefabOverrideKind.AddedChild:
                        instance.AddedGameObjects.RemoveAll(added => added.AddedFileId == entry.AddedFileId);
                        break;
                    default:
                        break;
                }
            }
        }

        // An added component leaves the instance with the document that holds it.
        private static string RemoveComponentDocument(string text, long componentFileId)
        {
            IReadOnlyList<PrefabDocument> documents = PrefabOverrideDiff.Split(text);
            PrefabDocument? component = PrefabOverrideDiff.Find(documents, componentFileId);
            if (component == null)
            {
                return text;
            }

            string? gameObject = PrefabOverrideDiff.ReadProperty(component, "m_GameObject");
            long ownerFileId = PrefabOverrideDiff.FlowFileId(gameObject ?? string.Empty);
            string without = PrefabOverrideDiff.RemoveDocuments(text, new long[] { componentFileId });
            if (ownerFileId != 0)
            {
                without = PrefabOverrideDiff.RemoveFileIdFromList(without, ownerFileId, "m_Component", componentFileId);
            }

            return without;
        }

        // An added child leaves the instance with the documents of its whole subtree.
        private static string RemoveObjectDocuments(string text, long gameObjectFileId)
        {
            IReadOnlyList<PrefabDocument> documents = PrefabOverrideDiff.Split(text);
            PrefabDocument? gameObject = PrefabOverrideDiff.Find(documents, gameObjectFileId);
            if (gameObject == null)
            {
                return text;
            }

            List<long> removed = new List<long> { gameObjectFileId };
            foreach (long componentFileId in PrefabOverrideDiff.ComponentFileIds(gameObject))
            {
                removed.Add(componentFileId);
            }

            long transformFileId = 0;
            long fatherFileId = 0;
            foreach (PrefabDocument document in documents)
            {
                if (document.ClassId != PrefabOverrideDiff.TransformClassId)
                {
                    continue;
                }

                string? owner = PrefabOverrideDiff.ReadProperty(document, "m_GameObject");
                if (PrefabOverrideDiff.FlowFileId(owner ?? string.Empty) != gameObjectFileId)
                {
                    continue;
                }

                transformFileId = document.FileId;
                string? father = PrefabOverrideDiff.ReadProperty(document, "m_Father");
                fatherFileId = PrefabOverrideDiff.FlowFileId(father ?? string.Empty);
                break;
            }

            if (transformFileId != 0)
            {
                removed.Add(transformFileId);
            }

            string without = PrefabOverrideDiff.RemoveDocuments(text, removed);
            if (fatherFileId != 0 && transformFileId != 0)
            {
                without = PrefabOverrideDiff.RemoveFileIdFromList(without, fatherFileId, "m_Children", transformFileId);
            }

            return without;
        }

        // The instance object takes the source value again when its override is reverted.
        private static void RestoreInstanceValue(SceneDocument document, string sceneText, PrefabOverride entry)
        {
            foreach (PrefabDocument candidate in PrefabOverrideDiff.Split(sceneText))
            {
                string? source = PrefabOverrideDiff.ReadProperty(candidate, "m_CorrespondingSourceObject");
                if (source == null || PrefabOverrideDiff.FlowFileId(source) != entry.TargetFileId)
                {
                    continue;
                }

                try
                {
                    document.Apply(SceneOp.SetProperty(candidate.FileId, entry.PropertyPath, entry.SourceValue));
                }
                catch (SceneParseException error)
                {
                    throw new McpError.InvalidRequest(
                        RevertTool + " cannot revert " + entry.Path + ": " + error.Message);
                }

                return;
            }
        }

        // The source prefab takes the instance values of the applied overrides.
        private static string ApplyToSource(string sourceText, string sourceFile, IReadOnlyList<PrefabOverride> selected)
        {
            SceneDocument source = SceneDocument.Parse(sourceFile, sourceText);
            foreach (PrefabOverride entry in selected)
            {
                if (entry.Kind != PrefabOverrideKind.Property)
                {
                    continue;
                }

                try
                {
                    source.Apply(SceneOp.SetProperty(entry.TargetFileId, entry.PropertyPath, entry.InstanceValue));
                }
                catch (SceneParseException error)
                {
                    throw new McpError.InvalidRequest(
                        ApplyTool + " cannot apply " + entry.Path + ": " + error.Message);
                }
            }

            string text = source.Save();
            foreach (PrefabOverride entry in selected)
            {
                if (entry.Kind == PrefabOverrideKind.RemovedSourceComponent)
                {
                    text = RemoveComponentDocument(text, entry.TargetFileId);
                }
                else if (entry.Kind == PrefabOverrideKind.RemovedSourceChild)
                {
                    text = RemoveObjectDocuments(text, entry.TargetFileId);
                }
                else if (entry.Kind != PrefabOverrideKind.Property)
                {
                    throw new McpError.InvalidRequest(
                        ApplyTool + " cannot write a " + KindName(entry.Kind) + " override into the source prefab");
                }
            }

            return text;
        }

        private static PrefabInstanceDocument RequireInstance(string sceneText, long fileId, string toolName)
        {
            PrefabInstanceDocument? instance = PrefabOverrideDiff.FindInstance(sceneText, fileId);
            if (instance == null)
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed for " + fileId.ToString(CultureInfo.InvariantCulture)
                        + ": the object is not a prefab instance");
            }

            return instance;
        }

        // The source prefab of an instance is the asset that carries its guid.
        private static string RequireSourcePrefab(string root, string guid, string toolName)
        {
            string? path = FindSourcePrefab(root, guid);
            if (path == null)
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed: the source prefab with guid " + guid
                        + " is missing, so the instance keeps a broken relationship to its source");
            }

            return path;
        }

        private static string? FindSourcePrefab(string root, string guid)
        {
            if (string.IsNullOrEmpty(guid))
            {
                return null;
            }

            string assets = Path.Combine(root, "Assets");
            string searchRoot = Directory.Exists(assets) ? assets : root;
            foreach (string meta in Directory.EnumerateFiles(searchRoot, "*" + PrefabExtension + MetaExtension, SearchOption.AllDirectories))
            {
                if (!string.Equals(ReadMetaGuid(meta), guid, StringComparison.Ordinal))
                {
                    continue;
                }

                return Path.GetRelativePath(root, meta)[..^MetaExtension.Length].Replace('\\', '/');
            }

            return null;
        }

        private static string ReadMetaGuid(string metaFile)
        {
            foreach (string line in File.ReadLines(metaFile))
            {
                if (!line.StartsWith("guid:", StringComparison.Ordinal))
                {
                    continue;
                }

                return line["guid:".Length..].Trim();
            }

            return string.Empty;
        }

        private static PrefabSource ReadPrefabSource(string prefabRelativePath, string prefabFile, string toolName)
        {
            string metaFile = prefabFile + MetaExtension;
            if (!File.Exists(metaFile))
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed for '" + prefabRelativePath
                        + "': the prefab has no meta sidecar, so an instance cannot name its source");
            }

            string guid = ReadMetaGuid(metaFile);
            if (guid.Length == 0)
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed for '" + prefabRelativePath + "': the meta sidecar names no guid");
            }

            IReadOnlyList<PrefabDocument> documents = PrefabOverrideDiff.Split(ReadTextFile(prefabFile));

            if (documents.Count == 0)
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed for '" + prefabRelativePath + "': the prefab holds no document");
            }

            return new PrefabSource(guid, 100100000, documents);
        }

        private static SceneDocument OpenDocument(string fullPath, string toolName)
        {
            SceneDocument? document = SceneDocument.Opened(fullPath);
            if (document == null)
            {
                throw new McpError.InvalidRequest(
                    toolName + " cannot reach the open scene document: the scene is not open in the editor");
            }

            return document;
        }

        private static OpenSceneView CurrentScene(McpHost host, string root, JsonNode arguments, string toolName)
        {
            string sessionId = host.CurrentSessionId
                ?? throw new McpError.InvalidRequest(toolName + " requires an active MCP session");
            JsonNode hierarchy;
            try
            {
                hierarchy = host.CallTool(sessionId, "scene.hierarchy", new JsonObject());
            }
            catch (McpError error)
            {
                throw new McpError.InvalidRequest(toolName + " requires an open scene: " + error.Message);
            }

            string relative = hierarchy["content"]?["path"]?.GetValue<string>() ?? string.Empty;
            if (relative.Length == 0)
            {
                throw new McpError.InvalidRequest(toolName + " requires an open scene: call scene.open first");
            }

            string fullPath = ProjectAccess.ResolveFile(root, relative, toolName);
            SceneDocument? document = SceneDocument.Opened(fullPath);
            if (document == null && !string.IsNullOrWhiteSpace(host.ProjectPath))
            {
                string alternate = ProjectAccess.ResolveFile(host.ProjectPath!, relative, toolName);
                document = SceneDocument.Opened(alternate);
                if (document != null)
                {
                    fullPath = alternate;
                }
            }

            if (document == null)
            {
                throw new McpError.InvalidRequest(
                    toolName + " cannot reach the open scene document: the scene is not open in the editor");
            }

            SceneRevision? shared = SceneTools.OpenSceneRevision(fullPath);
            if (shared == null)
            {
                throw new McpError.InvalidRequest(
                    toolName + " cannot reach the open scene: the scene is not open in the editor");
            }

            return new OpenSceneView(relative, fullPath, document, shared);
        }

        // A write that names a revision the scene no longer has is a conflict: it changes nothing.
        private static ToolOutput? RefusalFor(OpenSceneView scene, JsonNode arguments, string toolName)
        {
            long? expected = OptionalRevision(arguments, toolName);
            if (expected == null || expected.Value == scene.Revision)
            {
                return null;
            }

            return ToolOutput.Untrusted(
                InstanceOrigin,
                SceneTools.ConflictPayload(scene.RelativePath, scene.RevisionState, expected.Value, toolName));
        }

        private static ChangeSet HoldChange(McpHost host, ChangeSetStore store, JsonObject operation, string toolName, JsonNode arguments)
        {
            store.EnsureAgentWritesAllowed(toolName, arguments);
            string? requestedProject = ProjectAccess.OptionalString(arguments, "projectPath");
            if (requestedProject != null)
            {
                operation["projectPath"] = requestedProject;
            }

            string sessionId = host.CurrentSessionId
                ?? throw new McpError.InvalidRequest(toolName + " requires an active MCP session");
            SessionIdentity identity = host.GetSessionIdentity(sessionId);
            operation["actor"] = identity.Agent;
            operation["sessionId"] = sessionId;
            return store.Hold(identity.Agent, operation);
        }

        private static JsonObject PendingPayload(OpenSceneView scene, ChangeSet set, JsonObject payload)
        {
            payload["status"] = "pending-review";
            payload["scene"] = scene.RelativePath;
            payload["changeId"] = set.Id;
            payload["changeSet"] = set.ToValue();
            payload["revision"] = scene.Revision;
            return payload;
        }

        private static IReadOnlyList<PrefabOverride> Select(IReadOnlyList<PrefabOverride> overrides, string[]? paths)
        {
            if (paths == null)
            {
                return overrides;
            }

            List<PrefabOverride> selected = new List<PrefabOverride>();
            foreach (PrefabOverride entry in overrides)
            {
                foreach (string path in paths)
                {
                    if (string.Equals(entry.Path, path, StringComparison.Ordinal))
                    {
                        selected.Add(entry);
                        break;
                    }
                }
            }

            return selected;
        }

        private static JsonArray PathValues(IReadOnlyList<PrefabOverride> selected)
        {
            JsonArray paths = new JsonArray();
            foreach (PrefabOverride entry in selected)
            {
                paths.Add(entry.Path);
            }

            return paths;
        }

        private static string DescribeOverrides(IReadOnlyList<PrefabOverride> selected)
        {
            List<string> parts = new List<string>();
            foreach (PrefabOverride entry in selected)
            {
                parts.Add(entry.Path + "=" + entry.InstanceValue);
            }

            return string.Join(", ", parts);
        }

        private static string KindName(PrefabOverrideKind kind)
        {
            switch (kind)
            {
                case PrefabOverrideKind.Property:
                    return "property";
                case PrefabOverrideKind.AddedComponent:
                    return "added-component";
                case PrefabOverrideKind.RemovedSourceComponent:
                    return "removed-source-component";
                case PrefabOverrideKind.AddedChild:
                    return "added-child";
                case PrefabOverrideKind.RemovedSourceChild:
                    return "removed-source-child";
                default:
                    return kind.ToString();
            }
        }

        private static long TransformFileIdOf(SceneDocument document, long gameObjectFileId, string toolName)
        {
            // The runtime loads no transform for a prefab instance root, so a
            // child that named it would fail to load with a missing father.
            if (IsPrefabInstanceRoot(document.Save(), gameObjectFileId))
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed: the parent " + gameObjectFileId.ToString(CultureInfo.InvariantCulture)
                        + " is a prefab instance root, and the runtime loads no transform for it, so the instance would hang under a transform that does not exist");
            }

            SceneInspection inspection;
            try
            {
                inspection = document.Inspect(gameObjectFileId);
            }
            catch (SceneParseException error)
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed: the parent " + gameObjectFileId.ToString(CultureInfo.InvariantCulture)
                        + " is not in the scene: " + error.Message);
            }

            foreach (SceneComponentInspection component in inspection.Components)
            {
                if (string.Equals(component.Type, "Transform", StringComparison.Ordinal)
                    || string.Equals(component.Type, "RectTransform", StringComparison.Ordinal))
                {
                    return component.FileId;
                }
            }

            throw new McpError.InvalidRequest(
                toolName + " failed: the parent " + gameObjectFileId.ToString(CultureInfo.InvariantCulture)
                    + " has no transform to parent under");
        }

        /// <summary>Whether the object is the root of a prefab instance in the scene.</summary>
        private static bool IsPrefabInstanceRoot(string sceneText, long gameObjectFileId)
        {
            IReadOnlyList<PrefabDocument> documents = PrefabOverrideDiff.Split(sceneText);
            HashSet<long> instances = new HashSet<long>();
            foreach (PrefabDocument document in documents)
            {
                if (document.ClassId == PrefabOverrideDiff.PrefabInstanceClassId)
                {
                    instances.Add(document.FileId);
                }
            }

            if (instances.Count == 0)
            {
                return false;
            }

            PrefabDocument? gameObject = PrefabOverrideDiff.Find(documents, gameObjectFileId);
            if (gameObject == null)
            {
                return false;
            }

            string? flow = PrefabOverrideDiff.ReadProperty(gameObject, "m_PrefabInstance");
            return flow != null && instances.Contains(PrefabOverrideDiff.FlowFileId(flow));
        }

        private static long NextFreeFileId(string sceneText)
        {
            long highest = 0;
            foreach (PrefabDocument document in PrefabOverrideDiff.Split(sceneText))
            {
                if (document.FileId > highest)
                {
                    highest = document.FileId;
                }
            }

            return highest + 1;
        }

        private static double[]? ReadPosition(JsonNode arguments, string toolName)
        {
            if (arguments is not JsonObject obj || !obj.ContainsKey("position") || obj["position"] == null)
            {
                return null;
            }

            if (obj["position"] is not JsonArray array)
            {
                throw new McpError.InvalidParams(toolName + " requires 'position' to be an array of three numbers");
            }

            if (array.Count != 3)
            {
                throw new McpError.InvalidParams(toolName + " requires 'position' to hold three numbers");
            }

            double[] position = new double[3];
            for (int index = 0; index < position.Length; index++)
            {
                if (array[index] is not JsonValue value || !value.TryGetValue(out double number))
                {
                    throw new McpError.InvalidParams(toolName + " requires 'position' to hold three numbers");
                }

                position[index] = number;
            }

            return position;
        }

        private static string PositionText(double[]? position, int axis)
        {
            if (position == null || axis >= position.Length)
            {
                return string.Empty;
            }

            return position[axis].ToString("R", CultureInfo.InvariantCulture);
        }

        private static double[]? RecordedPosition(JsonObject operation)
        {
            string x = RecordedOptionalText(operation, "positionX");
            if (x.Length == 0)
            {
                return null;
            }

            double[] position = new double[3];
            string[] values = new[] { x, RecordedOptionalText(operation, "positionY"), RecordedOptionalText(operation, "positionZ") };
            for (int index = 0; index < position.Length; index++)
            {
                if (!double.TryParse(values[index], NumberStyles.Float, CultureInfo.InvariantCulture, out position[index]))
                {
                    throw new McpError.InvalidRequest(InstantiateTool + " holds a recorded operation without a numeric position");
                }
            }

            return position;
        }

        private static string[]? ReadPaths(JsonNode arguments, string toolName)
        {
            if (arguments is not JsonObject obj || !obj.ContainsKey("paths") || obj["paths"] == null)
            {
                return null;
            }

            if (obj["paths"] is not JsonArray array)
            {
                throw new McpError.InvalidParams(toolName + " requires 'paths' to be an array of override paths");
            }

            List<string> paths = new List<string>();
            foreach (JsonNode? entry in array)
            {
                if (entry is JsonValue value && value.TryGetValue(out string? text) && !string.IsNullOrWhiteSpace(text))
                {
                    paths.Add(text.Trim());
                }
            }

            return paths.ToArray();
        }

        private static string[]? RecordedPaths(JsonObject operation)
        {
            if (operation["paths"] is not JsonArray array)
            {
                return null;
            }

            List<string> paths = new List<string>();
            foreach (JsonNode? entry in array)
            {
                if (entry is JsonValue value && value.TryGetValue(out string? text))
                {
                    paths.Add(text);
                }
            }

            return paths.ToArray();
        }

        private static JsonArray? PathsValue(string[]? paths)
        {
            if (paths == null)
            {
                return null;
            }

            JsonArray array = new JsonArray();
            foreach (string path in paths)
            {
                array.Add(path);
            }

            return array;
        }

        private static string RequirePrefabPath(JsonNode arguments, string toolName)
        {
            string? path = ProjectAccess.OptionalString(arguments, "prefabPath");
            if (string.IsNullOrWhiteSpace(path))
            {
                throw new McpError.InvalidParams(toolName + " requires a non-empty 'prefabPath' argument");
            }

            string trimmed = path!.Trim().Replace('\\', '/');
            if (Path.IsPathRooted(trimmed) || trimmed.StartsWith('/'))
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed for '" + path + "': path must be project-relative, not an absolute path");
            }

            if (!trimmed.EndsWith(PrefabExtension, StringComparison.OrdinalIgnoreCase))
            {
                throw new McpError.InvalidRequest(
                    toolName + " failed for '" + path + "': path must name a prefab asset");
            }

            return trimmed;
        }

        private static long RequireLong(JsonNode arguments, string propertyName, string toolName)
        {
            if (arguments is JsonObject obj && obj[propertyName] is JsonValue value)
            {
                if (value.TryGetValue(out long number))
                {
                    return number;
                }

                if (value.TryGetValue(out int small))
                {
                    return small;
                }
            }

            throw new McpError.InvalidRequest(toolName + " requires a '" + propertyName + "' argument");
        }

        private static long OptionalLong(JsonNode arguments, string propertyName)
        {
            if (arguments is JsonObject obj && obj[propertyName] is JsonValue value)
            {
                if (value.TryGetValue(out long number))
                {
                    return number;
                }

                if (value.TryGetValue(out int small))
                {
                    return small;
                }
            }

            return 0;
        }

        private static long? OptionalRevision(JsonNode arguments, string toolName)
        {
            if (arguments is JsonObject obj
                && obj.TryGetPropertyValue("expected_revision", out JsonNode? node)
                && node != null)
            {
                if (node is JsonValue value)
                {
                    if (value.TryGetValue(out long revision))
                    {
                        return revision;
                    }

                    if (value.TryGetValue(out int small))
                    {
                        return small;
                    }

                    if (value.TryGetValue(out double real) && real == Math.Floor(real))
                    {
                        return (long)real;
                    }
                }

                throw new McpError.InvalidRequest(toolName + " requires an integer 'expected_revision'");
            }

            return null;
        }

        private static string RecordedText(JsonObject operation, string propertyName, string toolName)
        {
            if (operation[propertyName] is JsonValue value
                && value.TryGetValue(out string? text)
                && !string.IsNullOrEmpty(text))
            {
                return text;
            }

            throw new McpError.InvalidRequest(
                toolName + " holds a recorded operation without a textual '" + propertyName + "'");
        }

        private static string RecordedOptionalText(JsonObject operation, string propertyName)
        {
            if (operation[propertyName] is JsonValue value && value.TryGetValue(out string? text) && text != null)
            {
                return text;
            }

            return string.Empty;
        }

        private static long RecordedLong(JsonObject operation, string propertyName, string toolName)
        {
            if (operation[propertyName] is JsonValue value && value.TryGetValue(out long number))
            {
                return number;
            }

            throw new McpError.InvalidRequest(
                toolName + " holds a recorded operation without a numeric '" + propertyName + "'");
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
                ToolName + " requires serialized field '"
                + key + "' to be a string, number, or boolean");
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
                    return full.Substring(fullRoot.Length + 1).Replace('\\', '/');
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

        private static void WriteTextFile(string path, string text)
        {
            try
            {
                File.WriteAllText(path, text);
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

        private sealed class OpenSceneView
        {
            public OpenSceneView(string relativePath, string fullPath, SceneDocument document, SceneRevision revision)
            {
                RelativePath = relativePath;
                FullPath = fullPath;
                Document = document;
                RevisionState = revision;
            }

            public string RelativePath { get; }

            public string FullPath { get; }

            public SceneDocument Document { get; }

            /// <summary>The revision the open scene shares with the scene tools.</summary>
            public SceneRevision RevisionState { get; }

            /// <summary>The revision of the open scene as it is right now.</summary>
            public long Revision => RevisionState.Number;
        }

        private sealed class PrefabSource
        {
            public PrefabSource(string guid, long mainObjectFileId, IReadOnlyList<PrefabDocument> documents)
            {
                Guid = guid;
                MainObjectFileId = mainObjectFileId;
                Documents = documents;
            }

            public string Guid { get; }

            public long MainObjectFileId { get; }

            public IReadOnlyList<PrefabDocument> Documents { get; }
        }
    }
}
