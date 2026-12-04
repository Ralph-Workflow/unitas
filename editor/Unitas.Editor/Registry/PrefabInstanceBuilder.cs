using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace Unitas.Editor.Mcp
{
    /// <summary>The documents one prefab instance adds to a scene.</summary>
    public sealed class PrefabInstanceSet
    {
        internal PrefabInstanceSet(long instanceFileId, long rootGameObjectFileId, string text, IReadOnlyList<PrefabModification> modifications)
        {
            InstanceFileId = instanceFileId;
            RootGameObjectFileId = rootGameObjectFileId;
            Text = text;
            Modifications = modifications;
        }

        /// <summary>The file id of the PrefabInstance document.</summary>
        public long InstanceFileId { get; }

        /// <summary>The file id of the instance root object.</summary>
        public long RootGameObjectFileId { get; }

        /// <summary>The whole document set the scene gains.</summary>
        public string Text { get; }

        /// <summary>The modifications the instance records over its source.</summary>
        public IReadOnlyList<PrefabModification> Modifications { get; }
    }

    /// <summary>
    /// Builds the Unity document set of a prefab instance: the PrefabInstance document with the
    /// overrides and the instance objects, each wired to the source object it came from.
    /// </summary>
    public static class PrefabInstanceBuilder
    {
        private const int TransformClassId = 4;

        /// <summary>
        /// Builds the instance document set. The source objects keep their file ids inside the
        /// prefab; the instance objects get fresh file ids in the scene.
        /// </summary>
        public static PrefabInstanceSet Build(
            IReadOnlyList<PrefabDocument> prefabDocuments,
            string prefabGuid,
            long sourceFileId,
            long instanceFileId,
            long firstObjectFileId,
            long parentTransformFileId,
            string? name,
            double[]? position)
        {
            PrefabDocument? rootTransform = null;
            foreach (PrefabDocument document in prefabDocuments)
            {
                if (document.ClassId != TransformClassId)
                {
                    continue;
                }

                string? father = PrefabOverrideDiff.ReadProperty(document, "m_Father");
                if (PrefabOverrideDiff.FlowFileId(father ?? string.Empty) == 0)
                {
                    rootTransform = document;
                    break;
                }
            }

            if (rootTransform == null)
            {
                throw new McpError.InvalidRequest("the prefab has no root transform to instantiate");
            }

            string? gameObjectFlow = PrefabOverrideDiff.ReadProperty(rootTransform, "m_GameObject");
            long rootGameObjectFileId = PrefabOverrideDiff.FlowFileId(gameObjectFlow ?? string.Empty);
            PrefabDocument? rootGameObject = PrefabOverrideDiff.Find(prefabDocuments, rootGameObjectFileId);
            if (rootGameObject == null)
            {
                throw new McpError.InvalidRequest("the prefab has no root object to instantiate");
            }

            Dictionary<long, long> fileIds = new Dictionary<long, long>();
            foreach (PrefabDocument document in prefabDocuments)
            {
                fileIds[document.FileId] = firstObjectFileId + fileIds.Count;
            }

            string sourceName = PrefabOverrideDiff.ReadName(rootGameObject);
            string[] sourcePosition = ReadPosition(rootTransform);
            List<PrefabModification> modifications = new List<PrefabModification>();
            if (!string.IsNullOrEmpty(name) && !string.Equals(name, sourceName, StringComparison.Ordinal))
            {
                modifications.Add(new PrefabModification(
                    rootGameObjectFileId,
                    prefabGuid,
                    "m_Name",
                    name!,
                    "{fileID: 0}"));
            }

            if (position != null)
            {
                string[] axes = new[] { "x", "y", "z" };
                for (int axis = 0; axis < axes.Length && axis < position.Length; axis++)
                {
                    string text = position[axis].ToString("R", CultureInfo.InvariantCulture);
                    if (SameNumber(sourcePosition[axis], text))
                    {
                        continue;
                    }

                    modifications.Add(new PrefabModification(
                        rootTransform.FileId,
                        prefabGuid,
                        "m_LocalPosition." + axes[axis],
                        text,
                        "{fileID: 0}"));
                }
            }

            StringBuilder builder = new StringBuilder();
            builder.Append(RenderInstanceObjects(prefabDocuments, fileIds, instanceFileId, prefabGuid, rootGameObject, rootTransform, name, position, parentTransformFileId));

            PrefabInstanceDocument instance = new PrefabInstanceDocument(
                instanceFileId,
                prefabGuid,
                sourceFileId,
                parentTransformFileId,
                modifications,
                new List<PrefabSourceReference>(),
                new List<PrefabSourceReference>(),
                new List<PrefabAddedObject>(),
                new List<PrefabAddedObject>());
            builder.Append(instance.Render());

            return new PrefabInstanceSet(instanceFileId, fileIds[rootGameObjectFileId], builder.ToString(), modifications);
        }

        private static string RenderInstanceObjects(
            IReadOnlyList<PrefabDocument> prefabDocuments,
            Dictionary<long, long> fileIds,
            long instanceFileId,
            string prefabGuid,
            PrefabDocument rootGameObject,
            PrefabDocument rootTransform,
            string? name,
            double[]? position,
            long parentTransformFileId)
        {
            StringBuilder builder = new StringBuilder();
            foreach (PrefabDocument document in prefabDocuments)
            {
                if (document.FileId == rootGameObject.FileId || document.FileId == rootTransform.FileId)
                {
                    continue;
                }

                builder.Append("--- !u!").Append(document.ClassId.ToString(CultureInfo.InvariantCulture))
                    .Append(" &").Append(fileIds[document.FileId].ToString(CultureInfo.InvariantCulture)).Append(" stripped\n");
                builder.Append(document.TypeName).Append(":\n");
                builder.Append("  m_CorrespondingSourceObject: {fileID: ")
                    .Append(document.FileId.ToString(CultureInfo.InvariantCulture))
                    .Append(", guid: ").Append(prefabGuid).Append(", type: 3}\n");
                builder.Append("  m_PrefabInstance: {fileID: ").Append(instanceFileId.ToString(CultureInfo.InvariantCulture)).Append("}\n");
                builder.Append("  m_PrefabAsset: {fileID: 0}\n");
            }

            builder.Append(RenderObject(rootGameObject, fileIds, instanceFileId, prefabGuid, name));
            builder.Append(RenderTransform(rootTransform, fileIds, instanceFileId, prefabGuid, position, parentTransformFileId));
            return builder.ToString();
        }

        private static string RenderObject(
            PrefabDocument source,
            Dictionary<long, long> fileIds,
            long instanceFileId,
            string prefabGuid,
            string? name)
        {
            List<string> body = RenderBody(source, fileIds, instanceFileId, prefabGuid);
            if (!string.IsNullOrEmpty(name))
            {
                SetValue(body, "m_Name", name!);
            }

            return "--- !u!" + source.ClassId.ToString(CultureInfo.InvariantCulture)
                + " &" + fileIds[source.FileId].ToString(CultureInfo.InvariantCulture) + "\n"
                + RenderLines(body);
        }

        private static string RenderTransform(
            PrefabDocument source,
            Dictionary<long, long> fileIds,
            long instanceFileId,
            string prefabGuid,
            double[]? position,
            long parentTransformFileId)
        {
            List<string> body = RenderBody(source, fileIds, instanceFileId, prefabGuid);
            SetFlowFileId(body, "m_Father", parentTransformFileId);
            if (position != null)
            {
                SetValue(body, "m_LocalPosition", FormatPosition(position));
            }

            return "--- !u!" + source.ClassId.ToString(CultureInfo.InvariantCulture)
                + " &" + fileIds[source.FileId].ToString(CultureInfo.InvariantCulture) + "\n"
                + RenderLines(body);
        }

        /// <summary>
        /// The body of a source document with the instance wiring and the file ids of the source
        /// objects rewritten to the ids the instance uses.
        /// </summary>
        private static List<string> RenderBody(
            PrefabDocument source,
            Dictionary<long, long> fileIds,
            long instanceFileId,
            string prefabGuid)
        {
            List<string> body = new List<string>();
            foreach (string line in source.Body)
            {
                string rewritten = line;
                foreach (KeyValuePair<long, long> entry in fileIds)
                {
                    rewritten = RewriteFileId(rewritten, entry.Key, entry.Value);
                }

                body.Add(rewritten);
            }

            SetValue(body, "m_CorrespondingSourceObject", "{fileID: " + source.FileId.ToString(CultureInfo.InvariantCulture) + ", guid: " + prefabGuid + ", type: 3}");
            SetFlowFileId(body, "m_PrefabInstance", instanceFileId);
            return body;
        }

        private static string RenderLines(List<string> body)
        {
            StringBuilder builder = new StringBuilder();
            foreach (string line in body)
            {
                builder.Append(line);
            }

            return builder.ToString();
        }

        private static string RewriteFileId(string line, long oldFileId, long newFileId)
        {
            string needle = "{fileID: " + oldFileId.ToString(CultureInfo.InvariantCulture) + "}";
            string replacement = "{fileID: " + newFileId.ToString(CultureInfo.InvariantCulture) + "}";
            return line.Replace(needle, replacement, StringComparison.Ordinal);
        }

        private static void SetValue(List<string> body, string key, string value)
        {
            for (int index = 0; index < body.Count; index++)
            {
                string content = SceneYamlContent(body[index]);
                int colon = content.IndexOf(':', StringComparison.Ordinal);
                if (colon < 0)
                {
                    continue;
                }

                if (!string.Equals(content[..colon].Trim(), key, StringComparison.Ordinal))
                {
                    continue;
                }

                body[index] = content[..(colon + 1)] + " " + value + Terminator(body[index]);
                return;
            }
        }

        private static void SetFlowFileId(List<string> body, string key, long fileId)
        {
            for (int index = 0; index < body.Count; index++)
            {
                string content = SceneYamlContent(body[index]);
                int colon = content.IndexOf(':', StringComparison.Ordinal);
                if (colon < 0)
                {
                    continue;
                }

                if (!string.Equals(content[..colon].Trim(), key, StringComparison.Ordinal))
                {
                    continue;
                }

                body[index] = content[..(colon + 1)] + " {fileID: " + fileId.ToString(CultureInfo.InvariantCulture) + "}" + Terminator(body[index]);
                return;
            }
        }

        private static string SceneYamlContent(string line)
        {
            if (line.EndsWith("\r\n", StringComparison.Ordinal))
            {
                return line[..^2];
            }

            return line.EndsWith('\n') ? line[..^1] : line;
        }

        private static string Terminator(string line)
        {
            if (line.EndsWith("\r\n", StringComparison.Ordinal))
            {
                return "\r\n";
            }

            return line.EndsWith('\n') ? "\n" : string.Empty;
        }

        private static string[] ReadPosition(PrefabDocument transform)
        {
            string? value = PrefabOverrideDiff.ReadProperty(transform, "m_LocalPosition");
            string[] axes = new string[3];
            for (int axis = 0; axis < axes.Length; axis++)
            {
                string[] names = new[] { "x", "y", "z" };
                axes[axis] = PrefabOverrideDiff.ReadFlowMember(value ?? string.Empty, names[axis]) ?? "0";
            }

            return axes;
        }

        private static string FormatPosition(double[] position)
        {
            string[] axes = new string[3];
            for (int axis = 0; axis < axes.Length; axis++)
            {
                double value = axis < position.Length ? position[axis] : 0;
                axes[axis] = value.ToString("R", CultureInfo.InvariantCulture);
            }

            return "{x: " + axes[0] + ", y: " + axes[1] + ", z: " + axes[2] + "}";
        }

        private static bool SameNumber(string source, string value)
        {
            if (double.TryParse(source, NumberStyles.Float, CultureInfo.InvariantCulture, out double left)
                && double.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out double right))
            {
                return Math.Abs(left - right) < 0.000001;
            }

            return string.Equals(source, value, StringComparison.Ordinal);
        }
    }
}
