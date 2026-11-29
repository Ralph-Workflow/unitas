using System;

namespace Unitas.Editor.Mcp
{
    public sealed class EditorRuntime : IDisposable
    {
        private readonly PlaySessionManager playSessions;
        private readonly EditTaskWorkerManager? editTaskWorkers;

        public EditorRuntime(McpHost host, PlaySessionManager playSessions)
            : this(host, playSessions, null)
        {
        }

        public EditorRuntime(
            McpHost host,
            PlaySessionManager playSessions,
            EditTaskWorkerManager? editTaskWorkers)
        {
            ArgumentNullException.ThrowIfNull(host);
            ArgumentNullException.ThrowIfNull(playSessions);
            Host = host;
            this.playSessions = playSessions;
            this.editTaskWorkers = editTaskWorkers;
        }

        public McpHost Host { get; }

        public EditTaskWorkerManager? EditTaskWorkers => editTaskWorkers;

        public void Dispose()
        {
            playSessions.Dispose();
            editTaskWorkers?.Dispose();
        }
    }
}
