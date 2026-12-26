using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_audio_create(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_destroy(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_play(ulong handle, ulong entity, uint oneShot);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_pause(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_unpause(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_stop(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_volume(ulong handle, ulong entity, float volume);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_master_volume(ulong handle, float volume);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_pitch(ulong handle, ulong entity, float pitch);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_mute(ulong handle, ulong entity, uint mute);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_loop(ulong handle, ulong entity, uint looping);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_priority(ulong handle, ulong entity, uint priority);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_spatial_blend(ulong handle, ulong entity, float blend);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_min_max_distance(ulong handle, ulong entity, float minDistance, float maxDistance);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_time(ulong handle, ulong entity, double time);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_clip(ulong handle, ulong entity, ulong clipId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_custom_duration(ulong handle, ulong entity, double duration);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_position(ulong handle, ulong entity, float x, float y, float z);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_group(ulong handle, ulong entity, uint group);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_group(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_audio_load_music(ulong handle, ulong address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_audio_load_music_bytes(ulong handle, ulong address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_audio_pending_stream_count(ulong handle);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_audio_pending_stream_entity(ulong handle, ulong index);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_pending_stream_name(ulong handle, ulong index, ulong outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_music(ulong handle, ulong entity, ulong stream);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_get_music_info(ulong handle, ulong stream, ulong outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_state(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern double unitas_runtime_audio_time(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_silence_reason(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_listener(ulong handle, float x, float y, float z, float fx, float fy, float fz);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_clear_listener(ulong handle);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_paused(ulong handle, uint paused);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_gameplay_paused(ulong handle, uint paused);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_audio_mix(ulong handle, ulong frames, ulong outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_audio_load_clip(ulong handle, ulong address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_audio_register_clip_samples(ulong handle, uint channels, uint sampleRate, ulong frameCount, ulong inBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_clip_info(ulong handle, ulong clipId, ulong outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_source_config(ulong handle, ulong entity, ulong outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_low_pass_filter(ulong handle, ulong entity, uint enabled, float cutoffHz, float resonanceQ);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_high_pass_filter(ulong handle, ulong entity, uint enabled, float cutoffHz, float resonanceQ);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_echo_filter(ulong handle, ulong entity, uint enabled, float delaySeconds, float dryDb, float feedbackDb, float wetDb);
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_distortion_filter(ulong handle, ulong entity, uint enabled, float distortionLevel);
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_reverb_filter(ulong handle, ulong entity, uint enabled, float roomSize, float damping, float wetLevel, float dryLevel);
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_set_chorus_filter(ulong handle, ulong entity, uint enabled, float delayMs, float depth, float rateHz, float feedback, float dryLevel, float wetLevel);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_audio_clear_filters(ulong handle, ulong entity);

        private static readonly RuntimeAudioHost AudioHostInstance = CreateAudioHost();

        private static RuntimeAudioHost CreateAudioHost()
        {
            RuntimeAudioHost host = new RuntimeAudioHost();
            UnityEngine.AudioListener.RegisterDefaultProviderFactory(() => host.HasActiveRuntime ? host : null);
            UnityEngine.AudioSettings.RegisterDefaultDeviceProviderFactory(() => host.HasActiveRuntime ? host : null);
            return host;
        }

        public static void AttachAudioListenerHost(ulong runtime)
        {
            AudioHostInstance.Attach(runtime);
        }

        public static void DetachAudioListenerHost(ulong runtime)
        {
            AudioHostInstance.Detach(runtime);
        }

        public static ulong ActiveAudioListenerRuntime => AudioHostInstance.CurrentRuntime;

        private sealed class RuntimeAudioHost : UnityEngine.IAudioListenerProvider, UnityEngine.IAudioDeviceProvider
        {
            private ulong _liveRuntime;

            private ulong EffectiveRuntime => _liveRuntime != 0UL ? _liveRuntime : PlayerLoopRuntime;

            internal ulong CurrentRuntime => EffectiveRuntime;

            internal bool HasActiveRuntime => EffectiveRuntime != 0UL;

            public void Attach(ulong runtime)
            {
                _liveRuntime = runtime;
            }

            public void Detach(ulong runtime)
            {
                if (_liveRuntime == runtime)
                {
                    _liveRuntime = 0UL;
                }
            }

            public void SetGameplayPaused(bool paused)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL)
                {
                    return;
                }

                unitas_runtime_audio_set_gameplay_paused(runtime, paused ? 1U : 0U);
            }

            public void SetMasterVolume(float volume)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL)
                {
                    return;
                }

                unitas_runtime_audio_set_master_volume(runtime, volume);
            }

            public double GetDspTime()
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL)
                {
                    return 0.0;
                }

                double time = unitas_runtime_audio_dsp_time(runtime);
                return double.IsNaN(time) || time < 0.0 ? 0.0 : time;
            }

            public uint GetOutputSampleRate()
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL)
                {
                    return 0U;
                }

                return unitas_runtime_audio_get_device_sample_rate(runtime);
            }
        }
    }
}
