using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;
using Unitas.Editor.Scene;

namespace Unitas.Editor.Mcp
{
    /// <summary>The kinds of override a prefab instance holds over its source.</summary>
    public enum PrefabOverrideKind
    {
        Property,
        AddedComponent,
        RemovedSourceComponent,
        AddedChild,
        RemovedSourceChild,
    }

    /// <summary>One override of a prefab instance: what the source says and what the instance says.</summary>
    public sealed class PrefabOverride
    {
        public PrefabOverride(
            string path,
            PrefabOverrideKind kind,
            long targetFileId,
            string propertyPath,
            string sourceValue,
            string instanceValue,
            long addedFileId = 0)
        {
            Path = path;
            Kind = kind;
            TargetFileId = targetFileId;
            PropertyPath = propertyPath;
            SourceValue = sourceValue;
            InstanceValue = instanceValue;
            AddedFileId = addedFileId;
        }

        /// <summary>The selection path that names this override for revert and apply.</summary>
        public string Path { get; }

        public PrefabOverrideKind Kind { get; }

        /// <summary>The source object the override targets.</summary>
        public long TargetFileId { get; }

        /// <summary>The property the override changes; empty for a structural override.</summary>
        public string PropertyPath { get; }

        /// <summary>The value the source prefab holds.</summary>
        public string SourceValue { get; }

        /// <summary>The value the instance holds.</summary>
        public string InstanceValue { get; }

        /// <summary>The file id of the object the instance added; zero for every other kind.</summary>
        public long AddedFileId { get; }
    }

    /// <summary>One Unity document of a scene or prefab file, kept verbatim.</summary>
    public sealed class PrefabDocument
    {
        internal PrefabDocument(long fileId, int classId, bool stripped, string typeName, List<string> body, string text)
        {
            FileId = fileId;
            ClassId = classId;
            Stripped = stripped;
            TypeName = typeName;
            Body = body;
            Text = text;
        }

        public long FileId { get; }

        public int ClassId { get; }

        public bool Stripped { get; }

        /// <summary>The Unity type the document holds, such as GameObject or Transform.</summary>
        public string TypeName { get; }

        /// <summary>The lines of the document below its header.</summary>
        public List<string> Body { get; }

        /// <summary>The whole document text.</summary>
        public string Text { get; }
    }

    /// <summary>A reference to a source object: the file id inside the source prefab and the prefab guid.</summary>
    public sealed class PrefabSourceReference
    {
        public PrefabSourceReference(long fileId, string guid, string type)
        {
            FileId = fileId;
            Guid = guid;
            Type = type;
        }

        public long FileId { get; }

        public string Guid { get; }

        public string Type { get; }

        public string ToFlow()
        {
            return "{fileID: " + FileId.ToString(CultureInfo.InvariantCulture) + ", guid: " + Guid + ", type: " + Type + "}";
        }
    }

    /// <summary>An object an instance added over its source.</summary>
    public sealed class PrefabAddedObject
    {
        public PrefabAddedObject(PrefabSourceReference target, int insertIndex, long addedFileId)
        {
            Target = target;
            InsertIndex = insertIndex;
            AddedFileId = addedFileId;
        }

        public PrefabSourceReference Target { get; }

        public int InsertIndex { get; }

        public long AddedFileId { get; }
    }

    /// <summary>One property modification of an instance.</summary>
    public sealed class PrefabModification
    {
        public PrefabModification(long targetFileId, string targetGuid, string propertyPath, string value, string objectReference)
        {
            TargetFileId = targetFileId;
            TargetGuid = targetGuid;
            PropertyPath = propertyPath;
            Value = value;
            ObjectReference = objectReference;
        }

        public long TargetFileId { get; }

        public string TargetGuid { get; }

        public string PropertyPath { get; }

        public string Value { get; }

        /// <summary>The object reference the modification carries, as the file spells it.</summary>
        public string ObjectReference { get; }
    }

    /// <summary>The PrefabInstance document of a scene, parsed.</summary>
    public sealed class PrefabInstanceDocument
    {
        public PrefabInstanceDocument(
            long fileId,
            string sourceGuid,
            long sourceFileId,
            long transformParent,
            List<PrefabModification> modifications,
            List<PrefabSourceReference> removedComponents,
            List<PrefabSourceReference> removedGameObjects,
            List<PrefabAddedObject> addedGameObjects,
            List<PrefabAddedObject> addedComponents)
        {
            FileId = fileId;
            SourceGuid = sourceGuid;
            SourceFileId = sourceFileId;
            TransformParent = transformParent;
            Modifications = modifications;
            RemovedComponents = removedComponents;
            RemovedGameObjects = removedGameObjects;
            AddedGameObjects = addedGameObjects;
            AddedComponents = addedComponents;
        }

        public long FileId { get; }

        public string SourceGuid { get; }

        public long SourceFileId { get; }

        /// <summary>The transform the instance hangs under; zero when it sits at the scene root.</summary>
        public long TransformParent { get; }

        public List<PrefabModification> Modifications { get; }

        public List<PrefabSourceReference> RemovedComponents { get; }

        public List<PrefabSourceReference> RemovedGameObjects { get; }

        public List<PrefabAddedObject> AddedGameObjects { get; }

        public List<PrefabAddedObject> AddedComponents { get; }

        /// <summary>The document text Unity reads for this instance.</summary>
        public string Render()
        {
            StringBuilder builder = new StringBuilder();
            builder.Append("--- !u!1001 &").Append(FileId.ToString(CultureInfo.InvariantCulture)).Append('\n');
            builder.Append("PrefabInstance:\n");
            builder.Append("  m_ObjectHideFlags: 0\n");
            builder.Append("  serializedVersion: 2\n");
            builder.Append("  m_Modification:\n");
            builder.Append("    serializedVersion: 3\n");
            builder.Append("    m_TransformParent: {fileID: ").Append(TransformParent.ToString(CultureInfo.InvariantCulture)).Append("}\n");
            if (Modifications.Count == 0)
            {
                builder.Append("    m_Modifications: []\n");
            }
            else
            {
                builder.Append("    m_Modifications:\n");
                foreach (PrefabModification modification in Modifications)
                {
                    builder.Append("    - target: {fileID: ")
                        .Append(modification.TargetFileId.ToString(CultureInfo.InvariantCulture))
                        .Append(", guid: ").Append(modification.TargetGuid).Append(", type: 3}\n");
                    builder.Append("      propertyPath: ").Append(modification.PropertyPath).Append('\n');
                    builder.Append("      value: ").Append(modification.Value).Append('\n');
                    builder.Append("      objectReference: ").Append(modification.ObjectReference).Append('\n');
                }
            }

            AppendReferences(builder, "m_RemovedComponents", RemovedComponents);
            AppendReferences(builder, "m_RemovedGameObjects", RemovedGameObjects);
            AppendAdded(builder, "m_AddedGameObjects", AddedGameObjects);
            AppendAdded(builder, "m_AddedComponents", AddedComponents);
            builder.Append("  m_SourcePrefab: {fileID: ")
                .Append(SourceFileId.ToString(CultureInfo.InvariantCulture))
                .Append(", guid: ").Append(SourceGuid).Append(", type: 3}\n");
            return builder.ToString();
        }

        private static void AppendReferences(StringBuilder builder, string key, List<PrefabSourceReference> references)
        {
            if (references.Count == 0)
            {
                builder.Append("    ").Append(key).Append(": []\n");
                return;
            }

            builder.Append("    ").Append(key).Append(":\n");
            foreach (PrefabSourceReference reference in references)
            {
                builder.Append("    - ").Append(reference.ToFlow()).Append('\n');
            }
        }

        private static void AppendAdded(StringBuilder builder, string key, List<PrefabAddedObject> added)
        {
            if (added.Count == 0)
            {
                builder.Append("    ").Append(key).Append(": []\n");
                return;
            }

            builder.Append("    ").Append(key).Append(":\n");
            foreach (PrefabAddedObject entry in added)
            {
                builder.Append("    - targetCorrespondingSourceObject: ").Append(entry.Target.ToFlow()).Append('\n');
                builder.Append("      insertIndex: ").Append(entry.InsertIndex.ToString(CultureInfo.InvariantCulture)).Append('\n');
                builder.Append("      addedObject: {fileID: ").Append(entry.AddedFileId.ToString(CultureInfo.InvariantCulture)).Append("}\n");
            }
        }
    }

    /// <summary>
    /// Reads and writes the PrefabInstance document of a scene: the parsed override set of an
    /// instance and the document text Unity reads for it.
    /// </summary>
    public static class PrefabOverrideDiff
    {
        public const int PrefabInstanceClassId = 1001;
        public const int TransformClassId = 4;

        /// <summary>Splits a scene or prefab file into its documents, keeping every line verbatim.</summary>
        public static IReadOnlyList<PrefabDocument> Split(string text)
        {
            List<PrefabDocument> documents = new List<PrefabDocument>();
            List<string> lines = SceneYaml.SplitLines(text);
            int index = 0;
            while (index < lines.Count)
            {
                if (!SceneYaml.IsHeaderStart(lines[index]))
                {
                    index++;
                    continue;
                }

                int classId;
                long fileId;
                bool stripped;
                if (!SceneYaml.TryParseHeader(SceneYaml.Content(lines[index]), out classId, out fileId, out stripped))
                {
                    index++;
                    continue;
                }

                int headerIndex = index;
                index++;
                List<string> body = new List<string>();
                while (index < lines.Count && !SceneYaml.IsHeaderStart(lines[index]))
                {
                    body.Add(lines[index]);
                    index++;
                }

                string typeName = string.Empty;
                if (body.Count > 0)
                {
                    string typeContent = SceneYaml.Content(body[0]);
                    int colon = typeContent.IndexOf(':', StringComparison.Ordinal);
                    typeName = colon < 0 ? typeContent.Trim() : typeContent[..colon].Trim();
                }

                StringBuilder builder = new StringBuilder();
                builder.Append(lines[headerIndex]);
                foreach (string line in body)
                {
                    builder.Append(line);
                }

                documents.Add(new PrefabDocument(fileId, classId, stripped, typeName, body, builder.ToString()));
            }

            return documents;
        }

        /// <summary>The document with that file id, or null when the file holds none.</summary>
        public static PrefabDocument? Find(IReadOnlyList<PrefabDocument> documents, long fileId)
        {
            foreach (PrefabDocument document in documents)
            {
                if (document.FileId == fileId)
                {
                    return document;
                }
            }

            return null;
        }

        /// <summary>The PrefabInstance document with that file id, or null when the file holds none.</summary>
        public static PrefabInstanceDocument? FindInstance(string text, long fileId)
        {
            PrefabDocument? document = Find(Split(text), fileId);
            if (document == null || document.ClassId != PrefabInstanceClassId || document.Stripped)
            {
                return null;
            }

            return ParseInstance(document);
        }

        /// <summary>Adds a document to the end of a scene file.</summary>
        public static string AppendDocument(string text, string documentText)
        {
            StringBuilder builder = new StringBuilder();
            builder.Append(text);
            if (text.Length > 0 && !text.EndsWith('\n'))
            {
                builder.Append('\n');
            }

            builder.Append(documentText);
            return builder.ToString();
        }

        /// <summary>Swaps the document with that file id for other text; the file is unchanged when it holds none.</summary>
        public static string ReplaceDocument(string text, long fileId, string replacement)
        {
            List<string> lines = SceneYaml.SplitLines(text);
            int headerIndex = -1;
            for (int index = 0; index < lines.Count; index++)
            {
                if (!SceneYaml.IsHeaderStart(lines[index]))
                {
                    continue;
                }

                int classId;
                long currentFileId;
                bool stripped;
                if (!SceneYaml.TryParseHeader(SceneYaml.Content(lines[index]), out classId, out currentFileId, out stripped))
                {
                    continue;
                }

                if (currentFileId == fileId)
                {
                    headerIndex = index;
                    break;
                }
            }

            if (headerIndex < 0)
            {
                return text;
            }

            int bodyEnd = lines.Count;
            for (int index = headerIndex + 1; index < lines.Count; index++)
            {
                if (SceneYaml.IsHeaderStart(lines[index]))
                {
                    bodyEnd = index;
                    break;
                }
            }

            StringBuilder builder = new StringBuilder();
            for (int index = 0; index < headerIndex; index++)
            {
                builder.Append(lines[index]);
            }

            builder.Append(replacement);
            for (int index = bodyEnd; index < lines.Count; index++)
            {
                builder.Append(lines[index]);
            }

            return builder.ToString();
        }

        /// <summary>Removes the documents with those file ids from a scene file.</summary>
        public static string RemoveDocuments(string text, IReadOnlyCollection<long> fileIds)
        {
            List<string> lines = SceneYaml.SplitLines(text);
            StringBuilder builder = new StringBuilder();
            bool skipping = false;
            foreach (string line in lines)
            {
                if (SceneYaml.IsHeaderStart(line))
                {
                    int classId;
                    long fileId;
                    bool stripped;
                    skipping = SceneYaml.TryParseHeader(SceneYaml.Content(line), out classId, out fileId, out stripped)
                        && Contains(fileIds, fileId);
                }

                if (!skipping)
                {
                    builder.Append(line);
                }
            }

            return builder.ToString();
        }

        /// <summary>The typed override set of an instance, with the source value and the instance value.</summary>
        public static IReadOnlyList<PrefabOverride> Compute(PrefabInstanceDocument instance, string sceneText, string? sourceText)
        {
            List<PrefabOverride> overrides = new List<PrefabOverride>();
            IReadOnlyList<PrefabDocument> sceneDocuments = Split(sceneText);
            IReadOnlyList<PrefabDocument> sourceDocuments = sourceText == null
                ? new List<PrefabDocument>()
                : Split(sourceText);

            foreach (PrefabModification modification in instance.Modifications)
            {
                PrefabDocument? target = Find(sourceDocuments, modification.TargetFileId);
                string sourceValue = target == null
                    ? string.Empty
                    : ReadProperty(target, modification.PropertyPath) ?? string.Empty;
                overrides.Add(new PrefabOverride(
                    modification.PropertyPath,
                    PrefabOverrideKind.Property,
                    modification.TargetFileId,
                    modification.PropertyPath,
                    sourceValue,
                    modification.Value));
            }

            foreach (PrefabSourceReference removed in instance.RemovedComponents)
            {
                PrefabDocument? target = Find(sourceDocuments, removed.FileId);
                overrides.Add(new PrefabOverride(
                    "removedComponent:" + removed.FileId.ToString(CultureInfo.InvariantCulture),
                    PrefabOverrideKind.RemovedSourceComponent,
                    removed.FileId,
                    string.Empty,
                    target == null ? string.Empty : target.TypeName,
                    "removed"));
            }

            foreach (PrefabSourceReference removed in instance.RemovedGameObjects)
            {
                PrefabDocument? target = Find(sourceDocuments, removed.FileId);
                overrides.Add(new PrefabOverride(
                    "removedChild:" + removed.FileId.ToString(CultureInfo.InvariantCulture),
                    PrefabOverrideKind.RemovedSourceChild,
                    removed.FileId,
                    string.Empty,
                    target == null ? string.Empty : ReadName(target),
                    "removed"));
            }

            foreach (PrefabAddedObject added in instance.AddedComponents)
            {
                PrefabDocument? document = Find(sceneDocuments, added.AddedFileId);
                overrides.Add(new PrefabOverride(
                    "addedComponent:" + added.AddedFileId.ToString(CultureInfo.InvariantCulture),
                    PrefabOverrideKind.AddedComponent,
                    added.Target.FileId,
                    string.Empty,
                    string.Empty,
                    document == null ? "added" : document.TypeName,
                    added.AddedFileId));
            }

            foreach (PrefabAddedObject added in instance.AddedGameObjects)
            {
                PrefabDocument? document = Find(sceneDocuments, added.AddedFileId);
                overrides.Add(new PrefabOverride(
                    "addedChild:" + added.AddedFileId.ToString(CultureInfo.InvariantCulture),
                    PrefabOverrideKind.AddedChild,
                    added.Target.FileId,
                    string.Empty,
                    string.Empty,
                    document == null ? "added" : ReadName(document),
                    added.AddedFileId));
            }

            return overrides;
        }

        /// <summary>The file ids a document lists in its m_Component list.</summary>
        public static IReadOnlyList<long> ComponentFileIds(PrefabDocument document)
        {
            List<long> fileIds = new List<long>();
            bool inList = false;
            foreach (string line in document.Body)
            {
                string content = SceneYaml.Content(line);
                string trimmed = content.Trim();
                if (trimmed.StartsWith("m_Component:", StringComparison.Ordinal))
                {
                    inList = true;
                    continue;
                }

                if (!inList)
                {
                    continue;
                }

                if (!trimmed.StartsWith("- ", StringComparison.Ordinal))
                {
                    break;
                }

                int start = trimmed.IndexOf("{fileID:", StringComparison.Ordinal);
                if (start >= 0)
                {
                    fileIds.Add(FlowFileId(trimmed[start..]));
                }
            }

            return fileIds;
        }

        /// <summary>Removes a file id from a list property of a document.</summary>
        public static string RemoveFileIdFromList(string text, long documentFileId, string key, long fileId)
        {
            List<string> lines = SceneYaml.SplitLines(text);
            int headerIndex = -1;
            for (int index = 0; index < lines.Count; index++)
            {
                if (!SceneYaml.IsHeaderStart(lines[index]))
                {
                    continue;
                }

                int classId;
                long currentFileId;
                bool stripped;
                if (SceneYaml.TryParseHeader(SceneYaml.Content(lines[index]), out classId, out currentFileId, out stripped)
                    && currentFileId == documentFileId)
                {
                    headerIndex = index;
                    break;
                }
            }

            if (headerIndex < 0)
            {
                return text;
            }

            int bodyEnd = lines.Count;
            for (int index = headerIndex + 1; index < lines.Count; index++)
            {
                if (SceneYaml.IsHeaderStart(lines[index]))
                {
                    bodyEnd = index;
                    break;
                }
            }

            bool inList = false;
            int removeIndex = -1;
            for (int index = headerIndex + 1; index < bodyEnd; index++)
            {
                string trimmed = SceneYaml.Content(lines[index]).Trim();
                if (!inList)
                {
                    if (trimmed.StartsWith(key + ":", StringComparison.Ordinal))
                    {
                        inList = true;
                    }

                    continue;
                }

                if (!trimmed.StartsWith("- ", StringComparison.Ordinal))
                {
                    break;
                }

                if (trimmed.Contains("{fileID: " + fileId.ToString(CultureInfo.InvariantCulture) + "}", StringComparison.Ordinal))
                {
                    removeIndex = index;
                    break;
                }
            }

            if (removeIndex < 0)
            {
                return text;
            }

            StringBuilder builder = new StringBuilder();
            for (int index = 0; index < lines.Count; index++)
            {
                if (index != removeIndex)
                {
                    builder.Append(lines[index]);
                }
            }

            return builder.ToString();
        }

        /// <summary>The value a document holds for that property path, or null when it holds none.</summary>
        public static string? ReadProperty(PrefabDocument document, string propertyPath)
        {
            int separator = propertyPath.IndexOf('.', StringComparison.Ordinal);
            string key = separator < 0 ? propertyPath : propertyPath[..separator];
            string? member = separator < 0 ? null : propertyPath[(separator + 1)..];
            string? line = FindKeyLine(document, key);
            if (line == null)
            {
                return null;
            }

            string value = AfterColon(line);
            if (member == null)
            {
                return value;
            }

            return ReadFlowMember(value, member);
        }

        /// <summary>The name a GameObject document holds.</summary>
        public static string ReadName(PrefabDocument document)
        {
            string? line = FindKeyLine(document, "m_Name");
            return line == null ? string.Empty : AfterColon(line);
        }

        /// <summary>The value a flow mapping holds for that member.</summary>
        public static string? ReadFlowMember(string flow, string member)
        {
            int start = flow.IndexOf(member + ":", StringComparison.Ordinal);
            if (start < 0)
            {
                return null;
            }

            int colon = start + member.Length;
            int end = flow.IndexOfAny(new[] { ',', '}' }, colon + 1);
            string value = end < 0 ? flow[(colon + 1)..] : flow[(colon + 1)..end];
            return value.Trim();
        }

        /// <summary>The text after the first colon of a line, trimmed.</summary>
        public static string AfterColon(string line)
        {
            int colon = line.IndexOf(':', StringComparison.Ordinal);
            return colon < 0 ? string.Empty : line[(colon + 1)..].Trim();
        }

        /// <summary>The file id a flow mapping names, or zero when it names none.</summary>
        public static long FlowFileId(string flow)
        {
            string value = FlowValue(flow, "fileID");
            return long.TryParse(value, NumberStyles.Integer, CultureInfo.InvariantCulture, out long fileId) ? fileId : 0;
        }

        /// <summary>The value a flow mapping holds for that key.</summary>
        public static string FlowValue(string flow, string key)
        {
            int start = flow.IndexOf(key + ":", StringComparison.Ordinal);
            if (start < 0)
            {
                return string.Empty;
            }

            int colon = start + key.Length;
            int end = flow.IndexOfAny(new[] { ',', '}' }, colon + 1);
            string value = end < 0 ? flow[(colon + 1)..] : flow[(colon + 1)..end];
            return value.Trim();
        }

        private static string? FindKeyLine(PrefabDocument document, string key)
        {
            int baseIndent = BodyIndent(document);
            foreach (string line in document.Body)
            {
                string content = SceneYaml.Content(line);
                if (SceneYaml.Indent(content) != baseIndent + 2)
                {
                    continue;
                }

                int colon = content.IndexOf(':', StringComparison.Ordinal);
                if (colon < baseIndent + 2)
                {
                    continue;
                }

                if (string.Equals(content[(baseIndent + 2)..colon].Trim(), key, StringComparison.Ordinal))
                {
                    return content;
                }
            }

            return null;
        }

        private static int BodyIndent(PrefabDocument document)
        {
            foreach (string line in document.Body)
            {
                string content = SceneYaml.Content(line);
                if (content.Trim().Length == 0)
                {
                    continue;
                }

                return SceneYaml.Indent(content);
            }

            return 0;
        }

        private static PrefabInstanceDocument? ParseInstance(PrefabDocument document)
        {
            List<string> body = document.Body;
            InstanceState state = new InstanceState();
            int index = 1;
            while (index < body.Count)
            {
                string content = SceneYaml.Content(body[index]);
                if (SceneYaml.Indent(content) != 2)
                {
                    index++;
                    continue;
                }

                string trimmed = content.Trim();
                if (trimmed.StartsWith("m_SourcePrefab:", StringComparison.Ordinal))
                {
                    string flow = AfterColon(content);
                    state.SourceGuid = FlowValue(flow, "guid");
                    state.SourceFileId = FlowFileId(flow);
                    index++;
                    continue;
                }

                if (trimmed.StartsWith("m_Modification:", StringComparison.Ordinal))
                {
                    index = ParseModificationBlock(body, index + 1, state);
                    continue;
                }

                index++;
            }

            return new PrefabInstanceDocument(
                document.FileId,
                state.SourceGuid,
                state.SourceFileId,
                state.TransformParent,
                state.Modifications,
                state.RemovedComponents,
                state.RemovedGameObjects,
                state.AddedGameObjects,
                state.AddedComponents);
        }

        private static int ParseModificationBlock(List<string> body, int index, InstanceState state)
        {
            while (index < body.Count)
            {
                string content = SceneYaml.Content(body[index]);
                if (SceneYaml.Indent(content) != 4)
                {
                    break;
                }

                string trimmed = content.Trim();
                if (trimmed.StartsWith("m_TransformParent:", StringComparison.Ordinal))
                {
                    state.TransformParent = FlowFileId(AfterColon(content));
                    index++;
                    continue;
                }

                if (trimmed.StartsWith("m_Modifications:", StringComparison.Ordinal))
                {
                    index = ParseModifications(body, index + 1, state.Modifications);
                    continue;
                }

                if (trimmed.StartsWith("m_RemovedComponents:", StringComparison.Ordinal))
                {
                    index = ParseReferences(body, index + 1, state.RemovedComponents);
                    continue;
                }

                if (trimmed.StartsWith("m_RemovedGameObjects:", StringComparison.Ordinal))
                {
                    index = ParseReferences(body, index + 1, state.RemovedGameObjects);
                    continue;
                }

                if (trimmed.StartsWith("m_AddedGameObjects:", StringComparison.Ordinal))
                {
                    index = ParseAdded(body, index + 1, state.AddedGameObjects);
                    continue;
                }

                if (trimmed.StartsWith("m_AddedComponents:", StringComparison.Ordinal))
                {
                    index = ParseAdded(body, index + 1, state.AddedComponents);
                    continue;
                }

                index++;
            }

            return index;
        }

        private static int ParseModifications(List<string> body, int index, List<PrefabModification> modifications)
        {
            while (index < body.Count)
            {
                string content = SceneYaml.Content(body[index]);
                if (SceneYaml.Indent(content) != 4)
                {
                    break;
                }

                string trimmed = content.Trim();
                if (!trimmed.StartsWith("- ", StringComparison.Ordinal))
                {
                    break;
                }

                string first = trimmed[2..];
                string flow = AfterColon(first);
                long targetFileId = FlowFileId(flow);
                string targetGuid = FlowValue(flow, "guid");
                string propertyPath = string.Empty;
                string value = string.Empty;
                string objectReference = "{fileID: 0}";
                index++;
                while (index < body.Count && SceneYaml.Indent(SceneYaml.Content(body[index])) == 6)
                {
                    string line = SceneYaml.Content(body[index]).Trim();
                    if (line.StartsWith("propertyPath:", StringComparison.Ordinal))
                    {
                        propertyPath = AfterColon(line);
                    }
                    else if (line.StartsWith("value:", StringComparison.Ordinal))
                    {
                        value = AfterColon(line);
                    }
                    else if (line.StartsWith("objectReference:", StringComparison.Ordinal))
                    {
                        objectReference = AfterColon(line);
                    }

                    index++;
                }

                modifications.Add(new PrefabModification(targetFileId, targetGuid, propertyPath, value, objectReference));
            }

            return index;
        }

        private static int ParseReferences(List<string> body, int index, List<PrefabSourceReference> references)
        {
            while (index < body.Count)
            {
                string content = SceneYaml.Content(body[index]);
                if (SceneYaml.Indent(content) != 4)
                {
                    break;
                }

                string trimmed = content.Trim();
                if (!trimmed.StartsWith("- ", StringComparison.Ordinal))
                {
                    break;
                }

                string flow = trimmed[2..].Trim();
                references.Add(new PrefabSourceReference(FlowFileId(flow), FlowValue(flow, "guid"), FlowValue(flow, "type")));
                index++;
            }

            return index;
        }

        private static int ParseAdded(List<string> body, int index, List<PrefabAddedObject> added)
        {
            while (index < body.Count)
            {
                string content = SceneYaml.Content(body[index]);
                if (SceneYaml.Indent(content) != 4)
                {
                    break;
                }

                string trimmed = content.Trim();
                if (!trimmed.StartsWith("- ", StringComparison.Ordinal))
                {
                    break;
                }

                string flow = AfterColon(trimmed[2..]);
                PrefabSourceReference target = new PrefabSourceReference(FlowFileId(flow), FlowValue(flow, "guid"), FlowValue(flow, "type"));
                int insertIndex = -1;
                long addedFileId = 0;
                index++;
                while (index < body.Count && SceneYaml.Indent(SceneYaml.Content(body[index])) == 6)
                {
                    string line = SceneYaml.Content(body[index]).Trim();
                    if (line.StartsWith("insertIndex:", StringComparison.Ordinal))
                    {
                        int.TryParse(AfterColon(line), NumberStyles.Integer, CultureInfo.InvariantCulture, out insertIndex);
                    }
                    else if (line.StartsWith("addedObject:", StringComparison.Ordinal))
                    {
                        addedFileId = FlowFileId(AfterColon(line));
                    }

                    index++;
                }

                added.Add(new PrefabAddedObject(target, insertIndex, addedFileId));
            }

            return index;
        }

        private static bool Contains(IReadOnlyCollection<long> fileIds, long fileId)
        {
            foreach (long candidate in fileIds)
            {
                if (candidate == fileId)
                {
                    return true;
                }
            }

            return false;
        }

        private sealed class InstanceState
        {
            public string SourceGuid { get; set; } = string.Empty;

            public long SourceFileId { get; set; }

            public long TransformParent { get; set; }

            public List<PrefabModification> Modifications { get; } = new List<PrefabModification>();

            public List<PrefabSourceReference> RemovedComponents { get; } = new List<PrefabSourceReference>();

            public List<PrefabSourceReference> RemovedGameObjects { get; } = new List<PrefabSourceReference>();

            public List<PrefabAddedObject> AddedGameObjects { get; } = new List<PrefabAddedObject>();

            public List<PrefabAddedObject> AddedComponents { get; } = new List<PrefabAddedObject>();
        }
    }
}
