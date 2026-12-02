using System;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The audio analysis surface: the post-mix output the listener and the
    /// sources read, the window the spectrum scales its samples with, and the
    /// configuration event the device raises.
    /// </summary>
    public static class AudioAnalysisTests
    {
        public static void Run()
        {
            TheListenerAndTheSourceReadThePostMixOutput();
            TheWindowScalesACopyOfTheSamples();
            TheConfigurationEventFiresOncePerVersionBump();
        }

        private static void TheListenerAndTheSourceReadThePostMixOutput()
        {
            RecordingProvider provider = new RecordingProvider();
            IAudioAnalysisProvider? saved = AudioSettings.Provider;
            AudioSettings.Provider = provider;
            try
            {
                float[] samples = new float[8];
                AudioListener.GetOutputData(samples, 1);
                Check.That("The listener reads the post-mix output", provider.OutputCalls == 1);
                Check.Equal("The listener reads the channel it asked for", 1, provider.LastChannel);
                Check.Equal("The listener reads the listener bus", 0UL, provider.LastEntityId);

                AudioSource source = new AudioSource();
                source.GetOutputData(samples, 0);
                Check.That("The source reads the post-mix output", provider.OutputCalls == 2);
                Check.Equal("The source reads the channel it asked for", 0, provider.LastChannel);
            }
            finally
            {
                AudioSettings.Provider = saved;
            }
        }

        private static void TheWindowScalesACopyOfTheSamples()
        {
            float[] samples = new float[4];
            for (int index = 0; index < samples.Length; index++)
            {
                samples[index] = 1.0f;
            }
            AudioSettings.ApplyWindow(samples, FFTWindow.BlackmanHarris);
            Check.That("The blackman-harris window scales the samples", samples[0] < 1.0f);
            Check.That("The blackman-harris window scales every sample", samples[3] < 1.0f);

            float[] untouched = new float[4];
            for (int index = 0; index < untouched.Length; index++)
            {
                untouched[index] = 1.0f;
            }
            AudioSettings.ApplyWindow(untouched, FFTWindow.None);
            Check.That("The window none leaves the samples alone", untouched[0] == 1.0f);
            Check.That("The window none leaves every sample alone", untouched[3] == 1.0f);
        }

        private static void TheConfigurationEventFiresOncePerVersionBump()
        {
            RecordingProvider provider = new RecordingProvider();
            IAudioAnalysisProvider? saved = AudioSettings.Provider;
            AudioSettings.Provider = provider;
            AudioSettings.ResetObservedConfiguration();
            int changes = 0;
            bool deviceChanged = false;
            Action<bool> handler = changed =>
            {
                changes++;
                deviceChanged = changed;
            };
            AudioSettings.OnAudioConfigurationChanged += handler;
            try
            {
                AudioSettings.PollAudioConfiguration();
                Check.Equal("The first poll reads the version without raising the event", 0, changes);

                provider.Version = 1;
                AudioSettings.PollAudioConfiguration();
                Check.Equal("A version bump raises the configuration event once", 1, changes);
                Check.That("The configuration event reports the device change", deviceChanged);

                AudioSettings.PollAudioConfiguration();
                Check.Equal("The same version raises the configuration event no more", 1, changes);

                provider.Version = 2;
                AudioSettings.PollAudioConfiguration();
                Check.Equal("A second version bump raises the configuration event again", 2, changes);
            }
            finally
            {
                AudioSettings.OnAudioConfigurationChanged -= handler;
                AudioSettings.ResetObservedConfiguration();
                AudioSettings.Provider = saved;
            }
        }

        private sealed class RecordingProvider : IAudioAnalysisProvider
        {
            public int OutputCalls { get; private set; }

            public int LastChannel { get; private set; }

            public ulong LastEntityId { get; private set; }

            public ulong Version { get; set; }

            public void GetOutputData(float[] array, int channel, ulong entityId)
            {
                OutputCalls++;
                LastChannel = channel;
                LastEntityId = entityId;
                for (int index = 0; index < array.Length; index++)
                {
                    array[index] = 0.5f;
                }
            }

            public void GetSpectrumData(float[] array, int channel, FFTWindow window, ulong entityId)
            {
                LastChannel = channel;
                LastEntityId = entityId;
                for (int index = 0; index < array.Length; index++)
                {
                    array[index] = 0.25f;
                }
            }

            public ulong GetConfigVersion()
            {
                return Version;
            }
        }
    }
}
