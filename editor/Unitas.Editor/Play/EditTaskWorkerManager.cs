using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    /// <summary>
    /// A structured edit-task failure: a machine-readable kind plus a message.
    /// Mirrors the worker's EditTaskFailure in crates/unitas-build/src/control.rs
    /// (EDIT_TASK_PROTOCOL_VERSION must stay in sync with EditTaskProtocolVersion).
    /// </summary>
    public sealed class EditTaskFailure
    {
        public const string KindUnsupportedTask = "unsupported_task";
        public const string KindTaskFailed = "task_failed";
        public const string KindInvalidRequest = "invalid_request";
        public const string KindWorkerUnavailable = "worker_unavailable";

        public EditTaskFailure(string kind, string message)
        {
            Kind = kind;
            Message = message;
        }

        public string Kind { get; }

        public string Message { get; }
    }

    /// <summary>
    /// One capability row from the worker's edit_task_describe answer.
    /// </summary>
    public sealed class EditTaskCapability
    {
        public EditTaskCapability(string kind, bool supported)
        {
            Kind = kind;
            Supported = supported;
        }

        public string Kind { get; }

        public bool Supported { get; }
    }

    /// <summary>
    /// A typed result of one edit-task round trip: either JSON result data or a
    /// structured worker failure. Transport failures (worker exited, timed out,
    /// closed the line) surface as McpError like every other worker command.
    /// </summary>
    public sealed class EditTaskOutcome
    {
        public EditTaskOutcome(JsonObject result)
        {
            Result = result;
            Failure = null;
        }

        public EditTaskOutcome(EditTaskFailure failure)
        {
            Result = null;
            Failure = failure;
        }

        public JsonObject? Result { get; }

        public EditTaskFailure? Failure { get; }

        public bool Succeeded => Result != null;
    }

    /// <summary>
    /// Owns the disposable task workers this manager started: sends the versioned
    /// edit_task protocol over the worker's JSON-line control connection,
    /// normalizes responses into EditTaskOutcome, and disposes only the workers
    /// it started. The editor never interprets or executes project code itself;
    /// a task the worker cannot run answers the structured unsupported_task
    /// failure, which keeps capability discovery honest.
    /// </summary>
    public sealed class EditTaskWorkerManager : IDisposable
    {
        public const string EditTaskCommand = "edit_task";
        public const string EditTaskDescribeCommand = "edit_task_describe";

        // Mirrors EDIT_TASK_PROTOCOL_VERSION in crates/unitas-build/src/control.rs.
        public const ulong ProtocolVersion = 1;

        private readonly PlayWorkerFactory workerFactory;
        private readonly List<IPlayWorker> ownedWorkers = new List<IPlayWorker>();
        private readonly object gate = new object();
        private bool disposed;

        public EditTaskWorkerManager(PlayWorkerFactory workerFactory)
        {
            this.workerFactory = workerFactory ?? DefaultWorkerFactory;
        }
        /// <summary>
        /// Starts a fresh owned task worker and asks it which edit-task kinds it
        /// can execute. Transport problems throw; a healthy worker answers with
        /// its capability catalog and protocol version.
        /// </summary>
        public IReadOnlyList<EditTaskCapability> DescribeTasks(out ulong protocolVersion)
        {
            ThrowIfDisposed();
            IPlayWorker worker = StartOwnedWorker();
            try
            {
                JsonObject response = worker.SendCommand(new JsonObject
                {
                    ["cmd"] = EditTaskDescribeCommand,
                    ["v"] = ProtocolVersion,
                });
                protocolVersion = ReadProtocolVersion(response);
                return ReadCapabilities(response);
            }
            catch
            {
                DisposeWorker(worker);
                throw;
            }
        }

        /// <summary>
        /// Starts a fresh owned task worker and executes one edit task.
        /// Structured worker failures (unsupported task, task failure, invalid
        /// request) return a failed EditTaskOutcome; transport failure throws.
        /// The worker is disposed in both cases: a task worker serves exactly
        /// one task, so a crash or wedge never contaminates the next request.
        /// </summary>
        public EditTaskOutcome ExecuteTask(
            string taskKind,
            string projectName,
            string projectRoot,
            JsonObject? arguments = null)
        {
            if (string.IsNullOrWhiteSpace(taskKind))
            {
                throw new ArgumentException("edit task kind must not be empty.", nameof(taskKind));
            }

            ThrowIfDisposed();
            IPlayWorker worker = StartOwnedWorker();
            EditTaskOutcome outcome;
            try
            {
                JsonObject command = new JsonObject
                {
                    ["cmd"] = EditTaskCommand,
                    ["v"] = ProtocolVersion,
                    ["task"] = taskKind,
                    ["project"] = new JsonObject
                    {
                        ["name"] = projectName ?? string.Empty,
                        ["root"] = projectRoot ?? string.Empty,
                    },
                    ["args"] = arguments?.DeepClone() ?? new JsonObject(),
                };
                JsonObject response = worker.SendCommand(command);
                outcome = ReadOutcome(response);
            }
            finally
            {
                // One task per worker: the child is released whether the task
                // succeeded, failed structurally, or the transport threw.
                DisposeWorker(worker);
            }

            return outcome;
        }

        public void Dispose()
        {
            lock (gate)
            {
                if (disposed)
                {
                    return;
                }

                disposed = true;
                foreach (IPlayWorker worker in ownedWorkers)
                {
                    worker.Dispose();
                }

                ownedWorkers.Clear();
            }
        }

        private static WorkerProcess DefaultWorkerFactory(string? bundleDirectory)
        {
            return WorkerProcess.StartDefault(bundleDirectory);
        }

        private IPlayWorker StartOwnedWorker()
        {
            IPlayWorker worker = workerFactory(null);
            lock (gate)
            {
                if (disposed)
                {
                    worker.Dispose();
                    throw new ObjectDisposedException(nameof(EditTaskWorkerManager));
                }

                ownedWorkers.Add(worker);
            }

            return worker;
        }

        private void DisposeWorker(IPlayWorker worker)
        {
            lock (gate)
            {
                ownedWorkers.Remove(worker);
            }

            worker.Dispose();
        }

        private void ThrowIfDisposed()
        {
            lock (gate)
            {
                ObjectDisposedException.ThrowIf(disposed, this);
            }
        }

        private static ulong ReadProtocolVersion(JsonObject response)
        {
            if (response["version"] is JsonValue value)
            {
                // JsonValuePrimitive<ulong> answers neither decimal nor string
                // TryGetValue, so read the raw JSON text back.
                if (value.TryGetValue(out decimal number))
                {
                    return (ulong)number;
                }

                if (ulong.TryParse(
                        value.ToJsonString(),
                        NumberStyles.Integer,
                        CultureInfo.InvariantCulture,
                        out ulong parsed))
                {
                    return parsed;
                }
            }

            throw new McpError.InvalidRequest(
                "edit_task_describe response carries no protocol version");
        }

        private static List<EditTaskCapability> ReadCapabilities(JsonObject response)
        {
            if (response["ok"] is JsonValue okValue
                && okValue.TryGetValue(out bool ok)
                && !ok)
            {
                throw new McpError.InvalidRequest(
                    "edit_task_describe failed: " + DescribeErrorText(response));
            }

            if (response["tasks"] is not JsonArray tasks)
            {
                throw new McpError.InvalidRequest(
                    "edit_task_describe response carries no task catalog");
            }

            List<EditTaskCapability> capabilities = new List<EditTaskCapability>();
            foreach (JsonNode? entry in tasks)
            {
                if (entry is JsonObject task
                    && task["kind"] is JsonValue kindValue
                    && kindValue.TryGetValue(out string? kind)
                    && task["supported"] is JsonValue supportedValue
                    && supportedValue.TryGetValue(out bool supported))
                {
                    capabilities.Add(new EditTaskCapability(kind, supported));
                }
            }

            return capabilities;
        }

        private static EditTaskOutcome ReadOutcome(JsonObject response)
        {
            bool ok = response["ok"] is JsonValue okValue && okValue.TryGetValue(out bool okFlag) && okFlag;
            if (ok)
            {
                JsonObject result = response["result"] as JsonObject ?? new JsonObject();
                return new EditTaskOutcome(result);
            }

            if (response["error"] is JsonObject error)
            {
                string kind = error["kind"] is JsonValue kindValue
                    && kindValue.TryGetValue(out string? kindText)
                    && !string.IsNullOrWhiteSpace(kindText)
                    ? kindText
                    : EditTaskFailure.KindTaskFailed;
                string message = error["message"] is JsonValue messageValue
                    && messageValue.TryGetValue(out string? messageText)
                    ? messageText
                    : "edit task failed";
                return new EditTaskOutcome(new EditTaskFailure(kind, message));
            }

            // Legacy plain-string errors stay a structured task_failed so
            // consumers only handle one failure shape.
            return new EditTaskOutcome(new EditTaskFailure(
                EditTaskFailure.KindTaskFailed,
                DescribeErrorText(response)));
        }

        private static string DescribeErrorText(JsonObject response)
        {
            return response["error"] is JsonValue value && value.TryGetValue(out string? text)
                ? text
                : "edit task failed without a worker error";
        }
    }
}
