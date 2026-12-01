using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using Unitas.Bridge;
using Unitas.Bridge.Scripting;
using Unity.Profiling;
using UnityEngine;
using UnityEngine.LowLevel;
using UnityEngine.Profiling;

namespace Unitas.Bridge.Tests
{
    public sealed class ProfilerProbeScript : MonoBehaviour
    {
        private static readonly Unity.Profiling.ProfilerMarker FixedInnerMarker =
            new Unity.Profiling.ProfilerMarker("Script.FixedInner");

        private static readonly UnityEngine.Profiling.ProfilerMarker UpdateInnerMarker =
            new UnityEngine.Profiling.ProfilerMarker("Script.UpdateInner");

        public override void FixedUpdate()
        {
            Profiler.BeginSample("Script.FixedOuter");
            using (FixedInnerMarker.Auto())
            {
            }

            Profiler.EndSample();
        }

        public override void Update()
        {
            Profiler.BeginSample("Script.UpdateOuter", this);
            using (UpdateInnerMarker.Auto())
            {
            }

            Profiler.EndSample();
        }
    }

    public static class ProfilerTests
    {
        private const string SceneFixture = "crates/unitas-runtime/tests/fixtures/scene_with_script.unity";

        private const string InitializationPhase = "UnityEngine.PlayerLoop.Initialization";
        private const string EarlyUpdatePhase = "UnityEngine.PlayerLoop.EarlyUpdate";
        private const string FixedUpdatePhase = "UnityEngine.PlayerLoop.FixedUpdate";
        private const string PreUpdatePhase = "UnityEngine.PlayerLoop.PreUpdate";
        private const string UpdatePhase = "UnityEngine.PlayerLoop.Update";
        private const string PreLateUpdatePhase = "UnityEngine.PlayerLoop.PreLateUpdate";
        private const string PostLateUpdatePhase = "UnityEngine.PlayerLoop.PostLateUpdate";

        private const string ScriptRunBehaviourUpdate = "UnityEngine.PlayerLoop.Update.ScriptRunBehaviourUpdate";
        private const string CustomUpdateType = "MyGame.PlayerLoop.ProfiledCustomUpdate";

        public static void Run()
        {
            RuntimeInterop.InstallProfilerHost();
            TestTickRecordsPlayerLoopPhasesInOrder();
            TestCustomPlayerLoopSystemSamplesNestUnderPhase();
            TestMonoBehaviourSamplesNestInCapture();
            TestCaptureDecoderReadsTheVersionTwoLayout();
            TestCaptureDecoderReportsATruncatedCapture();
            TestCaptureDecoderRefusesAnUnknownVersion();
        }

        private static void TestTickRecordsPlayerLoopPhasesInOrder()
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.Tick(0.02);

                Profiler.StartCapture();
                Check.Equal("Profiler.enabled is true during capture", true, Profiler.enabled);
                host.Tick(0.02);
                Profiler.StopCapture();
                Check.Equal("Profiler.enabled is false after capture stops", false, Profiler.enabled);

                ProfilerCapture capture = Profiler.GetCapture();
                Check.Equal("Capture root is named Capture", "Capture", capture.Root.Name);
                Check.That("Capture records at least one Frame node", capture.Frames.Count >= 1);
                Check.Equal("A complete capture is not truncated", false, capture.Truncated);
                Check.That("A capture reports the markers it holds", capture.RetainedNodes > 0);
                Check.That("A complete capture dropped no measured time", capture.DroppedNanoseconds == 0);

                if (capture.Frames.Count >= 1)
                {
                    ProfilerMarkerNode frame = capture.Frames[0];
                    Check.Equal("Frame node is at depth 1", 1, frame.Depth);
                    Check.Equal("Frame node is named Frame", "Frame", frame.Name);

                    List<string> phaseNames = new List<string>();
                    for (int index = 0; index < frame.Children.Count; index++)
                    {
                        ProfilerMarkerNode phase = frame.Children[index];
                        phaseNames.Add(phase.Name);
                    }

                    Check.Equal(
                        "Frame records the seven Unity player loop phases in order",
                        string.Join(
                            ",",
                            InitializationPhase,
                            EarlyUpdatePhase,
                            FixedUpdatePhase,
                            PreUpdatePhase,
                            UpdatePhase,
                            PreLateUpdatePhase,
                            PostLateUpdatePhase),
                        string.Join(",", phaseNames));
                }

                host.Shutdown();
            }
        }

        private static void TestCustomPlayerLoopSystemSamplesNestUnderPhase()
        {
            using (BridgeHost host = new BridgeHost())
            {
                Unity.Profiling.ProfilerMarker innerMarker = new Unity.Profiling.ProfilerMarker("Custom.Inner");
                PlayerLoopSystem root = UnityEngine.LowLevel.PlayerLoop.GetCurrentPlayerLoop();
                PlayerLoopSystem updatePhase = FindPhase(root, UpdatePhase);
                PlayerLoopSystem custom = new PlayerLoopSystem
                {
                    type = CustomUpdateType,
                    subSystemList = Array.Empty<PlayerLoopSystem>(),
                    updateDelegate = () =>
                    {
                        Profiler.BeginSample("Custom.Outer");
                        using (innerMarker.Auto())
                        {
                        }

                        Profiler.EndSample();
                    },
                };
                updatePhase = InsertChild(updatePhase, IndexOfChild(updatePhase, ScriptRunBehaviourUpdate) + 1, custom);
                root = ReplaceChild(root, UpdatePhase, updatePhase);
                UnityEngine.LowLevel.PlayerLoop.SetPlayerLoop(root);

                host.Tick(0.02);
                Profiler.StartCapture();
                host.Tick(0.02);
                Profiler.StopCapture();

                ProfilerCapture capture = Profiler.GetCapture();
                ProfilerMarkerNode? updateNode = capture.Root.FindDescendant(UpdatePhase);
                Check.That("Update phase is present in the capture tree", updateNode != null);

                ProfilerMarkerNode? outerNode = updateNode?.FindChild("Custom.Outer");
                Check.That("Custom.Outer sample nests directly under Update phase", outerNode != null);
                if (outerNode != null)
                {
                    Check.Equal("Custom.Outer sample is at depth 3", 3, outerNode.Depth);
                    ProfilerMarkerNode? innerNode = outerNode.FindChild("Custom.Inner");
                    Check.That("Custom.Inner marker nests directly under Custom.Outer", innerNode != null);
                    if (innerNode != null)
                    {
                        Check.Equal("Custom.Inner marker is at depth 4", 4, innerNode.Depth);
                        Check.That(
                            "Outer sample duration is at least Inner marker duration",
                            outerNode.DurationNanoseconds >= innerNode.DurationNanoseconds);
                    }
                }

                host.Shutdown();
            }
        }

        private static void TestMonoBehaviourSamplesNestInCapture()
        {
            string scenePath = ResolveFixture(SceneFixture);
            Check.That("The profiler scene fixture exists", File.Exists(scenePath));

            ScriptGlueRegistry.Clear();
            ScriptGlueRegistry.Register(0UL, 1UL, () => new ProfilerProbeScript());

            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(0.02);

                    Profiler.StartCapture();
                    host.Tick(0.02);
                    Profiler.StopCapture();

                    ProfilerCapture capture = Profiler.GetCapture();
                    ProfilerMarkerNode? fixedOuter = capture.Root.FindDescendant("Script.FixedOuter");
                    ProfilerMarkerNode? updateOuter = capture.Root.FindDescendant("Script.UpdateOuter");
                    Check.That("Script.FixedOuter sample is recorded during tick", fixedOuter != null);
                    Check.That("Script.UpdateOuter sample is recorded during tick", updateOuter != null);

                    if (fixedOuter != null)
                    {
                        ProfilerMarkerNode? fixedInner = fixedOuter.FindChild("Script.FixedInner");
                        Check.That("Script.FixedInner nests under Script.FixedOuter", fixedInner != null);
                    }

                    if (updateOuter != null)
                    {
                        ProfilerMarkerNode? updateInner = updateOuter.FindChild("Script.UpdateInner");
                        Check.That("Script.UpdateInner nests under Script.UpdateOuter", updateInner != null);
                    }

                    host.Shutdown();
                }
            }
            finally
            {
                ScriptGlueRegistry.Clear();
            }
        }

        /// The decoder reads the capture the way the runtime profiler writes
        /// it: a header that carries the retention metadata of the capture,
        /// then the markers in the order they were written.
        private static void TestCaptureDecoderReadsTheVersionTwoLayout()
        {
            byte[] bytes = CaptureBytes(
                2,
                false,
                3,
                0,
                "Capture",
                (1, 1000UL, "Frame"),
                (2, 400UL, "UnityEngine.PlayerLoop.Update"),
                (2, 200UL, "Script.RunBehaviourUpdate"));

            ProfilerCapture capture = RuntimeInterop.DeserializeProfilerCapture(bytes);
            Check.Equal("The capture root is named Capture", "Capture", capture.Root.Name);
            Check.Equal("The capture holds one frame", 1, capture.Frames.Count);
            Check.Equal("The frame is named Frame", "Frame", capture.Frames[0].Name);
            Check.Equal("The frame is at depth 1", 1, capture.Frames[0].Depth);
            Check.That("The frame carries its duration", capture.Frames[0].DurationNanoseconds == 1000);
            Check.Equal("The frame carries two phases", 2, capture.Frames[0].Children.Count);
            Check.Equal(
                "The first phase is named after the player loop phase",
                "UnityEngine.PlayerLoop.Update",
                capture.Frames[0].Children[0].Name);
            Check.Equal("The phase is at depth 2", 2, capture.Frames[0].Children[0].Depth);
            Check.That(
                "The phase carries its duration",
                capture.Frames[0].Children[0].DurationNanoseconds == 400);
            Check.Equal("The capture is not truncated", false, capture.Truncated);
            Check.Equal("The capture reports the markers it holds", 3, (int)capture.RetainedNodes);
            Check.That(
                "The capture reports the measured time its tree no longer holds",
                capture.DroppedNanoseconds == 0);
        }

        /// A capture that dropped its retained tree says so, so a reader can
        /// tell a bounded capture from a complete one.
        private static void TestCaptureDecoderReportsATruncatedCapture()
        {
            byte[] bytes = CaptureBytes(
                2,
                true,
                42,
                1_500_000UL,
                "Capture",
                (1, 1000UL, "Frame"));

            ProfilerCapture capture = RuntimeInterop.DeserializeProfilerCapture(bytes);
            Check.Equal("A truncated capture says so", true, capture.Truncated);
            Check.Equal("The capture reports the markers it holds", 42, (int)capture.RetainedNodes);
            Check.That(
                "The capture reports the measured time its tree no longer holds",
                capture.DroppedNanoseconds == 1_500_000UL);
        }

        /// A capture of another version is refused with an error, so it is
        /// never read as an empty capture.
        private static void TestCaptureDecoderRefusesAnUnknownVersion()
        {
            byte[] bytes = CaptureBytes(3, false, 0, 0, "Capture");

            bool refused = false;
            string message = string.Empty;
            try
            {
                _ = RuntimeInterop.DeserializeProfilerCapture(bytes);
            }
            catch (InvalidDataException error)
            {
                refused = true;
                message = error.Message;
            }

            Check.That("A capture of an unknown version is refused", refused);
            Check.That(
                "The refusal names the unsupported version",
                message.Contains("version 3", StringComparison.Ordinal));
        }

        /// Builds the bytes of a capture the way the runtime profiler writes
        /// them: the magic, the version, the number of markers the capture
        /// retains, the retention flags, the measured time the retained tree
        /// no longer holds, the root duration and name, and then the markers.
        private static byte[] CaptureBytes(
            uint version,
            bool truncated,
            uint retainedNodes,
            ulong droppedNanoseconds,
            string rootName,
            params (int Depth, ulong DurationNanoseconds, string Name)[] markers)
        {
            using (MemoryStream stream = new MemoryStream())
            using (BinaryWriter writer = new BinaryWriter(stream))
            {
                writer.Write(0x50524643u);
                writer.Write(version);
                writer.Write(retainedNodes);
                writer.Write(truncated ? 1u : 0u);
                writer.Write(droppedNanoseconds);
                writer.Write(0UL);
                WriteCaptureName(writer, rootName);
                foreach ((int depth, ulong durationNanoseconds, string name) in markers)
                {
                    writer.Write((uint)depth);
                    writer.Write(durationNanoseconds);
                    WriteCaptureName(writer, name);
                }

                writer.Flush();
                return stream.ToArray();
            }
        }

        private static void WriteCaptureName(BinaryWriter writer, string name)
        {
            byte[] nameBytes = Encoding.UTF8.GetBytes(name);
            writer.Write((uint)nameBytes.Length);
            writer.Write(nameBytes);
        }

        private static PlayerLoopSystem FindPhase(PlayerLoopSystem root, string phaseType)
        {
            foreach (PlayerLoopSystem child in root.subSystemList ?? Array.Empty<PlayerLoopSystem>())
            {
                if (child.type == phaseType)
                {
                    return child;
                }
            }

            return default;
        }

        private static PlayerLoopSystem ReplaceChild(PlayerLoopSystem parent, string childType, PlayerLoopSystem replacement)
        {
            List<PlayerLoopSystem> children = new List<PlayerLoopSystem>(parent.subSystemList ?? Array.Empty<PlayerLoopSystem>());
            for (int index = 0; index < children.Count; index++)
            {
                if (children[index].type == childType)
                {
                    children[index] = replacement;
                    break;
                }
            }

            parent.subSystemList = children.ToArray();
            return parent;
        }

        private static PlayerLoopSystem InsertChild(PlayerLoopSystem parent, int index, PlayerLoopSystem child)
        {
            List<PlayerLoopSystem> children = new List<PlayerLoopSystem>(parent.subSystemList ?? Array.Empty<PlayerLoopSystem>());
            children.Insert(index < 0 ? 0 : index, child);
            parent.subSystemList = children.ToArray();
            return parent;
        }

        private static int IndexOfChild(PlayerLoopSystem parent, string childType)
        {
            PlayerLoopSystem[] children = parent.subSystemList ?? Array.Empty<PlayerLoopSystem>();
            for (int index = 0; index < children.Length; index++)
            {
                if (children[index].type == childType)
                {
                    return index;
                }
            }

            return -1;
        }

        private static string ResolveFixture(string relativePath)
        {
            return File.Exists(relativePath)
                ? Path.GetFullPath(relativePath)
                : Path.GetFullPath("../../../../../" + relativePath);
        }
    }
}
