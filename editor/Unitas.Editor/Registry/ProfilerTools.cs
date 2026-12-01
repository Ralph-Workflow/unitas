using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Bridge;
using UnityEngine.Profiling;

namespace Unitas.Editor.Mcp
{
    /// <summary>
    /// The frame-profiler tools. The play family profiles a play-mode worker
    /// session over the worker's control protocol; the editor family profiles
    /// the editor instance over the bridge's profiler wrapper, which reads the
    /// live runtime image the editor loop ticks. Every answer names the
    /// capture context it came from.
    /// </summary>
    public static class ProfilerTools
    {
        public const string PlayProfileOrigin = "unitas://play/profile";
        public const string EditorProfileOrigin = "unitas://profile";
        public const string EditorCaptureContext = "editor-instance";

        /// Whether the editor instance started a capture. The capture lives in
        /// the live runtime image, so a read before the first start has
        /// nothing to answer and says so instead of reporting an empty
        /// capture.
        private static bool _editorCaptureStarted;

        public static void Register(McpHost host, PlaySessionManager sessionManager)
        {
            ArgumentNullException.ThrowIfNull(host);
            ArgumentNullException.ThrowIfNull(sessionManager);

            host.RegisterTool(
                new ToolDefinition(
                    "play.profile.start",
                    "Start a frame-profiler capture in a play-mode worker session",
                    PlaySessionSchema(),
                    Scope.ExecuteProjectCode),
                arguments => HandlePlayProfileStart(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    "play.profile.stop",
                    "Stop the frame-profiler capture of a play-mode worker session",
                    PlaySessionSchema(),
                    Scope.ExecuteProjectCode),
                arguments => HandlePlayProfileStop(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    "play.profile.read",
                    "Read the captured frames of a play-mode worker session",
                    PlaySessionSchema(),
                    Scope.ExecuteProjectCode),
                arguments => HandlePlayProfileRead(host, sessionManager, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    "profile.start",
                    "Start a frame-profiler capture of the editor instance",
                    EmptySchema(),
                    Scope.ExecuteProjectCode),
                arguments => HandleEditorProfileStart(arguments));

            host.RegisterTool(
                new ToolDefinition(
                    "profile.stop",
                    "Stop the frame-profiler capture of the editor instance",
                    EmptySchema(),
                    Scope.ExecuteProjectCode),
                arguments => HandleEditorProfileStop(arguments));

            host.RegisterTool(
                new ToolDefinition(
                    "profile.read",
                    "Read the captured frames of the editor instance",
                    EmptySchema(),
                    Scope.ExecuteProjectCode),
                arguments => HandleEditorProfileRead(arguments));
        }

        private static ToolOutput HandlePlayProfileStart(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ResolveSession(host, manager, arguments);
            session.StartProfile();
            return ToolOutput.Untrusted(PlayProfileOrigin, PlayPayload(session))
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandlePlayProfileStop(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ResolveSession(host, manager, arguments);
            session.StopProfile();
            return ToolOutput.Untrusted(PlayProfileOrigin, PlayPayload(session))
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandlePlayProfileRead(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            PlaySession session = ResolveSession(host, manager, arguments);
            JsonObject response = session.ReadProfile();
            JsonObject payload = PlayPayload(session);
            payload["frames"] = response["frames"]?.DeepClone();
            // The worker answers the retention metadata of its capture; the
            // editor answer names the same fields the same way.
            CopyCaptureField(payload, response, "truncated", "truncated");
            CopyCaptureField(payload, response, "retained_nodes", "retainedNodes");
            CopyCaptureField(payload, response, "dropped_ms", "droppedMs");
            return ToolOutput.Untrusted(PlayProfileOrigin, payload)
                .WithAffectedIdentities(session.PlaySessionId);
        }

        private static ToolOutput HandleEditorProfileStart(JsonNode arguments)
        {
            StartEditorCapture();
            _editorCaptureStarted = true;
            JsonObject payload = new JsonObject
            {
                ["captureContext"] = EditorCaptureContext,
                ["state"] = "recording",
                ["capturedMs"] = 0.0,
            };
            return ToolOutput.Untrusted(EditorProfileOrigin, payload);
        }

        private static ToolOutput HandleEditorProfileStop(JsonNode arguments)
        {
            StopEditorCapture();
            JsonObject payload = new JsonObject
            {
                ["captureContext"] = EditorCaptureContext,
                ["state"] = "stopped",
                ["capturedMs"] = 0.0,
            };
            return ToolOutput.Untrusted(EditorProfileOrigin, payload);
        }

        private static ToolOutput HandleEditorProfileRead(JsonNode arguments)
        {
            RequireEditorCapture();
            ProfilerCapture capture = ReadEditorCapture();
            JsonArray frames = new JsonArray();
            double capturedMs = 0.0;
            foreach (ProfilerMarkerNode frame in capture.Frames)
            {
                frames.Add(FrameJson(frame));
                capturedMs += frame.DurationNanoseconds / 1_000_000.0;
            }

            JsonObject payload = new JsonObject
            {
                ["captureContext"] = EditorCaptureContext,
                ["frames"] = frames,
                ["capturedMs"] = capturedMs,
                ["truncated"] = capture.Truncated,
                ["retainedNodes"] = (long)capture.RetainedNodes,
                ["droppedMs"] = capture.DroppedNanoseconds / 1_000_000.0,
            };
            return ToolOutput.Untrusted(EditorProfileOrigin, payload);
        }

        /// Refuses a read that no capture answers, the way the worker family
        /// refuses a read before its capture starts.
        private static void RequireEditorCapture()
        {
            if (!_editorCaptureStarted)
            {
                throw new McpError.InvalidRequest(
                    "no capture was started; call profile.start first");
            }
        }

        /// The payload every play-session answer carries. It names the capture
        /// context, so an answer is never read as another session's capture.
        private static JsonObject PlayPayload(PlaySession session)
        {
            return new JsonObject
            {
                ["captureContext"] = "play-session:" + session.PlaySessionId,
                ["playSessionId"] = session.PlaySessionId,
                ["state"] = session.State,
                ["framesMs"] = session.FramesMs,
            };
        }

        /// Copies a capture field of a worker answer into an editor answer,
        /// under the name the editor family uses.
        private static void CopyCaptureField(
            JsonObject payload,
            JsonObject response,
            string workerName,
            string editorName)
        {
            JsonNode? value = response[workerName];
            if (value != null)
            {
                payload[editorName] = value.DeepClone();
            }
        }

        private static JsonObject FrameJson(ProfilerMarkerNode node)
        {
            JsonArray children = new JsonArray();
            foreach (ProfilerMarkerNode child in node.Children)
            {
                children.Add(FrameJson(child));
            }

            return new JsonObject
            {
                ["name"] = node.Name,
                ["durationNs"] = node.DurationNanoseconds,
                ["children"] = children,
            };
        }

        /// The editor instance reads the live runtime image through the
        /// bridge's profiler wrapper, so the capture holds the frames the
        /// editor loop ticked.
        private static void StartEditorCapture()
        {
            RuntimeInterop.InstallProfilerHost();
            try
            {
                Profiler.StartCapture();
            }
            catch (Exception error) when (error is DllNotFoundException
                || error is EntryPointNotFoundException
                || error is BadImageFormatException)
            {
                throw new McpError.InvalidRequest(
                    "the editor instance runtime library is not loaded: " + error.Message);
            }
        }

        private static void StopEditorCapture()
        {
            RuntimeInterop.InstallProfilerHost();
            try
            {
                Profiler.StopCapture();
            }
            catch (Exception error) when (error is DllNotFoundException
                || error is EntryPointNotFoundException
                || error is BadImageFormatException)
            {
                throw new McpError.InvalidRequest(
                    "the editor instance runtime library is not loaded: " + error.Message);
            }
        }

        private static ProfilerCapture ReadEditorCapture()
        {
            RuntimeInterop.InstallProfilerHost();
            try
            {
                return Profiler.GetCapture();
            }
            catch (Exception error) when (error is DllNotFoundException
                || error is EntryPointNotFoundException
                || error is BadImageFormatException)
            {
                throw new McpError.InvalidRequest(
                    "the editor instance runtime library is not loaded: " + error.Message);
            }
            catch (InvalidDataException error)
            {
                throw new McpError.InvalidRequest(
                    "the editor instance capture could not be read: " + error.Message);
            }
        }

        private static PlaySession ResolveSession(
            McpHost host,
            PlaySessionManager manager,
            JsonNode arguments)
        {
            string? playSessionId = ExtractOptionalString(arguments, "playSessionId");
            return manager.GetSession(playSessionId, host.CurrentSessionId);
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

        private static JsonObject PlaySessionSchema()
        {
            return new JsonObject
            {
                ["type"] = "object",
                ["properties"] = new JsonObject
                {
                    ["playSessionId"] = new JsonObject
                    {
                        ["type"] = "string",
                    },
                },
            };
        }

        private static JsonObject EmptySchema()
        {
            return new JsonObject
            {
                ["type"] = "object",
                ["properties"] = new JsonObject(),
            };
        }
    }
}
