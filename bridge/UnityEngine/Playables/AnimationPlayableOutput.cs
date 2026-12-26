using System;

namespace UnityEngine.Playables
{
    /// <summary>An output that samples an animation playable onto a runtime object.</summary>
    public struct AnimationPlayableOutput : IEquatable<AnimationPlayableOutput>
    {
        private readonly PlayableOutput _output;

        internal AnimationPlayableOutput(PlayableOutput output)
        {
            _output = output;
        }

        /// <summary>Creates an animation output that samples the given source playable.</summary>
        public static AnimationPlayableOutput Create(PlayableGraph graph, string name, Playable source)
        {
            if (graph == null)
            {
                throw new ArgumentNullException(nameof(graph));
            }

            if (!source.IsValid())
            {
                throw new ArgumentException("The source playable must be valid.", nameof(source));
            }

            ulong outputId = graph.Provider.CreateAnimationOutput(graph.Handle, name ?? string.Empty, source.Handle, 0UL);
            if (outputId == 0)
            {
                throw new InvalidOperationException("The native runtime refused to create the animation output.");
            }

            return new AnimationPlayableOutput(graph.RegisterOutput(outputId, source.Handle, name ?? string.Empty));
        }

        /// <summary>
        /// Creates an animation output that samples the given source playable and
        /// drives the given animator.
        /// </summary>
        public static AnimationPlayableOutput Create(PlayableGraph graph, string name, Playable source, Animator target)
        {
            if (graph == null)
            {
                throw new ArgumentNullException(nameof(graph));
            }

            if (!source.IsValid())
            {
                throw new ArgumentException("The source playable must be valid.", nameof(source));
            }

            if (target == null)
            {
                throw new ArgumentNullException(nameof(target));
            }

            GameObject? owner = target.OwnerOrNull;
            if (owner == null || owner.NativeEntityId == 0)
            {
                throw new InvalidOperationException("The animator is not bound to a runtime object.");
            }

            ulong outputId = graph.Provider.CreateAnimationOutput(graph.Handle, name ?? string.Empty, source.Handle, owner.NativeEntityId);
            if (outputId == 0)
            {
                throw new InvalidOperationException("The native runtime refused to create the animation output.");
            }

            return new AnimationPlayableOutput(graph.RegisterOutput(outputId, source.Handle, name ?? string.Empty));
        }

        /// <summary>The output that carries the animation output.</summary>
        public PlayableOutput GetHandle()
        {
            return _output;
        }

        /// <summary>The playable the output samples.</summary>
        public Playable GetSourcePlayable()
        {
            return _output.GetSourcePlayable();
        }

        /// <summary>Binds the output to the given playable.</summary>
        public void SetSourcePlayable(Playable value)
        {
            _output.SetSourcePlayable(value);
        }

        /// <inheritdoc />
        public static bool operator ==(AnimationPlayableOutput lhs, AnimationPlayableOutput rhs) => lhs.Equals(rhs);

        /// <inheritdoc />
        public static bool operator !=(AnimationPlayableOutput lhs, AnimationPlayableOutput rhs) => !(lhs == rhs);

        /// <inheritdoc />
        public bool Equals(AnimationPlayableOutput other)
        {
            return _output.Equals(other._output);
        }

        /// <inheritdoc />
        public override bool Equals(object? obj)
        {
            return obj is AnimationPlayableOutput other && Equals(other);
        }

        /// <inheritdoc />
        public override int GetHashCode()
        {
            return HashCode.Combine(_output);
        }
    }
}
