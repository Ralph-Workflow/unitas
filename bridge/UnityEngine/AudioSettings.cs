using System;

namespace UnityEngine
{
    /// <summary>
    /// The window the spectrum analysis applies to the samples it reads.
    /// </summary>
    public enum FFTWindow
    {
        Rectangular = 0,
        None = Rectangular,
        Triangle = 1,
        Hamming = 2,
        Hanning = 3,
        Blackman = 4,
        BlackmanHarris = 5,
    }

    /// <summary>
    /// The speaker layout the audio output renders.
    /// </summary>
    public enum AudioSpeakerMode
    {
        Mono = 0,
        Stereo = 1,
        Quad = 2,
        Surround = 3,
        Mode5point1 = 4,
        Mode7point1 = 5,
        Prologic = 6,
        MonoDownmix = 7,
    }

    /// <summary>
    /// The native side that answers the audio device queries.
    /// </summary>
    public interface IAudioDeviceProvider
    {
        /// <summary>
        /// The time the audio output has played, in seconds.
        /// </summary>
        double GetDspTime();

        /// <summary>
        /// The sample rate the audio output renders at, zero when no runtime
        /// answers for it.
        /// </summary>
        uint GetOutputSampleRate();
    }

    /// <summary>
    /// The native side that answers the audio analysis requests.
    /// </summary>
    public interface IAudioAnalysisProvider
    {
        /// <summary>
        /// Fills the array with the newest samples of the post-mix output.
        /// </summary>
        /// <param name="array">The array the samples are written into.</param>
        /// <param name="channel">The channel the samples are read from.</param>
        /// <param name="entityId">The source the samples are read for, zero for the listener.</param>
        void GetOutputData(float[] array, int channel, ulong entityId);

        /// <summary>
        /// Fills the array with the magnitude spectrum of the post-mix output.
        /// </summary>
        /// <param name="array">The array the spectrum is written into.</param>
        /// <param name="channel">The channel the samples are read from.</param>
        /// <param name="window">The window the samples are scaled with.</param>
        /// <param name="entityId">The source the samples are read for, zero for the listener.</param>
        void GetSpectrumData(float[] array, int channel, FFTWindow window, ulong entityId);

        /// <summary>
        /// The version of the device configuration.
        /// </summary>
        ulong GetConfigVersion();
    }

    /// <summary>
    /// The audio device settings and the events they raise.
    /// </summary>
    public static class AudioSettings
    {
        /// <summary>
        /// Raised once per observed device or configuration change. The
        /// argument tells whether the device itself changed.
        /// </summary>
        public static event Action<bool>? OnAudioConfigurationChanged;

        /// <summary>
        /// The native side that answers the audio analysis requests.
        /// </summary>
        public static IAudioAnalysisProvider? Provider { get; set; }

        private static IAudioDeviceProvider? s_deviceProvider;
        private static Func<IAudioDeviceProvider?>? s_defaultDeviceProviderFactory;

        /// <summary>
        /// The sample rate the output renders at when no runtime answers for
        /// it.
        /// </summary>
        private const int DefaultOutputSampleRate = 44100;

        /// <summary>
        /// The native side that answers the audio device queries. Assigning
        /// takes precedence over the registered factory.
        /// </summary>
        public static IAudioDeviceProvider? DeviceProvider
        {
            get => s_deviceProvider ?? s_defaultDeviceProviderFactory?.Invoke();
            set => s_deviceProvider = value;
        }

        /// <summary>
        /// Registers the provider factory the bridge installs at startup. A
        /// direct <c>DeviceProvider</c> assignment still takes precedence.
        /// </summary>
        public static void RegisterDefaultDeviceProviderFactory(Func<IAudioDeviceProvider?>? factory)
        {
            s_defaultDeviceProviderFactory = factory;
        }

        /// <summary>
        /// The time the audio output has played, in seconds.
        /// </summary>
        public static double dspTime
        {
            get
            {
                IAudioDeviceProvider? provider = DeviceProvider;
                return provider != null ? provider.GetDspTime() : 0.0;
            }
        }

        /// <summary>
        /// The sample rate the audio output renders at.
        /// </summary>
        public static int outputSampleRate
        {
            get
            {
                IAudioDeviceProvider? provider = DeviceProvider;
                if (provider == null)
                {
                    return DefaultOutputSampleRate;
                }
                uint rate = provider.GetOutputSampleRate();
                return rate == 0U ? DefaultOutputSampleRate : (int)rate;
            }
        }

        /// <summary>
        /// The speaker layout the audio output renders.
        /// </summary>
        public static AudioSpeakerMode speakerMode => AudioSpeakerMode.Stereo;

        private static ulong _observedVersion;
        private static bool _observedVersionOnce;

        /// <summary>
        /// Reads the device configuration version and raises the configuration
        /// event once per version bump.
        /// </summary>
        public static void PollAudioConfiguration()
        {
            IAudioAnalysisProvider? provider = Provider;
            if (provider == null)
            {
                return;
            }
            ulong version = provider.GetConfigVersion();
            if (!_observedVersionOnce)
            {
                _observedVersionOnce = true;
                _observedVersion = version;
                return;
            }
            if (version == _observedVersion)
            {
                return;
            }
            _observedVersion = version;
            OnAudioConfigurationChanged?.Invoke(true);
        }

        /// <summary>
        /// Forgets the observed configuration version, so the next poll reads
        /// the current version as the first one it sees.
        /// </summary>
        public static void ResetObservedConfiguration()
        {
            _observedVersionOnce = false;
            _observedVersion = 0;
        }

        /// <summary>
        /// Scales the samples with the multipliers of the window.
        /// </summary>
        /// <param name="samples">The samples the window is applied to.</param>
        /// <param name="window">The window the samples are scaled with.</param>
        public static void ApplyWindow(float[] samples, FFTWindow window)
        {
            if (samples == null)
            {
                throw new ArgumentNullException(nameof(samples));
            }
            int count = samples.Length;
            if (count <= 1)
            {
                return;
            }
            double divisor = count - 1;
            for (int index = 0; index < count; index++)
            {
                double phase = 2.0 * Math.PI * index / divisor;
                double multiplier = WindowMultiplier(window, phase, index, divisor);
                samples[index] = (float)(samples[index] * multiplier);
            }
        }

        /// <summary>
        /// The weight the window gives the sample at the index.
        /// </summary>
        /// <param name="window">The window the sample is scaled with.</param>
        /// <param name="phase">The phase of the sample inside the window.</param>
        /// <param name="index">The index of the sample inside the window.</param>
        /// <param name="divisor">The last index of the window.</param>
        private static double WindowMultiplier(FFTWindow window, double phase, int index, double divisor)
        {
            switch (window)
            {
                case FFTWindow.Triangle:
                    return 1.0 - Math.Abs((2.0 * index / divisor) - 1.0);
                case FFTWindow.Hamming:
                    return 0.54 - (0.46 * Math.Cos(phase));
                case FFTWindow.Hanning:
                    return 0.5 - (0.5 * Math.Cos(phase));
                case FFTWindow.Blackman:
                    return 0.42 - (0.5 * Math.Cos(phase)) + (0.08 * Math.Cos(2.0 * phase));
                case FFTWindow.BlackmanHarris:
                    return 0.35836
                        - (0.48829 * Math.Cos(phase))
                        + (0.14128 * Math.Cos(2.0 * phase))
                        - (0.01168 * Math.Cos(3.0 * phase));
                default:
                    return 1.0;
            }
        }
    }
}
