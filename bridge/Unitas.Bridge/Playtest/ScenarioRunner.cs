using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Text;
using UnityEngine;

namespace Unitas.Bridge.Playtest
{
    public sealed partial class ScenarioRunner
    {
        // Per-process capture folder: sibling gate runs share the machine temp
        // directory, and a shared folder lets one run delete or overwrite
        // another run's capture between the write and the read.
        private static readonly string CaptureFolderName =
            "unitas-playtest-" + Environment.ProcessId.ToString(CultureInfo.InvariantCulture);

        public ScenarioResult Run(
            ScenarioDocument scenario,
            Func<BridgeHost>? hostFactory = null,
            bool disposeHost = true,
            IReadOnlyList<EditorOpTiming>? editorOps = null)
        {
            ArgumentNullException.ThrowIfNull(scenario);
            Func<BridgeHost> factory = hostFactory ?? (() => new BridgeHost());
            List<ScenarioStepRecord> stepRecords = new List<ScenarioStepRecord>();
            List<ScenarioMessage> messages = new List<ScenarioMessage>();
            List<string> captures = new List<string>();
            List<double> frameWallMs = new List<double>();
            CheckpointResult?[] checkpointResults = new CheckpointResult?[scenario.Checkpoints.Count];
            LogRecorder.Clear();
            // Each scenario run starts on a fresh clock so repeated runs observe identical values.
            Time.Reset();
            BridgeHost host = factory();
            try
            {
                string? setupScene = null;
                string? setupError = null;
                if (!string.IsNullOrEmpty(scenario.Scene))
                {
                    setupScene = scenario.Scene;
                    try
                    {
                        host.LoadScene(scenario.Scene);
                        if (host.SceneCount == 0)
                        {
                            string? failure = host.GetErrorMessage();
                            setupError = string.IsNullOrEmpty(failure)
                                ? "scene was not loaded: " + scenario.Scene
                                : failure;
                        }
                    }
                    catch (Exception ex)
                    {
                        setupError = ex.Message;
                    }
                }

                if (setupError != null)
                {
                    AppendRecordedMessages(messages);
                    return new ScenarioResult(scenario.Name, ScenarioStatus.FailedSetup, false, setupScene, setupError, stepRecords, new List<CheckpointResult>(), messages, captures, null);
                }

                int frameCounter = 0;
                int executedSteps = 0;
                EvaluateCheckpoints(scenario, checkpointResults, executedSteps, frameCounter, captures, frameWallMs, editorOps);
                foreach (ScenarioStep step in scenario.Steps)
                {
                    int frameStart = frameCounter;
                    int measuredBefore = frameWallMs.Count;
                    int? frames;
                    Stopwatch stepWatch = Stopwatch.StartNew();
                    try
                    {
                        frames = ExecuteStep(host, step, ref frameCounter, frameWallMs);
                    }
                    catch (Exception ex)
                    {
                        messages.Add(new ScenarioMessage("error", frameStart, ex.Message));
                        break;
                    }

                    stepWatch.Stop();
                    stepRecords.Add(new ScenarioStepRecord(
                        executedSteps,
                        StepKindName(step.Kind),
                        frames,
                        frameStart,
                        frameCounter,
                        StepFrameMs(stepWatch.Elapsed.TotalMilliseconds, frameWallMs, measuredBefore)));
                    executedSteps++;
                    EvaluateCheckpoints(scenario, checkpointResults, executedSteps, frameCounter, captures, frameWallMs, editorOps);
                }

                EvaluateOpTimeCheckpoints(scenario, checkpointResults, frameCounter, captures, frameWallMs, editorOps);

                for (int index = 0; index < checkpointResults.Length; index++)
                {
                    if (checkpointResults[index] == null)
                    {
                        checkpointResults[index] = new CheckpointResult(scenario.Checkpoints[index].Id, CheckpointStatus.Unevaluable, null, null, "checkpoint boundary not reached");
                    }
                }

                List<CheckpointResult> checkpoints = Compact(checkpointResults);
                bool passed = true;
                foreach (CheckpointResult checkpoint in checkpoints)
                {
                    if (checkpoint.Status != CheckpointStatus.Passed)
                    {
                        passed = false;
                        break;
                    }
                }

                AppendRecordedMessages(messages);
                ScenarioStatus status = passed ? ScenarioStatus.Passed : ScenarioStatus.Failed;
                return new ScenarioResult(scenario.Name, status, true, setupScene, null, stepRecords, checkpoints, messages, captures, null);
            }
            finally
            {
                if (disposeHost)
                {
                    host.Dispose();
                }
            }
        }

        private static int? ExecuteStep(BridgeHost host, ScenarioStep step, ref int frameCounter, List<double> frameWallMs)
        {
            if (step is LoadSceneStep loadSceneStep)
            {
                host.LoadScene(loadSceneStep.Path, loadSceneStep.Mode);
                frameCounter += 1;
                return null;
            }

            if (step is TickStep tickStep)
            {
                Stopwatch frameWatch = new Stopwatch();
                for (int frame = 0; frame < tickStep.Frames; frame++)
                {
                    frameWatch.Restart();
                    host.Tick(tickStep.DeltaSeconds);
                    frameWatch.Stop();
                    frameWallMs.Add(frameWatch.Elapsed.TotalMilliseconds);
                }

                frameCounter += tickStep.Frames;
                return tickStep.Frames;
            }

            if (step is InjectKeyStep injectKeyStep)
            {
                if (!Enum.TryParse(injectKeyStep.Key, true, out KeyCode key))
                {
                    throw new InvalidOperationException("unknown key code: " + injectKeyStep.Key);
                }

                host.InjectKey(key, injectKeyStep.Pressed);
                return null;
            }

            if (step is InjectMouseButtonStep mouseButtonStep)
            {
                host.InjectMouseButton(mouseButtonStep.Button, mouseButtonStep.Pressed);
                return null;
            }

            if (step is InjectPointerStep pointerStep)
            {
                host.InjectPointerPosition(pointerStep.X, pointerStep.Y);
                return null;
            }

            if (step is InjectScrollStep scrollStep)
            {
                host.InjectScroll(scrollStep.X, scrollStep.Y);
                return null;
            }

            if (step is SetTimeScaleStep timeScaleStep)
            {
                UnityEngine.Time.timeScale = (float)timeScaleStep.Value;
                return null;
            }
            if (step is SetFixedTimestepStep fixedTimestepStep)
            {
                host.SetFixedTimestep(fixedTimestepStep.Value);
                return null;
            }

            if (step is SetQualityStep qualityStep)
            {
                RuntimeInterop.ApplyDisplayQualityLevel(qualityStep.Level);
                return null;
            }

            if (step is InjectGamepadAxisStep gamepadAxisStep)
            {
                host.InjectAxis(gamepadAxisStep.Axis, gamepadAxisStep.Value);
                return null;
            }

            throw new InvalidOperationException("unsupported scenario step: " + step.Kind);
        }

        // The report's per-step frame_ms is the wall time of one frame of that
        // step: the mean of the frames the step measured. A step that measured
        // no frame (an injection, a quality change) reports the wall time the
        // step itself took.
        private static double StepFrameMs(double stepElapsedMs, List<double> frameWallMs, int measuredBefore)
        {
            int measured = frameWallMs.Count - measuredBefore;
            if (measured <= 0)
            {
                return stepElapsedMs;
            }

            double sum = 0.0;
            for (int index = measuredBefore; index < frameWallMs.Count; index++)
            {
                sum += frameWallMs[index];
            }

            return sum / measured;
        }

        private static void EvaluateCheckpoints(
            ScenarioDocument scenario,
            CheckpointResult?[] results,
            int executedSteps,
            int frameCounter,
            List<string> captures,
            List<double> frameWallMs,
            IReadOnlyList<EditorOpTiming>? editorOps)
        {
            for (int index = 0; index < scenario.Checkpoints.Count; index++)
            {
                if (results[index] != null)
                {
                    continue;
                }

                ScenarioCheckpoint checkpoint = scenario.Checkpoints[index];
                if (checkpoint.Kind == CheckpointKind.OpTimeAssert)
                {
                    continue;
                }

                if (checkpoint.AfterStep != executedSteps)
                {
                    continue;
                }

                results[index] = EvaluateCheckpoint(scenario.Name, checkpoint, frameCounter, captures, frameWallMs, editorOps);
            }
        }

        // An op-time checkpoint measures the authoring phase, which finished
        // before the scenario ran, so its after_step is ignored and it is
        // evaluated once the run is over.
        private static void EvaluateOpTimeCheckpoints(
            ScenarioDocument scenario,
            CheckpointResult?[] results,
            int frameCounter,
            List<string> captures,
            List<double> frameWallMs,
            IReadOnlyList<EditorOpTiming>? editorOps)
        {
            for (int index = 0; index < scenario.Checkpoints.Count; index++)
            {
                if (results[index] != null)
                {
                    continue;
                }

                ScenarioCheckpoint checkpoint = scenario.Checkpoints[index];
                if (checkpoint.Kind != CheckpointKind.OpTimeAssert)
                {
                    continue;
                }

                results[index] = EvaluateCheckpoint(scenario.Name, checkpoint, frameCounter, captures, frameWallMs, editorOps);
            }
        }

        private static CheckpointResult EvaluateCheckpoint(
            string scenarioName,
            ScenarioCheckpoint checkpoint,
            int frameCounter,
            List<string> captures,
            List<double> frameWallMs,
            IReadOnlyList<EditorOpTiming>? editorOps)
        {
            CheckpointResult result;
            try
            {
                switch (checkpoint.Kind)
                {
                    case CheckpointKind.TransformPosition:
                        result = CheckpointEvaluators.EvaluateTransformPosition(checkpoint);
                        break;
                    case CheckpointKind.Log:
                        result = CheckpointEvaluators.EvaluateLog(checkpoint);
                        break;
                    case CheckpointKind.FrameCount:
                        result = CheckpointEvaluators.EvaluateFrameCount(checkpoint, frameCounter);
                        break;
                    case CheckpointKind.RenderCapture:
                        result = EvaluateRenderCapture(scenarioName, checkpoint, captures);
                        break;
                    case CheckpointKind.PerfAssert:
                        result = CheckpointEvaluators.EvaluatePerfAssert(checkpoint, frameWallMs);
                        break;
                    case CheckpointKind.OpTimeAssert:
                        result = CheckpointEvaluators.EvaluateOpTimeAssert(checkpoint, editorOps);
                        break;
                    default:
                        result = new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "unsupported checkpoint kind: " + checkpoint.Kind);
                        break;
                }
            }
            catch (Exception ex)
            {
                result = new CheckpointResult(checkpoint.Id, CheckpointStatus.Unevaluable, null, null, "checkpoint evaluation failed: " + ex.Message);
            }

            result.Kind = checkpoint.Kind;
            return result;
        }

        private static CheckpointResult EvaluateRenderCapture(string scenarioName, ScenarioCheckpoint checkpoint, List<string> captures)
        {
            CheckpointResult result = CheckpointEvaluators.EvaluateRenderCapture(checkpoint, CapturePath(scenarioName, checkpoint.Id), out string? written);
            if (written != null)
            {
                captures.Add(written);
            }

            return result;
        }

        private static string CapturePath(string scenarioName, string checkpointId)
        {
            return Path.Combine(Path.GetTempPath(), CaptureFolderName, SanitizeFileName(scenarioName) + "-" + SanitizeFileName(checkpointId) + ".bmp");
        }

        private static string SanitizeFileName(string value)
        {
            char[] invalid = Path.GetInvalidFileNameChars();
            StringBuilder builder = new StringBuilder(value.Length);
            foreach (char character in value)
            {
                builder.Append(Array.IndexOf(invalid, character) >= 0 ? '_' : character);
            }

            return builder.ToString();
        }

        private static List<CheckpointResult> Compact(CheckpointResult?[] results)
        {
            List<CheckpointResult> checkpoints = new List<CheckpointResult>();
            foreach (CheckpointResult? result in results)
            {
                if (result != null)
                {
                    checkpoints.Add(result);
                }
            }

            return checkpoints;
        }

        private static void AppendRecordedMessages(List<ScenarioMessage> messages)
        {
            foreach (LogEntry entry in LogRecorder.Entries)
            {
                messages.Add(new ScenarioMessage(SeverityName(entry.Severity), entry.Frame, entry.Message));
            }
        }

        private static string SeverityName(LogSeverity severity)
        {
            switch (severity)
            {
                case LogSeverity.Warning:
                    return "warning";
                case LogSeverity.Error:
                    return "error";
                default:
                    return "log";
            }
        }

        private static string StepKindName(ScenarioStepKind kind)
        {
            switch (kind)
            {
                case ScenarioStepKind.LoadScene:
                    return "load_scene";
                case ScenarioStepKind.Tick:
                    return "tick";
                case ScenarioStepKind.InjectKey:
                    return "inject_key";
                case ScenarioStepKind.InjectMouseButton:
                    return "inject_mouse_button";
                case ScenarioStepKind.InjectPointer:
                    return "inject_pointer";
                case ScenarioStepKind.InjectScroll:
                    return "inject_scroll";
                case ScenarioStepKind.SetTimeScale:
                    return "set_time_scale";
                case ScenarioStepKind.SetFixedTimestep:
                    return "set_fixed_timestep";
                case ScenarioStepKind.SetQuality:
                    return "set_quality";
                case ScenarioStepKind.InjectGamepadAxis:
                    return "inject_gamepad_axis";
                default:
                    return kind.ToString();
            }
        }
    }
}
