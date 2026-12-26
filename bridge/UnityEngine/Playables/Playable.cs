using System;

namespace UnityEngine.Playables
{
    /// <summary>A handle to a playable node inside a playable graph.</summary>
    public struct Playable : IEquatable<Playable>
    {
        private readonly PlayableGraph? _graph;
        private readonly ulong _nodeId;

        internal Playable(PlayableGraph graph, ulong nodeId)
        {
            _graph = graph;
            _nodeId = nodeId;
        }

        /// <summary>A playable that refers to nothing.</summary>
        public static Playable Null
        {
            get { return default; }
        }

        /// <summary>The native node handle of the playable.</summary>
        public ulong Handle
        {
            get { return _nodeId; }
        }

        /// <summary>Whether the playable still lives in a live graph.</summary>
        public bool IsValid()
        {
            return _graph != null && _nodeId != 0 && _graph.IsValid();
        }

        /// <summary>The number of inputs the playable takes.</summary>
        public int GetInputCount()
        {
            return _graph == null ? 0 : _graph.GetInputCount(_nodeId);
        }

        /// <summary>The playable connected to the given input.</summary>
        public Playable GetInput(int inputIndex)
        {
            return _graph == null ? Null : _graph.GetInput(_nodeId, inputIndex);
        }

        /// <summary>Sets the weight of the given input.</summary>
        public void SetInputWeight(int inputIndex, float weight)
        {
            if (_graph != null)
            {
                _graph.SetInputWeight(_nodeId, inputIndex, weight);
            }
        }

        /// <inheritdoc />
        public static bool operator ==(Playable lhs, Playable rhs) => lhs.Equals(rhs);

        /// <inheritdoc />
        public static bool operator !=(Playable lhs, Playable rhs) => !(lhs == rhs);

        /// <inheritdoc />
        public bool Equals(Playable other)
        {
            return _nodeId == other._nodeId && ReferenceEquals(_graph, other._graph);
        }

        /// <inheritdoc />
        public override bool Equals(object? obj)
        {
            return obj is Playable other && Equals(other);
        }

        /// <inheritdoc />
        public override int GetHashCode()
        {
            return HashCode.Combine(_nodeId);
        }
    }
}
