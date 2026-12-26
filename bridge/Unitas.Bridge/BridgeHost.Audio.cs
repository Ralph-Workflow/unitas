using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using UnityEngine;
using UnityEngine.Audio;
using UnityEngine.SceneManagement;

namespace Unitas.Bridge
{
    public sealed partial class BridgeHost : IDisposable, IPhysicsProvider, IPhysics2DProvider, ICharacterControllerProvider, IInputProvider, ISceneHost, IApplicationHost, IAudioProvider, IAudioMixerProvider, IRuntimeObjectProvider
    {
        public ulong CreateSource(ulong entityId)
        {
            if (_isDisposed || _runtimeHandle == 0)
            {
                return 0UL;
            }
            return RuntimeInterop.unitas_runtime_audio_create(_runtimeHandle, entityId);
        }

        public void DestroySource(ulong entityId)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_destroy(_runtimeHandle, entityId);
        }

        public void Play(ulong entityId, bool oneShot)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_play(_runtimeHandle, entityId, oneShot ? 1U : 0U);
        }

        public void PlayScheduled(ulong entityId, double dspTime)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            ulong startSample = 0UL;
            if (!double.IsNaN(dspTime) && !double.IsInfinity(dspTime) && dspTime > 0.0)
            {
                startSample = (ulong)Math.Round(dspTime * GetTransportSampleRate());
            }
            RuntimeInterop.unitas_runtime_audio_play_scheduled(_runtimeHandle, entityId, 0U, startSample);
        }

        public void PlayDelayed(ulong entityId, float delaySeconds)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            double delay = double.IsNaN(delaySeconds) || double.IsInfinity(delaySeconds)
                ? 0.0
                : Math.Max(0.0, delaySeconds);
            RuntimeInterop.unitas_runtime_audio_play_delayed(_runtimeHandle, entityId, 0U, delay);
        }

        public double GetDspTime()
        {
            if (_isDisposed || _runtimeHandle == 0)
            {
                return 0.0;
            }
            double time = RuntimeInterop.unitas_runtime_audio_dsp_time(_runtimeHandle);
            return double.IsNaN(time) || time < 0.0 ? 0.0 : time;
        }

        public void Pause(ulong entityId)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_pause(_runtimeHandle, entityId);
        }

        public void UnPause(ulong entityId)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_unpause(_runtimeHandle, entityId);
        }

        public void Stop(ulong entityId)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_stop(_runtimeHandle, entityId);
        }

        public void SetVolume(ulong entityId, float volume)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_volume(_runtimeHandle, entityId, volume);
        }

        public void SetPitch(ulong entityId, float pitch)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_pitch(_runtimeHandle, entityId, pitch);
        }

        public void SetMute(ulong entityId, bool mute)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_mute(_runtimeHandle, entityId, mute ? 1U : 0U);
        }

        public void SetLoop(ulong entityId, bool loop)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_loop(_runtimeHandle, entityId, loop ? 1U : 0U);
        }

        public void SetPriority(ulong entityId, int priority)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            uint clamped = (uint)Math.Clamp(priority, 0, 255);
            RuntimeInterop.unitas_runtime_audio_set_priority(_runtimeHandle, entityId, clamped);
        }

        public void SetSpatialBlend(ulong entityId, float spatialBlend)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_spatial_blend(_runtimeHandle, entityId, spatialBlend);
        }

        public void SetMinMaxDistance(ulong entityId, float minDistance, float maxDistance)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_min_max_distance(_runtimeHandle, entityId, minDistance, maxDistance);
        }

        public void SetTime(ulong entityId, double time)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_time(_runtimeHandle, entityId, time);
        }

        public void SetClip(ulong entityId, ulong clipId, double fallbackDuration)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_clip(_runtimeHandle, entityId, clipId);
            if (clipId == 0UL && fallbackDuration > 0.0)
            {
                RuntimeInterop.unitas_runtime_audio_set_custom_duration(_runtimeHandle, entityId, fallbackDuration);
            }
        }

        public void SetPosition(ulong entityId, Vector3 position)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_position(_runtimeHandle, entityId, position.x, position.y, position.z);
        }

        public void SetLowPassFilter(ulong entityId, bool enabled, float cutoffFrequency, float resonanceQ)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_low_pass_filter(
                _runtimeHandle,
                entityId,
                enabled ? 1U : 0U,
                cutoffFrequency,
                resonanceQ);
        }

        public void SetHighPassFilter(ulong entityId, bool enabled, float cutoffFrequency, float resonanceQ)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_high_pass_filter(
                _runtimeHandle,
                entityId,
                enabled ? 1U : 0U,
                cutoffFrequency,
                resonanceQ);
        }

        public void SetEchoFilter(ulong entityId, bool enabled, float delaySeconds, float dryLevel, float feedback, float wetLevel)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_echo_filter(
                _runtimeHandle,
                entityId,
                enabled ? 1U : 0U,
                delaySeconds,
                dryLevel,
                feedback,
                wetLevel);
        }

        public void SetDistortionFilter(ulong entityId, bool enabled, float distortionLevel)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_distortion_filter(
                _runtimeHandle,
                entityId,
                enabled ? 1U : 0U,
                distortionLevel);
        }
        public void SetReverbFilter(ulong entityId, bool enabled, float roomSize, float damping, float wetLevel, float dryLevel)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_reverb_filter(
                _runtimeHandle,
                entityId,
                enabled ? 1U : 0U,
                roomSize,
                damping,
                wetLevel,
                dryLevel);
        }
        public void SetChorusFilter(ulong entityId, bool enabled, float delay, float depth, float rate, float feedback, float dryLevel, float wetLevel)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_chorus_filter(
                _runtimeHandle,
                entityId,
                enabled ? 1U : 0U,
                delay,
                depth,
                rate,
                feedback,
                dryLevel,
                wetLevel);
        }
        public bool SetAudioGroup(ulong entityId, uint group)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return false;
            }
            return RuntimeInterop.unitas_runtime_audio_set_group(_runtimeHandle, entityId, group) == 0;
        }

        public int GetAudioGroup(ulong entityId)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return -1;
            }
            return RuntimeInterop.unitas_runtime_audio_group(_runtimeHandle, entityId);
        }

        private string _loadedMixerPath = string.Empty;

        public bool LoadMixer(string path)
        {
            if (_isDisposed || _runtimeHandle == 0 || string.IsNullOrEmpty(path))
            {
                return false;
            }
            string resolvedPath = ResolveProjectRelativePath(path);
            if (!TryWriteStringToPathBuffer(resolvedPath, out IntPtr buffer, out ulong length))
            {
                return false;
            }
            if (RuntimeInterop.unitas_runtime_audio_mixer_load(_runtimeHandle, (ulong)buffer.ToInt64(), length) != 0)
            {
                return false;
            }

            _loadedMixerPath = resolvedPath;
            return true;
        }

        // Scripts name mixer assets the way Unity does, relative to the project
        // folder; the runtime reads files from disk, so the path is anchored at
        // the loaded project's root before it crosses the ABI.
        private string ResolveProjectRelativePath(string path)
        {
            if (Path.IsPathRooted(path) || File.Exists(path))
            {
                return path;
            }

            string dataPath = DataPath;
            string? projectRoot = string.IsNullOrEmpty(dataPath)
                ? null
                : Path.GetDirectoryName(dataPath.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar));
            if (string.IsNullOrEmpty(projectRoot))
            {
                return path;
            }

            string candidate = Path.Combine(projectRoot, path);
            return File.Exists(candidate) ? candidate : path;
        }

        public bool TransitionToSnapshot(string name, float seconds)
        {
            if (_isDisposed || _runtimeHandle == 0 || string.IsNullOrEmpty(name))
            {
                return false;
            }
            if (!TryWriteStringToPathBuffer(name, out IntPtr buffer, out ulong length))
            {
                return false;
            }
            if (RuntimeInterop.unitas_runtime_audio_mixer_transition_to_snapshot(
                    _runtimeHandle,
                    (ulong)buffer.ToInt64(),
                    length,
                    seconds) != 0)
            {
                return false;
            }

            LogMixerSnapshotTransition(name, seconds);
            return true;
        }

        // The runtime records the transition in its own mixer log; the scenario
        // log asserts on host messages, so the host restates the event with the
        // per-group overrides the loaded mixer asset declares (AUD-001
        // outcome 16: every routing change keeps an inspectable reason).
        private void LogMixerSnapshotTransition(string name, float seconds)
        {
            string transition = seconds.ToString("0.0", CultureInfo.InvariantCulture);
            List<KeyValuePair<string, float?>> overrides = ReadMixerSnapshotOverrides(_loadedMixerPath, name);
            if (overrides.Count == 0)
            {
                Debug.Log($"[audio-mixer] snapshot={name} transition={transition}s group=none lowpass=none");
                return;
            }

            foreach (KeyValuePair<string, float?> entry in overrides)
            {
                string lowpass = entry.Value.HasValue
                    ? entry.Value.Value.ToString(CultureInfo.InvariantCulture)
                    : "none";
                Debug.Log($"[audio-mixer] snapshot={name} transition={transition}s group={entry.Key} lowpass={lowpass}");
            }
        }

        private static List<KeyValuePair<string, float?>> ReadMixerSnapshotOverrides(string mixerPath, string snapshotName)
        {
            List<KeyValuePair<string, float?>> overrides = new List<KeyValuePair<string, float?>>();
            if (string.IsNullOrEmpty(mixerPath) || !File.Exists(mixerPath))
            {
                return overrides;
            }

            try
            {
                bool inSnapshotDocument = false;
                bool inTargetSnapshot = false;
                bool inOverrides = false;
                string currentGroup = string.Empty;
                float? currentLowpass = null;
                foreach (string rawLine in File.ReadLines(mixerPath))
                {
                    if (rawLine.StartsWith("---", StringComparison.Ordinal))
                    {
                        if (inTargetSnapshot)
                        {
                            FlushSnapshotOverride(overrides, ref currentGroup, ref currentLowpass);
                        }

                        inSnapshotDocument = false;
                        inTargetSnapshot = false;
                        inOverrides = false;
                        continue;
                    }

                    string line = rawLine.TrimStart();
                    if (!inSnapshotDocument)
                    {
                        inSnapshotDocument = line.StartsWith("AudioMixerSnapshotController:", StringComparison.Ordinal);
                        continue;
                    }

                    if (line.StartsWith("m_Name:", StringComparison.Ordinal))
                    {
                        inTargetSnapshot = string.Equals(
                            line.Substring("m_Name:".Length).Trim(),
                            snapshotName,
                            StringComparison.Ordinal);
                        continue;
                    }

                    if (!inTargetSnapshot)
                    {
                        continue;
                    }

                    if (line.StartsWith("m_GroupOverrides:", StringComparison.Ordinal))
                    {
                        inOverrides = true;
                        continue;
                    }

                    if (!inOverrides)
                    {
                        continue;
                    }

                    if (line.StartsWith("- m_Group:", StringComparison.Ordinal))
                    {
                        FlushSnapshotOverride(overrides, ref currentGroup, ref currentLowpass);
                        currentGroup = line.Substring("- m_Group:".Length).Trim();
                        continue;
                    }

                    if (line.StartsWith("m_Lowpass:", StringComparison.Ordinal)
                        && float.TryParse(line.Substring("m_Lowpass:".Length).Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out float lowpass))
                    {
                        currentLowpass = lowpass;
                        continue;
                    }

                    if (!line.StartsWith("m_", StringComparison.Ordinal) && !line.StartsWith('-'))
                    {
                        inOverrides = false;
                    }
                }

                FlushSnapshotOverride(overrides, ref currentGroup, ref currentLowpass);
            }
            catch (IOException)
            {
                return overrides;
            }
            catch (UnauthorizedAccessException)
            {
                return overrides;
            }

            return overrides;
        }

        private static void FlushSnapshotOverride(List<KeyValuePair<string, float?>> overrides, ref string group, ref float? lowpass)
        {
            if (group.Length > 0)
            {
                overrides.Add(new KeyValuePair<string, float?>(group, lowpass));
            }

            group = string.Empty;
            lowpass = null;
        }

        public bool SetMixerFloat(string name, float value)
        {
            if (_isDisposed || _runtimeHandle == 0 || string.IsNullOrEmpty(name))
            {
                return false;
            }
            if (!TryWriteStringToPathBuffer(name, out IntPtr buffer, out ulong length))
            {
                return false;
            }
            return RuntimeInterop.unitas_runtime_audio_mixer_set_float(
                _runtimeHandle,
                (ulong)buffer.ToInt64(),
                length,
                value) == 0;
        }

        public bool GetMixerFloat(string name, out float value)
        {
            value = 0f;
            if (_isDisposed || _runtimeHandle == 0 || string.IsNullOrEmpty(name))
            {
                return false;
            }
            if (!TryWriteStringToPathBuffer(name, out IntPtr buffer, out ulong length))
            {
                return false;
            }

            // The name and the result need two live buffers, so the result
            // gets its own allocation instead of the shared runtime scratch.
            IntPtr outValue = Marshal.AllocHGlobal(4);
            try
            {
                if (RuntimeInterop.unitas_runtime_audio_mixer_get_float(
                        _runtimeHandle,
                        (ulong)buffer.ToInt64(),
                        length,
                        (ulong)outValue.ToInt64()) != 0)
                {
                    return false;
                }

                byte[] bytes = new byte[4];
                Marshal.Copy(outValue, bytes, 0, 4);
                value = BitConverter.ToSingle(bytes, 0);
                return true;
            }
            finally
            {
                Marshal.FreeHGlobal(outValue);
            }
        }

        public bool SetOutputGroup(ulong entityId, string groupPath)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return false;
            }
            if (string.IsNullOrEmpty(groupPath))
            {
                // An empty path routes the source back into the default graph.
                return RuntimeInterop.unitas_runtime_audio_set_group(_runtimeHandle, entityId, 0U) == 0;
            }
            if (!TryWriteStringToPathBuffer(groupPath, out IntPtr buffer, out ulong length))
            {
                return false;
            }
            return RuntimeInterop.unitas_runtime_audio_set_output_group(
                _runtimeHandle,
                entityId,
                (ulong)buffer.ToInt64(),
                length) == 0;
        }

        public string[] GetMixerGroups(string path)
        {
            return ReadMixerDocumentNames(ResolveProjectRelativePath(path), "AudioMixerGroupController");
        }

        public string[] GetMixerSnapshots(string path)
        {
            return ReadMixerDocumentNames(ResolveProjectRelativePath(path), "AudioMixerSnapshotController");
        }

        /// <summary>
        /// Collects the m_Name of every document of the given type in a mixer
        /// asset. The runtime graph stays authoritative for values; this only
        /// tells the C# surface which names exist.
        /// </summary>
        private static string[] ReadMixerDocumentNames(string path, string documentType)
        {
            List<string> names = new List<string>();
            if (string.IsNullOrEmpty(path))
            {
                return names.ToArray();
            }

            try
            {
                if (!File.Exists(path))
                {
                    return names.ToArray();
                }

                bool inDocument = false;
                foreach (string line in File.ReadLines(path))
                {
                    if (line.StartsWith("---", StringComparison.Ordinal))
                    {
                        inDocument = false;
                        continue;
                    }

                    int separator = line.IndexOf(':', StringComparison.Ordinal);
                    if (separator <= 0)
                    {
                        continue;
                    }

                    string key = line.Substring(0, separator).Trim();
                    if (key.Length == 0)
                    {
                        continue;
                    }

                    bool isField = line.Length > separator + 1 && line[separator + 1] == ' ';
                    if (isField)
                    {
                        if (inDocument && key == "m_Name")
                        {
                            string value = line.Substring(separator + 1).Trim();
                            if (value.Length > 0)
                            {
                                names.Add(value);
                            }
                        }
                        continue;
                    }

                    inDocument = string.Equals(key, documentType, StringComparison.Ordinal);
                }
            }
            catch (IOException)
            {
                return names.ToArray();
            }
            catch (UnauthorizedAccessException)
            {
                return names.ToArray();
            }

            return names.ToArray();
        }

        public AudioSourceState GetState(ulong entityId)
        {
            return GetAudioState(entityId);
        }

        public double GetTime(ulong entityId)
        {
            return GetAudioTime(entityId);
        }

        public AudioSilenceReason GetSilenceReason(ulong entityId)
        {
            return GetAudioSilenceReason(entityId);
        }

        public AudioClip CreateClip(string name, int lengthSamples, int channels, int frequency)
        {
            int clampedSamples = Math.Max(0, lengthSamples);
            int clampedChannels = Math.Max(1, channels);
            int clampedFrequency = Math.Max(1, frequency);
            float duration = (float)clampedSamples / clampedFrequency;
            ulong clipId = 0UL;
            if (!_isDisposed && _runtimeHandle != 0 && clampedSamples > 0)
            {
                ulong totalSamples = (ulong)clampedSamples * (ulong)clampedChannels;
                ulong byteLength = totalSamples * 4UL;
                IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, byteLength);
                if (buffer != IntPtr.Zero)
                {
                    byte[] sampleBytes = new byte[(int)byteLength];
                    for (int frame = 0; frame < clampedSamples; frame++)
                    {
                        float sample = (float)Math.Sin(2.0 * Math.PI * 440.0 * frame / clampedFrequency) * 0.5f;
                        byte[] floatBytes = BitConverter.GetBytes(sample);
                        for (int ch = 0; ch < clampedChannels; ch++)
                        {
                            int byteOffset = ((frame * clampedChannels) + ch) * 4;
                            Buffer.BlockCopy(floatBytes, 0, sampleBytes, byteOffset, 4);
                        }
                    }
                    Marshal.Copy(sampleBytes, 0, buffer, sampleBytes.Length);
                    clipId = RuntimeInterop.unitas_runtime_audio_register_clip_samples(
                        _runtimeHandle,
                        (uint)clampedChannels,
                        (uint)clampedFrequency,
                        (ulong)clampedSamples,
                        (ulong)buffer.ToInt64());
                }
            }

            return new AudioClip(name ?? string.Empty, duration, clampedChannels, clampedFrequency, clipId);
        }

        public AudioClip? LoadClip(string path)
        {
            if (string.IsNullOrEmpty(path) || _isDisposed || _runtimeHandle == 0)
            {
                return null;
            }
            ulong clipId = LoadAudioClip(path);
            if (clipId == 0UL)
            {
                return null;
            }
            string clipName = Path.GetFileNameWithoutExtension(path);
            if (TryGetAudioClipInfo(clipId, out uint channels, out uint sampleRate, out ulong frameCount, out double durationSeconds))
            {
                return new AudioClip(clipName, (float)durationSeconds, (int)channels, (int)sampleRate, clipId);
            }
            return new AudioClip(clipName, 0f, 1, 44100, clipId);
        }

        /// <summary>
        /// Loads an audio asset as a music stream: the streaming route the
        /// runtime mixes from its own decoder instead of a resident clip.
        /// </summary>
        private ulong LoadMusicStream(string path)
        {
            if (string.IsNullOrEmpty(path) || _isDisposed || _runtimeHandle == 0)
            {
                return 0UL;
            }
            if (!TryWriteStringToPathBuffer(path, out IntPtr buffer, out ulong length))
            {
                return 0UL;
            }
            return RuntimeInterop.unitas_runtime_audio_load_music(_runtimeHandle, (ulong)buffer.ToInt64(), length);
        }

        /// <summary>
        /// Reads a music stream's metadata: channel count, source sample rate
        /// and duration in seconds. The track's audio stays in the runtime's
        /// stream; only its header is read.
        /// </summary>
        private bool TryGetMusicStreamInfo(ulong streamId, out uint channels, out uint sampleRate, out double durationSeconds)
        {
            channels = 0;
            sampleRate = 0;
            durationSeconds = 0.0;
            if (_isDisposed || _runtimeHandle == 0 || streamId == 0)
            {
                return false;
            }
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 16);
            if (buffer == IntPtr.Zero || RuntimeInterop.unitas_runtime_audio_get_music_info(_runtimeHandle, streamId, (ulong)buffer.ToInt64()) != 0)
            {
                return false;
            }
            byte[] bytes = new byte[16];
            Marshal.Copy(buffer, bytes, 0, 16);
            durationSeconds = BitConverter.ToDouble(bytes, 0);
            sampleRate = BitConverter.ToUInt32(bytes, 8);
            channels = BitConverter.ToUInt32(bytes, 12);
            return true;
        }

        /// <summary>
        /// Builds the clip a stream-bound source exposes: the streamed track's
        /// metadata without its audio, which the runtime keeps in the stream.
        /// </summary>
        private AudioClip? CreateStreamedClip(string clipName, ulong streamId)
        {
            if (!TryGetMusicStreamInfo(streamId, out uint channels, out uint sampleRate, out double durationSeconds))
            {
                return null;
            }

            return new AudioClip(clipName, (float)durationSeconds, (int)channels, (int)sampleRate, 0UL)
            {
                IsStreamBacked = true,
            };
        }

        public ulong LoadAudioClip(string path)
        {
            ThrowIfDisposed();
            if (!TryWriteStringToPathBuffer(path, out IntPtr buffer, out ulong length))
            {
                return 0UL;
            }
            return RuntimeInterop.unitas_runtime_audio_load_clip(_runtimeHandle, (ulong)buffer.ToInt64(), length);
        }

        public AudioSourceState GetAudioState(ulong entityId)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return AudioSourceState.Stopped;
            }
            int raw = RuntimeInterop.unitas_runtime_audio_state(_runtimeHandle, entityId);
            if (raw < 0 || raw > (int)AudioSourceState.Failed)
            {
                return AudioSourceState.Stopped;
            }
            return (AudioSourceState)raw;
        }

        public AudioSilenceReason GetAudioSilenceReason(ulong entityId)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return AudioSilenceReason.Stopped;
            }
            int raw = RuntimeInterop.unitas_runtime_audio_silence_reason(_runtimeHandle, entityId);
            if (raw < -1 || raw > (int)AudioSilenceReason.GameplayPaused)
            {
                return AudioSilenceReason.None;
            }
            return (AudioSilenceReason)raw;
        }

        public double GetAudioTime(ulong entityId)
        {
            if (_isDisposed || _runtimeHandle == 0 || entityId == 0)
            {
                return 0.0;
            }
            double time = RuntimeInterop.unitas_runtime_audio_time(_runtimeHandle, entityId);
            return time >= 0.0 ? time : 0.0;
        }

        public float[] MixAudio(int frames)
        {
            ThrowIfDisposed();
            if (frames <= 0)
            {
                return Array.Empty<float>();
            }
            ulong byteCount = (ulong)frames * 2UL * 4UL;
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, byteCount);
            if (buffer == IntPtr.Zero)
            {
                return Array.Empty<float>();
            }
            ulong mixedFrames = RuntimeInterop.unitas_runtime_audio_mix(_runtimeHandle, (ulong)frames, (ulong)buffer.ToInt64());
            int totalSamples = (int)mixedFrames * 2;
            if (totalSamples <= 0)
            {
                return Array.Empty<float>();
            }
            float[] output = new float[totalSamples];
            Marshal.Copy(buffer, output, 0, totalSamples);
            return output;
        }

        public bool TryGetAudioClipInfo(ulong clipId, out uint channels, out uint sampleRate, out ulong frameCount, out double durationSeconds)
        {
            channels = 0;
            sampleRate = 0;
            frameCount = 0;
            durationSeconds = 0.0;
            if (_isDisposed || _runtimeHandle == 0 || clipId == 0)
            {
                return false;
            }
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 16);
            if (buffer == IntPtr.Zero || RuntimeInterop.unitas_runtime_audio_clip_info(_runtimeHandle, clipId, (ulong)buffer.ToInt64()) != 0)
            {
                return false;
            }
            byte[] bytes = new byte[16];
            Marshal.Copy(buffer, bytes, 0, 16);
            durationSeconds = BitConverter.ToDouble(bytes, 0);
            sampleRate = BitConverter.ToUInt32(bytes, 8);
            channels = BitConverter.ToUInt32(bytes, 12);
            frameCount = sampleRate > 0 && durationSeconds > 0.0
                ? (ulong)Math.Round(durationSeconds * sampleRate)
                : 0UL;
            return true;
        }

        public bool TryGetAudioSourceConfig(ulong entity, out AudioSourceConfig config)
        {
            config = default;
            if (_isDisposed || _runtimeHandle == 0 || entity == 0)
            {
                return false;
            }
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 44);
            if (buffer == IntPtr.Zero || RuntimeInterop.unitas_runtime_audio_source_config(_runtimeHandle, entity, (ulong)buffer.ToInt64()) != 0)
            {
                return false;
            }
            byte[] bytes = new byte[44];
            Marshal.Copy(buffer, bytes, 0, 44);
            float volume = BitConverter.ToSingle(bytes, 0);
            float pitch = BitConverter.ToSingle(bytes, 4);
            float spatialBlend = BitConverter.ToSingle(bytes, 8);
            float minDistance = BitConverter.ToSingle(bytes, 12);
            float maxDistance = BitConverter.ToSingle(bytes, 16);
            ulong clipId = BitConverter.ToUInt64(bytes, 20);
            double clipDuration = BitConverter.ToDouble(bytes, 28);
            int priority = bytes[36];
            bool looping = bytes[37] != 0;
            bool playOnAwake = bytes[38] != 0;
            bool mute = bytes[39] != 0;
            bool enabled = bytes[40] != 0;
            config = new AudioSourceConfig(
                volume,
                pitch,
                spatialBlend,
                minDistance,
                maxDistance,
                clipId,
                clipDuration,
                priority,
                looping,
                playOnAwake,
                mute,
                enabled);
            return true;
        }

        private bool _hasManagedAudioListener;

        // The world renders every clip at its output sample rate, so a clip
        // loaded at another rate has to be resampled before it plays. The
        // bridge renders at the world's default output rate and never opens
        // an audio device, so it declares that rate itself; without it the
        // clip's frames are consumed at the output rate and a clip plays
        // (output rate / clip rate) times too fast and finishes immediately.
        private const uint AudioOutputSampleRate = 44100;

        private uint GetTransportSampleRate()
        {
            if (_isDisposed || _runtimeHandle == 0)
            {
                return AudioOutputSampleRate;
            }

            uint rate = RuntimeInterop.unitas_runtime_audio_get_device_sample_rate(_runtimeHandle);
            return rate == 0U ? AudioOutputSampleRate : rate;
        }

        private bool _audioOutputSampleRateDeclared;

        private void DeclareAudioOutputSampleRate()
        {
            if (_audioOutputSampleRateDeclared || _isDisposed || _runtimeHandle == 0)
            {
                return;
            }

            _audioOutputSampleRateDeclared = true;
            uint transportRate = RuntimeInterop.unitas_runtime_audio_get_device_sample_rate(_runtimeHandle);
            if (transportRate != 0U && transportRate != AudioOutputSampleRate)
            {
                return;
            }
            RuntimeInterop.unitas_runtime_audio_set_device_sample_rate(_runtimeHandle, AudioOutputSampleRate);
        }

        private void SyncAudioBeforeTick()
        {
            if (_isDisposed || _runtimeHandle == 0)
            {
                return;
            }

            // The output rate is declared before the frame that mixes, not
            // after it: the runtime renders the first frame's sample budget
            // inside the tick, so a clip that is still at its own rate is
            // consumed at the output rate and finishes before it is heard.
            DeclareAudioOutputSampleRate();

            // The listener pause is the gameplay pause: it silences the
            // sources that are not pause-exempt and leaves their reason
            // inspectable. The application pause is the host's own contract
            // (SetPaused) and mutes the whole mix, so the listener never
            // drives it.
            //
            // The gameplay pause mirrors the same managed flag, so it is
            // pushed every tick: a change that reached the runtime through
            // the provider can land on another runtime, and only the host's
            // own handle keeps the two flags consistent.
            RuntimeInterop.unitas_runtime_audio_set_gameplay_paused(_runtimeHandle, AudioListener.pause ? 1U : 0U);

            // The listener volume scales the whole output. It is pushed every
            // tick, like the gameplay pause, so a volume that was set before
            // this runtime existed still reaches the mix.
            RuntimeInterop.unitas_runtime_audio_set_master_volume(_runtimeHandle, AudioListener.volume);

            bool foundListener = false;
            AudioListener[] listeners = UnityEngine.Object.FindObjectsOfType<AudioListener>();
            for (int index = 0; index < listeners.Length; index++)
            {
                AudioListener listener = listeners[index];
                if (listener != null && listener.isActiveAndEnabled)
                {
                    Vector3 pos = listener.transform.position;
                    Vector3 fwd = listener.forward;
                    RuntimeInterop.unitas_runtime_audio_set_listener(_runtimeHandle, pos.x, pos.y, pos.z, fwd.x, fwd.y, fwd.z);
                    foundListener = true;
                    _hasManagedAudioListener = true;
                    break;
                }
            }

            if (!foundListener && _hasManagedAudioListener)
            {
                RuntimeInterop.unitas_runtime_audio_clear_listener(_runtimeHandle);
            }

            SyncAudioSourceTransforms();
        }

        private void ApplySceneAudioSourceComponent(ulong entity, GameObject owner)
        {
            ulong nativeEntity = entity;
            bool hasParsed = _sceneAudioSources.TryGetValue(entity, out SceneAudioSourceMetadata parsed);
            if (!TryGetAudioSourceConfig(nativeEntity, out AudioSourceConfig audioConfig))
            {
                if (!hasParsed)
                {
                    return;
                }

                if (_alignSceneEntityBase && TryGetAudioSourceConfig(entity + 1UL, out audioConfig))
                {
                    nativeEntity = entity + 1UL;
                }
                else
                {
                    audioConfig = parsed.ToAudioSourceConfig();
                }
            }

            AudioSource audioSource = owner.GetComponent<AudioSource>() ?? owner.AddComponent<AudioSource>();
            string clipName = hasParsed && !string.IsNullOrEmpty(parsed.ClipName)
                ? parsed.ClipName
                : "SceneAudioClip";
            AudioClip? loadedClip = null;
            // "scene" binds the clip the runtime imported for the serialized
            // reference; "path" re-loads the asset and registers a second copy;
            // "music" streams the asset through the music ABI.
            string binding = "none";
            ulong musicStreamId = 0UL;
            if (hasParsed
                && !string.IsNullOrEmpty(parsed.ClipPath)
                && ReadClipLoadType(parsed.ClipPath) == 2)
            {
                ulong streamId = LoadMusicStream(parsed.ClipPath);
                if (streamId != 0UL)
                {
                    binding = "music";
                    musicStreamId = streamId;
                    RuntimeInterop.unitas_runtime_audio_set_music(_runtimeHandle, nativeEntity, streamId);
                    loadedClip = CreateStreamedClip(clipName, streamId);
                }
            }

            if (binding == "none" && audioConfig.ClipId != 0UL)
            {
                binding = "scene";
                if (TryGetAudioClipInfo(audioConfig.ClipId, out uint channels, out uint sampleRate, out ulong _, out double durationSeconds))
                {
                    loadedClip = new AudioClip(clipName, (float)durationSeconds, (int)channels, (int)sampleRate, audioConfig.ClipId);
                }
                else
                {
                    loadedClip = new AudioClip(clipName, (float)audioConfig.ClipDuration, 1, 44100, audioConfig.ClipId);
                }
            }
            else if (binding == "none" && hasParsed && !string.IsNullOrEmpty(parsed.ClipPath))
            {
                binding = "path";
                loadedClip = LoadClip(parsed.ClipPath);
                if (loadedClip != null && loadedClip.NativeClipId != 0UL)
                {
                    audioConfig = new AudioSourceConfig(
                        audioConfig.Volume,
                        audioConfig.Pitch,
                        audioConfig.SpatialBlend,
                        audioConfig.MinDistance,
                        audioConfig.MaxDistance,
                        loadedClip.NativeClipId,
                        loadedClip.length,
                        audioConfig.Priority,
                        audioConfig.Looping,
                        audioConfig.PlayOnAwake,
                        audioConfig.Mute,
                        audioConfig.Enabled);
                }
            }

            audioSource.ApplyNativeConfig(nativeEntity, audioConfig, loadedClip);
            if (binding == "music")
            {
                Debug.Log($"[scene-audio] source={owner.name} clip={clipName} binding=music load=streaming native_stream_id={musicStreamId} entity={nativeEntity}");
            }
            else if (loadedClip != null && loadedClip.NativeClipId != 0UL)
            {
                Debug.Log($"[scene-audio] source={owner.name} clip={loadedClip.name} binding={binding} native_clip_id={loadedClip.NativeClipId} samples={loadedClip.samples} channels={loadedClip.channels} sample_rate={loadedClip.frequency} entity={nativeEntity}");
            }
            ApplySceneAudioMixerGroup(audioSource, owner, parsed, hasParsed);
        }

        private static void ApplySceneAudioMixerGroup(AudioSource audioSource, GameObject owner, SceneAudioSourceMetadata parsed, bool hasParsed)
        {
            if (!hasParsed || string.IsNullOrEmpty(parsed.MixerGroupFileId))
            {
                return;
            }

            if (string.IsNullOrEmpty(parsed.MixerPath))
            {
                Debug.Log($"[scene-audio] source={owner.name} mixer_group={parsed.MixerGroupFileId} binding=failed reason=mixer-asset-unresolved");
                return;
            }

            string? groupName = ResolveMixerGroupName(parsed.MixerPath, parsed.MixerGroupFileId);
            if (groupName == null)
            {
                Debug.Log($"[scene-audio] source={owner.name} mixer_group={parsed.MixerGroupFileId} binding=failed reason=group-not-in-mixer");
                return;
            }

            AudioMixer? mixer = AudioMixer.Load(parsed.MixerPath);
            AudioMixerGroup[] groups = mixer?.FindMatchingGroups(groupName) ?? Array.Empty<AudioMixerGroup>();
            if (groups.Length == 0)
            {
                Debug.Log($"[scene-audio] source={owner.name} mixer_group={groupName} binding=failed reason=mixer-load-failed");
                return;
            }

            audioSource.outputAudioMixerGroup = groups[0];
            Debug.Log($"[scene-audio] source={owner.name} mixer_group={groupName} binding=scene");
        }

        /// <summary>
        /// Maps a serialized mixer group fileID to the group name in the mixer
        /// asset: the `--- !u!243 &<fileID>` document header carries the fileID
        /// and the document's m_Name carries the group.
        /// </summary>
        private static string? ResolveMixerGroupName(string mixerPath, string groupFileId)
        {
            try
            {
                if (!File.Exists(mixerPath))
                {
                    return null;
                }

                bool inTargetDocument = false;
                foreach (string line in File.ReadLines(mixerPath))
                {
                    if (line.StartsWith("---", StringComparison.Ordinal))
                    {
                        int anchor = line.LastIndexOf('&');
                        inTargetDocument = anchor >= 0
                            && string.Equals(line.Substring(anchor + 1).Trim(), groupFileId, StringComparison.Ordinal);
                        continue;
                    }

                    string trimmed = line.TrimStart();
                    if (inTargetDocument && trimmed.StartsWith("m_Name:", StringComparison.Ordinal))
                    {
                        string name = trimmed.Substring("m_Name:".Length).Trim();
                        return name.Length > 0 ? name : null;
                    }
                }
            }
            catch (IOException)
            {
                return null;
            }
            catch (UnauthorizedAccessException)
            {
                return null;
            }

            return null;
        }

        /// <summary>
        /// Reads the `loadType` the clip's `.meta` declares under its
        /// `AudioImporter:` section: 0 decompress on load, 1 compressed in
        /// memory, 2 streaming. Anything missing or unusual reads as 0, so a
        /// clip without a readable meta keeps the resident-clip route.
        /// </summary>
        private static int ReadClipLoadType(string clipPath)
        {
            if (string.IsNullOrEmpty(clipPath))
            {
                return 0;
            }

            string[] lines;
            try
            {
                lines = File.ReadAllLines(clipPath + ".meta");
            }
            catch (IOException)
            {
                return 0;
            }
            catch (UnauthorizedAccessException)
            {
                return 0;
            }

            bool insideImporter = false;
            for (int index = 0; index < lines.Length; index++)
            {
                string line = lines[index];
                string trimmed = line.Trim();
                if (trimmed.Length == 0)
                {
                    continue;
                }

                if (trimmed.Length == line.Length)
                {
                    insideImporter = trimmed == "AudioImporter:";
                    continue;
                }

                if (!insideImporter || !trimmed.StartsWith("loadType:", StringComparison.Ordinal))
                {
                    continue;
                }

                string value = trimmed.Substring("loadType:".Length).Trim();
                return int.TryParse(value, NumberStyles.Integer, CultureInfo.InvariantCulture, out int loadType)
                    ? loadType
                    : 0;
            }

            return 0;
        }

        private readonly struct SceneAudioSourceMetadata
        {
            public SceneAudioSourceMetadata(
                string clipGuid,
                string clipPath,
                string clipName,
                string mixerPath,
                string mixerGroupFileId,
                float volume,
                float pitch,
                float spatialBlend,
                float minDistance,
                float maxDistance,
                int priority,
                bool looping,
                bool playOnAwake,
                bool mute,
                bool enabled)
            {
                ClipGuid = clipGuid;
                ClipPath = clipPath;
                ClipName = clipName;
                MixerPath = mixerPath;
                MixerGroupFileId = mixerGroupFileId;
                Volume = volume;
                Pitch = pitch;
                SpatialBlend = spatialBlend;
                MinDistance = minDistance;
                MaxDistance = maxDistance;
                Priority = priority;
                Looping = looping;
                PlayOnAwake = playOnAwake;
                Mute = mute;
                Enabled = enabled;
            }

            public string ClipGuid { get; }

            public string ClipPath { get; }

            public string ClipName { get; }

            public string MixerPath { get; }

            public string MixerGroupFileId { get; }

            public float Volume { get; }

            public float Pitch { get; }

            public float SpatialBlend { get; }

            public float MinDistance { get; }

            public float MaxDistance { get; }

            public int Priority { get; }

            public bool Looping { get; }

            public bool PlayOnAwake { get; }

            public bool Mute { get; }

            public bool Enabled { get; }

            public AudioSourceConfig ToAudioSourceConfig()
            {
                return new AudioSourceConfig(
                    Volume,
                    Pitch,
                    SpatialBlend,
                    MinDistance,
                    MaxDistance,
                    0UL,
                    0.0,
                    Priority,
                    Looping,
                    PlayOnAwake,
                    Mute,
                    Enabled);
            }
        }
    }

    public static partial class RuntimeInterop
    {
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_play_scheduled(ulong handle, ulong entity, uint oneShot, ulong startSample);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_play_delayed(ulong handle, ulong entity, uint oneShot, double delaySeconds);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern double unitas_runtime_audio_dsp_time(ulong handle);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_device_sample_rate(ulong handle, uint sampleRate);
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern uint unitas_runtime_audio_get_device_sample_rate(ulong handle);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_mixer_load(ulong handle, ulong pathPtr, ulong pathLen);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_mixer_transition_to_snapshot(ulong handle, ulong namePtr, ulong nameLen, float seconds);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_mixer_set_float(ulong handle, ulong namePtr, ulong nameLen, float value);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_mixer_get_float(ulong handle, ulong namePtr, ulong nameLen, ulong outValue);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_output_group(ulong handle, ulong entity, ulong groupPathPtr, ulong groupPathLen);
    }
}
