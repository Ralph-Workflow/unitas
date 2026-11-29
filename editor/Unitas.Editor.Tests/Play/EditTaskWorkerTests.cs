using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests.Play
{
    public static class EditTaskWorkerTests
    {
        public static void Run()
        {
            SerializeVersionedRequestAndNormalizeStructuredResponses();
            NormalizeLegacyStringErrorAsTaskFailed();
            UnsupportedTaskOutcomeCarriesWorkerKindAndMessage();
            DescribeTasksReadsCatalogAndVersion();
            ExecuteTaskDisposesTheWorkerAfterAStructuredFailure();
            TransportFailureStillDisposesTheWorker();
            ManagerDisposalReleasesOnlyOwnedWorkers();
            DescribingAfterDisposalRefusesAndDisposesTheWorker();
            RealWorkerRoundTripExecutesAndReportsUnsupportedTask();
        }

        private static void SerializeVersionedRequestAndNormalizeStructuredResponses()
        {
            using RecordingWorker worker = new RecordingWorker();
            worker.EnqueueResponse(new JsonObject
            {
                ["ok"] = true,
                ["result"] = new JsonObject { ["value"] = 42 },
            });
            using (EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker))
            {
                EditTaskOutcome outcome = manager.ExecuteTask(
                    "bake_nav",
                    "marble-rush",
                    "/tmp/project",
                    new JsonObject { ["level"] = "arena-2" });

                Check.That("edit_task: the task outcome is a success", outcome.Succeeded);
                Check.Equal(
                    "edit_task: the result payload round-trips",
                    "42",
                    Text(outcome.Result?["value"]));

                JsonObject sent = worker.LastCommand!;
                Check.Equal(
                    "edit_task: the command name is edit_task",
                    "edit_task",
                    Text(sent["cmd"]));
                Check.Equal("edit_task: the protocol version is stamped", "1", Text(sent["v"]));
                Check.Equal("edit_task: the task kind is stamped", "bake_nav", Text(sent["task"]));
                Check.Equal(
                    "edit_task: the project name is stamped",
                    "marble-rush",
                    Text(sent["project"]?["name"]));
                Check.Equal(
                    "edit_task: the project root is stamped",
                    "/tmp/project",
                    Text(sent["project"]?["root"]));
                Check.Equal(
                    "edit_task: the arguments are stamped",
                    "arena-2",
                    Text(sent["args"]?["level"]));
            }
        }

        private static void NormalizeLegacyStringErrorAsTaskFailed()
        {
            using RecordingWorker worker = new RecordingWorker();
            worker.EnqueueResponse(new JsonObject
            {
                ["ok"] = false,
                ["error"] = "legacy plain failure text",
            });
            using (EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker))
            {
                EditTaskOutcome outcome = manager.ExecuteTask("bake_nav", "p", "/tmp/p");

                Check.That("edit_task: the outcome is a failure", !outcome.Succeeded);
                Check.Equal(
                    "edit_task: a legacy string error normalizes to task_failed",
                    EditTaskFailure.KindTaskFailed,
                    outcome.Failure?.Kind ?? string.Empty);
                Check.Equal(
                    "edit_task: the legacy message survives normalization",
                    "legacy plain failure text",
                    outcome.Failure?.Message ?? string.Empty);
            }
        }

        private static void UnsupportedTaskOutcomeCarriesWorkerKindAndMessage()
        {
            using RecordingWorker worker = new RecordingWorker();
            worker.EnqueueResponse(new JsonObject
            {
                ["ok"] = false,
                ["error"] = new JsonObject
                {
                    ["kind"] = EditTaskFailure.KindUnsupportedTask,
                    ["message"] = "the worker cannot execute bake_nav",
                },
            });
            using (EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker))
            {
                EditTaskOutcome outcome = manager.ExecuteTask("bake_nav", "p", "/tmp/p");

                Check.That("edit_task: the outcome is a failure", !outcome.Succeeded);
                Check.Equal(
                    "edit_task: the structured kind survives the round trip",
                    EditTaskFailure.KindUnsupportedTask,
                    outcome.Failure?.Kind ?? string.Empty);
                Check.Equal(
                    "edit_task: the structured message survives the round trip",
                    "the worker cannot execute bake_nav",
                    outcome.Failure?.Message ?? string.Empty);
            }
        }

        private static void DescribeTasksReadsCatalogAndVersion()
        {
            using RecordingWorker worker = new RecordingWorker();
            worker.EnqueueResponse(new JsonObject
            {
                ["ok"] = true,
                ["version"] = 1,
                ["tasks"] = new JsonArray(
                    new JsonObject { ["kind"] = "compile_scripts", ["supported"] = true },
                    new JsonObject { ["kind"] = "bake_nav", ["supported"] = false }),
            });
            using (EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker))
            {
                IReadOnlyList<EditTaskCapability> capabilities = manager.DescribeTasks(out ulong version);

                Check.Equal("edit_task: the worker protocol version is reported", "1", version.ToString(CultureInfo.InvariantCulture));
                Check.Equal("edit_task: the catalog lists both kinds", 2, capabilities.Count);
                Check.Equal(
                    "edit_task: the supported kind is reported",
                    "compile_scripts",
                    capabilities[0].Kind);
                Check.That("edit_task: the supported kind claims support", capabilities[0].Supported);
                Check.Equal(
                    "edit_task: the unsupported kind is reported",
                    "bake_nav",
                    capabilities[1].Kind);
                Check.That("edit_task: the unsupported kind claims no support", !capabilities[1].Supported);

                JsonObject sent = worker.LastCommand!;
                Check.Equal(
                    "edit_task: the describe command name is edit_task_describe",
                    "edit_task_describe",
                    Text(sent["cmd"]));
                Check.Equal(
                    "edit_task: the describe request is versioned",
                    "1",
                    Text(sent["v"]));
            }
        }

        private static void ExecuteTaskDisposesTheWorkerAfterAStructuredFailure()
        {
            using RecordingWorker worker = new RecordingWorker();
            worker.EnqueueResponse(new JsonObject
            {
                ["ok"] = false,
                ["error"] = new JsonObject
                {
                    ["kind"] = EditTaskFailure.KindTaskFailed,
                    ["message"] = "compilation failed",
                },
            });
            using (EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker))
            {
                manager.ExecuteTask("compile_scripts", "p", "/tmp/p");
                Check.That(
                    "edit_task: a structurally failed task still releases its worker",
                    worker.Disposed);
            }
        }

        private static void TransportFailureStillDisposesTheWorker()
        {
            using ThrowingWorker worker = new ThrowingWorker();
            using (EditTaskWorkerManager manager = new EditTaskWorkerManager(_ => worker))
            {
                bool reported = false;
                try
                {
                    manager.ExecuteTask("bake_nav", "p", "/tmp/p");
                }
                catch (McpError.InvalidRequest error)
                {
                    reported = error.Message.Contains("worker process exited", StringComparison.Ordinal);
                }

                Check.That(
                    "edit_task: a transport failure surfaces as a session-ended error",
                    reported);
                Check.That(
                    "edit_task: a transport failure still releases its worker",
                    worker.Disposed);
            }
        }

        private static void ManagerDisposalReleasesOnlyOwnedWorkers()
        {
            using OwnedTrackingManagerScope scope = new OwnedTrackingManagerScope(true);
            using (scope.Manager)
            {
                scope.OwnedWorker.EnqueueResponse(new JsonObject
                {
                    ["ok"] = true,
                    ["result"] = new JsonObject(),
                });
                scope.Manager.ExecuteTask("bake_nav", "p", "/tmp/p");
                Check.That(
                    "edit_task: a completed task already released its worker",
                    scope.OwnedWorker.Disposed);

                scope.UnownedWorker.EnqueueResponse(new JsonObject
                {
                    ["ok"] = true,
                    ["result"] = new JsonObject(),
                });
                scope.Manager.ExecuteTask("bake_nav", "p", "/tmp/p");
                Check.That(
                    "edit_task: the second task's worker was also released after use",
                    scope.UnownedWorker.Disposed);
            }

            Check.That(
                "edit_task: manager disposal does not double-dispose released workers",
                scope.OwnedWorker.DisposeCount == 1
                && scope.UnownedWorker.DisposeCount == 1);
        }

        private static void DescribingAfterDisposalRefusesAndDisposesTheWorker()
        {
            using RecordingWorker worker = new RecordingWorker();
            using ManagerScope scope = new ManagerScope(worker);
            scope.Manager.Dispose();

            bool refused = false;
            try
            {
                scope.Manager.DescribeTasks(out _);
            }
            catch (ObjectDisposedException)
            {
                refused = true;
            }

            Check.That("edit_task: a disposed manager refuses new work", refused);
            Check.That(
                "edit_task: a disposed manager never hands out a fresh worker",
                scope.FactoryCalls == 0);
        }

        // A real round trip against the built unitas-player proves the wire
        // shape end to end: the worker answers describe with a version and a
        // task catalog, and a task kind it cannot yet execute answers the
        // structured unsupported_task failure instead of a fabricated success.
        private static void RealWorkerRoundTripExecutesAndReportsUnsupportedTask()
        {
            string playerBinary = WorkerProcess.ResolvePlayerBinaryPath();
            Check.That(
                "edit_task: the real worker binary resolved for the round trip",
                File.Exists(playerBinary));
            using WorkerProcess worker = WorkerProcess.StartDefault(null);
            JsonObject describe = worker.SendCommand(new JsonObject
            {
                ["cmd"] = EditTaskWorkerManager.EditTaskDescribeCommand,
                ["v"] = EditTaskWorkerManager.ProtocolVersion,
            });
            Check.That(
                "edit_task: the real worker answers describe",
                describe["ok"]?.GetValue<bool>() == true);
            Check.Equal(
                "edit_task: the real worker speaks the pinned protocol version",
                "1",
                Text(describe["version"]));
            Check.That(
                "edit_task: the real worker reports a task catalog",
                describe["tasks"] is JsonArray);

            JsonObject execute = worker.SendCommand(new JsonObject
            {
                ["cmd"] = EditTaskWorkerManager.EditTaskCommand,
                ["v"] = EditTaskWorkerManager.ProtocolVersion,
                ["task"] = "no_such_task_kind",
                ["project"] = new JsonObject
                {
                    ["name"] = "probe",
                    ["root"] = Directory.GetCurrentDirectory(),
                },
                ["args"] = new JsonObject(),
            });
            Check.That(
                "edit_task: an unknown task kind is a structured refusal, not a success",
                execute["ok"]?.GetValue<bool>() == false
                && Text(execute["error"]?["kind"]) == EditTaskFailure.KindUnsupportedTask);
        }

        private static string Text(JsonNode? node)
        {
            return node is JsonValue value && value.TryGetValue(out string? text)
                ? text
                : node?.ToJsonString() ?? string.Empty;
        }

        private sealed class ManagerScope : IDisposable
        {
            public EditTaskWorkerManager Manager { get; }

            public int FactoryCalls { get; private set; }

            public ManagerScope(IPlayWorker worker)
            {
                Manager = new EditTaskWorkerManager(_ =>
                {
                    FactoryCalls++;
                    return worker;
                });
            }

            public void Dispose()
            {
                // Dispose is idempotent on the manager; the scope only mirrors it.
                Manager.Dispose();
            }
        }

        private sealed class OwnedTrackingManagerScope : IDisposable
        {
            public RecordingWorker OwnedWorker { get; } = new RecordingWorker();

            public RecordingWorker UnownedWorker { get; } = new RecordingWorker();

            public EditTaskWorkerManager Manager { get; }

            public OwnedTrackingManagerScope(bool firstIsOwned)
            {
                bool nextIsOwned = firstIsOwned;
                Manager = new EditTaskWorkerManager(_ =>
                {
                    bool isOwned = nextIsOwned;
                    nextIsOwned = false;
                    return isOwned ? (IPlayWorker)OwnedWorker : UnownedWorker;
                });
            }

            public void Dispose()
            {
                Manager.Dispose();
                OwnedWorker.Dispose();
                UnownedWorker.Dispose();
            }
        }

        private sealed class RecordingWorker : IPlayWorker
        {
            private readonly Queue<JsonObject> responses = new Queue<JsonObject>();

            public JsonObject? LastCommand { get; private set; }

            public bool Disposed { get; private set; }

            public int DisposeCount { get; private set; }

            public bool HasExited => false;

            public int? ExitCode => null;

            public int? ProcessId => 4242;

            public void EnqueueResponse(JsonObject response)
            {
                responses.Enqueue(response);
            }

            public JsonObject SendCommand(JsonObject command)
            {
                LastCommand = command;
                if (responses.Count == 0)
                {
                    throw new McpError.InvalidRequest("play session ended: worker process exited (test queue empty)");
                }

                return responses.Dequeue();
            }

            public void Kill()
            {
            }

            public void Dispose()
            {
                Disposed = true;
                DisposeCount++;
            }
        }

        private sealed class ThrowingWorker : IPlayWorker
        {
            public bool Disposed { get; private set; }

            public bool HasExited => false;

            public int? ExitCode => null;

            public int? ProcessId => null;

            public JsonObject SendCommand(JsonObject command)
            {
                throw new McpError.InvalidRequest("play session ended: worker process exited (transport failure)");
            }

            public void Kill()
            {
            }

            public void Dispose()
            {
                Disposed = true;
            }
        }
    }
}
