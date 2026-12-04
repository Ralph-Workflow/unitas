using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text.Json;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace Unitas.Bridge.Playtest
{
    public sealed class ScenarioDocument
    {
        private const double DefaultDeltaSeconds = 0.02;
        private const double DefaultTolerance = 0.001;
        private const int DefaultCaptureSize = 256;
        private const string AnySeverity = "any";
        private const string LogSeverityName = "log";

        private static readonly HashSet<string> StepKindNames = new HashSet<string>(StringComparer.Ordinal)
        {
            "load_scene",
            "tick",
            "inject_key",
            "inject_mouse_button",
            "inject_pointer",
            "inject_scroll",
            "set_time_scale",
            "set_fixed_timestep",
            "set_quality",
            "inject_gamepad_axis",
            "record_input",
            "replay_input",
        };

        public ScenarioDocument(
            string name,
            string scene,
            IReadOnlyList<ScenarioStep> steps,
            IReadOnlyList<ScenarioCheckpoint> checkpoints,
            string? baseDirectory = null)
        {
            Name = name;
            Scene = scene;
            Steps = steps;
            Checkpoints = checkpoints;
            BaseDirectory = string.IsNullOrEmpty(baseDirectory)
                ? Directory.GetCurrentDirectory()
                : Path.GetFullPath(baseDirectory);
        }

        public string Name { get; }

        public string Scene { get; }

        public IReadOnlyList<ScenarioStep> Steps { get; }

        public IReadOnlyList<ScenarioCheckpoint> Checkpoints { get; }

        // The directory the document's relative paths resolve against, such as
        // a replay step's input stream file.
        public string BaseDirectory { get; }

        public static ScenarioDocument Parse(string json, string? baseDirectory = null)
        {
            ArgumentNullException.ThrowIfNull(json);
            string referenceBase = string.IsNullOrEmpty(baseDirectory) ? Directory.GetCurrentDirectory() : Path.GetFullPath(baseDirectory);

            JsonDocument document;
            try
            {
                document = JsonDocument.Parse(json);
            }
            catch (JsonException exception)
            {
                throw Fail("$", "invalid JSON document (" + exception.Message + ")");
            }

            using (document)
            {
                JsonElement root = document.RootElement;
                if (root.ValueKind != JsonValueKind.Object)
                {
                    throw Fail("$", "document root must be a JSON object");
                }

                string name = ReadRequiredString(root, "name", "name");
                string scene = ReadOptionalString(root, "scene", "scene") ?? string.Empty;

                List<ScenarioStep> steps = new List<ScenarioStep>();
                bool hasLoadSceneStep = false;
                if (root.TryGetProperty("steps", out JsonElement stepsElement))
                {
                    if (stepsElement.ValueKind != JsonValueKind.Array)
                    {
                        throw Fail("steps", "'steps' must be an array");
                    }

                    int index = 0;
                    foreach (JsonElement stepElement in stepsElement.EnumerateArray())
                    {
                        string path = "steps[" + index.ToString(CultureInfo.InvariantCulture) + "]";
                        ScenarioStep step = ParseStep(stepElement, path);
                        if (step.Kind == ScenarioStepKind.LoadScene)
                        {
                            hasLoadSceneStep = true;
                        }

                        steps.Add(step);
                        index++;
                    }
                }

                if (scene.Length == 0 && !hasLoadSceneStep)
                {
                    throw Fail("scene", "scenario requires a non-empty 'scene' or a 'load_scene' step");
                }

                List<ScenarioCheckpoint> checkpoints = new List<ScenarioCheckpoint>();
                if (root.TryGetProperty("checkpoints", out JsonElement checkpointsElement))
                {
                    if (checkpointsElement.ValueKind != JsonValueKind.Array)
                    {
                        throw Fail("checkpoints", "'checkpoints' must be an array");
                    }

                    HashSet<string> ids = new HashSet<string>(StringComparer.Ordinal);
                    int index = 0;
                    foreach (JsonElement checkpointElement in checkpointsElement.EnumerateArray())
                    {
                        string path = "checkpoints[" + index.ToString(CultureInfo.InvariantCulture) + "]";
                        checkpoints.Add(ParseCheckpoint(checkpointElement, path, ids, referenceBase));
                        index++;
                    }
                }

                return new ScenarioDocument(name, scene, steps.ToArray(), checkpoints.ToArray(), referenceBase);
            }
        }

        private static ScenarioStep ParseStep(JsonElement element, string path)
        {
            if (element.ValueKind != JsonValueKind.Object)
            {
                throw Fail(path, "step must be a JSON object");
            }

            string kind = string.Empty;
            int count = 0;
            foreach (JsonProperty property in element.EnumerateObject())
            {
                kind = property.Name;
                count++;
            }

            if (count != 1)
            {
                throw Fail(path, "step must name exactly one step kind");
            }

            string kindPath = path + "." + kind;
            if (!StepKindNames.Contains(kind))
            {
                throw Fail(kindPath, "unknown step kind '" + kind + "'");
            }

            JsonElement body = element.GetProperty(kind);
            if (body.ValueKind != JsonValueKind.Object)
            {
                throw Fail(kindPath, "step '" + kind + "' must be a JSON object");
            }

            switch (kind)
            {
                case "load_scene":
                    return ParseLoadSceneStep(body, kindPath);
                case "tick":
                    return ParseTickStep(body, kindPath);
                case "inject_key":
                    return ParseInjectKeyStep(body, kindPath);
                case "inject_mouse_button":
                    return ParseInjectMouseButtonStep(body, kindPath);
                case "inject_pointer":
                    return ParseInjectPointerStep(body, kindPath);
                case "inject_scroll":
                    return ParseInjectScrollStep(body, kindPath);
                case "set_time_scale":
                    return ParseSetTimeScaleStep(body, kindPath);
                case "set_fixed_timestep":
                    return ParseSetFixedTimestepStep(body, kindPath);
                case "set_quality":
                    return ParseSetQualityStep(body, kindPath);
                case "inject_gamepad_axis":
                    return ParseInjectGamepadAxisStep(body, kindPath);
                case "record_input":
                    return ParseRecordInputStep(body, kindPath);
                case "replay_input":
                    return ParseReplayInputStep(body, kindPath);
                default:
                    throw Fail(kindPath, "unknown step kind '" + kind + "'");
            }
        }

        private static LoadSceneStep ParseLoadSceneStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "path", "mode");
            string scenePath = ReadRequiredString(body, "path", path + ".path");
            LoadSceneMode mode = LoadSceneMode.Single;
            if (body.TryGetProperty("mode", out JsonElement modeElement))
            {
                if (modeElement.ValueKind != JsonValueKind.String)
                {
                    throw Fail(path + ".mode", "'mode' must be a string");
                }

                string modeText = modeElement.GetString() ?? string.Empty;
                if (string.Equals(modeText, "single", StringComparison.OrdinalIgnoreCase))
                {
                    mode = LoadSceneMode.Single;
                }
                else if (string.Equals(modeText, "additive", StringComparison.OrdinalIgnoreCase))
                {
                    mode = LoadSceneMode.Additive;
                }
                else
                {
                    throw Fail(path + ".mode", "'mode' must be 'single' or 'additive'");
                }
            }

            return new LoadSceneStep(scenePath, mode);
        }

        private static TickStep ParseTickStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "frames", "delta_seconds");
            int frames = ReadOptionalInt(body, "frames", path + ".frames", 1);
            if (frames < 0)
            {
                throw Fail(path + ".frames", "'frames' must be >= 0");
            }

            double deltaSeconds = ReadOptionalNumber(body, "delta_seconds", path + ".delta_seconds", DefaultDeltaSeconds);
            if (deltaSeconds <= 0)
            {
                throw Fail(path + ".delta_seconds", "'delta_seconds' must be > 0");
            }

            return new TickStep(frames, deltaSeconds);
        }

        private static InjectKeyStep ParseInjectKeyStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "key", "pressed");
            string key = ReadRequiredString(body, "key", path + ".key");
            if (!Enum.TryParse(key, true, out KeyCode _))
            {
                throw Fail(path + ".key", "unknown key '" + key + "'");
            }

            bool pressed = ReadOptionalBool(body, "pressed", path + ".pressed", false);
            return new InjectKeyStep(key, pressed);
        }

        private static InjectMouseButtonStep ParseInjectMouseButtonStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "button", "pressed");
            int button = ReadRequiredInt(body, "button", path + ".button");
            if (button < 0)
            {
                throw Fail(path + ".button", "'button' must be >= 0");
            }

            bool pressed = ReadOptionalBool(body, "pressed", path + ".pressed", false);
            return new InjectMouseButtonStep(button, pressed);
        }

        private static InjectPointerStep ParseInjectPointerStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "x", "y");
            double x = ReadRequiredNumber(body, "x", path + ".x");
            double y = ReadRequiredNumber(body, "y", path + ".y");
            return new InjectPointerStep(x, y);
        }

        private static InjectScrollStep ParseInjectScrollStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "x", "y");
            double x = ReadOptionalNumber(body, "x", path + ".x", 0.0);
            double y = ReadOptionalNumber(body, "y", path + ".y", 0.0);
            return new InjectScrollStep(x, y);
        }

        private static SetTimeScaleStep ParseSetTimeScaleStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "value");
            double value = ReadRequiredNumber(body, "value", path + ".value");
            if (value <= 0)
            {
                throw Fail(path + ".value", "'value' must be > 0");
            }

            return new SetTimeScaleStep(value);
        }
        private static SetFixedTimestepStep ParseSetFixedTimestepStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "value");
            double value = ReadRequiredNumber(body, "value", path + ".value");
            if (value <= 0)
            {
                throw Fail(path + ".value", "'value' must be > 0");
            }
            return new SetFixedTimestepStep(value);
        }

        private static SetQualityStep ParseSetQualityStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "level");
            int level = ReadRequiredInt(body, "level", path + ".level");
            return new SetQualityStep(level);
        }

        private static InjectGamepadAxisStep ParseInjectGamepadAxisStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "axis", "value");
            string axis = ReadRequiredString(body, "axis", path + ".axis");
            double value = ReadRequiredNumber(body, "value", path + ".value");
            if (value < -1.0 || value > 1.0)
            {
                throw Fail(path + ".value", "'value' must be within [-1, 1]");
            }

            return new InjectGamepadAxisStep(axis, value);
        }

        private static RecordInputStep ParseRecordInputStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "enabled");
            bool enabled = ReadOptionalBool(body, "enabled", path + ".enabled", true);
            return new RecordInputStep(enabled);
        }

        private static ReplayInputStep ParseReplayInputStep(JsonElement body, string path)
        {
            RejectUnknownProperties(body, path, "file");
            string file = ReadRequiredString(body, "file", path + ".file");
            return new ReplayInputStep(file);
        }

        // Reads an input stream file against the schema v1 shape: the version,
        // the tick delta, the frame count, and the flattened events.
        internal static ScenarioInputStream ParseInputStream(string json, string path)
        {
            ArgumentNullException.ThrowIfNull(json);

            JsonDocument document;
            try
            {
                document = JsonDocument.Parse(json);
            }
            catch (JsonException exception)
            {
                throw Fail(path, "invalid JSON document (" + exception.Message + ")");
            }

            using (document)
            {
                JsonElement root = document.RootElement;
                if (root.ValueKind != JsonValueKind.Object)
                {
                    throw Fail(path, "the input stream must be a JSON object");
                }

                RejectUnknownProperties(root, path, "version", "delta_seconds", "duration_frames", "events");

                int version = ReadRequiredInt(root, "version", path + ".version");
                if (version != 1)
                {
                    throw Fail(path + ".version", "unsupported input stream version " + version.ToString(CultureInfo.InvariantCulture));
                }

                double deltaSeconds = ReadOptionalNumber(root, "delta_seconds", path + ".delta_seconds", DefaultDeltaSeconds);
                if (deltaSeconds <= 0)
                {
                    throw Fail(path + ".delta_seconds", "'delta_seconds' must be > 0");
                }

                int durationFrames = ReadRequiredInt(root, "duration_frames", path + ".duration_frames");
                if (durationFrames < 0)
                {
                    throw Fail(path + ".duration_frames", "'duration_frames' must be >= 0");
                }

                List<ScenarioInputEvent> events = new List<ScenarioInputEvent>();
                if (root.TryGetProperty("events", out JsonElement eventsElement))
                {
                    if (eventsElement.ValueKind != JsonValueKind.Array)
                    {
                        throw Fail(path + ".events", "'events' must be an array");
                    }

                    int index = 0;
                    foreach (JsonElement eventElement in eventsElement.EnumerateArray())
                    {
                        events.Add(ParseInputEvent(eventElement, path, index, durationFrames));
                        index++;
                    }
                }

                return new ScenarioInputStream(version, deltaSeconds, durationFrames, events);
            }
        }

        private static ScenarioInputEvent ParseInputEvent(JsonElement element, string path, int index, int durationFrames)
        {
            string eventPath = path + ":events[" + index.ToString(CultureInfo.InvariantCulture) + "]";
            if (element.ValueKind != JsonValueKind.Object)
            {
                throw Fail(eventPath, "an input event must be a JSON object");
            }

            int frame = ReadRequiredInt(element, "frame", eventPath + ".frame");
            if (frame < 0 || frame > durationFrames)
            {
                throw Fail(eventPath + ".frame", "'frame' must be within [0, " + durationFrames.ToString(CultureInfo.InvariantCulture) + "]");
            }

            string kind = ReadRequiredString(element, "kind", eventPath + ".kind");
            switch (kind)
            {
                case "key":
                    RejectUnknownProperties(element, eventPath, "frame", "kind", "key", "pressed");
                    return new ScenarioInputEvent(
                        frame,
                        kind,
                        key: ReadRequiredString(element, "key", eventPath + ".key"),
                        pressed: ReadRequiredBool(element, "pressed", eventPath + ".pressed"));
                case "mouse_button":
                    RejectUnknownProperties(element, eventPath, "frame", "kind", "button", "pressed");
                    return new ScenarioInputEvent(
                        frame,
                        kind,
                        button: ReadRequiredInt(element, "button", eventPath + ".button"),
                        pressed: ReadRequiredBool(element, "pressed", eventPath + ".pressed"));
                case "pointer":
                    RejectUnknownProperties(element, eventPath, "frame", "kind", "x", "y");
                    return new ScenarioInputEvent(
                        frame,
                        kind,
                        x: ReadRequiredNumber(element, "x", eventPath + ".x"),
                        y: ReadRequiredNumber(element, "y", eventPath + ".y"));
                case "scroll":
                    RejectUnknownProperties(element, eventPath, "frame", "kind", "x", "y");
                    return new ScenarioInputEvent(
                        frame,
                        kind,
                        x: ReadRequiredNumber(element, "x", eventPath + ".x"),
                        y: ReadRequiredNumber(element, "y", eventPath + ".y"));
                case "gamepad_axis":
                    RejectUnknownProperties(element, eventPath, "frame", "kind", "axis", "value");
                    return new ScenarioInputEvent(
                        frame,
                        kind,
                        axis: ReadRequiredString(element, "axis", eventPath + ".axis"),
                        value: ReadRequiredNumber(element, "value", eventPath + ".value"));
                default:
                    throw Fail(eventPath + ".kind", "unknown input event kind '" + kind + "'");
            }
        }

        private static ScenarioCheckpoint ParseCheckpoint(JsonElement element, string path, HashSet<string> ids, string referenceBase)
        {
            if (element.ValueKind != JsonValueKind.Object)
            {
                throw Fail(path, "checkpoint must be a JSON object");
            }

            string id = ReadRequiredString(element, "id", path + ".id");
            if (!ids.Add(id))
            {
                throw Fail(path + ".id", "duplicate checkpoint id '" + id + "'");
            }

            int afterStep = ReadOptionalInt(element, "after_step", path + ".after_step", 0);
            if (afterStep < 0)
            {
                throw Fail(path + ".after_step", "'after_step' must be >= 0");
            }

            string kind = ReadRequiredString(element, "kind", path + ".kind");
            switch (kind)
            {
                case "transform_position":
                    return ParseTransformPositionCheckpoint(element, path, id, afterStep);
                case "log":
                    return ParseLogCheckpoint(element, path, id, afterStep);
                case "frame_count":
                    return ParseFrameCountCheckpoint(element, path, id, afterStep);
                case "render_capture":
                    return ParseRenderCaptureCheckpoint(element, path, id, afterStep, referenceBase);
                case "perf_assert":
                    return ParsePerfAssertCheckpoint(element, path, id, afterStep);
                case "op_time_assert":
                    return ParseOpTimeAssertCheckpoint(element, path, id, afterStep);
                default:
                    throw Fail(path + ".kind", "unknown checkpoint kind '" + kind + "'");
            }
        }

        private static ScenarioCheckpoint ParseTransformPositionCheckpoint(
            JsonElement element,
            string path,
            string id,
            int afterStep)
        {
            RejectUnknownProperties(element, path, "id", "after_step", "kind", "object", "expected", "tolerance");
            string objectName = ReadRequiredString(element, "object", path + ".object");
            double[] expected = ReadRequiredVector(element, "expected", path + ".expected");
            double tolerance = ReadOptionalNumber(element, "tolerance", path + ".tolerance", DefaultTolerance);
            if (tolerance < 0)
            {
                throw Fail(path + ".tolerance", "'tolerance' must be >= 0");
            }

            return new ScenarioCheckpoint(
                id,
                afterStep,
                CheckpointKind.TransformPosition,
                objectName,
                expected,
                tolerance,
                null,
                null,
                null,
                null,
                0,
                0,
                null);
        }

        private static ScenarioCheckpoint ParseLogCheckpoint(JsonElement element, string path, string id, int afterStep)
        {
            RejectUnknownProperties(element, path, "id", "after_step", "kind", "severity", "contains");
            string rawSeverity = ReadOptionalString(element, "severity", path + ".severity") ?? AnySeverity;
            string severity = rawSeverity.ToLowerInvariant();
            if (string.Equals(severity, "info", StringComparison.Ordinal))
            {
                severity = LogSeverityName;
            }

            if (!IsKnownSeverity(severity))
            {
                throw Fail(path + ".severity", "unknown severity '" + rawSeverity + "'");
            }

            string contains = ReadOptionalString(element, "contains", path + ".contains") ?? string.Empty;
            return new ScenarioCheckpoint(
                id,
                afterStep,
                CheckpointKind.Log,
                null,
                null,
                DefaultTolerance,
                severity,
                contains,
                null,
                null,
                0,
                0,
                null);
        }

        private static ScenarioCheckpoint ParseFrameCountCheckpoint(JsonElement element, string path, string id, int afterStep)
        {
            RejectUnknownProperties(element, path, "id", "after_step", "kind", "expected");
            int expectedFrameCount = ReadRequiredInt(element, "expected", path + ".expected");
            if (expectedFrameCount < 0)
            {
                throw Fail(path + ".expected", "'expected' must be >= 0");
            }

            return new ScenarioCheckpoint(
                id,
                afterStep,
                CheckpointKind.FrameCount,
                null,
                null,
                DefaultTolerance,
                null,
                null,
                expectedFrameCount,
                null,
                0,
                0,
                null);
        }

        private static ScenarioCheckpoint ParseRenderCaptureCheckpoint(
            JsonElement element,
            string path,
            string id,
            int afterStep,
            string referenceBase)
        {
            RejectUnknownProperties(
                element,
                path,
                "id",
                "after_step",
                "kind",
                "camera",
                "width",
                "height",
                "expected_non_background_pixels",
                "reference",
                "tolerance");
            string cameraName = ReadRequiredString(element, "camera", path + ".camera");
            int width = ReadOptionalInt(element, "width", path + ".width", DefaultCaptureSize);
            if (width <= 0)
            {
                throw Fail(path + ".width", "'width' must be > 0");
            }

            int height = ReadOptionalInt(element, "height", path + ".height", DefaultCaptureSize);
            if (height <= 0)
            {
                throw Fail(path + ".height", "'height' must be > 0");
            }

            int? expectedNonBackgroundPixels = null;
            if (element.TryGetProperty("expected_non_background_pixels", out JsonElement pixelsElement))
            {
                expectedNonBackgroundPixels = ReadInt(pixelsElement, "expected_non_background_pixels", path + ".expected_non_background_pixels");
                if (expectedNonBackgroundPixels.Value < 0)
                {
                    throw Fail(path + ".expected_non_background_pixels", "'expected_non_background_pixels' must be >= 0");
                }
            }

            string? reference = ReadOptionalString(element, "reference", path + ".reference");
            if (reference != null && reference.Length == 0)
            {
                throw Fail(path + ".reference", "'reference' must not be empty");
            }

            double tolerance = DefaultTolerance;
            if (element.TryGetProperty("tolerance", out JsonElement toleranceElement))
            {
                if (reference == null)
                {
                    throw Fail(path + ".tolerance", "'tolerance' requires 'reference'");
                }

                tolerance = ReadNumber(toleranceElement, "tolerance", path + ".tolerance");
                if (tolerance < 0.0 || tolerance > 1.0)
                {
                    throw Fail(path + ".tolerance", "'tolerance' must be between 0 and 1");
                }
            }
            else if (reference != null)
            {
                tolerance = 0.0;
            }

            string? referencePath = reference == null ? null : ResolveReferencePath(reference, referenceBase);

            return new ScenarioCheckpoint(
                id,
                afterStep,
                CheckpointKind.RenderCapture,
                null,
                null,
                tolerance,
                null,
                null,
                null,
                cameraName,
                width,
                height,
                expectedNonBackgroundPixels,
                referencePath);
        }

        private static ScenarioCheckpoint ParsePerfAssertCheckpoint(JsonElement element, string path, string id, int afterStep)
        {
            RejectUnknownProperties(element, path, "id", "after_step", "kind", "max_frame_ms", "avg_frame_ms_over", "avg_frame_ms");
            double maxFrameMs = ReadRequiredNumber(element, "max_frame_ms", path + ".max_frame_ms");
            if (maxFrameMs <= 0)
            {
                throw Fail(path + ".max_frame_ms", "'max_frame_ms' must be > 0");
            }

            bool hasWindow = element.TryGetProperty("avg_frame_ms_over", out JsonElement windowElement);
            bool hasAverage = element.TryGetProperty("avg_frame_ms", out JsonElement averageElement);
            if (hasWindow != hasAverage)
            {
                throw Fail(
                    path + (hasWindow ? ".avg_frame_ms_over" : ".avg_frame_ms"),
                    "'avg_frame_ms_over' and 'avg_frame_ms' must be given together");
            }

            int? avgFrameMsOver = null;
            double? avgFrameMs = null;
            if (hasWindow)
            {
                avgFrameMsOver = ReadInt(windowElement, "avg_frame_ms_over", path + ".avg_frame_ms_over");
                if (avgFrameMsOver.Value < 1)
                {
                    throw Fail(path + ".avg_frame_ms_over", "'avg_frame_ms_over' must be >= 1");
                }

                avgFrameMs = ReadNumber(averageElement, "avg_frame_ms", path + ".avg_frame_ms");
                if (avgFrameMs.Value <= 0)
                {
                    throw Fail(path + ".avg_frame_ms", "'avg_frame_ms' must be > 0");
                }
            }

            return new ScenarioCheckpoint(
                id,
                afterStep,
                CheckpointKind.PerfAssert,
                null,
                null,
                DefaultTolerance,
                null,
                null,
                null,
                null,
                0,
                0,
                null,
                null,
                maxFrameMs,
                avgFrameMsOver,
                avgFrameMs);
        }

        private static ScenarioCheckpoint ParseOpTimeAssertCheckpoint(JsonElement element, string path, string id, int afterStep)
        {
            RejectUnknownProperties(element, path, "id", "after_step", "kind", "max_op_ms", "op");
            double maxOpMs = ReadRequiredNumber(element, "max_op_ms", path + ".max_op_ms");
            if (maxOpMs <= 0)
            {
                throw Fail(path + ".max_op_ms", "'max_op_ms' must be > 0");
            }

            string? op = ReadOptionalString(element, "op", path + ".op");
            if (op != null && op.Length == 0)
            {
                throw Fail(path + ".op", "'op' must not be empty");
            }

            return new ScenarioCheckpoint(
                id,
                afterStep,
                CheckpointKind.OpTimeAssert,
                null,
                null,
                DefaultTolerance,
                null,
                null,
                null,
                null,
                0,
                0,
                null,
                null,
                null,
                null,
                null,
                maxOpMs,
                op);
        }

        private static string ResolveReferencePath(string reference, string referenceBase)
        {
            if (Path.IsPathRooted(reference))
            {
                return Path.GetFullPath(reference);
            }

            return Path.GetFullPath(Path.Combine(referenceBase, reference));
        }

        private static bool IsKnownSeverity(string severity)
        {
            return string.Equals(severity, AnySeverity, StringComparison.Ordinal)
                || string.Equals(severity, LogSeverityName, StringComparison.Ordinal)
                || string.Equals(severity, "warning", StringComparison.Ordinal)
                || string.Equals(severity, "error", StringComparison.Ordinal);
        }

        private static void RejectUnknownProperties(JsonElement element, string path, params string[] allowed)
        {
            foreach (JsonProperty property in element.EnumerateObject())
            {
                if (Array.IndexOf(allowed, property.Name) < 0)
                {
                    throw Fail(path + "." + property.Name, "unknown property '" + property.Name + "'");
                }
            }
        }

        private static string ReadRequiredString(JsonElement parent, string property, string path)
        {
            if (!parent.TryGetProperty(property, out JsonElement value))
            {
                throw Fail(path, "missing required property '" + property + "'");
            }

            string text = ReadString(value, property, path);
            if (text.Length == 0)
            {
                throw Fail(path, "'" + property + "' must not be empty");
            }

            return text;
        }

        private static string? ReadOptionalString(JsonElement parent, string property, string path)
        {
            if (!parent.TryGetProperty(property, out JsonElement value))
            {
                return null;
            }

            return ReadString(value, property, path);
        }

        private static string ReadString(JsonElement value, string property, string path)
        {
            if (value.ValueKind != JsonValueKind.String)
            {
                throw Fail(path, "'" + property + "' must be a string");
            }

            return value.GetString() ?? string.Empty;
        }

        private static int ReadRequiredInt(JsonElement parent, string property, string path)
        {
            if (!parent.TryGetProperty(property, out JsonElement value))
            {
                throw Fail(path, "missing required property '" + property + "'");
            }

            return ReadInt(value, property, path);
        }

        private static int ReadOptionalInt(JsonElement parent, string property, string path, int fallback)
        {
            if (!parent.TryGetProperty(property, out JsonElement value))
            {
                return fallback;
            }

            return ReadInt(value, property, path);
        }

        private static int ReadInt(JsonElement value, string property, string path)
        {
            if (value.ValueKind != JsonValueKind.Number || !value.TryGetInt32(out int number))
            {
                throw Fail(path, "'" + property + "' must be an integer");
            }

            return number;
        }

        private static double ReadRequiredNumber(JsonElement parent, string property, string path)
        {
            if (!parent.TryGetProperty(property, out JsonElement value))
            {
                throw Fail(path, "missing required property '" + property + "'");
            }

            return ReadNumber(value, property, path);
        }

        private static double ReadOptionalNumber(JsonElement parent, string property, string path, double fallback)
        {
            if (!parent.TryGetProperty(property, out JsonElement value))
            {
                return fallback;
            }

            return ReadNumber(value, property, path);
        }

        private static double ReadNumber(JsonElement value, string property, string path)
        {
            if (value.ValueKind != JsonValueKind.Number || !value.TryGetDouble(out double number))
            {
                throw Fail(path, "'" + property + "' must be a number");
            }

            return number;
        }

        private static bool ReadOptionalBool(JsonElement parent, string property, string path, bool fallback)
        {
            if (!parent.TryGetProperty(property, out JsonElement value))
            {
                return fallback;
            }

            return ReadBool(value, property, path);
        }

        private static bool ReadRequiredBool(JsonElement parent, string property, string path)
        {
            if (!parent.TryGetProperty(property, out JsonElement value))
            {
                throw Fail(path, "missing required property '" + property + "'");
            }

            return ReadBool(value, property, path);
        }

        private static bool ReadBool(JsonElement value, string property, string path)
        {
            if (value.ValueKind != JsonValueKind.True && value.ValueKind != JsonValueKind.False)
            {
                throw Fail(path, "'" + property + "' must be a boolean");
            }

            return value.GetBoolean();
        }

        private static double[] ReadRequiredVector(JsonElement parent, string property, string path)
        {
            if (!parent.TryGetProperty(property, out JsonElement value))
            {
                throw Fail(path, "missing required property '" + property + "'");
            }

            if (value.ValueKind != JsonValueKind.Array)
            {
                throw Fail(path, "'" + property + "' must be an array of three numbers");
            }

            if (value.GetArrayLength() != 3)
            {
                throw Fail(path, "'" + property + "' must contain exactly three numbers");
            }

            double[] components = new double[3];
            int index = 0;
            foreach (JsonElement item in value.EnumerateArray())
            {
                if (item.ValueKind != JsonValueKind.Number || !item.TryGetDouble(out double number))
                {
                    throw Fail(path + "[" + index.ToString(CultureInfo.InvariantCulture) + "]", "'" + property + "' component must be a number");
                }

                components[index] = number;
                index++;
            }

            return components;
        }

        private static ScenarioFormatException Fail(string path, string reason)
        {
            return new ScenarioFormatException("Scenario format error at " + path + ": " + reason);
        }
    }

    // One input event: the frame it belongs to, the input kind, and that
    // kind's payload fields, flattened as the stream schema states.
    public sealed class ScenarioInputEvent
    {
        public ScenarioInputEvent(
            int frame,
            string kind,
            string key = "",
            bool pressed = false,
            int button = 0,
            double x = 0.0,
            double y = 0.0,
            string axis = "",
            double value = 0.0)
        {
            Frame = frame;
            Kind = kind;
            Key = key;
            Pressed = pressed;
            Button = button;
            X = x;
            Y = y;
            Axis = axis;
            Value = value;
        }

        public int Frame { get; }

        public string Kind { get; }

        public string Key { get; }

        public bool Pressed { get; }

        public int Button { get; }

        public double X { get; }

        public double Y { get; }

        public string Axis { get; }

        public double Value { get; }
    }

    // An input stream in the schema v1 shape: what a replay step reads and
    // what the report's recorded_input section carries.
    public sealed class ScenarioInputStream
    {
        public ScenarioInputStream(int version, double deltaSeconds, int durationFrames, IReadOnlyList<ScenarioInputEvent> events)
        {
            Version = version;
            DeltaSeconds = deltaSeconds;
            DurationFrames = durationFrames;
            Events = events;
        }

        public int Version { get; }

        public double DeltaSeconds { get; }

        public int DurationFrames { get; }

        public IReadOnlyList<ScenarioInputEvent> Events { get; }
    }
}
