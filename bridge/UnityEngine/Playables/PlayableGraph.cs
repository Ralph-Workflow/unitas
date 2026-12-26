using System;
using System.Collections.Generic;

namespace UnityEngine.Playables
{
    /// <summary>
    /// A playable graph drives the native playables and the outputs that sample them.
    /// The graph owns the native handle; the playables and outputs carry it around.
    /// </summary>
    public sealed class PlayableGraph : IDisposable
    {
        private readonly IPlayableProvider _provider;
        private readonly ulong _graphId;
        private readonly List<PlayableOutput> _outputs = new List<PlayableOutput>();
        private readonly Dictionary<ulong, NodeState> _nodes = new Dictionary<ulong, NodeState>();
        private readonly Dictionary<ulong, string> _outputNames = new Dictionary<ulong, string>();
        private readonly Dictionary<ulong, ulong> _outputSources = new Dictionary<ulong, ulong>();
        private DirectorUpdateMode _updateMode = DirectorUpdateMode.DSPClock;
        private bool _destroyed;

        internal PlayableGraph(IPlayableProvider provider, ulong graphId, string name)
        {
            _provider = provider;
            _graphId = graphId;
            this.name = name;
        }

        /// <summary>The name of the graph.</summary>
        public string name { get; set; }

        /// <summary>The provider that owns the native graph.</summary>
        internal IPlayableProvider Provider => _provider;

        /// <summary>The native handle of the graph.</summary>
        internal ulong Handle => _graphId;

        /// <summary>Creates a playable graph on the running host.</summary>
        public static PlayableGraph Create(string name = "PlayableGraph")
        {
            IPlayableProvider? provider = PlayableProvider.Current;
            if (provider == null)
            {
                throw new InvalidOperationException("No playable provider is available; the runtime host is not running.");
            }

            return Create(name, provider);
        }

        /// <summary>Creates a playable graph on the given provider.</summary>
        public static PlayableGraph Create(string name, IPlayableProvider provider)
        {
            if (provider == null)
            {
                throw new ArgumentNullException(nameof(provider));
            }

            ulong graphId = provider.CreatePlayableGraph(name ?? string.Empty);
            if (graphId == 0)
            {
                throw new InvalidOperationException("The native runtime refused to create the playable graph.");
            }

            return new PlayableGraph(provider, graphId, name ?? string.Empty);
        }

        /// <summary>The number of outputs the graph created.</summary>
        public int GetOutputCount()
        {
            return _outputs.Count;
        }

        /// <summary>The output at the given index.</summary>
        public PlayableOutput GetOutput(int index)
        {
            if (index < 0 || index >= _outputs.Count)
            {
                throw new ArgumentOutOfRangeException(nameof(index));
            }

            return _outputs[index];
        }

        /// <summary>Starts the graph.</summary>
        public void Play()
        {
            _provider.PlayPlayableGraph(_graphId);
        }

        /// <summary>Stops the graph.</summary>
        public void Stop()
        {
            _provider.StopPlayableGraph(_graphId);
        }

        /// <summary>Whether the graph is playing.</summary>
        public bool IsPlaying()
        {
            return _provider.IsPlayableGraphPlaying(_graphId);
        }

        /// <summary>Advances the graph by the given step.</summary>
        public void Evaluate(float deltaTime = 0f)
        {
            _provider.EvaluatePlayableGraph(_graphId, deltaTime);
        }

        /// <summary>How the graph advances its time.</summary>
        public DirectorUpdateMode GetTimeUpdateMode()
        {
            return _updateMode;
        }

        /// <summary>Sets how the graph advances its time.</summary>
        public void SetTimeUpdateMode(DirectorUpdateMode mode)
        {
            if (_provider.SetPlayableGraphTimeUpdateMode(_graphId, mode))
            {
                _updateMode = mode;
            }
        }

        /// <summary>Whether the graph still owns a native graph.</summary>
        public bool IsValid()
        {
            return !_destroyed && _graphId != 0;
        }

        /// <summary>Destroys the native graph.</summary>
        public void Destroy()
        {
            if (_destroyed)
            {
                return;
            }

            _destroyed = true;
            _provider.DestroyPlayableGraph(_graphId);
            _outputs.Clear();
            _outputNames.Clear();
            _outputSources.Clear();
            _nodes.Clear();
        }

        /// <summary>Destroys the native graph.</summary>
        public void Dispose()
        {
            Destroy();
            GC.SuppressFinalize(this);
        }

        /// <summary>Connects a source playable to a destination playable port.</summary>
        public void Connect(Playable source, Playable destination, int sourcePort = 0, int destinationPort = 0)
        {
            if (!source.IsValid() || !destination.IsValid())
            {
                throw new ArgumentException("The source and the destination playable must both be valid.", nameof(source));
            }

            if (sourcePort < 0 || destinationPort < 0)
            {
                throw new ArgumentOutOfRangeException(nameof(sourcePort));
            }

            if (!_provider.ConnectPlayable(_graphId, source.Handle, (uint)sourcePort, destination.Handle, (uint)destinationPort, 1.0))
            {
                throw new InvalidOperationException("The native runtime refused the playable connection.");
            }

            RegisterInput(destination.Handle, destinationPort, source);
        }

        internal Playable RegisterNode(ulong nodeId, int inputCount)
        {
            _nodes[nodeId] = new NodeState(inputCount);
            return new Playable(this, nodeId);
        }

        internal PlayableOutput RegisterOutput(ulong outputId, ulong sourceNodeId, string outputName)
        {
            _outputNames[outputId] = outputName;
            _outputSources[outputId] = sourceNodeId;
            PlayableOutput output = new PlayableOutput(this, outputId);
            _outputs.Add(output);
            return output;
        }

        internal int GetInputCount(ulong nodeId)
        {
            return _nodes.TryGetValue(nodeId, out NodeState? state) ? state.InputCount : 0;
        }

        internal Playable GetInput(ulong nodeId, int inputIndex)
        {
            if (_nodes.TryGetValue(nodeId, out NodeState? state) && state.Inputs.TryGetValue(inputIndex, out Playable input))
            {
                return input;
            }

            return Playable.Null;
        }

        internal void SetInputWeight(ulong nodeId, int inputIndex, float weight)
        {
            if (inputIndex < 0)
            {
                throw new ArgumentOutOfRangeException(nameof(inputIndex));
            }

            _provider.SetPlayableInputWeight(_graphId, nodeId, (uint)inputIndex, weight);
        }

        internal string GetOutputName(ulong outputId)
        {
            return _outputNames.TryGetValue(outputId, out string? outputName) ? outputName : string.Empty;
        }

        internal void SetOutputName(ulong outputId, string outputName)
        {
            // shortcut: the native output keeps the name it was created with; only the managed view renames.
            _outputNames[outputId] = outputName ?? string.Empty;
        }

        internal Playable GetOutputSource(ulong outputId)
        {
            ulong sourceNodeId = GetOutputSourceNode(outputId);
            return sourceNodeId == 0UL ? Playable.Null : new Playable(this, sourceNodeId);
        }

        internal ulong GetOutputSourceNode(ulong outputId)
        {
            return _outputSources.TryGetValue(outputId, out ulong sourceNodeId) ? sourceNodeId : 0UL;
        }

        internal void SetOutputSource(ulong outputId, Playable value)
        {
            if (GetOutputSourceNode(outputId) == value.Handle)
            {
                return;
            }

            throw new NotSupportedException(
                "The native runtime binds an output to its source when the output is created; an existing output cannot be rebound.");
        }

        private void RegisterInput(ulong nodeId, int inputIndex, Playable source)
        {
            if (!_nodes.TryGetValue(nodeId, out NodeState? state))
            {
                state = new NodeState(inputIndex + 1);
                _nodes[nodeId] = state;
            }

            state.Inputs[inputIndex] = source;
            if (inputIndex >= state.InputCount)
            {
                state.InputCount = inputIndex + 1;
            }
        }

        /// <summary>The playables a node owns.</summary>
        private sealed class NodeState
        {
            internal NodeState(int inputCount)
            {
                InputCount = inputCount;
                Inputs = new Dictionary<int, Playable>();
            }

            internal int InputCount { get; set; }

            internal Dictionary<int, Playable> Inputs { get; }
        }
    }
}
