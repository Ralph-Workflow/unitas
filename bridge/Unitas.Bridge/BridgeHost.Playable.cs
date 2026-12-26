using System;
using System.Runtime.InteropServices;
using System.Text;
using UnityEngine.Playables;

namespace Unitas.Bridge
{
    /// <summary>
    /// The playable graph operations of the native runtime. The strings and the
    /// clip bytes travel through the runtime path buffer.
    /// </summary>
    public sealed partial class BridgeHost : IPlayableProvider
    {
        /// <inheritdoc />
        public ulong CreatePlayableGraph(string name)
        {
            if (_runtimeHandle == 0UL)
            {
                return 0UL;
            }

            byte[] utf8 = Encoding.UTF8.GetBytes(name ?? string.Empty);
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)utf8.Length);
            if (buffer == IntPtr.Zero)
            {
                return 0UL;
            }

            Marshal.Copy(utf8, 0, buffer, utf8.Length);
            return RuntimeInterop.unitas_runtime_playable_graph_create(_runtimeHandle, (UIntPtr)buffer, (ulong)utf8.Length);
        }

        /// <inheritdoc />
        public bool DestroyPlayableGraph(ulong graph)
        {
            if (_runtimeHandle == 0UL || graph == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_playable_graph_destroy(_runtimeHandle, graph) == 0;
        }

        /// <inheritdoc />
        public bool PlayPlayableGraph(ulong graph)
        {
            if (_runtimeHandle == 0UL || graph == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_playable_graph_play(_runtimeHandle, graph) == 0;
        }

        /// <inheritdoc />
        public bool StopPlayableGraph(ulong graph)
        {
            if (_runtimeHandle == 0UL || graph == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_playable_graph_stop(_runtimeHandle, graph) == 0;
        }

        /// <inheritdoc />
        public bool IsPlayableGraphPlaying(ulong graph)
        {
            if (_runtimeHandle == 0UL || graph == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_playable_graph_is_playing(_runtimeHandle, graph) == 1;
        }

        /// <inheritdoc />
        public bool EvaluatePlayableGraph(ulong graph, double deltaSeconds)
        {
            if (_runtimeHandle == 0UL || graph == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_playable_graph_evaluate(_runtimeHandle, graph, deltaSeconds) == 0;
        }

        /// <inheritdoc />
        public bool SetPlayableGraphTimeUpdateMode(ulong graph, DirectorUpdateMode mode)
        {
            if (_runtimeHandle == 0UL || graph == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_playable_graph_set_time_update_mode(_runtimeHandle, graph, (uint)mode) == 0;
        }

        /// <inheritdoc />
        public ulong CreateClipPlayable(ulong graph, byte[] clipBytes)
        {
            if (_runtimeHandle == 0UL || graph == 0UL || clipBytes == null || clipBytes.Length == 0)
            {
                return 0UL;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)clipBytes.Length);
            if (buffer == IntPtr.Zero)
            {
                return 0UL;
            }

            Marshal.Copy(clipBytes, 0, buffer, clipBytes.Length);
            return RuntimeInterop.unitas_runtime_playable_create_clip(_runtimeHandle, graph, (UIntPtr)buffer, (ulong)clipBytes.Length);
        }

        /// <inheritdoc />
        public ulong CreateMixerPlayable(ulong graph, uint inputCount)
        {
            if (_runtimeHandle == 0UL || graph == 0UL)
            {
                return 0UL;
            }

            return RuntimeInterop.unitas_runtime_playable_create_mixer(_runtimeHandle, graph, inputCount);
        }

        /// <inheritdoc />
        public bool ConnectPlayable(ulong graph, ulong source, uint sourcePort, ulong destination, uint destinationPort, double weight)
        {
            if (_runtimeHandle == 0UL || graph == 0UL || source == 0UL || destination == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_playable_connect(_runtimeHandle, graph, source, sourcePort, destination, destinationPort, weight) == 0;
        }

        /// <inheritdoc />
        public bool SetPlayableInputWeight(ulong graph, ulong destination, uint destinationPort, double weight)
        {
            if (_runtimeHandle == 0UL || graph == 0UL || destination == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_playable_set_input_weight(_runtimeHandle, graph, destination, destinationPort, weight) == 0;
        }

        /// <inheritdoc />
        public ulong CreateAnimationOutput(ulong graph, string name, ulong source, ulong targetEntity)
        {
            if (_runtimeHandle == 0UL || graph == 0UL || source == 0UL)
            {
                return 0UL;
            }

            byte[] utf8 = Encoding.UTF8.GetBytes(name ?? string.Empty);
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)utf8.Length);
            if (buffer == IntPtr.Zero)
            {
                return 0UL;
            }

            Marshal.Copy(utf8, 0, buffer, utf8.Length);
            return RuntimeInterop.unitas_runtime_playable_create_animation_output(_runtimeHandle, graph, (UIntPtr)buffer, (ulong)utf8.Length, source, targetEntity);
        }
    }
}
