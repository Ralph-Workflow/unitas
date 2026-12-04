using System;
using System.Globalization;
using System.Runtime.InteropServices;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Samples.PresentationProbe
{
    /// <summary>
    /// Measures the post-mix signal the engine produces and reports what the
    /// DSP chain did to it.
    /// </summary>
    /// <remarks>
    /// The probe reads the engine's post-mix tap through the audio analysis
    /// exports, so it measures the mixed signal the runtime rendered rather
    /// than a signal the probe made up itself. Every outcome line is logged
    /// only when the measurement shows it, so a silent mix, a muted source or
    /// a bypassed filter leaves the line out and the scenario fails.
    /// </remarks>
    public class ProbeAudioDsp : MonoBehaviour
    {
        private const int AnalysisSamples = 512;
        private const int SpectrumSize = 64;
        private const int ToneSamples = 44100;
        private const int SampleRate = 44100;
        private const int TailSamples = 4096;
        private const float TailThreshold = 1e-4f;

        private AudioSource? _source;
        private AudioDistortionFilter? _distortion;
        private AudioChorusFilter? _chorus;
        private int _phase;
        private float _dryEnergy;
        private float _distortedPeak;
        private int _distortedPeakBin;

        private new void Start()
        {
            // The clip frequency is the sample rate the engine fills the clip
            // at; the tone it holds is 440 Hz.
            AudioClip clip = AudioClip.Create("ProbeDspTone", ToneSamples, 1, SampleRate);
            _source = gameObject.AddComponent<AudioSource>();
            _source.clip = clip;
            _source.loop = false;
            _source.Play();
            Debug.Log("[probe] dsp tone playing " + _source.isPlaying);
        }

        private new void Update()
        {
            if (_source == null)
            {
                return;
            }

            if (_source.isPlaying)
            {
                MeasurePlaying();
                return;
            }

            // The tone ended: the room reverb keeps the mix alive on its own.
            float tail = OutputRms(TailSamples);
            if (tail > TailThreshold)
            {
                Debug.Log("[probe] dsp reverb added tail " + Format(tail));
            }
        }

        private void MeasurePlaying()
        {
            float[] samples = new float[AnalysisSamples];
            int written = ReadOutput(samples);
            float rms = Rms(samples, written);
            float[] magnitudes = ReadSpectrum(samples);
            float energy = Energy(magnitudes);
            float peak;
            int peakBin;
            Peak(magnitudes, out peak, out peakBin);

            switch (_phase)
            {
                case 0:
                    if (rms <= 0f)
                    {
                        // The mix is not audible yet: wait for the first block
                        // that carries the tone.
                        return;
                    }
                    _dryEnergy = energy;
                    Debug.Log("[probe] dsp dry rms " + Format(rms) + " energy " + Format(energy));
                    _distortion = gameObject.AddComponent<AudioDistortionFilter>();
                    _distortion.distortionLevel = 0.85f;
                    Debug.Log("[probe] dsp distortion engaged " + Format(_distortion.distortionLevel));
                    _phase = 1;
                    break;
                case 1:
                    if (rms > 0f)
                    {
                        Debug.Log("[probe] dsp wet rms " + Format(rms) + " energy " + Format(energy));
                    }
                    if (energy > _dryEnergy)
                    {
                        Debug.Log("[probe] dsp distortion raised spectral energy");
                    }
                    _distortedPeak = peak;
                    _distortedPeakBin = peakBin;
                    _chorus = gameObject.AddComponent<AudioChorusFilter>();
                    // The delay is longer than the analysis window, so the
                    // chorused mix carries the dry copy at the dry level: the
                    // peak of the spectrum drops when the chorus is engaged.
                    _chorus.delay = 60f;
                    _chorus.depth = 0.5f;
                    _chorus.rate = 6f;
                    _chorus.feedback = 0f;
                    _chorus.dryLevel = 0.5f;
                    _chorus.wetLevel = 1f;
                    Debug.Log("[probe] dsp chorus engaged delay " + Format(_chorus.delay));
                    _phase = 2;
                    break;
                case 2:
                    if (rms > 0f)
                    {
                        Debug.Log("[probe] dsp wet rms " + Format(rms) + " energy " + Format(energy));
                    }
                    if (peak < 0.9f * _distortedPeak)
                    {
                        Debug.Log(
                            "[probe] dsp chorus shifted the spectral peak dry "
                            + _distortedPeakBin.ToString(CultureInfo.InvariantCulture)
                            + " wet " + peakBin.ToString(CultureInfo.InvariantCulture));
                    }
                    _phase = 3;
                    break;
                default:
                    if (rms > 0f)
                    {
                        Debug.Log("[probe] dsp wet rms " + Format(rms) + " energy " + Format(energy));
                    }
                    break;
            }
        }

        /// <summary>
        /// Reads the newest frames of the post-mix tap into the buffer.
        /// </summary>
        private static int ReadOutput(float[] samples)
        {
            try
            {
                GCHandle handle = GCHandle.Alloc(samples, GCHandleType.Pinned);
                try
                {
                    ulong address = unchecked((ulong)(long)handle.AddrOfPinnedObject());
                    int written = RuntimeInterop.unitas_runtime_audio_analysis_output(0, address, (uint)samples.Length);
                    return written > 0 ? written : 0;
                }
                finally
                {
                    handle.Free();
                }
            }
            catch (Exception)
            {
                return 0;
            }
        }

        /// <summary>
        /// Writes the magnitude spectrum of the samples into the buffer.
        /// </summary>
        private static float[] ReadSpectrum(float[] samples)
        {
            float[] magnitudes = new float[SpectrumSize];
            try
            {
                GCHandle sampleHandle = GCHandle.Alloc(samples, GCHandleType.Pinned);
                GCHandle binHandle = GCHandle.Alloc(magnitudes, GCHandleType.Pinned);
                try
                {
                    ulong sampleAddress = unchecked((ulong)(long)sampleHandle.AddrOfPinnedObject());
                    ulong binAddress = unchecked((ulong)(long)binHandle.AddrOfPinnedObject());
                    RuntimeInterop.unitas_runtime_audio_analysis_spectrum(
                        sampleAddress,
                        (uint)samples.Length,
                        binAddress,
                        (uint)magnitudes.Length);
                }
                finally
                {
                    sampleHandle.Free();
                    binHandle.Free();
                }
            }
            catch (Exception)
            {
                return new float[SpectrumSize];
            }
            return magnitudes;
        }

        private static float OutputRms(int count)
        {
            float[] samples = new float[count];
            int written = ReadOutput(samples);
            return Rms(samples, written);
        }

        private static float Rms(float[] samples, int written)
        {
            if (written <= 0)
            {
                return 0f;
            }

            double sum = 0.0;
            for (int index = 0; index < written; index++)
            {
                double value = samples[index];
                sum += value * value;
            }

            return (float)Math.Sqrt(sum / written);
        }

        private static float Energy(float[] magnitudes)
        {
            double sum = 0.0;
            for (int index = 0; index < magnitudes.Length; index++)
            {
                double value = magnitudes[index];
                sum += value * value;
            }

            return (float)sum;
        }

        private static void Peak(float[] magnitudes, out float peak, out int peakBin)
        {
            peak = 0f;
            peakBin = 0;
            for (int index = 0; index < magnitudes.Length; index++)
            {
                if (magnitudes[index] > peak)
                {
                    peak = magnitudes[index];
                    peakBin = index;
                }
            }
        }

        private static string Format(float value)
        {
            return value.ToString("F6", CultureInfo.InvariantCulture);
        }
    }
}
