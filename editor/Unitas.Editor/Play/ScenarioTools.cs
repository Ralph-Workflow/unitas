using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading;
using Unitas.Bridge.Playtest;

namespace Unitas.Editor.Mcp
{
    public static class ScenarioTools
    {
        public const string ScenarioRunOrigin = "unitas://scenario/run";

        private const int PathSearchDepth = 8;

        // Every step result names the process that ran it: the authoring steps
        // stay in the editor instance, the play document runs in a worker.
        private const string EditorOrigin = "editor";
        private const string WorkerOrigin = "worker";

        // The worker's error output arrives on its own thread, so a failure
        // reads the tail once the worker is gone.
        private const int DiagnosticsWaitMilliseconds = 500;
        private const int DiagnosticsPollMilliseconds = 25;
        private const int DiagnosticsLineLimit = 10;

        // A worker that has exited closes its error output, so the wait for
        // that end is bounded and short.
        private static readonly TimeSpan DiagnosticsStreamTimeout = TimeSpan.FromSeconds(5);

        private const string EditorToolStep = "editor_tool";
        private const string EditorFileDigestStep = "editor_file_digest";
        private const string EditorAssertFileUnchangedStep = "editor_assert_file_unchanged";
        private const string EditorAssertFileChangedStep = "editor_assert_file_changed";

        private static readonly string[] EditorStepKinds =
        {
            EditorToolStep,
            EditorFileDigestStep,
            EditorAssertFileUnchangedStep,
            EditorAssertFileChangedStep,
        };

        private sealed class EditorStep
        {
            public EditorStep(string kind, JsonObject body)
            {
                Kind = kind;
                Body = body;
            }

            public string Kind { get; }

            public JsonObject Body { get; }
        }

        // A created object's fileID is assigned at apply time, so a scenario that
        // creates and then destroys the same object references it as
        // "$create.fileId" instead of pinning a value that scene growth invalidates.
        private const string CreatedFileIdReference = "$create.fileId";

        private static readonly HashSet<string> CreatedFileIdTools =
            new HashSet<string>(StringComparer.Ordinal)
            {
                "scene.create_object",
                "scene.duplicate_object",
            };

        internal static void SubstituteCreatedFileId(JsonObject arguments, JsonNode? createdFileId, string tool)
        {
            bool referenced = false;
            foreach (KeyValuePair<string, JsonNode?> pair in arguments)
            {
                if (pair.Value is JsonValue value
                    && value.TryGetValue(out string? text)
                    && string.Equals(text, CreatedFileIdReference, StringComparison.Ordinal))
                {
                    referenced = true;
                }
            }

            if (!referenced)
            {
                return;
            }

            if (createdFileId == null)
            {
                throw new McpError.InvalidParams(
                    tool + " references " + CreatedFileIdReference
                    + " but no earlier editor step created or duplicated an object");
            }

            foreach (KeyValuePair<string, JsonNode?> pair in arguments)
            {
                if (pair.Value is JsonValue value
                    && value.TryGetValue(out string? text)
                    && string.Equals(text, CreatedFileIdReference, StringComparison.Ordinal))
                {
                    arguments[pair.Key] = createdFileId.DeepClone();
                }
            }
        }

        public static void Register(McpHost host)
        {
            ArgumentNullException.ThrowIfNull(host);
            host.RegisterTool(
                new ToolDefinition(
                    "scenario.run",
                    "Run a declared scenario document (untrusted project text) and return structured per-step and per-checkpoint results",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["scenarioPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["projectPath"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                        },
                        ["required"] = new JsonArray("scenarioPath"),
                    },
                    Scope.ExecuteProjectCode),
                arguments => HandleRun(host, arguments));
        }

        private static ToolOutput HandleRun(McpHost host, JsonNode arguments)
        {
            string callerSessionId = RequireCallerSession(host);
            string scenarioPath = RequireScenarioPath(arguments);
            string? projectPath = ExtractOptionalString(arguments, "projectPath");
            string operationId = host.StartOperation(callerSessionId, "scenario.run", Scope.ExecuteProjectCode);
            host.Operations.UpdateStage(operationId, "running");
            System.Threading.SynchronizationContext? previousContext = System.Threading.SynchronizationContext.Current;
            try
            {
                string scenarioText = LoadScenarioText(scenarioPath, projectPath, out string scenarioDirectory);
                string playText = SplitEditorSteps(scenarioText, out List<EditorStep> editorSteps);
                ScenarioDocument document = ParsePlayDocument(playText);
                string? projectRoot = ResolveScenarioProjectRoot(document, projectPath);
                JsonArray editorResults = RunEditorSteps(host, callerSessionId, editorSteps, projectRoot);
                System.Diagnostics.Stopwatch dbgPhase = System.Diagnostics.Stopwatch.StartNew();
                JsonObject payload = RunPlayPhaseInWorker(playText, projectRoot, scenarioDirectory, editorResults);
                System.Console.WriteLine("DBG playphase=" + dbgPhase.Elapsed.TotalSeconds.ToString("F2", System.Globalization.CultureInfo.InvariantCulture) + "s");
                host.CompleteOperation(operationId, ScenarioRunOrigin, payload);
                return ToolOutput.Untrusted(ScenarioRunOrigin, payload)
                    .WithOperation(operationId);
            }
            catch (McpError error)
            {
                host.FailOperation(operationId, error.Message);
                throw;
            }
            catch (Exception error)
            {
                host.FailOperation(operationId, error.Message);
                throw new McpError.InvalidRequest(error.Message);
            }
            finally
            {
                System.Threading.SynchronizationContext.SetSynchronizationContext(previousContext);
            }
        }

        private static string LoadScenarioText(string scenarioPath, string? projectPath, out string scenarioDirectory)
        {
            string root = string.IsNullOrWhiteSpace(projectPath)
                ? Directory.GetCurrentDirectory()
                : Path.GetFullPath(projectPath);
            string? resolved = ResolveExistingPath(scenarioPath, root);
            if (resolved == null)
            {
                throw new McpError.InvalidRequest("scenario file does not exist: " + scenarioPath);
            }

            string text = File.ReadAllText(resolved);
            scenarioDirectory = Path.GetDirectoryName(resolved) ?? root;
            return ResolveEmbeddedPaths(text, scenarioDirectory);
        }

        private static ScenarioDocument ParsePlayDocument(string json)
        {
            try
            {
                return ScenarioDocument.Parse(json);
            }
            catch (ScenarioFormatException error)
            {
                throw new McpError.InvalidRequest("scenario document is invalid: " + error.Message);
            }
        }

        private static string? ResolveScenarioProjectRoot(ScenarioDocument document, string? projectPath)
        {
            string root = string.IsNullOrWhiteSpace(projectPath)
                ? Directory.GetCurrentDirectory()
                : Path.GetFullPath(projectPath);
            return ResolveProjectRoot(document, root);
        }

        // Editor steps are the authoring half of a scenario: they run the
        // editor's own commands before the play phase starts, so a scenario can
        // edit a scene, prove the edit landed, and undo it again.
        private static string SplitEditorSteps(string scenarioText, out List<EditorStep> editorSteps)
        {
            editorSteps = new List<EditorStep>();
            JsonNode? parsed = JsonNode.Parse(scenarioText);
            if (parsed is not JsonObject map || map["steps"] is not JsonArray steps)
            {
                return scenarioText;
            }

            JsonArray playSteps = new JsonArray();
            foreach (JsonNode? step in steps)
            {
                if (step is JsonObject stepObject && stepObject.Count == 1)
                {
                    KeyValuePair<string, JsonNode?> only = default;
                    foreach (KeyValuePair<string, JsonNode?> pair in stepObject)
                    {
                        only = pair;
                        break;
                    }

                    if (Array.IndexOf(EditorStepKinds, only.Key) >= 0)
                    {
                        editorSteps.Add(new EditorStep(
                            only.Key,
                            only.Value as JsonObject ?? new JsonObject()));
                        continue;
                    }
                }

                playSteps.Add(step?.DeepClone());
            }

            map["steps"] = playSteps;
            return map.ToJsonString();
        }

        private static JsonArray RunEditorSteps(
            McpHost host,
            string sessionId,
            List<EditorStep> editorSteps,
            string? projectRoot)
        {
            JsonArray results = new JsonArray();
            Dictionary<string, string> digests = new Dictionary<string, string>(StringComparer.Ordinal);
            Dictionary<string, string> namedDigests = new Dictionary<string, string>(StringComparer.Ordinal);
            Dictionary<string, byte[]> baselines = new Dictionary<string, byte[]>(StringComparer.Ordinal);
            JsonNode? createdFileId = null;
            foreach (EditorStep step in editorSteps)
            {
                JsonObject result = RunEditorStep(host, sessionId, step, projectRoot, digests, namedDigests, baselines, ref createdFileId);
                results.Add(result);
                if (result["ok"]?.GetValue<bool>() != true)
                {
                    string reason = result["error"]?.GetValue<string>() ?? "editor step failed";
                    RestoreBaselines(baselines);
                    throw new McpError.InvalidRequest(
                        "scenario editor step " + step.Kind + " failed: " + reason);
                }
            }

            return results;
        }

        // A failed authoring step must not leave the project scene edited, so the
        // bytes recorded before the first edit are written back.
        private static void RestoreBaselines(Dictionary<string, byte[]> baselines)
        {
            foreach (KeyValuePair<string, byte[]> baseline in baselines)
            {
                try
                {
                    File.WriteAllBytes(baseline.Key, baseline.Value);
                }
                catch (IOException)
                {
                }
                catch (UnauthorizedAccessException)
                {
                }
            }
        }

        private static JsonObject RunEditorStep(
            McpHost host,
            string sessionId,
            EditorStep step,
            string? projectRoot,
            Dictionary<string, string> digests,
            Dictionary<string, string> namedDigests,
            Dictionary<string, byte[]> baselines,
            ref JsonNode? createdFileId)
        {
            JsonObject result = new JsonObject
            {
                ["kind"] = step.Kind,
                ["ok"] = false,
            };
            Stopwatch watch = Stopwatch.StartNew();
            try
            {
                switch (step.Kind)
                {
                    case EditorToolStep:
                        {
                            string tool = RequireStepString(step, "tool");
                            JsonObject arguments = step.Body["arguments"] as JsonObject ?? new JsonObject();
                            if (projectRoot != null && arguments["projectPath"] == null)
                            {
                                arguments["projectPath"] = projectRoot;
                            }
                            SubstituteCreatedFileId(arguments, createdFileId, tool);
                            JsonNode payload = host.CallTool(sessionId, tool, arguments);
                            result["tool"] = tool;
                            result["payload"] = payload.DeepClone();
                            JsonObject? applied = UnwrapContent(payload);
                            if (applied?["fileId"] is JsonNode appliedFileId
                                && CreatedFileIdTools.Contains(tool))
                            {
                                createdFileId = appliedFileId.DeepClone();
                            }
                            result["ok"] = true;
                            break;
                        }

                    case EditorFileDigestStep:
                        {
                            string path = ResolveStepFile(step, projectRoot);
                            string digest = FileDigest(path);
                            if (!digests.ContainsKey(path))
                            {
                                digests[path] = digest;
                                baselines[path] = File.ReadAllBytes(path);
                            }

                            // A named digest is a second baseline for the same file, so a
                            // scenario can prove that a file came back to a state it held
                            // between two of its steps.
                            string? digestId = OptionalStepString(step, "id");
                            if (digestId != null)
                            {
                                namedDigests[digestId] = digest;
                                result["id"] = digestId;
                            }

                            result["path"] = path;
                            result["sha256"] = digest;
                            result["ok"] = true;
                            break;
                        }

                    case EditorAssertFileUnchangedStep:
                    case EditorAssertFileChangedStep:
                        {
                            string path = ResolveStepFile(step, projectRoot);
                            string? digestId = OptionalStepString(step, "id");
                            string? recorded = null;
                            bool known;
                            if (digestId != null)
                            {
                                known = namedDigests.TryGetValue(digestId, out recorded);
                            }
                            else
                            {
                                known = digests.TryGetValue(path, out recorded);
                            }

                            string baseline = recorded ?? string.Empty;
                            if (!known)
                            {
                                throw new McpError.InvalidRequest(
                                    step.Kind + " has no recorded digest for "
                                    + (digestId ?? path));
                            }

                            string current = FileDigest(path);
                            bool changed = !string.Equals(current, baseline, StringComparison.Ordinal);
                            bool expectChanged = step.Kind == EditorAssertFileChangedStep;
                            result["path"] = path;
                            result["baseline"] = baseline;
                            result["current"] = current;
                            result["ok"] = changed == expectChanged;
                            if (result["ok"]?.GetValue<bool>() != true)
                            {
                                result["error"] = expectChanged
                                    ? "the file did not change: " + path
                                    : "the file changed but was expected to be restored: " + path
                                        + " (baseline " + baseline + ", current " + current + ")";
                            }

                            break;
                        }

                    default:
                        throw new McpError.InvalidRequest("unknown editor step kind: " + step.Kind);
                }
            }
            catch (McpError error)
            {
                result["error"] = error.Message;
            }
            catch (Exception error)
            {
                result["error"] = error.Message;
            }

            watch.Stop();
            result["duration_ms"] = watch.Elapsed.TotalMilliseconds;
            result["origin"] = EditorOrigin;

            return result;
        }

        // A tool answers with an envelope, so the fileID a create applied lives
        // in its content; a payload that is not enveloped keeps its own fields.
        private static JsonObject? UnwrapContent(JsonNode? envelope) =>
            envelope is JsonObject obj ? (obj["content"] as JsonObject ?? obj) : null;

        private static string RequireStepString(EditorStep step, string property)
        {
            if (step.Body[property] is JsonValue value && value.TryGetValue(out string? text))
            {
                return text;
            }

            throw new McpError.InvalidRequest(
                "editor step " + step.Kind + " requires a '" + property + "' string");
        }

        private static string? OptionalStepString(EditorStep step, string property)
        {
            if (step.Body[property] is JsonValue value
                && value.TryGetValue(out string? text)
                && !string.IsNullOrWhiteSpace(text))
            {
                return text;
            }

            return null;
        }

        private static string ResolveStepFile(EditorStep step, string? projectRoot)
        {
            string path = RequireStepString(step, "path");
            string candidate = Path.IsPathRooted(path)
                ? path
                : Path.Combine(projectRoot ?? Directory.GetCurrentDirectory(), path);
            if (!File.Exists(candidate))
            {
                throw new McpError.InvalidRequest("editor step file does not exist: " + candidate);
            }

            return Path.GetFullPath(candidate);
        }

        private static string FileDigest(string path)
        {
            byte[] bytes = System.Security.Cryptography.SHA256.HashData(File.ReadAllBytes(path));
            return System.BitConverter.ToString(bytes).Replace("-", string.Empty, StringComparison.Ordinal).ToLowerInvariant();
        }

        // The play document runs in a worker: the editor instance never loads
        // or runs project code, so the scenario's world lives in the worker
        // process and a crash there cannot take the editor down. The prepared
        // play document is staged beside the scenario and named by path: the
        // durable control mode is the path form, and an inline document is
        // rejected as bare "invalid request" by workers that only speak path.
        private static JsonObject RunPlayPhaseInWorker(
            string playText,
            string? projectRoot,
            string scenarioDirectory,
            JsonArray editorResults)
        {
            if (projectRoot == null)
            {
                throw new McpError.InvalidRequest(
                    "scenario.run could not resolve the project that owns the scenario scene; pass 'projectPath'");
            }

            string stagedPath = StagePlayDocument(playText, projectRoot, scenarioDirectory);
            try
            {
                System.Diagnostics.Stopwatch dbgWatch = System.Diagnostics.Stopwatch.StartNew();
                using WorkerProcess worker = WorkerProcess.StartDefault(null, null, projectRoot);
                double dbgStart = dbgWatch.Elapsed.TotalSeconds;
                JsonObject answer;
                try
                {
                    answer = worker.SendCommand(BuildWorkerRequest(stagedPath, projectRoot, editorResults));
                    System.Console.WriteLine("DBG worker start=" + dbgStart.ToString("F2", System.Globalization.CultureInfo.InvariantCulture) + "s cmd=" + dbgWatch.Elapsed.TotalSeconds.ToString("F2", System.Globalization.CultureInfo.InvariantCulture) + "s exe=" + worker.ExecutablePath + " args=" + string.Join(" ", worker.Arguments));
                }
                catch (McpError error)
                {
                    throw new McpError.InvalidRequest(
                        "scenario.run failed in the play worker: " + error.Message + WorkerDiagnostics(worker));
                }

                return BuildPayload(answer, worker, projectRoot, editorResults);
            }
            finally
            {
                try
                {
                    File.Delete(stagedPath);
                }
                catch (IOException)
                {
                }
                catch (UnauthorizedAccessException)
                {
                }
            }
        }

        private static string StagePlayDocument(
            string playText,
            string projectRoot,
            string scenarioDirectory)
        {
            Directory.CreateDirectory(scenarioDirectory);
            string stagedPath = Path.Combine(
                scenarioDirectory,
                ".unitas-scenario-play-" + Guid.NewGuid().ToString("N") + ".json");
            File.WriteAllText(stagedPath, RewriteWorkerPaths(playText, projectRoot));
            return stagedPath;
        }

        private static JsonObject BuildWorkerRequest(
            string scenarioPath,
            string projectRoot,
            JsonArray editorResults)
        {
            JsonObject request = new JsonObject
            {
                ["cmd"] = "scenario",
                ["path"] = scenarioPath,
                ["base_directory"] = projectRoot,
                ["repeat"] = 1,
            };
            JsonArray editorOps = BuildEditorOps(editorResults);
            if (editorOps.Count > 0)
            {
                request["editor_ops"] = editorOps;
            }

            return request;
        }

        // The worker resolves the document's scene paths against its own
        // project root, so a path under that root travels as the project
        // relative form the worker opens. A path outside the project root is
        // left untouched.
        private static string RewriteWorkerPaths(string playText, string projectRoot)
        {
            if (JsonNode.Parse(playText) is not JsonObject document)
            {
                return playText;
            }

            if (document["scene"] is JsonValue)
            {
                document["scene"] = ProjectRelativePath(ReadString(document["scene"]), projectRoot);
            }

            if (document["steps"] is JsonArray steps)
            {
                foreach (JsonNode? node in steps)
                {
                    if (node is JsonObject step && step["load_scene"] is JsonObject loadScene)
                    {
                        loadScene["path"] = ProjectRelativePath(ReadString(loadScene["path"]), projectRoot);
                    }
                }
            }

            return document.ToJsonString();
        }

        private static string? ProjectRelativePath(string? path, string projectRoot)
        {
            if (string.IsNullOrEmpty(path) || !Path.IsPathRooted(path))
            {
                return path;
            }

            string full = Path.GetFullPath(path);
            string root = Path.GetFullPath(projectRoot);
            string prefix = root.EndsWith(Path.DirectorySeparatorChar)
                ? root
                : root + Path.DirectorySeparatorChar;
            if (!full.StartsWith(prefix, StringComparison.Ordinal))
            {
                return path;
            }

            return full.Substring(prefix.Length).Replace(Path.DirectorySeparatorChar, '/');
        }

        private static JsonArray BuildEditorOps(JsonArray editorResults)
        {
            JsonArray ops = new JsonArray();
            foreach (JsonNode? node in editorResults)
            {
                if (node is not JsonObject result)
                {
                    continue;
                }

                ops.Add(new JsonObject
                {
                    ["op"] = ReadString(result["tool"]) ?? ReadString(result["kind"]) ?? "editor_step",
                    ["duration_ms"] = ReadDouble(result["duration_ms"]),
                    ["ok"] = ReadBool(result["ok"], false),
                });
            }

            return ops;
        }

        private static JsonObject BuildPayload(
            JsonObject answer,
            WorkerProcess worker,
            string projectRoot,
            JsonArray editorResults)
        {
            if (!ReadBool(answer["ok"], false))
            {
                string reason = ReadString(answer["error"]) ?? "the play worker reported no scenario result";
                throw new McpError.InvalidRequest(
                    "scenario.run failed in the play worker: " + reason + WorkerDiagnostics(worker));
            }

            if (answer["report"] is not JsonObject report)
            {
                throw new McpError.InvalidRequest(
                    "scenario.run failed in the play worker: the worker answer carries no scenario report"
                    + WorkerDiagnostics(worker));
            }

            bool passed = string.Equals(ReadString(report["status"]), "passed", StringComparison.Ordinal);
            report["ok"] = passed;
            if (!passed)
            {
                report["error"] = FailureReason(report);
            }

            report["editorSteps"] = editorResults;
            report["origin"] = new JsonObject
            {
                ["editor"] = EditorOrigin,
                ["play"] = WorkerOrigin,
            };
            report["worker"] = new JsonObject
            {
                ["process_id"] = worker.ProcessId,
                ["project"] = projectRoot,
            };
            return report;
        }

        private static string FailureReason(JsonObject report)
        {
            string? setupError = ReadString(report["setup"]?["error"]);
            if (!string.IsNullOrEmpty(setupError))
            {
                return setupError;
            }

            if (report["checkpoints"] is JsonArray checkpoints)
            {
                foreach (JsonNode? node in checkpoints)
                {
                    if (node is not JsonObject checkpoint)
                    {
                        continue;
                    }

                    if (string.Equals(ReadString(checkpoint["status"]), "passed", StringComparison.Ordinal))
                    {
                        continue;
                    }

                    string? reason = ReadString(checkpoint["reason"]);
                    return string.IsNullOrEmpty(reason)
                        ? ("checkpoint failed: " + (ReadString(checkpoint["id"]) ?? string.Empty))
                        : reason;
                }
            }

            return "scenario failed";
        }

        // The worker's error output arrives on its own thread, so a failure
        // reads the tail after the worker is gone.
        private static string WorkerDiagnostics(WorkerProcess worker)
        {
            IReadOnlyList<string> lines = worker.LastErrorLines;
            if (lines.Count == 0 && worker.HasExited)
            {
                // The worker is gone, so its error output has ended. Waiting
                // for that end keeps the whole tail, instead of the part that
                // happened to arrive before a poll gave up on a busy host.
                worker.WaitForErrorStreamCompletion(DiagnosticsStreamTimeout);
                lines = worker.LastErrorLines;
            }

            Stopwatch wait = Stopwatch.StartNew();
            while (lines.Count == 0 && wait.ElapsedMilliseconds < DiagnosticsWaitMilliseconds)
            {
                Thread.Sleep(DiagnosticsPollMilliseconds);
                lines = worker.LastErrorLines;
            }

            if (lines.Count == 0)
            {
                return string.Empty;
            }

            List<string> tail = new List<string>();
            for (int index = Math.Max(0, lines.Count - DiagnosticsLineLimit); index < lines.Count; index++)
            {
                tail.Add(lines[index]);
            }

            return "; worker stderr: " + string.Join(" | ", tail);
        }

        private static string? ReadString(JsonNode? node)
        {
            return node is JsonValue value && value.TryGetValue(out string? text) ? text : null;
        }

        private static double ReadDouble(JsonNode? node)
        {
            return node is JsonValue value && value.TryGetValue(out double number) ? number : 0.0;
        }

        private static bool ReadBool(JsonNode? node, bool fallback)
        {
            return node is JsonValue value && value.TryGetValue(out bool flag) ? flag : fallback;
        }

        private static string ResolveEmbeddedPaths(string json, string scenarioDirectory)
        {
            JsonNode? node;
            try
            {
                node = JsonNode.Parse(json);
            }
            catch (JsonException)
            {
                return json;
            }

            if (node != null)
            {
                ResolveNode(node, scenarioDirectory);
                return node.ToJsonString();
            }

            return json;
        }

        private static void ResolveNode(JsonNode node, string scenarioDirectory)
        {
            if (node is JsonObject map)
            {
                List<KeyValuePair<string, JsonNode?>> pairs = new List<KeyValuePair<string, JsonNode?>>();
                foreach (KeyValuePair<string, JsonNode?> pair in map)
                {
                    pairs.Add(pair);
                }

                foreach (KeyValuePair<string, JsonNode?> pair in pairs)
                {
                    if (TryResolvePathValue(pair.Value, scenarioDirectory, out JsonValue? resolved))
                    {
                        map[pair.Key] = resolved;
                    }
                    else if (pair.Value != null)
                    {
                        ResolveNode(pair.Value, scenarioDirectory);
                    }
                }

                return;
            }

            if (node is JsonArray array)
            {
                for (int index = 0; index < array.Count; index++)
                {
                    if (TryResolvePathValue(array[index], scenarioDirectory, out JsonValue? resolved))
                    {
                        array[index] = resolved;
                    }
                    else if (array[index] != null)
                    {
                        ResolveNode(array[index]!, scenarioDirectory);
                    }
                }
            }
        }

        private static bool TryResolvePathValue(JsonNode? node, string scenarioDirectory, out JsonValue? resolved)
        {
            resolved = null;
            if (!(node is JsonValue value) || !value.TryGetValue(out string? text))
            {
                return false;
            }

            if (string.IsNullOrWhiteSpace(text)
                || (text.IndexOf('/', StringComparison.Ordinal) < 0 && text.IndexOf('\\', StringComparison.Ordinal) < 0)
                || Path.IsPathRooted(text))
            {
                return false;
            }

            string? fullPath = ResolveExistingPath(text, scenarioDirectory);
            if (fullPath == null)
            {
                return false;
            }

            resolved = JsonValue.Create(fullPath);
            return true;
        }

        private static string? ResolveExistingPath(string path, string root)
        {
            string candidate = Path.GetFullPath(Path.Combine(root, path));
            if (File.Exists(candidate))
            {
                return candidate;
            }

            DirectoryInfo? directory = new DirectoryInfo(root);
            for (int depth = 0; depth < PathSearchDepth && directory != null; depth++)
            {
                candidate = Path.GetFullPath(Path.Combine(directory.FullName, path));
                if (File.Exists(candidate))
                {
                    return candidate;
                }

                directory = directory.Parent;
            }

            return null;
        }

        private static string RequireCallerSession(McpHost host)
        {
            string? sessionId = host.CurrentSessionId;
            if (string.IsNullOrEmpty(sessionId))
            {
                throw new McpError.InvalidRequest("tool invocation requires an active MCP session");
            }

            return sessionId!;
        }

        private static string RequireScenarioPath(JsonNode arguments)
        {
            string? scenarioPath = ExtractOptionalString(arguments, "scenarioPath");
            if (scenarioPath == null)
            {
                throw new McpError.InvalidParams("scenario.run requires a 'scenarioPath' argument");
            }

            return scenarioPath;
        }

        private static string? ExtractOptionalString(JsonNode arguments, string propertyName)
        {
            if (arguments is JsonObject obj
                && obj[propertyName] is JsonValue value
                && value.TryGetValue(out string? text)
                && !string.IsNullOrWhiteSpace(text))
            {
                return text;
            }

            return null;
        }

        private static string? ResolveProjectRoot(ScenarioDocument document, string root)
        {
            foreach (string scenePath in EnumerateScenePaths(document))
            {
                string? resolved = ResolveExistingPath(scenePath, root);
                if (resolved == null)
                {
                    continue;
                }

                DirectoryInfo? directory = new DirectoryInfo(Path.GetDirectoryName(resolved) ?? root);
                while (directory != null)
                {
                    if (Directory.Exists(Path.Combine(directory.FullName, "Assets"))
                        && Directory.Exists(Path.Combine(directory.FullName, "ProjectSettings")))
                    {
                        return directory.FullName;
                    }

                    directory = directory.Parent;
                }
            }

            return null;
        }

        private static IEnumerable<string> EnumerateScenePaths(ScenarioDocument document)
        {
            if (!string.IsNullOrWhiteSpace(document.Scene))
            {
                yield return document.Scene;
            }

            foreach (ScenarioStep step in document.Steps)
            {
                if (step is LoadSceneStep loadSceneStep && !string.IsNullOrWhiteSpace(loadSceneStep.Path))
                {
                    yield return loadSceneStep.Path;
                }
            }
        }

    }
}
