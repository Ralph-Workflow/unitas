using System;

namespace UnityEngine.Playables
{
    /// <summary>A playable that mixes the animation playables connected to its inputs.</summary>
    public struct AnimationMixerPlayable : IEquatable<AnimationMixerPlayable>
    {
        private readonly Playable _playable;

        internal AnimationMixerPlayable(Playable playable)
        {
            _playable = playable;
        }

        /// <summary>Creates a mixer playable with the given input count.</summary>
        public static AnimationMixerPlayable Create(PlayableGraph graph, int inputCount = 0)
        {
            if (graph == null)
            {
                throw new ArgumentNullException(nameof(graph));
            }

            if (inputCount < 0)
            {
                throw new ArgumentOutOfRangeException(nameof(inputCount));
            }

            ulong nodeId = graph.Provider.CreateMixerPlayable(graph.Handle, (uint)inputCount);
            if (nodeId == 0)
            {
                throw new InvalidOperationException("The native runtime refused to create the mixer playable.");
            }

            return new AnimationMixerPlayable(graph.RegisterNode(nodeId, inputCount));
        }

        /// <summary>The playable that carries the mixer.</summary>
        public Playable GetHandle()
        {
            return _playable;
        }

        /// <summary>The number of inputs the mixer takes.</summary>
        public int GetInputCount()
        {
            return _playable.GetInputCount();
        }

        /// <summary>Sets the weight of the given input.</summary>
        public void SetInputWeight(int inputIndex, float weight)
        {
            _playable.SetInputWeight(inputIndex, weight);
        }

        /// <inheritdoc />
        public static bool operator ==(AnimationMixerPlayable lhs, AnimationMixerPlayable rhs) => lhs.Equals(rhs);

        /// <inheritdoc />
        public static bool operator !=(AnimationMixerPlayable lhs, AnimationMixerPlayable rhs) => !(lhs == rhs);

        /// <inheritdoc />
        public bool Equals(AnimationMixerPlayable other)
        {
            return _playable.Equals(other._playable);
        }

        /// <inheritdoc />
        public override bool Equals(object? obj)
        {
            return obj is AnimationMixerPlayable other && Equals(other);
        }

        /// <inheritdoc />
        public override int GetHashCode()
        {
            return HashCode.Combine(_playable);
        }
    }
}
