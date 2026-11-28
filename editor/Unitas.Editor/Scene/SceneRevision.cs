namespace Unitas.Editor.Scene
{
    /// <summary>
    /// The revision of one scene document and the actor of its newest change. A write that
    /// names an older revision is a conflict: it changes nothing and names the newer change.
    /// </summary>
    public sealed class SceneRevision
    {
        public SceneRevision()
        {
            Actor = string.Empty;
            SessionId = string.Empty;
            Tool = string.Empty;
        }

        /// <summary>The revision of the document. It starts at one and grows with every change.</summary>
        public long Number { get; private set; } = 1;

        /// <summary>The agent that made the newest change.</summary>
        public string Actor { get; private set; }

        /// <summary>The session that made the newest change.</summary>
        public string SessionId { get; private set; }

        /// <summary>The tool that made the newest change.</summary>
        public string Tool { get; private set; }

        public void Advance(string actor, string sessionId, string tool)
        {
            Number++;
            Actor = actor;
            SessionId = sessionId;
            Tool = tool;
        }
    }
}
