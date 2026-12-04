namespace Unitas.Editor.Scene
{
    public enum SceneOpKind
    {
        SetProperty,
        CreateGameObject,
        DestroyGameObject,
        Reparent,
        SetActive,
        DuplicateGameObject,
    }

    /// <summary>
    /// The file a scene edit writes. Undoing the edit puts the previous content back,
    /// so the edit and the file it wrote change and change back together.
    /// </summary>
    public sealed class SceneFileEdit
    {
        public SceneFileEdit(string path, string before, string after)
        {
            Path = path ?? string.Empty;
            Before = before ?? string.Empty;
            After = after ?? string.Empty;
        }

        /// <summary>The file the edit writes.</summary>
        public string Path { get; }

        /// <summary>The content the file holds before the edit.</summary>
        public string Before { get; }

        /// <summary>The content the file holds after the edit.</summary>
        public string After { get; }

        /// <summary>The same file seen from the other side: what it wrote becomes what it restores.</summary>
        public SceneFileEdit Flipped()
        {
            return new SceneFileEdit(Path, After, Before);
        }
    }

    /// <summary>
    /// A reversible scene edit. The inverse op returned by SceneDocument.Apply carries the
    /// document text from before the edit, so applying it restores that text verbatim.
    /// </summary>
    public sealed class SceneOp
    {
        private SceneOp(
            SceneOpKind kind,
            long fileId,
            long parentFileId,
            string propertyPath,
            string value,
            string objectName,
            string documentSnapshot,
            SceneFileEdit? fileEdit)
        {
            Kind = kind;
            FileId = fileId;
            ParentFileId = parentFileId;
            PropertyPath = propertyPath;
            Value = value;
            ObjectName = objectName;
            DocumentSnapshot = documentSnapshot;
            FileEdit = fileEdit;
        }

        public SceneOpKind Kind { get; }

        public long FileId { get; }

        public long ParentFileId { get; }

        public string PropertyPath { get; }

        public string Value { get; }

        public string ObjectName { get; }

        public string DocumentSnapshot { get; }

        /// <summary>The file this edit writes, or null when it writes no file.</summary>
        public SceneFileEdit? FileEdit { get; }

        public static SceneOp SetProperty(long fileId, string path, string value)
        {
            return new SceneOp(
                SceneOpKind.SetProperty,
                fileId,
                0,
                path ?? string.Empty,
                value ?? string.Empty,
                string.Empty,
                string.Empty,
                null);
        }

        public static SceneOp CreateGameObject(string name, long parentFileId)
        {
            return new SceneOp(
                SceneOpKind.CreateGameObject,
                0,
                parentFileId,
                string.Empty,
                string.Empty,
                name ?? string.Empty,
                string.Empty,
                null);
        }

        public static SceneOp DestroyGameObject(long fileId)
        {
            return new SceneOp(
                SceneOpKind.DestroyGameObject,
                fileId,
                0,
                string.Empty,
                string.Empty,
                string.Empty,
                string.Empty,
                null);
        }

        /// <summary>Moves one object under a new parent; a parent file id of 0 is the scene root.</summary>
        public static SceneOp Reparent(long fileId, long parentFileId)
        {
            return new SceneOp(
                SceneOpKind.Reparent,
                fileId,
                parentFileId,
                string.Empty,
                string.Empty,
                string.Empty,
                string.Empty,
                null);
        }

        public static SceneOp SetActive(long fileId, bool active)
        {
            return new SceneOp(
                SceneOpKind.SetActive,
                fileId,
                0,
                string.Empty,
                active ? "1" : "0",
                string.Empty,
                string.Empty,
                null);
        }

        /// <summary>
        /// Copies one object. A parent file id of -1 keeps the source object's parent,
        /// 0 moves the copy to the scene root and a positive id names the new parent.
        /// </summary>
        public static SceneOp DuplicateGameObject(long fileId, string name, long parentFileId)
        {
            return new SceneOp(
                SceneOpKind.DuplicateGameObject,
                fileId,
                parentFileId,
                string.Empty,
                string.Empty,
                name ?? string.Empty,
                string.Empty,
                null);
        }

        public SceneOp WithSnapshot(string documentSnapshot)
        {
            return new SceneOp(
                Kind,
                FileId,
                ParentFileId,
                PropertyPath,
                Value,
                ObjectName,
                documentSnapshot ?? string.Empty,
                FileEdit);
        }

        /// <summary>The same edit with the file it writes attached to it.</summary>
        public SceneOp WithFileEdit(SceneFileEdit fileEdit)
        {
            return new SceneOp(
                Kind,
                FileId,
                ParentFileId,
                PropertyPath,
                Value,
                ObjectName,
                DocumentSnapshot,
                fileEdit);
        }
    }
}
