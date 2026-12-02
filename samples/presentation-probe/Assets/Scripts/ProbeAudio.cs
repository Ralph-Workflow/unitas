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
        private const int RoutingToneSamples = 441000;

        private AudioSource? _source;
        private AudioSource? _mutedSource;
        private AudioSource? _distantSource;

        private new void Start()
        {
            AudioSettings.OnAudioConfigurationChanged += OnAudioConfigurationChanged;
            Debug.Log("[probe] audio configuration listener registered");
            AudioClip clip = AudioClip.Create("ProbeTone", ToneSamples, 1, ToneFrequency);
            _source = gameObject.AddComponent<AudioSource>();
            _source.clip = clip;
            _source.Play();
            Debug.Log("[probe] tone playing " + _source.isPlaying);
            AudioClip routingClip = AudioClip.Create("ProbeRoutingTone", RoutingToneSamples, 1, ToneFrequency);
            _mutedSource = gameObject.AddComponent<AudioSource>();
            _mutedSource.clip = routingClip;
            _mutedSource.mute = true;
            _mutedSource.Play();
            _distantSource = gameObject.AddComponent<AudioSource>();
            _distantSource.clip = routingClip;
            _distantSource.spatialBlend = 1f;
            _distantSource.minDistance = 0.5f;
            _distantSource.maxDistance = 1f;
            _distantSource.Play();
        }

        private void OnAudioConfigurationChanged(bool deviceChanged)
        {
            Debug.Log("[probe] audio configuration changed " + deviceChanged);
        }

        private new void Update()
        {
            LogRouting("muted", _mutedSource);
            LogRouting("distant", _distantSource);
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

        private static void LogRouting(string label, AudioSource? source)
        {
            if (source == null)
            {
                return;
            }

            Debug.Log("[probe] audio source " + label + " reason " + source.silenceReason + " state " + source.state);
        }
    }
}
