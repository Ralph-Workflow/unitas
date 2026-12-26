using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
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
    public sealed partial class BridgeHost : IPlayableProvider, IPlayableDirectorProvider
    {
        /// <summary>The transform the runtime writes: the position, the rotation
        /// and the scale, every value a double.</summary>
        private const int TransformValueCount = 10;

        private const int TransformBlobBytes = TransformValueCount * sizeof(double);

        /// <summary>The native playback state of a playing timeline.</summary>
        private const int NativeStatePlaying = 1;

        /// <summary>The native wrap codes of the runtime timeline. The managed
        /// enum carries Unity's values, so the codes are translated here.</summary>
        private const int NativeWrapModeLoop = 1;

        private const int NativeWrapModeHold = 3;

        private const int NativeWrapModeNone = 4;

        /// <summary>The entities a playable output drives. The runtime owns their
        /// pose, so the host reads it back instead of writing over it.</summary>
        private readonly HashSet<ulong> _playableBoundEntities = new HashSet<ulong>();

        private readonly Dictionary<PlayableDirector, ulong> _directorHandles = new Dictionary<PlayableDirector, ulong>(DirectorReferenceComparer.Instance);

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

        private ulong EnsureDirectorHandle(PlayableDirector director)
        {
            if (_isDisposed || _runtimeHandle == 0UL || director == null)
            {
                return 0UL;
            }

            if (_directorHandles.TryGetValue(director, out ulong handle) && handle != 0UL)
            {
                return handle;
            }

            handle = RuntimeInterop.unitas_runtime_director_create(_runtimeHandle);
            if (handle != 0UL)
            {
                // The runtime creates a director that plays once; Unity's director
                // holds the last frame, so the native wrap mode starts at Hold.
                RuntimeInterop.unitas_runtime_director_set_wrap_mode(_runtimeHandle, handle, NativeWrapModeHold);
                _directorHandles[director] = handle;
            }

            return handle;
        }

        /// <summary>Looks up the native director of a component without creating
        /// one. A read of the native state never brings a director to life. The
        /// lookup finds a destroyed director too, so the host can release it.</summary>
        private ulong LookupDirectorHandle(PlayableDirector director)
        {
            if (_isDisposed || _runtimeHandle == 0UL || ReferenceEquals(director, null))
            {
                return 0UL;
            }

            return _directorHandles.TryGetValue(director, out ulong handle) ? handle : 0UL;
        }

        /// <summary>Maps a native playback state onto Unity's PlayState. Unity has
        /// no stopped state, so a stopped or a finished timeline reads as paused.</summary>
        private static PlayState ToPlayState(int nativeState)
        {
            return nativeState == NativeStatePlaying ? PlayState.Playing : PlayState.Paused;
        }

        /// <summary>Maps Unity's wrap mode onto the native wrap code.</summary>
        private static int ToNativeWrapMode(DirectorWrapMode wrapMode)
        {
            switch (wrapMode)
            {
                case DirectorWrapMode.Loop:
                    return NativeWrapModeLoop;
                case DirectorWrapMode.None:
                    return NativeWrapModeNone;
                default:
                    return NativeWrapModeHold;
            }
        }

        /// <summary>Maps a native wrap code onto Unity's wrap mode.</summary>
        private static DirectorWrapMode ToDirectorWrapMode(int nativeMode)
        {
            switch (nativeMode)
            {
                case NativeWrapModeLoop:
                    return DirectorWrapMode.Loop;
                case NativeWrapModeNone:
                    return DirectorWrapMode.None;
                default:
                    return DirectorWrapMode.Hold;
            }
        }

        /// <inheritdoc />
        public void Play(PlayableDirector director)
        {
            ulong handle = EnsureDirectorHandle(director);
            if (handle != 0UL)
            {
                RuntimeInterop.unitas_runtime_director_play(_runtimeHandle, handle);
            }
        }

        /// <inheritdoc />
        public void Pause(PlayableDirector director)
        {
            ulong handle = EnsureDirectorHandle(director);
            if (handle != 0UL)
            {
                RuntimeInterop.unitas_runtime_director_pause(_runtimeHandle, handle);
            }
        }

        /// <inheritdoc />
        public void Stop(PlayableDirector director)
        {
            ulong handle = EnsureDirectorHandle(director);
            if (handle != 0UL)
            {
                RuntimeInterop.unitas_runtime_director_stop(_runtimeHandle, handle);
            }
        }

        /// <inheritdoc />
        public void Evaluate(PlayableDirector director)
        {
            ulong handle = EnsureDirectorHandle(director);
            if (handle != 0UL)
            {
                RuntimeInterop.unitas_runtime_director_evaluate(_runtimeHandle, handle);
            }
        }

        /// <inheritdoc />
        public double GetTime(PlayableDirector director)
        {
            ulong handle = LookupDirectorHandle(director);
            if (handle == 0UL)
            {
                return 0.0;
            }

            // The runtime answers a negative time when the director is gone, and
            // a script never sees that sentinel.
            double time = RuntimeInterop.unitas_runtime_director_get_time(_runtimeHandle, handle);
            return time < 0.0 ? 0.0 : time;
        }

        /// <inheritdoc />
        public void SetTime(PlayableDirector director, double time)
        {
            ulong handle = EnsureDirectorHandle(director);
            if (handle != 0UL)
            {
                RuntimeInterop.unitas_runtime_director_set_time(_runtimeHandle, handle, time);
            }
        }

        /// <inheritdoc />
        public double GetDuration(PlayableDirector director)
        {
            ulong handle = LookupDirectorHandle(director);
            if (handle == 0UL)
            {
                return 0.0;
            }

            // The runtime answers a negative duration when the director is gone,
            // and a script never sees that sentinel.
            double duration = RuntimeInterop.unitas_runtime_director_get_duration(_runtimeHandle, handle);
            return duration < 0.0 ? 0.0 : duration;
        }

        /// <inheritdoc />
        public PlayState GetState(PlayableDirector director)
        {
            ulong handle = LookupDirectorHandle(director);
            if (handle == 0UL)
            {
                return PlayState.Paused;
            }

            int state = RuntimeInterop.unitas_runtime_director_get_state(_runtimeHandle, handle);
            return ToPlayState(state);
        }

        /// <inheritdoc />
        public DirectorWrapMode GetWrapMode(PlayableDirector director)
        {
            ulong handle = LookupDirectorHandle(director);
            if (handle == 0UL)
            {
                return DirectorWrapMode.Hold;
            }

            int mode = RuntimeInterop.unitas_runtime_director_get_wrap_mode(_runtimeHandle, handle);
            return ToDirectorWrapMode(mode);
        }

        /// <inheritdoc />
        public void SetWrapMode(PlayableDirector director, DirectorWrapMode wrapMode)
        {
            ulong handle = EnsureDirectorHandle(director);
            if (handle != 0UL)
            {
                RuntimeInterop.unitas_runtime_director_set_wrap_mode(_runtimeHandle, handle, ToNativeWrapMode(wrapMode));
            }
        }

        /// <inheritdoc />
        public void Destroy(PlayableDirector director)
        {
            if (ReferenceEquals(director, null) || !_directorHandles.TryGetValue(director, out ulong handle))
            {
                return;
            }

            _directorHandles.Remove(director);
            if (handle != 0UL && !_isDisposed && _runtimeHandle != 0UL)
            {
                RuntimeInterop.unitas_runtime_director_destroy(_runtimeHandle, handle);
            }
        }

        /// <summary>Releases the director state the host holds. The runtime is
        /// destroyed as a whole, so the native directors need no teardown.</summary>
        internal void ClearDirectorState()
        {
            _directorHandles.Clear();
            _playableBoundEntities.Clear();
        }

        /// <summary>
        /// Compares directors by reference. Unity's object hash code changes
        /// when an object is destroyed, so a destroyed director would no longer
        /// be found in a dictionary that uses it.
        /// </summary>
        private sealed class DirectorReferenceComparer : IEqualityComparer<PlayableDirector>
        {
            internal static readonly DirectorReferenceComparer Instance = new DirectorReferenceComparer();

            public bool Equals(PlayableDirector? x, PlayableDirector? y)
            {
                return ReferenceEquals(x, y);
            }

            public int GetHashCode(PlayableDirector obj)
            {
                return obj is null ? 0 : RuntimeHelpers.GetHashCode(obj);
            }
        }
    }
}
