using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using Unitas.Bridge;
using UnityEngine;
using UnityEngine.Playables;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The playable graph surface: the managed wrappers drive a fake provider,
    /// the clip playable keeps the pinned UACL wire format, and the emitted
    /// native declarations keep the pinned widths.
    /// </summary>
    public static class PlayableGraphTests
    {
        public static void Run()
        {
            ManagedGraphDrivesTheProvider();
            ClipPlayableKeepsTheUaclWireFormat();
            NativeDeclarationsKeepThePinnedWidths();
        }

        private static void ManagedGraphDrivesTheProvider()
        {
            FakePlayableProvider provider = new FakePlayableProvider();
            using PlayableGraph graph = PlayableGraph.Create("Timeline", provider);
            Check.Equal("The graph keeps the name it was created with", "Timeline", graph.name);
            Check.That("The created graph is valid", graph.IsValid());

            AnimationClip clip = new AnimationClip("Idle");
            clip.duration = 1.5f;
            AnimationClipPlayable clipPlayable = AnimationClipPlayable.Create(graph, clip);
            AnimationMixerPlayable mixer = AnimationMixerPlayable.Create(graph, 2);
            graph.Connect(clipPlayable.GetHandle(), mixer.GetHandle(), 0, 0);
            mixer.SetInputWeight(0, 0.5f);
            AnimationPlayableOutput output = AnimationPlayableOutput.Create(graph, "Animation", mixer.GetHandle());

            Check.That("The clip playable is valid", clipPlayable.GetHandle().IsValid());
            Check.That("The mixer playable is valid", mixer.GetHandle().IsValid());
            Check.Equal("The mixer keeps its input count", 2, mixer.GetInputCount());
            Check.Equal("The graph keeps the output it created", 1, graph.GetOutputCount());
            Check.Equal("The output keeps its name", "Animation", graph.GetOutput(0).name);
            Check.Equal("The output keeps its source", mixer.GetHandle().Handle, graph.GetOutput(0).GetSourcePlayable().Handle);
            Check.Equal("The mixer keeps the connected input", clipPlayable.GetHandle().Handle, mixer.GetHandle().GetInput(0).Handle);
            Check.That("The output handle is valid", output.GetHandle().IsValid());

            graph.Play();
            Check.That("The graph reports the playing state", graph.IsPlaying());
            graph.Evaluate(0.25f);
            graph.SetTimeUpdateMode(DirectorUpdateMode.Manual);
            Check.Equal("The graph keeps the update mode it was given", (int)DirectorUpdateMode.Manual, (int)graph.GetTimeUpdateMode());
            graph.Stop();
            Check.That("The graph reports the stopped state", !graph.IsPlaying());
            graph.Destroy();
            Check.That("The destroyed graph is not valid", !graph.IsValid());
            graph.Dispose();

            Check.Equal(
                "The provider records the graph calls in order",
                "create:Timeline|clip|mixer:2|connect:2:0:3:0:1|weight:3:0:0.5|output:Animation|play|evaluate:0.25|mode:3|stop|destroy",
                string.Join("|", provider.Calls));
        }

        private static void ClipPlayableKeepsTheUaclWireFormat()
        {
            FakePlayableProvider provider = new FakePlayableProvider();
            using PlayableGraph graph = PlayableGraph.Create("Graph", provider);

            AnimationClip clip = new AnimationClip("Idle");
            clip.duration = 1.5f;
            clip.sampleRate = 30f;
            clip.wrapMode = AnimationWrapMode.PingPong;
            clip.SetCurve(
                "Root",
                AnimationPropertyType.Vector3,
                "m_LocalPosition",
                new AnimationCurve(new Keyframe(0f, 1f), new Keyframe(1f, 2f, 3f, 4f, KeyframeInterpolationMode.Linear)));
            clip.AddEvent(0.25f, "Footstep", 1.5f, 2, "left");
            AnimationClipPlayable.Create(graph, clip);

            byte[]? bytes = provider.LastClipBytes;
            Check.That("The provider receives the encoded clip", bytes != null);
            if (bytes == null)
            {
                return;
            }

            Check.Equal("The clip bytes start with the UACL magic", "UACL", Encoding.ASCII.GetString(bytes, 0, 4));
            Check.Equal("The clip bytes carry wire version 3", 3, (int)BitConverter.ToUInt32(bytes, 4));

            int offset = 8;
            Check.Equal("The clip name survives the wire format", clip.name, ReadString(bytes, ref offset));
            Check.Equal("The clip duration survives the wire format", clip.duration, ReadSingle(bytes, ref offset));
            Check.Equal("The clip sample rate survives the wire format", clip.sampleRate, ReadSingle(bytes, ref offset));
            Check.Equal("The clip wrap mode survives the wire format", (int)clip.wrapMode, bytes[offset++]);

            int bindingCount = (int)BitConverter.ToUInt32(bytes, offset);
            offset += 4;
            Check.Equal("The clip binding count survives the wire format", clip.curves.Count, bindingCount);
            AnimationCurveBinding binding = clip.curves[0];
            Check.Equal("The binding path survives the wire format", binding.objectPath, ReadString(bytes, ref offset));
            Check.Equal("The binding component survives the wire format", binding.component, ReadString(bytes, ref offset));
            Check.Equal("The binding property survives the wire format", binding.property, ReadString(bytes, ref offset));
            Check.Equal("The binding property type survives the wire format", (int)binding.propertyType, bytes[offset++]);

            Keyframe[] keys = binding.curve.keys;
            for (int channel = 0; channel < 3; channel++)
            {
                int keyCount = (int)BitConverter.ToUInt32(bytes, offset);
                offset += 4;
                Check.Equal("The curve key count survives the wire format", keys.Length, keyCount);
                for (int key = 0; key < keyCount; key++)
                {
                    Check.Equal("The key time survives the wire format", keys[key].time, ReadSingle(bytes, ref offset));
                    Check.Equal("The key value survives the wire format", keys[key].value, ReadSingle(bytes, ref offset));
                    Check.Equal("The key in tangent survives the wire format", keys[key].inTangent, ReadSingle(bytes, ref offset));
                    Check.Equal("The key out tangent survives the wire format", keys[key].outTangent, ReadSingle(bytes, ref offset));
                    Check.Equal("The key interpolation survives the wire format", (int)keys[key].interpolation, bytes[offset++]);
                }
            }

            int eventCount = (int)BitConverter.ToUInt32(bytes, offset);
            offset += 4;
            Check.Equal("The clip event count survives the wire format", clip.events.Count, eventCount);
            AnimationEvent animationEvent = clip.events[0];
            Check.Equal("The event time survives the wire format", animationEvent.time, ReadSingle(bytes, ref offset));
            Check.Equal("The event function name survives the wire format", animationEvent.functionName, ReadString(bytes, ref offset));
            Check.Equal("The event float parameter survives the wire format", animationEvent.floatParameter, ReadSingle(bytes, ref offset));
            Check.Equal("The event int parameter survives the wire format", animationEvent.intParameter, (int)BitConverter.ToInt32(bytes, offset));
            offset += 4;
            Check.Equal("The event string parameter survives the wire format", animationEvent.stringParameter, ReadString(bytes, ref offset));
            Check.Equal("The clip bytes carry no trailing data", bytes.Length, offset);
            graph.Dispose();
        }

        private static void NativeDeclarationsKeepThePinnedWidths()
        {
            AssertDeclaration(
                "unitas_runtime_playable_graph_create",
                typeof(ulong),
                typeof(ulong),
                typeof(UIntPtr),
                typeof(ulong));
            AssertDeclaration("unitas_runtime_playable_graph_destroy", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_playable_graph_play", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_playable_graph_stop", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_playable_graph_is_playing", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration(
                "unitas_runtime_playable_graph_evaluate",
                typeof(int),
                typeof(ulong),
                typeof(ulong),
                typeof(double));
            AssertDeclaration(
                "unitas_runtime_playable_graph_set_time_update_mode",
                typeof(int),
                typeof(ulong),
                typeof(ulong),
                typeof(uint));
            AssertDeclaration(
                "unitas_runtime_playable_create_clip",
                typeof(ulong),
                typeof(ulong),
                typeof(ulong),
                typeof(UIntPtr),
                typeof(ulong));
            AssertDeclaration(
                "unitas_runtime_playable_create_mixer",
                typeof(ulong),
                typeof(ulong),
                typeof(ulong),
                typeof(uint));
            AssertDeclaration(
                "unitas_runtime_playable_connect",
                typeof(int),
                typeof(ulong),
                typeof(ulong),
                typeof(ulong),
                typeof(uint),
                typeof(ulong),
                typeof(uint),
                typeof(double));
            AssertDeclaration(
                "unitas_runtime_playable_set_input_weight",
                typeof(int),
                typeof(ulong),
                typeof(ulong),
                typeof(ulong),
                typeof(uint),
                typeof(double));
            AssertDeclaration(
                "unitas_runtime_playable_create_animation_output",
                typeof(ulong),
                typeof(ulong),
                typeof(ulong),
                typeof(UIntPtr),
                typeof(ulong),
                typeof(ulong),
                typeof(ulong));
        }

        private static void AssertDeclaration(string name, Type returnType, params Type[] parameterTypes)
        {
            var method = typeof(RuntimeInterop).GetMethods().FirstOrDefault(candidate => candidate.Name == name);
            Check.That(name + " is declared", method != null);
            if (method == null)
            {
                return;
            }

            Check.That(name + " returns the pinned type", method.ReturnType == returnType);
            var parameters = method.GetParameters();
            Check.Equal(name + " takes the pinned parameter count", parameterTypes.Length, parameters.Length);
            for (int index = 0; index < parameterTypes.Length && index < parameters.Length; index++)
            {
                Check.That(name + " parameter " + index + " keeps the pinned width", parameters[index].ParameterType == parameterTypes[index]);
            }

            var import = (DllImportAttribute?)Attribute.GetCustomAttribute(method, typeof(DllImportAttribute));
            Check.That(name + " is a native import", import != null);
            if (import == null)
            {
                return;
            }

            Check.Equal(name + " imports the runtime library", "unitas_runtime", import.Value);
            Check.That(name + " uses the cdecl calling convention", import.CallingConvention == CallingConvention.Cdecl);
        }

        private static string ReadString(byte[] bytes, ref int offset)
        {
            int length = (int)BitConverter.ToUInt32(bytes, offset);
            offset += 4;
            string value = Encoding.UTF8.GetString(bytes, offset, length);
            offset += length;
            return value;
        }

        private static float ReadSingle(byte[] bytes, ref int offset)
        {
            float value = BitConverter.ToSingle(bytes, offset);
            offset += 4;
            return value;
        }

        /// <summary>A provider that records the calls the managed wrappers make.</summary>
        private sealed class FakePlayableProvider : IPlayableProvider
        {
            private readonly List<string> _calls = new List<string>();
            private ulong _nextHandle = 1;

            internal List<string> Calls => _calls;

            internal byte[]? LastClipBytes { get; private set; }

            internal bool Playing { get; private set; }

            public ulong CreatePlayableGraph(string name)
            {
                _calls.Add("create:" + name);
                return _nextHandle++;
            }

            public bool DestroyPlayableGraph(ulong graph)
            {
                _calls.Add("destroy");
                return true;
            }

            public bool PlayPlayableGraph(ulong graph)
            {
                _calls.Add("play");
                Playing = true;
                return true;
            }

            public bool StopPlayableGraph(ulong graph)
            {
                _calls.Add("stop");
                Playing = false;
                return true;
            }

            public bool IsPlayableGraphPlaying(ulong graph)
            {
                return Playing;
            }

            public bool EvaluatePlayableGraph(ulong graph, double deltaSeconds)
            {
                _calls.Add("evaluate:" + deltaSeconds.ToString(CultureInfo.InvariantCulture));
                return true;
            }

            public bool SetPlayableGraphTimeUpdateMode(ulong graph, DirectorUpdateMode mode)
            {
                _calls.Add("mode:" + ((int)mode).ToString(CultureInfo.InvariantCulture));
                return true;
            }

            public ulong CreateClipPlayable(ulong graph, byte[] clipBytes)
            {
                _calls.Add("clip");
                LastClipBytes = clipBytes;
                return _nextHandle++;
            }

            public ulong CreateMixerPlayable(ulong graph, uint inputCount)
            {
                _calls.Add("mixer:" + inputCount.ToString(CultureInfo.InvariantCulture));
                return _nextHandle++;
            }

            public bool ConnectPlayable(ulong graph, ulong source, uint sourcePort, ulong destination, uint destinationPort, double weight)
            {
                _calls.Add(
                    "connect:" + source.ToString(CultureInfo.InvariantCulture)
                    + ":" + sourcePort.ToString(CultureInfo.InvariantCulture)
                    + ":" + destination.ToString(CultureInfo.InvariantCulture)
                    + ":" + destinationPort.ToString(CultureInfo.InvariantCulture)
                    + ":" + weight.ToString(CultureInfo.InvariantCulture));
                return true;
            }

            public bool SetPlayableInputWeight(ulong graph, ulong destination, uint destinationPort, double weight)
            {
                _calls.Add(
                    "weight:" + destination.ToString(CultureInfo.InvariantCulture)
                    + ":" + destinationPort.ToString(CultureInfo.InvariantCulture)
                    + ":" + weight.ToString(CultureInfo.InvariantCulture));
                return true;
            }

            public ulong CreateAnimationOutput(ulong graph, string name, ulong source, ulong targetEntity)
            {
                _calls.Add("output:" + name);
                return _nextHandle++;
            }
        }
    }
}
