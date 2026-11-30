using System;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class AudioSchedulingTests
    {
        private const int Rate44100 = 44100;
        private const int Rate48000 = 48000;

        public static void Run()
        {
            TestPlayScheduledUsesAbsoluteMixerSample();
            TestPlayDelayedStillSchedulesByDelaySeconds();
            TestPlayScheduledPastDspTimeStartsOnNextMix();
            TestPlayScheduledAt44100MapsOneSecondToSample44100();
            TestPlayScheduledAt48000MapsOneSecondToSample48000();
            TestPlayScheduledGaplessAdjacentSchedulesAt48000();
        }

        private static void TestPlayScheduledUsesAbsoluteMixerSample()
        {
            using (BridgeHost host = new BridgeHost())
            {
                GameObject go = new GameObject("PlayScheduledAbsolute");
                AudioSource source = go.AddComponent<AudioSource>();
                source.playOnAwake = false;
                source.clip = AudioClip.Create("ScheduledTone", Rate44100, 1, Rate44100);

                double dspTime = 2.5 / Rate44100;
                ulong absoluteSample = (ulong)Math.Round(dspTime * Rate44100);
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
                source.clip = AudioClip.Create("DelayedTone", Rate44100, 1, Rate44100);

                source.PlayDelayed(3f / Rate44100);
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
                source.clip = AudioClip.Create("PastTone", Rate44100, 1, Rate44100);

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

        private static void TestPlayScheduledAt44100MapsOneSecondToSample44100()
        {
            using (BridgeHost host = new BridgeHost())
            {
                Check.Equal(
                    "transport rate for the 44100 boundary case",
                    Rate44100,
                    (int)RuntimeInterop.unitas_runtime_audio_get_device_sample_rate(host.Handle));

                GameObject go = new GameObject("PlayScheduled44100");
                AudioSource source = go.AddComponent<AudioSource>();
                source.playOnAwake = false;
                source.clip = AudioClip.Create("Tone44100", Rate44100, 1, Rate44100);

                source.PlayScheduled(1.0);
                Check.That(
                    "PlayScheduled(1.0) at 44100 is Scheduled before sample 44100",
                    source.state == AudioSourceState.Scheduled);

                host.MixAudio(Rate44100);
                Check.That(
                    "PlayScheduled(1.0) at 44100 stays Scheduled when mixer reaches sample 44100",
                    source.state == AudioSourceState.Scheduled);

                host.MixAudio(1);
                Check.That(
                    "PlayScheduled(1.0) at 44100 starts at sample 44100",
                    source.state == AudioSourceState.Playing);

                UnityEngine.Object.Destroy(go);
                host.Shutdown();
            }
        }

        private static void TestPlayScheduledAt48000MapsOneSecondToSample48000()
        {
            using (BridgeHost host = new BridgeHost())
            {
                Check.Equal(
                    "set live transport rate to 48000",
                    0,
                    RuntimeInterop.unitas_runtime_audio_set_device_sample_rate(host.Handle, (uint)Rate48000));
                Check.Equal(
                    "live transport rate reports 48000",
                    Rate48000,
                    (int)RuntimeInterop.unitas_runtime_audio_get_device_sample_rate(host.Handle));

                GameObject go = new GameObject("PlayScheduled48000");
                AudioSource source = go.AddComponent<AudioSource>();
                source.playOnAwake = false;
                source.clip = AudioClip.Create("Tone48000", Rate48000, 1, Rate48000);

                source.PlayScheduled(1.0);
                Check.That(
                    "PlayScheduled(1.0) at 48000 is Scheduled before sample 48000",
                    source.state == AudioSourceState.Scheduled);

                host.MixAudio(Rate44100);
                Check.That(
                    "PlayScheduled(1.0) at 48000 stays Scheduled past the false 44100 mapping",
                    source.state == AudioSourceState.Scheduled);

                host.MixAudio(Rate48000 - Rate44100);
                Check.That(
                    "PlayScheduled(1.0) at 48000 stays Scheduled when mixer reaches sample 48000",
                    source.state == AudioSourceState.Scheduled);

                host.MixAudio(1);
                Check.That(
                    "PlayScheduled(1.0) at 48000 starts at sample 48000",
                    source.state == AudioSourceState.Playing);

                UnityEngine.Object.Destroy(go);
                host.Shutdown();
            }
        }

        private static void TestPlayScheduledGaplessAdjacentSchedulesAt48000()
        {
            using (BridgeHost host = new BridgeHost())
            {
                Check.Equal(
                    "gapless fixture sets transport rate to 48000",
                    0,
                    RuntimeInterop.unitas_runtime_audio_set_device_sample_rate(host.Handle, (uint)Rate48000));

                const int clipFrames = 64;
                const int startSample = 128;
                double startA = startSample / (double)Rate48000;
                double startB = (startSample + clipFrames) / (double)Rate48000;

                GameObject goA = new GameObject("GaplessA");
                AudioSource sourceA = goA.AddComponent<AudioSource>();
                sourceA.playOnAwake = false;
                sourceA.clip = AudioClip.Create("GaplessToneA", clipFrames, 1, Rate48000);

                GameObject goB = new GameObject("GaplessB");
                AudioSource sourceB = goB.AddComponent<AudioSource>();
                sourceB.playOnAwake = false;
                sourceB.clip = AudioClip.Create("GaplessToneB", clipFrames, 1, Rate48000);

                sourceA.PlayScheduled(startA);
                sourceB.PlayScheduled(startB);
                Check.That(
                    "gapless A is Scheduled before its absolute sample",
                    sourceA.state == AudioSourceState.Scheduled);
                Check.That(
                    "gapless B is Scheduled before its absolute sample",
                    sourceB.state == AudioSourceState.Scheduled);

                host.MixAudio(startSample);
                Check.That(
                    "gapless A stays Scheduled through the sample before start",
                    sourceA.state == AudioSourceState.Scheduled);
                Check.That(
                    "gapless B stays Scheduled while A has not started",
                    sourceB.state == AudioSourceState.Scheduled);

                host.MixAudio(1);
                Check.That(
                    "gapless A starts at its absolute sample",
                    sourceA.state == AudioSourceState.Playing);
                Check.That(
                    "gapless B stays Scheduled until A's clip ends",
                    sourceB.state == AudioSourceState.Scheduled);

                host.MixAudio(clipFrames - 1);
                Check.That(
                    "gapless B stays Scheduled through the sample before its start",
                    sourceB.state == AudioSourceState.Scheduled);
                Check.That(
                    "gapless A has reached the end of its frames as B's start sample arrives",
                    sourceA.state == AudioSourceState.Completed
                        || sourceA.state == AudioSourceState.Playing);

                host.MixAudio(1);
                Check.That(
                    "gapless B starts on the sample adjacent to A's end",
                    sourceB.state == AudioSourceState.Playing);
                Check.That(
                    "gapless A is complete when B starts with no intervening sample",
                    sourceA.state == AudioSourceState.Completed);

                UnityEngine.Object.Destroy(goA);
                UnityEngine.Object.Destroy(goB);
                host.Shutdown();
            }
        }
    }
}
