using System;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class AudioSchedulingTests
    {
        private const int OutputSampleRate = 44100;

        public static void Run()
        {
            TestPlayScheduledUsesAbsoluteMixerSample();
            TestPlayDelayedStillSchedulesByDelaySeconds();
            TestPlayScheduledPastDspTimeStartsOnNextMix();
        }

        private static void TestPlayScheduledUsesAbsoluteMixerSample()
        {
            using (BridgeHost host = new BridgeHost())
            {
                GameObject go = new GameObject("PlayScheduledAbsolute");
                AudioSource source = go.AddComponent<AudioSource>();
                source.playOnAwake = false;
                source.clip = AudioClip.Create("ScheduledTone", OutputSampleRate, 1, OutputSampleRate);

                double dspTime = 2.5 / OutputSampleRate;
                ulong absoluteSample = (ulong)Math.Round(dspTime * OutputSampleRate);
                Check.Equal(
                    "half-sample dspTime maps to the even absolute mixer sample",
                    2,
                    (int)absoluteSample);

                source.PlayScheduled(dspTime);
                Check.That(
                    "PlayScheduled leaves the source Scheduled before the absolute sample",
                    source.state == AudioSourceState.Scheduled);

                host.MixAudio((int)absoluteSample);
                Check.That(
                    "PlayScheduled stays Scheduled through frames before the absolute sample",
                    source.state == AudioSourceState.Scheduled);

                host.MixAudio(1);
                Check.That(
                    "PlayScheduled starts at the absolute mixer sample from dspTime",
                    source.state == AudioSourceState.Playing);

                UnityEngine.Object.Destroy(go);
                host.Shutdown();
            }
        }

        private static void TestPlayDelayedStillSchedulesByDelaySeconds()
        {
            using (BridgeHost host = new BridgeHost())
            {
                GameObject go = new GameObject("PlayDelayedRelative");
                AudioSource source = go.AddComponent<AudioSource>();
                source.playOnAwake = false;
                source.clip = AudioClip.Create("DelayedTone", OutputSampleRate, 1, OutputSampleRate);

                source.PlayDelayed(3f / OutputSampleRate);
                Check.That(
                    "PlayDelayed leaves the source Scheduled",
                    source.state == AudioSourceState.Scheduled);

                host.MixAudio(3);
                Check.That(
                    "PlayDelayed stays Scheduled until the delay elapses",
                    source.state == AudioSourceState.Scheduled);

                host.MixAudio(1);
                Check.That(
                    "PlayDelayed starts once the delay elapses",
                    source.state == AudioSourceState.Playing);

                UnityEngine.Object.Destroy(go);
                host.Shutdown();
            }
        }

        private static void TestPlayScheduledPastDspTimeStartsOnNextMix()
        {
            using (BridgeHost host = new BridgeHost())
            {
                GameObject go = new GameObject("PlayScheduledPast");
                AudioSource source = go.AddComponent<AudioSource>();
                source.playOnAwake = false;
                source.clip = AudioClip.Create("PastTone", OutputSampleRate, 1, OutputSampleRate);

                host.MixAudio(64);
                source.PlayScheduled(0.0);
                Check.That(
                    "PlayScheduled with a past dspTime is Scheduled until the next mix",
                    source.state == AudioSourceState.Scheduled);

                host.MixAudio(1);
                Check.That(
                    "PlayScheduled with a past dspTime starts on the next mix buffer",
                    source.state == AudioSourceState.Playing);

                UnityEngine.Object.Destroy(go);
                host.Shutdown();
            }
        }
    }
}
