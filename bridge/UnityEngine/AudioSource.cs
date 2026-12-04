using System;
using UnityEngine.Audio;

namespace UnityEngine
{
    public enum AudioSourceState
    {
        Scheduled = 0,
        Loading = 1,
        Playing = 2,
        Paused = 3,
        Virtualized = 4,
        Stopped = 5,
        Completed = 6,
        Failed = 7,
    }

    public enum AudioSilenceReason
    {
        None = -1,
        ZeroVolume = 0,
        Muted = 1,
        Paused = 2,
        Virtualized = 3,
        OutOfRange = 4,
        NoListener = 5,
        UnsupportedClip = 6,
        Stopped = 7,
        Completed = 8,
        GameplayPaused = 9,
    }

    public readonly struct AudioSourceConfig
    {
        public AudioSourceConfig(
            float volume,
            float pitch,
            float spatialBlend,
            float minDistance,
            float maxDistance,
            ulong clipId,
            double clipDuration,
            int priority,
            bool looping,
            bool playOnAwake,
            bool mute,
            bool enabled)
        {
            Volume = volume;
            Pitch = pitch;
            SpatialBlend = spatialBlend;
            MinDistance = minDistance;
            MaxDistance = maxDistance;
            ClipId = clipId;
            ClipDuration = clipDuration;
            Priority = priority;
            Looping = looping;
            PlayOnAwake = playOnAwake;
            Mute = mute;
            Enabled = enabled;
        }

        public float Volume { get; }

        public float Pitch { get; }

        public float SpatialBlend { get; }

        public float MinDistance { get; }

        public float MaxDistance { get; }

        public ulong ClipId { get; }

        public double ClipDuration { get; }

        public int Priority { get; }

        public bool Looping { get; }

        public bool PlayOnAwake { get; }

        public bool Mute { get; }

        public bool Enabled { get; }
    }

    public interface IAudioProvider
    {
        ulong CreateSource(ulong entityId);

        void DestroySource(ulong entityId);

        void Play(ulong entityId, bool oneShot);

        void PlayScheduled(ulong entityId, double dspTime);

        void PlayDelayed(ulong entityId, float delaySeconds);

        double GetDspTime();

        void Pause(ulong entityId);

        void UnPause(ulong entityId);

        void Stop(ulong entityId);

        void SetVolume(ulong entityId, float volume);

        void SetPitch(ulong entityId, float pitch);

        void SetMute(ulong entityId, bool mute);

        void SetLoop(ulong entityId, bool loop);

        void SetPriority(ulong entityId, int priority);

        void SetSpatialBlend(ulong entityId, float spatialBlend);

        void SetMinMaxDistance(ulong entityId, float minDistance, float maxDistance);

        void SetTime(ulong entityId, double time);

        void SetClip(ulong entityId, ulong clipId, double fallbackDuration);

        void SetPosition(ulong entityId, Vector3 position);

        AudioSourceState GetState(ulong entityId);

        double GetTime(ulong entityId);

        AudioSilenceReason GetSilenceReason(ulong entityId);

        AudioClip CreateClip(string name, int lengthSamples, int channels, int frequency);

        AudioClip? LoadClip(string path);

        void SetLowPassFilter(ulong entityId, bool enabled, float cutoffFrequency, float resonanceQ);

        void SetHighPassFilter(ulong entityId, bool enabled, float cutoffFrequency, float resonanceQ);

        void SetEchoFilter(
            ulong entityId,
            bool enabled,
            float delaySeconds,
            float dryLevel,
            float feedback,
            float wetLevel);

        void SetDistortionFilter(ulong entityId, bool enabled, float distortionLevel);

        void SetReverbFilter(
            ulong entityId,
            bool enabled,
            float roomSize,
            float damping,
            float wetLevel,
            float dryLevel);

        void SetChorusFilter(
            ulong entityId,
            bool enabled,
            float delay,
            float depth,
            float rate,
            float feedback,
            float dryLevel,
            float wetLevel);
    }

    public sealed class AudioSource : Behaviour
    {
        private AudioClip? _clip;
        private float _volume = 1.0f;
        private float _pitch = 1.0f;
        private bool _mute;
        private bool _loop;
        private bool _playOnAwake = true;
        private int _priority = 128;
        private float _spatialBlend;
        private float _minDistance = 1.0f;
        private float _maxDistance = 500.0f;
        private float _time;
        private ulong _nativeEntityId;
        private AudioSourceState _localState = AudioSourceState.Stopped;
        private AudioMixerGroup? _outputAudioMixerGroup;
        private string _outputGroupPath = string.Empty;

        public static IAudioProvider? Provider { get; set; }

        public static double dspTime
        {
            get
            {
                IAudioProvider? provider = Provider;
                return provider != null ? provider.GetDspTime() : 0.0;
            }
        }

        public AudioClip? clip
        {
            get => _clip;
            set
            {
                _clip = value;
                IAudioProvider? provider = Provider;
                if (provider != null)
                {
                    ulong entityId = EnsureNativeEntityId();
                    if (entityId != 0UL && !IsStreamBackedClip(value))
                    {
                        provider.SetClip(entityId, value?.NativeClipId ?? 0UL, value?.length ?? 0.0);
                    }
                }
            }
        }

        public float volume
        {
            get => _volume;
            set
            {
                _volume = Math.Clamp(value, 0f, 1f);
                IAudioProvider? provider = Provider;
                if (provider != null)
                {
                    ulong entityId = EnsureNativeEntityId();
                    if (entityId != 0UL)
                    {
                        provider.SetVolume(entityId, _volume);
                    }
                }
            }
        }

        public float pitch
        {
            get => _pitch;
            set
            {
                _pitch = value;
                IAudioProvider? provider = Provider;
                if (provider != null)
                {
                    ulong entityId = EnsureNativeEntityId();
                    if (entityId != 0UL)
                    {
                        provider.SetPitch(entityId, _pitch);
                    }
                }
            }
        }

        public bool mute
        {
            get => _mute;
            set
            {
                _mute = value;
                IAudioProvider? provider = Provider;
                if (provider != null)
                {
                    ulong entityId = EnsureNativeEntityId();
                    if (entityId != 0UL)
                    {
                        provider.SetMute(entityId, _mute);
                    }
                }
            }
        }

        public bool loop
        {
            get => _loop;
            set
            {
                _loop = value;
                IAudioProvider? provider = Provider;
                if (provider != null)
                {
                    ulong entityId = EnsureNativeEntityId();
                    if (entityId != 0UL)
                    {
                        provider.SetLoop(entityId, _loop);
                    }
                }
            }
        }

        public bool playOnAwake
        {
            get => _playOnAwake;
            set => _playOnAwake = value;
        }

        public int priority
        {
            get => _priority;
            set
            {
                _priority = Math.Clamp(value, 0, 255);
                IAudioProvider? provider = Provider;
                if (provider != null)
                {
                    ulong entityId = EnsureNativeEntityId();
                    if (entityId != 0UL)
                    {
                        provider.SetPriority(entityId, _priority);
                    }
                }
            }
        }

        public float spatialBlend
        {
            get => _spatialBlend;
            set
            {
                _spatialBlend = Math.Clamp(value, 0f, 1f);
                IAudioProvider? provider = Provider;
                if (provider != null)
                {
                    ulong entityId = EnsureNativeEntityId();
                    if (entityId != 0UL)
                    {
                        provider.SetSpatialBlend(entityId, _spatialBlend);
                    }
                }
            }
        }

        public float minDistance
        {
            get => _minDistance;
            set
            {
                _minDistance = Math.Max(0f, value);
                if (_maxDistance < _minDistance)
                {
                    _maxDistance = _minDistance;
                }
                IAudioProvider? provider = Provider;
                if (provider != null)
                {
                    ulong entityId = EnsureNativeEntityId();
                    if (entityId != 0UL)
                    {
                        provider.SetMinMaxDistance(entityId, _minDistance, _maxDistance);
                    }
                }
            }
        }

        public float maxDistance
        {
            get => _maxDistance;
            set
            {
                _maxDistance = Math.Max(_minDistance, Math.Max(0f, value));
                IAudioProvider? provider = Provider;
                if (provider != null)
                {
                    ulong entityId = EnsureNativeEntityId();
                    if (entityId != 0UL)
                    {
                        provider.SetMinMaxDistance(entityId, _minDistance, _maxDistance);
                    }
                }
            }
        }

        public float time
        {
            get => Provider != null && TryGetEntityId(out ulong id) ? (float)Provider.GetTime(id) : _time;
            set
            {
                _time = Math.Max(0f, value);
                IAudioProvider? provider = Provider;
                if (provider != null)
                {
                    ulong entityId = EnsureNativeEntityId();
                    if (entityId != 0UL)
                    {
                        provider.SetTime(entityId, _time);
                    }
                }
            }
        }

        public bool isPlaying
        {
            get
            {
                AudioSourceState currentState = state;
                return currentState == AudioSourceState.Playing || currentState == AudioSourceState.Virtualized;
            }
        }

        public AudioSourceState state => Provider != null && TryGetEntityId(out ulong id) ? Provider.GetState(id) : _localState;

        /// <summary>Mixer group this source is routed through; null routes it to the default graph.</summary>
        public AudioMixerGroup? outputAudioMixerGroup
        {
            get => _outputAudioMixerGroup;
            set
            {
                _outputAudioMixerGroup = value;
                _outputGroupPath = value?.path ?? string.Empty;
                IAudioMixerProvider? mixerProvider = AudioMixer.Provider;
                if (mixerProvider == null)
                {
                    return;
                }

                ulong entityId = EnsureNativeEntityId();
                if (entityId != 0UL)
                {
                    mixerProvider.SetOutputGroup(entityId, _outputGroupPath);
                }
            }
        }

        public AudioSilenceReason silenceReason => Provider != null && TryGetEntityId(out ulong id)
            ? Provider.GetSilenceReason(id)
            : (_mute ? AudioSilenceReason.Muted : (_volume <= 0f ? AudioSilenceReason.ZeroVolume : AudioSilenceReason.Stopped));

        /// <summary>
        /// Fills the array with the newest samples of the post-mix output this
        /// source hears.
        /// </summary>
        /// <param name="array">The array the samples are written into.</param>
        /// <param name="channel">The channel the samples are read from.</param>
        public void GetOutputData(float[] array, int channel)
        {
            if (array == null)
            {
                throw new ArgumentNullException(nameof(array));
            }
            IAudioAnalysisProvider? provider = AudioSettings.Provider;
            if (provider == null)
            {
                return;
            }
            ulong entityId = TryGetEntityId(out ulong id) ? id : 0UL;
            provider.GetOutputData(array, channel, entityId);
        }

        /// <summary>
        /// Fills the array with the magnitude spectrum of the post-mix output
        /// this source hears.
        /// </summary>
        /// <param name="array">The array the spectrum is written into.</param>
        /// <param name="channel">The channel the samples are read from.</param>
        /// <param name="window">The window the samples are scaled with.</param>
        public void GetSpectrumData(float[] array, int channel, FFTWindow window)
        {
            if (array == null)
            {
                throw new ArgumentNullException(nameof(array));
            }
            IAudioAnalysisProvider? provider = AudioSettings.Provider;
            if (provider == null)
            {
                return;
            }
            ulong entityId = TryGetEntityId(out ulong id) ? id : 0UL;
            provider.GetSpectrumData(array, channel, window, entityId);
        }

        public void Play()
        {
            if (!isActiveAndEnabled)
            {
                return;
            }

            IAudioProvider? provider = Provider;
            if (provider != null)
            {
                ulong entityId = EnsureNativeEntityId();
                if (entityId != 0UL)
                {
                    if (gameObject != null && !gameObject.IsDestroyed)
                    {
                        provider.SetPosition(entityId, transform.position);
                    }
                    if (_clip != null && !IsStreamBackedClip(_clip))
                    {
                        provider.SetClip(entityId, _clip.NativeClipId, _clip.length);
                    }
                    provider.Play(entityId, false);
                }
            }

            _localState = AudioSourceState.Playing;
        }

        public static void PlayClipAtPoint(AudioClip? clip, Vector3 position, float volume = 1.0f)
        {
            if (clip == null)
            {
                return;
            }

            GameObject temp = new GameObject("One shot audio");
            temp.transform.position = position;
            AudioSource source = temp.AddComponent<AudioSource>();
            source.playOnAwake = false;
            source.spatialBlend = 1.0f;
            source.volume = Math.Clamp(volume, 0f, 1f);
            source.clip = clip;
            source.Play();
            float lifetime = clip.length;
            float pitchAbs = Math.Abs(source.pitch);
            if (pitchAbs > 1e-6f)
            {
                lifetime /= pitchAbs;
            }

            Object.Destroy(temp, Math.Max(0f, lifetime));
        }

        public void PlayOneShot(AudioClip clip, float volumeScale = 1.0f)
        {
            if (clip == null || !isActiveAndEnabled)
            {
                return;
            }

            float scaledVolume = Math.Clamp(_volume * Math.Max(0f, volumeScale), 0f, 1f);
            IAudioProvider? provider = Provider;
            if (provider != null)
            {
                ulong entityId = EnsureNativeEntityId();
                if (entityId != 0UL)
                {
                    if (gameObject != null && !gameObject.IsDestroyed)
                    {
                        provider.SetPosition(entityId, transform.position);
                    }
                    if (!IsStreamBackedClip(clip))
                    {
                        provider.SetClip(entityId, clip.NativeClipId, clip.length);
                    }
                    if (Math.Abs(volumeScale - 1.0f) > 1e-6f)
                    {
                        provider.SetVolume(entityId, scaledVolume);
                    }
                    provider.Play(entityId, true);
                }
            }

            if (_clip == null)
            {
                _clip = clip;
            }

            _localState = AudioSourceState.Playing;
        }

        public void PlayScheduled(double dspTime)
        {
            if (!isActiveAndEnabled)
            {
                return;
            }

            IAudioProvider? provider = Provider;
            if (provider != null)
            {
                ulong entityId = EnsureNativeEntityId();
                if (entityId != 0UL)
                {
                    if (gameObject != null && !gameObject.IsDestroyed)
                    {
                        provider.SetPosition(entityId, transform.position);
                    }
                    if (_clip != null && !IsStreamBackedClip(_clip))
                    {
                        provider.SetClip(entityId, _clip.NativeClipId, _clip.length);
                    }
                    provider.PlayScheduled(entityId, dspTime);
                }
            }

            _localState = AudioSourceState.Scheduled;
        }

        public void PlayDelayed(float seconds)
        {
            if (!isActiveAndEnabled)
            {
                return;
            }

            IAudioProvider? provider = Provider;
            if (provider != null)
            {
                ulong entityId = EnsureNativeEntityId();
                if (entityId != 0UL)
                {
                    if (gameObject != null && !gameObject.IsDestroyed)
                    {
                        provider.SetPosition(entityId, transform.position);
                    }
                    if (_clip != null && !IsStreamBackedClip(_clip))
                    {
                        provider.SetClip(entityId, _clip.NativeClipId, _clip.length);
                    }
                    provider.PlayDelayed(entityId, seconds);
                }
            }

            _localState = AudioSourceState.Scheduled;
        }

        public void Pause()
        {
            IAudioProvider? provider = Provider;
            if (provider != null)
            {
                ulong entityId = EnsureNativeEntityId();
                if (entityId != 0UL)
                {
                    provider.Pause(entityId);
                }
            }

            _localState = AudioSourceState.Paused;
        }

        public void UnPause()
        {
            IAudioProvider? provider = Provider;
            if (provider != null)
            {
                ulong entityId = EnsureNativeEntityId();
                if (entityId != 0UL)
                {
                    provider.UnPause(entityId);
                }
            }

            _localState = AudioSourceState.Playing;
        }

        public void Stop()
        {
            IAudioProvider? provider = Provider;
            if (provider != null)
            {
                ulong entityId = EnsureNativeEntityId();
                if (entityId != 0UL)
                {
                    provider.Stop(entityId);
                }
            }

            _localState = AudioSourceState.Stopped;
            _time = 0f;
        }

        internal override void OnEnabledChanged(bool isEnabled)
        {
            if (!isEnabled)
            {
                Stop();
            }
        }

        internal void OnComponentDestroyed()
        {
            IAudioProvider? provider = Provider;
            if (provider != null && TryGetEntityId(out ulong entityId) && entityId != 0UL)
            {
                provider.Stop(entityId);
                provider.DestroySource(entityId);
            }

            _localState = AudioSourceState.Stopped;
            _time = 0f;
        }

        internal void ApplyNativeConfig(ulong entityId, AudioSourceConfig config, AudioClip? nativeClip)
        {
            _nativeEntityId = entityId;
            _volume = Math.Clamp(config.Volume, 0f, 1f);
            _pitch = config.Pitch;
            _spatialBlend = Math.Clamp(config.SpatialBlend, 0f, 1f);
            _minDistance = Math.Max(0f, config.MinDistance);
            _maxDistance = Math.Max(_minDistance, Math.Max(0f, config.MaxDistance));
            _priority = Math.Clamp(config.Priority, 0, 255);
            _loop = config.Looping;
            _playOnAwake = config.PlayOnAwake;
            _mute = config.Mute;
            enabled = config.Enabled;
            _clip = nativeClip;
        }

        // A stream-backed clip is the metadata placeholder of a track the
        // runtime streams: the native source already holds that stream, so
        // binding the placeholder as a resident clip would clear the music
        // binding and reset the playback position.
        private static bool IsStreamBackedClip(AudioClip? clip)
        {
            return clip != null && clip.IsStreamBacked;
        }

        // The native source identity is the id the runtime allocated for the
        // source itself (scene materialisation or CreateSource(0) below) —
        // never the GameObject's entity, which belongs to the scene world.
        internal bool TryGetEntityId(out ulong entityId)
        {
            entityId = _nativeEntityId;
            return entityId != 0UL;
        }

        internal ulong EnsureNativeEntityId()
        {
            if (_nativeEntityId != 0UL)
            {
                ApplySiblingFilters(_nativeEntityId);
                return _nativeEntityId;
            }

            GameObject? owner = gameObject;
            IAudioProvider? provider = Provider;
            if (provider == null)
            {
                return 0UL;
            }

            // 0 asks the runtime to allocate a dedicated source entity instead
            // of borrowing the GameObject's identity.
            _nativeEntityId = provider.CreateSource(0);

            if (_nativeEntityId != 0UL)
            {
                provider.SetVolume(_nativeEntityId, _volume);
                provider.SetPitch(_nativeEntityId, _pitch);
                provider.SetMute(_nativeEntityId, _mute);
                provider.SetLoop(_nativeEntityId, _loop);
                provider.SetPriority(_nativeEntityId, _priority);
                provider.SetSpatialBlend(_nativeEntityId, _spatialBlend);
                provider.SetMinMaxDistance(_nativeEntityId, _minDistance, _maxDistance);
                if (_clip != null && !IsStreamBackedClip(_clip))
                {
                    provider.SetClip(_nativeEntityId, _clip.NativeClipId, _clip.length);
                }
                if (owner != null && !owner.IsDestroyed)
                {
                    provider.SetPosition(_nativeEntityId, owner.transform.position);
                }
                ApplySiblingFilters(_nativeEntityId);
                if (_outputGroupPath.Length > 0)
                {
                    AudioMixer.Provider?.SetOutputGroup(_nativeEntityId, _outputGroupPath);
                }
            }

            return _nativeEntityId;
        }

        private void ApplySiblingFilters(ulong entityId)
        {
            IAudioProvider? provider = Provider;
            if (provider == null)
            {
                return;
            }
            GameObject? owner = gameObject;
            if (owner == null || owner.IsDestroyed)
            {
                return;
            }
            AudioLowPassFilter? lowPass = owner.GetComponent<AudioLowPassFilter>();
            if (lowPass != null)
            {
                provider.SetLowPassFilter(
                    entityId,
                    lowPass.enabled,
                    lowPass.cutoffFrequency,
                    lowPass.lowpassResonanceQ);
            }
            AudioHighPassFilter? highPass = owner.GetComponent<AudioHighPassFilter>();
            if (highPass != null)
            {
                provider.SetHighPassFilter(
                    entityId,
                    highPass.enabled,
                    highPass.cutoffFrequency,
                    highPass.highpassResonanceQ);
            }
            AudioEchoFilter? echo = owner.GetComponent<AudioEchoFilter>();
            if (echo != null)
            {
                provider.SetEchoFilter(
                    entityId,
                    echo.enabled,
                    echo.echoDelay,
                    echo.echoDryLevel,
                    echo.echoFeedback,
                    echo.echoWetLevel);
            }
            AudioDistortionFilter? distortion = owner.GetComponent<AudioDistortionFilter>();
            if (distortion != null)
            {
                provider.SetDistortionFilter(
                    entityId,
                    distortion.enabled,
                    distortion.distortionLevel);
            }
            AudioReverbFilter? reverb = owner.GetComponent<AudioReverbFilter>();
            if (reverb != null)
            {
                provider.SetReverbFilter(
                    entityId,
                    reverb.enabled,
                    reverb.roomSize,
                    reverb.damping,
                    reverb.wetLevel,
                    reverb.dryLevel);
            }
            AudioChorusFilter? chorus = owner.GetComponent<AudioChorusFilter>();
            if (chorus != null)
            {
                provider.SetChorusFilter(
                    entityId,
                    chorus.enabled,
                    chorus.delay,
                    chorus.depth,
                    chorus.rate,
                    chorus.feedback,
                    chorus.dryLevel,
                    chorus.wetLevel);
            }
        }
    }

    internal static class AudioFilterBinding
    {
        internal static ulong ResolveEntityId(Component component)
        {
            GameObject? owner = component.OwnerOrNull;
            if (owner == null || owner.IsDestroyed)
            {
                return 0UL;
            }
            AudioSource? source = owner.GetComponent<AudioSource>();
            if (source != null && source.TryGetEntityId(out ulong entityId))
            {
                return entityId;
            }

            // No native source exists yet; the filter is applied when the
            // source is created (ApplySiblingFilters), not onto the GameObject.
            return 0UL;
        }
    }
}
