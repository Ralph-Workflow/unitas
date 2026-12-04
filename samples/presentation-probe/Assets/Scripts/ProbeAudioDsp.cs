using System.Globalization;
using UnityEngine;

namespace Unitas.Samples.PresentationProbe
{
    public class ProbeAudioDsp : MonoBehaviour
    {
        private const int SpectrumSize = 64;
        private const int OutputSize = 256;
        private const int ToneFrequency = 440;
        private const int ToneSamples = 44100;

        private AudioSource? _source;
        private AudioDistortionFilter? _filter;
        private bool _dryMeasured;
        private float _dryEnergy;

        private new void Start()
        {
            AudioClip clip = AudioClip.Create("ProbeDspTone", ToneSamples, 1, ToneFrequency);
            _source = gameObject.AddComponent<AudioSource>();
            _source.clip = clip;
            _source.loop = true;
            _source.Play();
            Debug.Log("[probe] dsp tone playing " + _source.isPlaying);
        }

        private new void Update()
        {
            if (_source == null || !_source.isPlaying)
            {
                return;
            }

            float rms = OutputRms();
            float energy = SpectrumEnergy();
            if (!_dryMeasured)
            {
                _dryMeasured = true;
                _dryEnergy = energy;
                Debug.Log("[probe] dsp dry rms " + Format(rms) + " energy " + Format(energy));
                _filter = gameObject.AddComponent<AudioDistortionFilter>();
                _filter.distortionLevel = 0.85f;
                Debug.Log("[probe] dsp distortion engaged " + Format(_filter.distortionLevel));
                return;
            }

            Debug.Log("[probe] dsp wet rms " + Format(rms) + " energy " + Format(energy));
            if (energy > _dryEnergy)
            {
                Debug.Log("[probe] dsp distortion raised spectral energy");
            }
        }

        private static float OutputRms()
        {
            float[] output = new float[OutputSize];
            AudioListener.GetOutputData(output, 0);
            float sum = 0f;
            for (int index = 0; index < output.Length; index++)
            {
                sum += output[index] * output[index];
            }

            return Mathf.Sqrt(sum / output.Length);
        }

        private static float SpectrumEnergy()
        {
            float[] spectrum = new float[SpectrumSize];
            AudioListener.GetSpectrumData(spectrum, 0, FFTWindow.BlackmanHarris);
            float sum = 0f;
            for (int index = 0; index < spectrum.Length; index++)
            {
                sum += spectrum[index] * spectrum[index];
            }

            return sum;
        }

        private static string Format(float value)
        {
            return value.ToString("F6", CultureInfo.InvariantCulture);
        }
    }
}
