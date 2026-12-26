using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using UnityEngine;
using UnityEngine.Playables;

namespace Unitas.Bridge
{
    /// <summary>
    /// The playable graph operations of the native runtime. The strings and the
    /// clip bytes travel through the runtime path buffer.
    /// </summary>
    public sealed partial class BridgeHost : IPlayableProvider
    {
        /// <summary>The transform the runtime writes: the position, the rotation
        /// and the scale, every value a double.</summary>
        private const int TransformValueCount = 10;

        private const int TransformBlobBytes = TransformValueCount * sizeof(double);

        /// <summary>The entities a playable output drives. The runtime owns their
        /// pose, so the host reads it back instead of writing over it.</summary>
        private readonly HashSet<ulong> _playableBoundEntities = new HashSet<ulong>();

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
            ulong output = RuntimeInterop.unitas_runtime_playable_create_animation_output(_runtimeHandle, graph, (UIntPtr)buffer, (ulong)utf8.Length, source, targetEntity);
            if (output != 0UL && targetEntity != 0UL)
            {
                _playableBoundEntities.Add(targetEntity);
            }
            return output;
        }

        /// <summary>
        /// Reads the pose the runtime wrote for the entity a playable output
        /// drives. The runtime owns that pose, so the host reads it instead of
        /// deriving it from the managed transform.
        /// </summary>
        public bool TryReadPlayableTransform(ulong entity, out Vector3 position, out Quaternion rotation, out Vector3 scale)
        {
            position = Vector3.zero;
            rotation = Quaternion.identity;
            scale = Vector3.one;
            if (_isDisposed || _runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)TransformBlobBytes);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            if (RuntimeInterop.unitas_runtime_object_get_transform(_runtimeHandle, entity, (UIntPtr)buffer) != 0)
            {
                return false;
            }

            byte[] bytes = new byte[TransformBlobBytes];
            Marshal.Copy(buffer, bytes, 0, TransformBlobBytes);
            position = new Vector3(
                (float)BitConverter.ToDouble(bytes, 0),
                (float)BitConverter.ToDouble(bytes, 8),
                (float)BitConverter.ToDouble(bytes, 16));
            rotation = new Quaternion(
                (float)BitConverter.ToDouble(bytes, 24),
                (float)BitConverter.ToDouble(bytes, 32),
                (float)BitConverter.ToDouble(bytes, 40),
                (float)BitConverter.ToDouble(bytes, 48));
            scale = new Vector3(
                (float)BitConverter.ToDouble(bytes, 56),
                (float)BitConverter.ToDouble(bytes, 64),
                (float)BitConverter.ToDouble(bytes, 72));
            return true;
        }

        /// <summary>
        /// Reads the pose of every entity a playable output drives back into its
        /// managed transform.
        /// </summary>
        private void SyncPlayableTransforms()
        {
            if (_isDisposed || _runtimeHandle == 0UL || _playableBoundEntities.Count == 0)
            {
                return;
            }

            foreach (ulong entity in _playableBoundEntities)
            {
                if (!_entityGameObjects.TryGetValue(entity, out GameObject? owner) || owner == null || owner.IsDestroyed)
                {
                    continue;
                }

                if (!TryReadPlayableTransform(entity, out Vector3 position, out Quaternion rotation, out Vector3 scale))
                {
                    continue;
                }

                owner.transform.SeedLocalTransformFromScene(position, rotation, scale);
            }
        }
    }
}
