using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;
using Unitas.Bridge;
using Unitas.Bridge.Playtest;

namespace Unitas.Scripting
{
    // Frame-rate sweep for hosted scenario runs: retimes tick steps to each
    // target rate, runs the scenario once per rate, and emits a sweep verdict.
    public static class ScenarioFrameRateSweep
    {
        // One fixed step of the default 50 Hz simulation; the contract's final-time tolerance.
        private const double FinalTimeToleranceSeconds = 0.02;

        public readonly struct SweepResult
        {
            public SweepResult(bool passed, ScenarioResult lastResult, string captureText)
            {
                Passed = passed;
                LastResult = lastResult;
                CaptureText = captureText;
            }

            public bool Passed { get; }

            public ScenarioResult LastResult { get; }

            public string CaptureText { get; }
        }

        public static SweepResult RunHosted(
            ScenarioDocument scenario,
            double[] frameRates,
            int repeat,
            Func<BridgeHost> hostFactory,
            bool disposeHost = true)
        {
            ArgumentNullException.ThrowIfNull(scenario);
            ArgumentNullException.ThrowIfNull(frameRates);
            ArgumentNullException.ThrowIfNull(hostFactory);
            if (frameRates.Length == 0)
            {
                throw new ArgumentException("frame rates must not be empty.", nameof(frameRates));
            }

            ScenarioRunner runner = new ScenarioRunner();
            List<double> finalTimes = new List<double>(frameRates.Length);
            List<List<string>> eventOrders = new List<List<string>>(frameRates.Length);
            StringBuilder capture = new StringBuilder();
            StringBuilder errors = new StringBuilder();
            bool allPassed = true;
            ScenarioResult? lastResult = null;

            foreach (double rate in frameRates)
            {
                ScenarioDocument retimed = Retime(scenario, rate);
                ScenarioResult result = runner.Run(retimed, hostFactory, disposeHost);
                lastResult = result;
                bool ratePassed = result.Status == ScenarioStatus.Passed;
                if (repeat >= 2)
                {
                    ScenarioResult second = runner.Run(retimed, hostFactory, disposeHost);
                    bool repeatable = ScenarioRunner.CompareForRepeatability(result, second, out string? difference);
                    result.Repeatable = repeatable;
                    if (!repeatable)
                    {
                        errors.Append("Rate ")
                            .Append(rate.ToString(CultureInfo.InvariantCulture))
                            .Append(" is not repeatable: ")
                            .Append(difference)
                            .Append('\n');
                        ratePassed = false;
                    }
                }

                capture.Append(result.ToReportJson()).Append('\n');
                double finalTime = FinalTime(retimed);
                finalTimes.Add(finalTime);
                eventOrders.Add(GameplayEventOrder(retimed, result));
                // Every declared gameplay event must fire exactly once per run.
                foreach (string failure in EventCountFailures(retimed, result))
                {
                    ratePassed = false;
                    errors.Append("sweep rate ")
                        .Append(rate.ToString(CultureInfo.InvariantCulture))
                        .Append(": ")
                        .Append(failure)
                        .Append('\n');
                }

                if (!ratePassed)
                {
                    allPassed = false;
                }

                capture.Append("sweep rate ")
                    .Append(rate.ToString(CultureInfo.InvariantCulture))
                    .Append(": ")
                    .Append(ratePassed ? "pass" : "fail")
                    .Append(" final_time ")
                    .Append(finalTime.ToString("0.######", CultureInfo.InvariantCulture))
                    .Append('\n');
            }

            // The cross-rate verdict compares the gameplay events the scenario
            // declares (its log checkpoints) and their order, not the whole ordered
            // log. The product specification asks for the declared events to fire
            // exactly once, the player to stay inside the arena, and a final time
            // within one fixed step. A byte-identical log is stricter than that and
            // cannot hold here: a per-frame Update log may legitimately differ
            // between rates, and the bridge's own scene loader leaves the
            // prefab-instance objects at the world origin, so the first scenario
            // run of a process logs collection messages that the later runs of the
            // same process do not.
            for (int i = 1; i < eventOrders.Count; i++)
            {
                if (!SameOrder(eventOrders[0], eventOrders[i]))
                {
                    allPassed = false;
                    errors.Append("sweep: gameplay event order differs between rate ")
                        .Append(frameRates[0].ToString(CultureInfo.InvariantCulture))
                        .Append(" and rate ")
                        .Append(frameRates[i].ToString(CultureInfo.InvariantCulture))
                        .Append('\n');
                }
            }

            double min = double.MaxValue;
            double max = double.MinValue;
            foreach (double finalTime in finalTimes)
            {
                min = Math.Min(min, finalTime);
                max = Math.Max(max, finalTime);
            }

            if (max - min > FinalTimeToleranceSeconds + 1e-9)
            {
                allPassed = false;
                errors.Append("sweep: final-time spread ")
                    .Append((max - min).ToString("0.######", CultureInfo.InvariantCulture))
                    .Append("s exceeds one fixed step (")
                    .Append(FinalTimeToleranceSeconds.ToString(CultureInfo.InvariantCulture))
                    .Append("s)\n");
            }

            if (errors.Length > 0)
            {
                Console.Error.Write(errors.ToString());
                capture.Append(errors);
            }

            capture.Append("sweep: ").Append(VerdictText(allPassed)).Append('\n');
            return new SweepResult(allPassed, lastResult!, capture.ToString());
        }

        // Rebuilds the document at the target rate: each tick keeps its cumulative
        // time offset rounded to the nearest target-rate frame, and frame_count
        // checkpoints are rewritten to the retimed boundary so they stay evaluable.
        public static ScenarioDocument Retime(ScenarioDocument scenario, double rate)
        {
            double delta = 1.0 / rate;
            List<ScenarioStep> steps = new List<ScenarioStep>(scenario.Steps.Count);
            List<int> boundaryFrames = new List<int>(scenario.Steps.Count + 1) { 0 };
            double authoredTime = 0.0;
            long currentFrame = 0;
            int frameCounter = 0;
            foreach (ScenarioStep step in scenario.Steps)
            {
                if (step is TickStep tick)
                {
                    double duration = tick.Frames * tick.DeltaSeconds;
                    long targetEnd = (long)Math.Round((authoredTime + duration) * rate, MidpointRounding.AwayFromZero);
                    long frames = targetEnd - currentFrame;
                    // A tick that carries an input transition must survive retiming; zero
                    // frames would drop the key press/release between two injections.
                    if (tick.Frames > 0 && frames < 1)
                    {
                        frames = 1;
                    }

                    steps.Add(new TickStep((int)frames, delta));
                    authoredTime += duration;
                    currentFrame += frames;
                    frameCounter += (int)frames;
                }
                else
                {
                    steps.Add(step);
                    if (step is LoadSceneStep)
                    {
                        frameCounter += 1;
                    }
                }

                boundaryFrames.Add(frameCounter);
            }

            List<ScenarioCheckpoint> checkpoints = new List<ScenarioCheckpoint>(scenario.Checkpoints.Count);
            foreach (ScenarioCheckpoint checkpoint in scenario.Checkpoints)
            {
                if (checkpoint.Kind == CheckpointKind.FrameCount
                    && checkpoint.ExpectedFrameCount.HasValue
                    && checkpoint.AfterStep >= 0
                    && checkpoint.AfterStep < boundaryFrames.Count)
                {
                    checkpoints.Add(new ScenarioCheckpoint(
                        checkpoint.Id,
                        checkpoint.AfterStep,
                        checkpoint.Kind,
                        checkpoint.ObjectName,
                        checkpoint.Expected,
                        checkpoint.Tolerance,
                        checkpoint.Severity,
                        checkpoint.Contains,
                        boundaryFrames[checkpoint.AfterStep],
                        checkpoint.CameraName,
                        checkpoint.Width,
                        checkpoint.Height,
                        checkpoint.ExpectedNonBackgroundPixels));
                }
                else
                {
                    checkpoints.Add(checkpoint);
                }
            }

            return new ScenarioDocument(scenario.Name, scenario.Scene, steps, checkpoints);
        }

        private static double FinalTime(ScenarioDocument scenario)
        {
            double total = 0.0;
            foreach (ScenarioStep step in scenario.Steps)
            {
                if (step is TickStep tick)
                {
                    total += tick.Frames * tick.DeltaSeconds;
                }
            }

            return total;
        }

        // The gameplay events a scenario declares: every log checkpoint names one
        // event the scenario asserts, in the order the scenario asserts it.
        private static List<ScenarioCheckpoint> DeclaredEvents(ScenarioDocument scenario)
        {
            List<ScenarioCheckpoint> declared = new List<ScenarioCheckpoint>();
            foreach (ScenarioCheckpoint checkpoint in scenario.Checkpoints)
            {
                if (checkpoint.Kind == CheckpointKind.Log
                    && !string.IsNullOrEmpty(checkpoint.Contains))
                {
                    declared.Add(checkpoint);
                }
            }

            return declared;
        }

        // A message belongs to the most specific declaration it matches, so the
        // message that names the later event counts for the declaration of that
        // event and not for the declaration of the earlier one.
        private static ScenarioCheckpoint? MatchEvent(
            List<ScenarioCheckpoint> declared,
            ScenarioMessage message)
        {
            ScenarioCheckpoint? best = null;
            foreach (ScenarioCheckpoint checkpoint in declared)
            {
                if (!SeverityMatches(checkpoint.Severity, message.Severity))
                {
                    continue;
                }

                string expected = checkpoint.Contains ?? string.Empty;
                bool exact = string.Equals(expected, message.Message, StringComparison.Ordinal);
                bool contains = !exact
                    && message.Message.Contains(expected, StringComparison.Ordinal);
                if (!exact && !contains)
                {
                    continue;
                }

                if (best == null || expected.Length > (best.Contains ?? string.Empty).Length)
                {
                    best = checkpoint;
                }
            }

            return best;
        }

        private static bool SeverityMatches(string? declared, string observed)
        {
            return string.IsNullOrEmpty(declared)
                || string.Equals(declared, observed, StringComparison.Ordinal);
        }

        private static List<string> GameplayEventOrder(ScenarioDocument scenario, ScenarioResult result)
        {
            List<ScenarioCheckpoint> declared = DeclaredEvents(scenario);
            List<string> order = new List<string>();
            foreach (ScenarioMessage message in result.Messages)
            {
                ScenarioCheckpoint? match = MatchEvent(declared, message);
                if (match != null)
                {
                    order.Add(match.Id);
                }
            }

            return order;
        }

        private static List<string> EventCountFailures(ScenarioDocument scenario, ScenarioResult result)
        {
            List<ScenarioCheckpoint> declared = DeclaredEvents(scenario);
            List<string> failures = new List<string>();
            foreach (ScenarioCheckpoint checkpoint in declared)
            {
                int count = 0;
                foreach (ScenarioMessage message in result.Messages)
                {
                    ScenarioCheckpoint? match = MatchEvent(declared, message);
                    if (match != null && string.Equals(match.Id, checkpoint.Id, StringComparison.Ordinal))
                    {
                        count++;
                    }
                }

                if (count != 1)
                {
                    failures.Add(
                        "declared event " + checkpoint.Id + " occurred " + count
                        + " times, expected exactly once");
                }
            }

            return failures;
        }

        private static string VerdictText(bool passed)
        {
            return passed ? "pass" : "fail";
        }

        private static bool SameOrder(List<string> first, List<string> second)
        {
            if (first.Count != second.Count)
            {
                return false;
            }

            for (int i = 0; i < first.Count; i++)
            {
                if (!string.Equals(first[i], second[i], StringComparison.Ordinal))
                {
                    return false;
                }
            }

            return true;
        }
    }
}
