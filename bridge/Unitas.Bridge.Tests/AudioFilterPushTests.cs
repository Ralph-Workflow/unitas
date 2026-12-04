using System.Collections.Generic;
using UnityEngine;
namespace Unitas.Bridge.Tests
{
    public static class AudioFilterPushTests
    {
        private sealed class RecordingProvider : IAudioProvider
        {
            public readonly List<string> Calls = new List<string>();
            public float DistortionLevel;
            public bool DistortionEnabled;
            public float RoomSize;
            public float Damping;
            public float ReverbWetLevel;
            public float ReverbDryLevel;
            public bool ReverbEnabled;
            public float ChorusDelay;
            public float ChorusDepth;
            public float ChorusRate;
            public float ChorusFeedback;
            public float ChorusDryLevel;
            public float ChorusWetLevel;
            public bool ChorusEnabled;
            public ulong CreateSource(ulong entityId)
            {
                return 7UL;
            }
            public void DestroySource(ulong entityId)
            {
            }
            public void Play(ulong entityId, bool oneShot)
            {
            }
            public void PlayScheduled(ulong entityId, double dspTime)
            {
            }
            public void PlayDelayed(ulong entityId, float delaySeconds)
            {
            }
            public double GetDspTime()
            {
                return 0.0;
            }
            public void Pause(ulong entityId)
            {
            }
            public void UnPause(ulong entityId)
            {
            }
            public void Stop(ulong entityId)
            {
            }
            public void SetVolume(ulong entityId, float volume)
            {
            }
            public void SetPitch(ulong entityId, float pitch)
            {
            }
            public void SetMute(ulong entityId, bool mute)
            {
            }
            public void SetLoop(ulong entityId, bool loop)
            {
            }
            public void SetPriority(ulong entityId, int priority)
            {
            }
            public void SetSpatialBlend(ulong entityId, float spatialBlend)
            {
            }
            public void SetMinMaxDistance(ulong entityId, float minDistance, float maxDistance)
            {
            }
            public void SetTime(ulong entityId, double time)
            {
            }
            public void SetClip(ulong entityId, ulong clipId, double fallbackDuration)
            {
            }
            public void SetPosition(ulong entityId, Vector3 position)
            {
            }
            public AudioSourceState GetState(ulong entityId)
            {
                return AudioSourceState.Stopped;
            }
            public double GetTime(ulong entityId)
            {
                return 0.0;
            }
            public AudioSilenceReason GetSilenceReason(ulong entityId)
            {
                return AudioSilenceReason.None;
            }
            public AudioClip CreateClip(string name, int lengthSamples, int channels, int frequency)
            {
                return new AudioClip();
            }
            public AudioClip? LoadClip(string path)
            {
                return null;
            }
            public void SetLowPassFilter(ulong entityId, bool enabled, float cutoffFrequency, float resonanceQ)
            {
                Calls.Add("lowpass");
            }
            public void SetHighPassFilter(ulong entityId, bool enabled, float cutoffFrequency, float resonanceQ)
            {
                Calls.Add("highpass");
            }
            public void SetEchoFilter(ulong entityId, bool enabled, float delaySeconds, float dryLevel, float feedback, float wetLevel)
            {
                Calls.Add("echo");
            }
            public void SetDistortionFilter(ulong entityId, bool enabled, float distortionLevel)
            {
                Calls.Add("distortion");
                DistortionEnabled = enabled;
                DistortionLevel = distortionLevel;
            }
            public void SetReverbFilter(ulong entityId, bool enabled, float roomSize, float damping, float wetLevel, float dryLevel)
            {
                Calls.Add("reverb");
                ReverbEnabled = enabled;
                RoomSize = roomSize;
                Damping = damping;
                ReverbWetLevel = wetLevel;
                ReverbDryLevel = dryLevel;
            }
            public void SetChorusFilter(ulong entityId, bool enabled, float delay, float depth, float rate, float feedback, float dryLevel, float wetLevel)
            {
                Calls.Add("chorus");
                ChorusEnabled = enabled;
                ChorusDelay = delay;
                ChorusDepth = depth;
                ChorusRate = rate;
                ChorusFeedback = feedback;
                ChorusDryLevel = dryLevel;
                ChorusWetLevel = wetLevel;
            }
        }

        public static void Run()
        {
            IAudioProvider? savedProvider = AudioSource.Provider;
            RecordingProvider provider = new RecordingProvider();
            AudioSource.Provider = provider;
            try
            {
                GameObject go = new GameObject("FilterPush");
                AudioSource source = go.AddComponent<AudioSource>();
                source.volume = 0.5f;

                AudioDistortionFilter distortion = go.AddComponent<AudioDistortionFilter>();
                distortion.distortionLevel = 0.75f;
                Check.Equal("The distortion filter pushes its level", 0.75f, provider.DistortionLevel);
                Check.Equal("The distortion filter pushes as enabled", true, provider.DistortionEnabled);

                AudioReverbFilter reverb = go.AddComponent<AudioReverbFilter>();
                reverb.roomSize = 0.6f;
                reverb.damping = 0.3f;
                reverb.wetLevel = 0.8f;
                reverb.dryLevel = 0.4f;
                Check.Equal("The reverb filter pushes its room size", 0.6f, provider.RoomSize);
                Check.Equal("The reverb filter pushes its damping", 0.3f, provider.Damping);
                Check.Equal("The reverb filter pushes its wet level", 0.8f, provider.ReverbWetLevel);
                Check.Equal("The reverb filter pushes its dry level", 0.4f, provider.ReverbDryLevel);
                Check.Equal("The reverb filter pushes as enabled", true, provider.ReverbEnabled);

                AudioChorusFilter chorus = go.AddComponent<AudioChorusFilter>();
                chorus.delay = 25f;
                chorus.depth = 0.7f;
                chorus.rate = 3f;
                chorus.feedback = 0.2f;
                chorus.dryLevel = 0.6f;
                chorus.wetLevel = 0.9f;
                Check.Equal("The chorus filter pushes its delay", 25f, provider.ChorusDelay);
                Check.Equal("The chorus filter pushes its depth", 0.7f, provider.ChorusDepth);
                Check.Equal("The chorus filter pushes its rate", 3f, provider.ChorusRate);
                Check.Equal("The chorus filter pushes its feedback", 0.2f, provider.ChorusFeedback);
                Check.Equal("The chorus filter pushes its dry level", 0.6f, provider.ChorusDryLevel);
                Check.Equal("The chorus filter pushes its wet level", 0.9f, provider.ChorusWetLevel);
                Check.Equal("The chorus filter pushes as enabled", true, provider.ChorusEnabled);

                Check.That("The distortion filter reaches the provider", provider.Calls.Contains("distortion"));
                Check.That("The reverb filter reaches the provider", provider.Calls.Contains("reverb"));
                Check.That("The chorus filter reaches the provider", provider.Calls.Contains("chorus"));

                chorus.enabled = false;
                Check.Equal("A disabled chorus filter pushes as disabled", false, provider.ChorusEnabled);

                UnityEngine.Object.Destroy(go);
            }
            finally
            {
                AudioSource.Provider = savedProvider;
            }
        }
    }
}
