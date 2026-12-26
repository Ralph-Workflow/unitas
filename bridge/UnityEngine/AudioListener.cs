using System;

namespace UnityEngine
{
    /// <summary>The bridge surface that applies the listener pause to the audio mix.</summary>
    public interface IAudioListenerProvider
    {
        /// <summary>Pauses or resumes the gameplay mix.</summary>
        void SetGameplayPaused(bool paused);

        /// <summary>Scales the whole output by the listener volume.</summary>
        void SetMasterVolume(float volume);
    }

    public sealed class AudioListener : Behaviour
    {
        private static IAudioListenerProvider? s_provider;
        private static Func<IAudioListenerProvider?>? s_defaultProviderFactory;
        private static bool s_pause;
        private static float s_volume = 1.0f;

        /// <summary>Scales the whole output. The bridge applies it to the runtime.</summary>
        public static float volume
        {
            get => s_volume;
            set
            {
                s_volume = value;
                Provider?.SetMasterVolume(value);
            }
        }

        /// <summary>Pauses the audio mix. The bridge applies it to the runtime.</summary>
        public static bool pause
        {
            get => s_pause;
            set
            {
                if (s_pause == value)
                {
                    return;
                }

                s_pause = value;
                Provider?.SetGameplayPaused(value);
            }
        }

        /// <summary>The provider the pause is applied through. Assigning takes precedence over the registered factory.</summary>
        public static IAudioListenerProvider? Provider
        {
            get => s_provider ?? s_defaultProviderFactory?.Invoke();
            set => s_provider = value;
        }

        /// <summary>
        /// Registers the provider factory the bridge installs at startup. A
        /// direct <c>Provider</c> assignment still takes precedence.
        /// </summary>
        public static void RegisterDefaultProviderFactory(Func<IAudioListenerProvider?>? factory)
        {
            s_defaultProviderFactory = factory;
        }

        public Vector3 forward { get; set; } = new Vector3(0f, 0f, 1f);

        public Vector3 Velocity => Vector3.zero;

        /// <summary>
        /// Fills the array with the newest samples of the post-mix output the
        /// listener hears.
        /// </summary>
        /// <param name="array">The array the samples are written into.</param>
        /// <param name="channel">The channel the samples are read from.</param>
        public static void GetOutputData(float[] array, int channel)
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
            provider.GetOutputData(array, channel, 0UL);
        }

        /// <summary>
        /// Fills the array with the magnitude spectrum of the post-mix output
        /// the listener hears.
        /// </summary>
        /// <param name="array">The array the spectrum is written into.</param>
        /// <param name="channel">The channel the samples are read from.</param>
        /// <param name="window">The window the samples are scaled with.</param>
        public static void GetSpectrumData(float[] array, int channel, FFTWindow window)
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
            provider.GetSpectrumData(array, channel, window, 0UL);
        }
    }
}
