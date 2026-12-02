using System;

namespace UnityEngine
{
    /// <summary>
    /// The window the spectrum analysis applies to the samples it reads.
    /// </summary>
    public enum FFTWindow
    {
        None = 0,
        BlackmanHarris = 1,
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
            if (window == FFTWindow.None)
            {
                return;
            }
            int count = samples.Length;
            if (count == 0)
            {
                return;
            }
            double divisor = count - 1;
            for (int index = 0; index < count; index++)
            {
                double phase = 2.0 * Math.PI * index / divisor;
                double multiplier = 0.35836
                    - 0.48829 * Math.Cos(phase)
                    + 0.14128 * Math.Cos(2.0 * phase)
                    - 0.01168 * Math.Cos(3.0 * phase);
                samples[index] = (float)(samples[index] * multiplier);
            }
        }
    }
}
