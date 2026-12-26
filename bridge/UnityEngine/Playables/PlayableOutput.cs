using System;

namespace UnityEngine.Playables
{
    /// <summary>A handle to an output of a playable graph.</summary>
    public struct PlayableOutput : IEquatable<PlayableOutput>
    {
        private readonly PlayableGraph? _graph;
        private readonly ulong _outputId;

        internal PlayableOutput(PlayableGraph graph, ulong outputId)
        {
            _graph = graph;
            _outputId = outputId;
        }

        /// <summary>An output that refers to nothing.</summary>
        public static PlayableOutput Null
        {
            get { return default; }
        }

        /// <summary>The native handle of the output.</summary>
        public ulong Handle
        {
            get { return _outputId; }
        }

        /// <summary>Whether the output still lives in a live graph.</summary>
        public bool IsValid()
        {
            return _graph != null && _outputId != 0 && _graph.IsValid();
        }

        /// <summary>The name of the output.</summary>
        public string name
        {
            get { return _graph == null ? string.Empty : _graph.GetOutputName(_outputId); }
            set
            {
                if (_graph != null)
                {
                    _graph.SetOutputName(_outputId, value);
                }
            }
        }

        /// <summary>The playable the output samples.</summary>
        public Playable GetSourcePlayable()
        {
            return _graph == null ? Playable.Null : _graph.GetOutputSource(_outputId);
        }

        /// <summary>Binds the output to the given playable.</summary>
        public void SetSourcePlayable(Playable value)
        {
            if (_graph == null)
            {
                throw new InvalidOperationException("The output does not belong to a playable graph.");
            }

            _graph.SetOutputSource(_outputId, value);
        }

        /// <inheritdoc />
        public static bool operator ==(PlayableOutput lhs, PlayableOutput rhs) => lhs.Equals(rhs);

        /// <inheritdoc />
        public static bool operator !=(PlayableOutput lhs, PlayableOutput rhs) => !(lhs == rhs);

        /// <inheritdoc />
        public bool Equals(PlayableOutput other)
        {
            return _outputId == other._outputId && ReferenceEquals(_graph, other._graph);
        }

        /// <inheritdoc />
        public override bool Equals(object? obj)
        {
            return obj is PlayableOutput other && Equals(other);
        }

        /// <inheritdoc />
        public override int GetHashCode()
        {
            return HashCode.Combine(_outputId);
        }
    }
}
