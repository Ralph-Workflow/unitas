using System;
using System.Collections.Generic;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public sealed record DiagnosticEntry(
        string Severity,
        string Category,
        string Path,
        string Message,
        string Origin,
        long Time)
    {
        public JsonObject ToValue()
        {
            return new JsonObject
            {
                ["severity"] = Severity,
                ["category"] = Category,
                ["path"] = Path,
                ["message"] = Message,
                ["origin"] = Origin,
                ["time"] = Time,
            };
        }
    }

    public sealed class DiagnosticsStore
    {
        public const int DefaultCapacity = 256;

        private readonly IClock clock;
        private readonly Queue<DiagnosticEntry> entries = new Queue<DiagnosticEntry>();
        private readonly object storeLock = new object();

        public DiagnosticsStore(IClock? clock = null, int capacity = DefaultCapacity)
        {
            if (capacity <= 0)
            {
                throw new McpError.InvalidParams("diagnostics store capacity must be positive");
            }

            this.clock = clock ?? new SystemClock();
            Capacity = capacity;
        }

        public int Capacity { get; }

        public int Count
        {
            get
            {
                lock (storeLock)
                {
                    return entries.Count;
                }
            }
        }

        public void Ingest(string severity, string category, string path, string message, string origin)
        {
            DiagnosticEntry entry = new DiagnosticEntry(
                severity ?? string.Empty,
                category ?? string.Empty,
                path ?? string.Empty,
                message ?? string.Empty,
                origin ?? string.Empty,
                clock.NowMs());
            lock (storeLock)
            {
                entries.Enqueue(entry);
                while (entries.Count > Capacity)
                {
                    entries.Dequeue();
                }
            }
        }

        public IReadOnlyList<DiagnosticEntry> Snapshot()
        {
            lock (storeLock)
            {
                return new List<DiagnosticEntry>(entries);
            }
        }
    }
}
