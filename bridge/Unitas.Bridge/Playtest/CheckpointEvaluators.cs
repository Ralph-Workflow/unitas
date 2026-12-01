using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using UnityEngine;

namespace Unitas.Bridge.Playtest
{
    internal static class CheckpointEvaluators
    {
        internal static CheckpointResult EvaluateTransformPosition(ScenarioCheckpoint checkpoint)
        {
            string? objectName = checkpoint.ObjectName;
            if (string.IsNullOrEmpty(objectName))
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "object name missing");
            }

            GameObject? target = GameObject.Find(objectName);
            if (target == null)
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "object not found: " + objectName);
            }

            double[]? expected = checkpoint.Expected;
            if (expected == null || expected.Length != 3)
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "expected position missing");
            }

            Vector3 position = target.transform.position;
            bool within = Math.Abs(position.x - expected[0]) <= checkpoint.Tolerance
                && Math.Abs(position.y - expected[1]) <= checkpoint.Tolerance
                && Math.Abs(position.z - expected[2]) <= checkpoint.Tolerance;
            CheckpointStatus status = within ? CheckpointStatus.Passed : CheckpointStatus.Failed;
            return new CheckpointResult(checkpoint.Id, status, FormatVector(expected[0], expected[1], expected[2]), FormatVector(position.x, position.y, position.z), null);
        }

        internal static CheckpointResult EvaluateLog(ScenarioCheckpoint checkpoint)
        {
            string contains = checkpoint.Contains ?? string.Empty;
            LogSeverity? required = RequiredSeverity(checkpoint.Severity);
            string expected = contains.Length > 0 ? contains : "<any>";
            foreach (LogEntry entry in LogRecorder.Entries)
            {
                if (required.HasValue && entry.Severity != required.Value)
                {
                    continue;
                }

                if (contains.Length > 0 && entry.Message.IndexOf(contains, StringComparison.Ordinal) < 0)
                {
                    continue;
                }

                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Passed, expected, entry.Message, null);
            }

            return new CheckpointResult(checkpoint.Id, CheckpointStatus.Failed, expected, null, "no matching log message");
        }

        internal static CheckpointResult EvaluateFrameCount(ScenarioCheckpoint checkpoint, int frameCount)
        {
            int? expected = checkpoint.ExpectedFrameCount;
            if (!expected.HasValue)
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "expected frame count missing");
            }

            CheckpointStatus status = frameCount == expected.Value ? CheckpointStatus.Passed : CheckpointStatus.Failed;
            return new CheckpointResult(checkpoint.Id, status, expected.Value.ToString(CultureInfo.InvariantCulture), frameCount.ToString(CultureInfo.InvariantCulture), null);
        }

        internal static CheckpointResult EvaluateRenderCapture(ScenarioCheckpoint checkpoint, string capturePath, out string? writtenPath)
        {
            writtenPath = null;
            string? cameraName = checkpoint.CameraName;
            if (string.IsNullOrEmpty(cameraName))
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "camera not found: " + cameraName);
            }

            GameObject? cameraObject = GameObject.Find(cameraName);
            Camera? camera = cameraObject != null ? cameraObject.GetComponent<Camera>() : null;
            if (camera == null)
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "camera not found: " + cameraName);
            }

            camera.pixelWidth = checkpoint.Width;
            camera.pixelHeight = checkpoint.Height;
            SceneCapture.EnsureSceneRenderables();
            try
            {
                string? directory = Path.GetDirectoryName(capturePath);
                if (!string.IsNullOrEmpty(directory))
                {
                    Directory.CreateDirectory(directory);
                }

                if (File.Exists(capturePath))
                {
                    File.Delete(capturePath);
                }

                camera.CaptureToFile(capturePath);
            }
            catch (Exception ex)
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "capture failed: " + CaptureFailureDetail(camera, ex.Message));
            }

            if (!File.Exists(capturePath))
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "capture failed: " + CaptureFailureDetail(camera, null));
            }

            writtenPath = capturePath;
            BmpImage image;
            try
            {
                image = BmpImage.Load(capturePath);
            }
            catch (InvalidDataException ex)
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "capture failed: " + ex.Message);
            }

            int different = image.CountPixelsDifferentFrom(camera.backgroundColor);
            string observed = different.ToString(CultureInfo.InvariantCulture);
            int? threshold = checkpoint.ExpectedNonBackgroundPixels;
            string? referencePath = checkpoint.ReferencePath;
            if (string.IsNullOrEmpty(referencePath))
            {
                if (!threshold.HasValue)
                {
                    return new CheckpointResult(checkpoint.Id, CheckpointStatus.Passed, "<any>", observed, null);
                }

                CheckpointStatus status = different >= threshold.Value ? CheckpointStatus.Passed : CheckpointStatus.Failed;
                return new CheckpointResult(checkpoint.Id, status, threshold.Value.ToString(CultureInfo.InvariantCulture), observed, null);
            }

            if (threshold.HasValue && different < threshold.Value)
            {
                return new CheckpointResult(
                    checkpoint.Id,
                    CheckpointStatus.Failed,
                    threshold.Value.ToString(CultureInfo.InvariantCulture),
                    observed,
                    "non-background pixel threshold not met: " + observed + " is below " + threshold.Value.ToString(CultureInfo.InvariantCulture));
            }

            if (!File.Exists(referencePath))
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Failed, null, null, "reference image not found: " + referencePath);
            }

            BmpImage reference;
            try
            {
                reference = BmpImage.Load(referencePath);
            }
            catch (Exception ex)
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Failed, null, null, "reference image could not be read: " + referencePath + " (" + ex.Message + ")");
            }

            if (reference.Width != image.Width || reference.Height != image.Height)
            {
                return new CheckpointResult(
                    checkpoint.Id,
                    CheckpointStatus.Failed,
                    null,
                    null,
                    "reference image size " + reference.Width.ToString(CultureInfo.InvariantCulture) + "x" + reference.Height.ToString(CultureInfo.InvariantCulture)
                    + " does not match capture size " + image.Width.ToString(CultureInfo.InvariantCulture) + "x" + image.Height.ToString(CultureInfo.InvariantCulture));
            }

            int differing = image.CountPixelsDifferentFrom(reference);
            int total = image.Width * image.Height;
            double fraction = total > 0 ? (double)differing / total : 0.0;
            double tolerance = checkpoint.Tolerance;
            string referenceExpected = "tolerance " + FormatFraction(tolerance);
            string referenceObserved = differing.ToString(CultureInfo.InvariantCulture) + "/" + total.ToString(CultureInfo.InvariantCulture) + " (" + FormatFraction(fraction) + ")";
            if (fraction > tolerance)
            {
                return new CheckpointResult(
                    checkpoint.Id,
                    CheckpointStatus.Failed,
                    referenceExpected,
                    referenceObserved,
                    "reference comparison failed: " + referenceObserved + " exceeds " + referenceExpected);
            }

            return new CheckpointResult(checkpoint.Id, CheckpointStatus.Passed, referenceExpected, referenceObserved, null);
        }

        // Perf checkpoints read the wall time of every frame measured so far: the
        // per-frame ceiling fails on a single stall, the windowed average fails
        // on a sustained slowdown. Neither compares raw times between runs, so
        // the repeatability check compares these checkpoints by status only.
        internal static CheckpointResult EvaluatePerfAssert(ScenarioCheckpoint checkpoint, IReadOnlyList<double> frameWallMs)
        {
            double? maxFrameMs = checkpoint.MaxFrameMs;
            if (!maxFrameMs.HasValue)
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "max_frame_ms missing");
            }

            if (frameWallMs.Count == 0)
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "no frames were measured");
            }

            double ceiling = maxFrameMs.Value;
            double max = frameWallMs[0];
            int maxIndex = 0;
            for (int index = 1; index < frameWallMs.Count; index++)
            {
                if (frameWallMs[index] > max)
                {
                    max = frameWallMs[index];
                    maxIndex = index;
                }
            }

            int windowSize = checkpoint.AvgFrameMsOver.GetValueOrDefault();
            double averageCeiling = checkpoint.AvgFrameMs.GetValueOrDefault();
            bool hasAverage = checkpoint.AvgFrameMsOver.HasValue && checkpoint.AvgFrameMs.HasValue;
            double average = 0.0;
            if (hasAverage)
            {
                if (frameWallMs.Count < windowSize)
                {
                    return new CheckpointResult(
                        checkpoint.Id,
                        CheckpointStatus.Unevaluable,
                        null,
                        null,
                        "the average window of " + windowSize.ToString(CultureInfo.InvariantCulture)
                        + " frames needs more than the " + frameWallMs.Count.ToString(CultureInfo.InvariantCulture) + " measured frames");
                }

                double sum = 0.0;
                for (int index = frameWallMs.Count - windowSize; index < frameWallMs.Count; index++)
                {
                    sum += frameWallMs[index];
                }

                average = sum / windowSize;
            }

            string expected = "max_frame_ms <= " + FormatMilliseconds(ceiling);
            string observed = "max " + FormatMilliseconds(max) + " ms";
            if (hasAverage)
            {
                expected += ", avg_frame_ms <= " + FormatMilliseconds(averageCeiling)
                    + " over " + windowSize.ToString(CultureInfo.InvariantCulture) + " frames";
                observed += ", avg " + FormatMilliseconds(average) + " ms";
            }

            if (max > ceiling)
            {
                return new CheckpointResult(
                    checkpoint.Id,
                    CheckpointStatus.Failed,
                    expected,
                    observed,
                    "frame " + (maxIndex + 1).ToString(CultureInfo.InvariantCulture) + " took " + FormatMilliseconds(max)
                    + " ms, above the max_frame_ms ceiling of " + FormatMilliseconds(ceiling) + " ms");
            }

            if (hasAverage && average > averageCeiling)
            {
                return new CheckpointResult(
                    checkpoint.Id,
                    CheckpointStatus.Failed,
                    expected,
                    observed,
                    "the average frame wall time of " + FormatMilliseconds(average) + " ms over the last "
                    + windowSize.ToString(CultureInfo.InvariantCulture) + " frames is above the avg_frame_ms ceiling of "
                    + FormatMilliseconds(averageCeiling) + " ms");
            }

            return new CheckpointResult(checkpoint.Id, CheckpointStatus.Passed, expected, observed, null);
        }

        // An op-time checkpoint reads the wall time the editor spent on the
        // measured commands: the ceiling covers the slowest matching command,
        // so a single slow authoring command fails the checkpoint. The times
        // are wall-clock measurements, so the repeatability check compares
        // these checkpoints by status only.
        internal static CheckpointResult EvaluateOpTimeAssert(ScenarioCheckpoint checkpoint, IReadOnlyList<EditorOpTiming>? editorOps)
        {
            double? maxOpMs = checkpoint.MaxOpMs;
            if (!maxOpMs.HasValue)
            {
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "max_op_ms missing");
            }

            string? selector = checkpoint.Op;
            double ceiling = maxOpMs.Value;
            double measured = 0.0;
            string slowestOp = string.Empty;
            bool matched = false;
            if (editorOps != null)
            {
                foreach (EditorOpTiming timing in editorOps)
                {
                    if (selector != null && !string.Equals(timing.Op, selector, StringComparison.Ordinal))
                    {
                        continue;
                    }

                    if (!matched || timing.DurationMs > measured)
                    {
                        measured = timing.DurationMs;
                        slowestOp = timing.Op;
                        matched = true;
                    }
                }
            }

            if (!matched)
            {
                string reason = selector == null
                    ? "no editor ops were measured"
                    : "no measured editor op named '" + selector + "'";
                return new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, reason);
            }

            string expected = "max editor op ms <= " + FormatMilliseconds(ceiling);
            string observed = FormatMilliseconds(measured) + " ms (" + slowestOp + ")";
            if (measured > ceiling)
            {
                return new CheckpointResult(
                    checkpoint.Id,
                    CheckpointStatus.Failed,
                    expected,
                    observed,
                    "the editor op '" + slowestOp + "' took " + FormatMilliseconds(measured)
                    + " ms, above the max_op_ms ceiling of " + FormatMilliseconds(ceiling) + " ms");
            }

            return new CheckpointResult(checkpoint.Id, CheckpointStatus.Passed, expected, observed, null);
        }

        private static string CaptureFailureDetail(Camera camera, string? errorMessage)
        {
            string? failure = camera.LastCaptureFailure;
            if (!string.IsNullOrEmpty(failure))
            {
                return failure;
            }

            return string.IsNullOrEmpty(errorMessage) ? "the capture file was not written" : errorMessage;
        }

        private static LogSeverity? RequiredSeverity(string? severity)
        {
            if (string.IsNullOrEmpty(severity))
            {
                return null;
            }

            if (string.Equals(severity, "any", StringComparison.OrdinalIgnoreCase))
            {
                return null;
            }

            if (string.Equals(severity, "log", StringComparison.OrdinalIgnoreCase) || string.Equals(severity, "info", StringComparison.OrdinalIgnoreCase))
            {
                return LogSeverity.Info;
            }

            if (string.Equals(severity, "warning", StringComparison.OrdinalIgnoreCase))
            {
                return LogSeverity.Warning;
            }

            if (string.Equals(severity, "error", StringComparison.OrdinalIgnoreCase))
            {
                return LogSeverity.Error;
            }

            return null;
        }

        private static string FormatVector(double x, double y, double z)
        {
            return "(" + FormatNumber(x) + ", " + FormatNumber(y) + ", " + FormatNumber(z) + ")";
        }

        private static string FormatNumber(double value)
        {
            return value.ToString("F6", CultureInfo.InvariantCulture);
        }

        private static string FormatFraction(double value)
        {
            return value.ToString("F4", CultureInfo.InvariantCulture);
        }

        private static string FormatMilliseconds(double value)
        {
            return value.ToString("F4", CultureInfo.InvariantCulture);
        }
    }
}
