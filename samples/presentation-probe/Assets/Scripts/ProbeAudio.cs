using System.Globalization;
using UnityEngine;

namespace Unitas.Samples.PresentationProbe
{
    public class ProbeAudio : MonoBehaviour
    {
        private const int SpectrumSize = 64;
        private const int OutputSize = 256;
        private const int ToneFrequency = 440;
        private const int ToneSamples = 44100;

        private AudioSource? _source;

        private new void Start()
        {
            AudioSettings.OnAudioConfigurationChanged += OnAudioConfigurationChanged;
            Debug.Log("[probe] audio configuration listener registered");
            AudioClip clip = AudioClip.Create("ProbeTone", ToneSamples, 1, ToneFrequency);
            _source = gameObject.AddComponent<AudioSource>();
            _source.clip = clip;
            _source.Play();
            Debug.Log("[probe] tone playing " + _source.isPlaying);
        }

        private void OnAudioConfigurationChanged(bool deviceChanged)
        {
            Debug.Log("[probe] audio configuration changed " + deviceChanged);
        }

        private new void Update()
        {
            if (_source == null || !_source.isPlaying)
            {
                return;
            }

            float[] spectrum = new float[SpectrumSize];
            AudioListener.GetSpectrumData(spectrum, 0, FFTWindow.BlackmanHarris);
            float peakValue = 0f;
            int peakBin = 0;
            for (int index = 0; index < spectrum.Length; index++)
            {
                if (spectrum[index] > peakValue)
                {
                    peakValue = spectrum[index];
                    peakBin = index;
                }
            }

            Debug.Log("[probe] spectrum peak bin " + peakBin.ToString(CultureInfo.InvariantCulture));

            float[] output = new float[OutputSize];
            AudioListener.GetOutputData(output, 0);
            float sum = 0f;
            for (int index = 0; index < output.Length; index++)
            {
                sum += output[index] * output[index];
            }

            float rms = Mathf.Sqrt(sum / output.Length);
            Debug.Log("[probe] output rms " + rms.ToString("F4", CultureInfo.InvariantCulture));
        }
    }
}
