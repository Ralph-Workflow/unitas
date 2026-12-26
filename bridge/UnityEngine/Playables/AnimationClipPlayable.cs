using System;
using System.Collections.Generic;
using System.Text;

namespace UnityEngine.Playables
{
    /// <summary>A playable that plays an animation clip.</summary>
    public struct AnimationClipPlayable : IEquatable<AnimationClipPlayable>
    {
        private readonly Playable _playable;
        private readonly AnimationClip? _clip;

        internal AnimationClipPlayable(Playable playable, AnimationClip? clip)
        {
            _playable = playable;
            _clip = clip;
        }

        /// <summary>Creates a playable that plays the given clip.</summary>
        public static AnimationClipPlayable Create(PlayableGraph graph, AnimationClip clip)
        {
            if (graph == null)
            {
                throw new ArgumentNullException(nameof(graph));
            }

            if (clip == null)
            {
                throw new ArgumentNullException(nameof(clip));
            }

            ulong nodeId = graph.Provider.CreateClipPlayable(graph.Handle, PlayableClipEncoder.Encode(clip));
            if (nodeId == 0)
            {
                throw new InvalidOperationException("The native runtime refused to create the clip playable.");
            }

            return new AnimationClipPlayable(graph.RegisterNode(nodeId, 0), clip);
        }

        /// <summary>The playable that carries the clip.</summary>
        public Playable GetHandle()
        {
            return _playable;
        }

        /// <summary>The clip the playable plays.</summary>
        public AnimationClip? GetAnimationClip()
        {
            return _clip;
        }

        /// <inheritdoc />
        public static bool operator ==(AnimationClipPlayable lhs, AnimationClipPlayable rhs) => lhs.Equals(rhs);

        /// <inheritdoc />
        public static bool operator !=(AnimationClipPlayable lhs, AnimationClipPlayable rhs) => !(lhs == rhs);

        /// <inheritdoc />
        public bool Equals(AnimationClipPlayable other)
        {
            return _playable.Equals(other._playable);
        }

        /// <inheritdoc />
        public override bool Equals(object? obj)
        {
            return obj is AnimationClipPlayable other && Equals(other);
        }

        /// <inheritdoc />
        public override int GetHashCode()
        {
            return HashCode.Combine(_playable);
        }
    }

    /// <summary>
    /// Encodes an animation clip into the UACL v3 binary the native runtime reads.
    /// The layout matches the native clip wire format: the magic, the wire
    /// version, then the serialized clip.
    /// </summary>
    internal static class PlayableClipEncoder
    {
        private const uint WireVersion = 3;

        internal static byte[] Encode(AnimationClip clip)
        {
            List<byte> bytes = new List<byte>();
            bytes.AddRange(Encoding.ASCII.GetBytes("UACL"));
            WriteUInt32(bytes, WireVersion);
            WriteString(bytes, clip.name);
            WriteSingle(bytes, clip.duration);
            WriteSingle(bytes, clip.sampleRate);
            bytes.Add((byte)clip.wrapMode);

            WriteUInt32(bytes, (uint)clip.curves.Count);
            for (int index = 0; index < clip.curves.Count; index++)
            {
                WriteBinding(bytes, clip.curves[index]);
            }

            WriteUInt32(bytes, (uint)clip.events.Count);
            for (int index = 0; index < clip.events.Count; index++)
            {
                WriteEvent(bytes, clip.events[index]);
            }

            return bytes.ToArray();
        }

        private static void WriteBinding(List<byte> bytes, AnimationCurveBinding binding)
        {
            WriteString(bytes, binding.objectPath);
            WriteString(bytes, binding.component);
            WriteString(bytes, binding.property);
            bytes.Add((byte)binding.propertyType);

            int channels = ChannelCount(binding.propertyType);
            for (int channel = 0; channel < channels; channel++)
            {
                WriteFloatCurve(bytes, binding.curve);
            }
        }

        private static void WriteFloatCurve(List<byte> bytes, AnimationCurve curve)
        {
            Keyframe[] keys = curve.keys;
            WriteUInt32(bytes, (uint)keys.Length);
            for (int index = 0; index < keys.Length; index++)
            {
                Keyframe key = keys[index];
                WriteSingle(bytes, key.time);
                WriteSingle(bytes, key.value);
                WriteSingle(bytes, key.inTangent);
                WriteSingle(bytes, key.outTangent);
                bytes.Add((byte)key.interpolation);
            }
        }

        private static void WriteEvent(List<byte> bytes, AnimationEvent animationEvent)
        {
            WriteSingle(bytes, animationEvent.time);
            WriteString(bytes, animationEvent.functionName);
            WriteSingle(bytes, animationEvent.floatParameter);
            WriteInt32(bytes, animationEvent.intParameter);
            WriteString(bytes, animationEvent.stringParameter);
        }

        private static int ChannelCount(AnimationPropertyType propertyType)
        {
            switch (propertyType)
            {
                case AnimationPropertyType.Vector3:
                    return 3;
                case AnimationPropertyType.Quaternion:
                case AnimationPropertyType.Color:
                    return 4;
                default:
                    return 1;
            }
        }

        private static void WriteString(List<byte> bytes, string value)
        {
            byte[] utf8 = Encoding.UTF8.GetBytes(value ?? string.Empty);
            WriteUInt32(bytes, (uint)utf8.Length);
            bytes.AddRange(utf8);
        }

        private static void WriteUInt32(List<byte> bytes, uint value)
        {
            bytes.AddRange(BitConverter.GetBytes(value));
        }

        private static void WriteInt32(List<byte> bytes, int value)
        {
            bytes.AddRange(BitConverter.GetBytes(value));
        }

        private static void WriteSingle(List<byte> bytes, float value)
        {
            bytes.AddRange(BitConverter.GetBytes(value));
        }
    }
}
