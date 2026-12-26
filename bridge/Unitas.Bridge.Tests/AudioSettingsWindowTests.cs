using System;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The audio settings surface: the windows the spectrum scales its
    /// samples with, the values the device settings report and the listener
    /// volume that reaches the native master volume.
    /// </summary>
    public static class AudioSettingsWindowTests
    {
        public static void Run()
        {
            EveryWindowHasItsOwnShape();
            ASingleSampleIsLeftAlone();
            TheDeviceSettingsReportTheOutput();
            TheListenerVolumeReachesTheNativeMasterVolume();
        }

        private static void EveryWindowHasItsOwnShape()
        {
            float[] rectangular = Weights(FFTWindow.Rectangular);
            float[] none = Weights(FFTWindow.None);
            float[] triangle = Weights(FFTWindow.Triangle);
            float[] hamming = Weights(FFTWindow.Hamming);
            float[] hanning = Weights(FFTWindow.Hanning);
            float[] blackman = Weights(FFTWindow.Blackman);
            float[] blackmanHarris = Weights(FFTWindow.BlackmanHarris);

            Check.Equal("The rectangular window keeps the first sample", 1.0f, rectangular[0]);
            Check.Equal("The rectangular window keeps the last sample", 1.0f, rectangular[4]);
            Check.Equal("The window none is the rectangular window", rectangular[0], none[0]);
            Check.Equal("The window none keeps the last sample", rectangular[4], none[4]);

            Check.Equal("The triangle window starts at zero", 0.0f, triangle[0]);
            Check.Equal("The triangle window ends at zero", 0.0f, triangle[4]);
            Check.Equal("The triangle window halves the first step", 0.5f, triangle[1]);
            Check.Equal("The triangle window peaks at the middle", 1.0f, triangle[2]);

            Check.Equal("The hamming window starts at 0.08", 0.08f, hamming[0]);
            Check.Equal("The hamming window ends at 0.08", 0.08f, hamming[4]);
            Check.Equal("The hamming window peaks at the middle", 1.0f, hamming[2]);

            Check.Equal("The hanning window starts at zero", 0.0f, hanning[0]);
            Check.Equal("The hanning window ends at zero", 0.0f, hanning[4]);
            Check.Equal("The hanning window peaks at the middle", 1.0f, hanning[2]);

            Check.Equal("The blackman window starts at zero", 0.0f, blackman[0]);
            Check.Equal("The blackman window ends at zero", 0.0f, blackman[4]);
            Check.Equal("The blackman window peaks at the middle", 1.0f, blackman[2]);

            Check.Equal("The blackman-harris window peaks at 0.99961", 0.99961f, blackmanHarris[2]);
            Check.That("The blackman-harris window starts near zero", Math.Abs(blackmanHarris[0]) < 0.001f);
            Check.That("The blackman-harris window ends near zero", Math.Abs(blackmanHarris[4]) < 0.001f);

            Check.That("The triangle window differs from the rectangular window", triangle[1] < rectangular[1]);
            Check.That("The hamming window differs from the hanning window", hamming[0] > hanning[0]);
            Check.That("The blackman window differs from the hanning window", Math.Abs(blackman[1] - hanning[1]) > 0.1f);
            Check.That(
                "The blackman-harris window differs from the blackman window",
                Math.Abs(blackmanHarris[1] - blackman[1]) > 0.1f);
        }

        private static void ASingleSampleIsLeftAlone()
        {
            float[] single = new float[] { 0.5f };
            AudioSettings.ApplyWindow(single, FFTWindow.Triangle);
            Check.Equal("A single sample is left alone", 0.5f, single[0]);

            float[] other = new float[] { 0.25f };
            AudioSettings.ApplyWindow(other, FFTWindow.BlackmanHarris);
            Check.Equal("A single sample is left alone by the blackman-harris window", 0.25f, other[0]);

            float[] empty = Array.Empty<float>();
            AudioSettings.ApplyWindow(empty, FFTWindow.Hamming);
            Check.Equal("An empty window has no samples", 0, empty.Length);
        }

        private static void TheDeviceSettingsReportTheOutput()
        {
            double first = AudioSettings.dspTime;
            double second = AudioSettings.dspTime;
            Check.That("The dsp time is not negative", first >= 0.0);
            Check.That("The dsp time does not go backwards", second >= first);
            Check.That("The output sample rate is positive", AudioSettings.outputSampleRate > 0);
            Check.Equal(
                "The output sample rate falls back to 44100 without a runtime",
                44100,
                AudioSettings.outputSampleRate);
            Check.Equal(
                "The speaker mode is stereo",
                AudioSpeakerMode.Stereo.ToString(),
                AudioSettings.speakerMode.ToString());
        }

        private static void TheListenerVolumeReachesTheNativeMasterVolume()
        {
            float savedVolume = AudioListener.volume;
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    // The source is driven through the host API, so the test
                    // leaves no component behind for the suites that count
                    // the audio sources in the scene.
                    AudioClip clip = AudioClip.Create("MasterVolumeTone", 4410, 1, 44100);
                    ulong entityId = host.CreateSource(1UL);
                    host.SetClip(entityId, clip.NativeClipId, clip.length);
                    host.Play(entityId, false);

                    // The runtime opens its player loop on the second tick, so
                    // the source only mixes once a frame ran.
                    host.Tick(0.016);
                    host.Tick(0.016);

                    Check.That("The dsp time advances with the runtime", AudioSettings.dspTime > 0.0);
                    Check.Equal(
                        "The output sample rate follows the runtime",
                        44100,
                        AudioSettings.outputSampleRate);

                    AudioListener.volume = 1.0f;
                    float[] audible = host.MixAudio(256);
                    AudioListener.volume = 0.0f;
                    float[] muted = host.MixAudio(256);

                    Check.That("The mix carries the tone", Peak(audible) > 0.0f);
                    Check.Equal(
                        "The listener volume reaches the native master volume",
                        0.0f,
                        Peak(muted));
                    Check.Equal("The listener volume keeps the value it was set to", 0.0f, AudioListener.volume);
                }
            }
            finally
            {
                AudioListener.volume = savedVolume;
            }
        }

        private static float[] Weights(FFTWindow window)
        {
            float[] samples = new float[5];
            for (int index = 0; index < samples.Length; index++)
            {
                samples[index] = 1.0f;
            }
            AudioSettings.ApplyWindow(samples, window);
            return samples;
        }

        private static float Peak(float[] samples)
        {
            float peak = 0.0f;
            for (int index = 0; index < samples.Length; index++)
            {
                peak = Math.Max(peak, Math.Abs(samples[index]));
            }
            return peak;
        }
    }
}
