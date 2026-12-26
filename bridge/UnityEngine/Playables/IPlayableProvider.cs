namespace UnityEngine.Playables
{
    /// <summary>
    /// The native playable graph operations, supplied by the running host.
    /// The graph handle and the node handles are the ones the native runtime uses.
    /// </summary>
    public interface IPlayableProvider
    {
        /// <summary>Creates a native playable graph and returns its handle.</summary>
        ulong CreatePlayableGraph(string name);

        /// <summary>Destroys a native playable graph.</summary>
        bool DestroyPlayableGraph(ulong graph);

        /// <summary>Starts the native playable graph.</summary>
        bool PlayPlayableGraph(ulong graph);

        /// <summary>Stops the native playable graph.</summary>
        bool StopPlayableGraph(ulong graph);

        /// <summary>Reports whether the native playable graph is playing.</summary>
        bool IsPlayableGraphPlaying(ulong graph);

        /// <summary>Evaluates the native playable graph by the given step.</summary>
        bool EvaluatePlayableGraph(ulong graph, double deltaSeconds);

        /// <summary>Sets how the native playable graph advances its time.</summary>
        bool SetPlayableGraphTimeUpdateMode(ulong graph, DirectorUpdateMode mode);

        /// <summary>Creates a clip playable from the encoded clip bytes.</summary>
        ulong CreateClipPlayable(ulong graph, byte[] clipBytes);

        /// <summary>Creates a mixer playable with the given input count.</summary>
        ulong CreateMixerPlayable(ulong graph, uint inputCount);

        /// <summary>Connects a source playable to a destination playable port.</summary>
        bool ConnectPlayable(ulong graph, ulong source, uint sourcePort, ulong destination, uint destinationPort, double weight);

        /// <summary>Sets the weight of a destination playable port.</summary>
        bool SetPlayableInputWeight(ulong graph, ulong destination, uint destinationPort, double weight);

        /// <summary>Creates an animation output bound to a source playable and an optional target entity.</summary>
        ulong CreateAnimationOutput(ulong graph, string name, ulong source, ulong targetEntity);
    }

    /// <summary>Resolves the playable provider of the running host.</summary>
    public static class PlayableProvider
    {
        /// <summary>The provider of the running host, or null when no host is running.</summary>
        public static IPlayableProvider? Current => RuntimeObjectProvider.Current as IPlayableProvider;
    }
}
