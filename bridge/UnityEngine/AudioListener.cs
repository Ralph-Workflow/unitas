using System;

namespace UnityEngine
{
    public sealed class AudioListener : Behaviour
    {
        public static float volume { get; set; } = 1.0f;

        public static bool pause { get; set; }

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
