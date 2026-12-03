using System;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class PlayClipAtPointTests
    {
        private const int SampleRate = 44100;
        private const int ClipFrames = 64;

        public static void Run()
        {
            TestNullClipNoops();
            TestMixShowsEnergyAtPosition();
            TestPositionAffectsAttenuationAndPan();
            TestTempVoiceAbsentAfterClipEnds();
            TestPendingDestroyDoesNotLeakIntoNextHost();
        }

        private static void TestNullClipNoops()
        {
            using (BridgeHost host = new BridgeHost())
            {
                AudioSource.PlayClipAtPoint(null, Vector3.zero);
                Check.That(
                    "null PlayClipAtPoint leaves no One shot audio object",
                    GameObject.Find("One shot audio") == null);
            }
        }

        private static void TestMixShowsEnergyAtPosition()
        {
            using (BridgeHost host = new BridgeHost())
            {
                AudioClip clip = AudioClip.Create("ClipAtPointTone", ClipFrames, 1, SampleRate);
                AudioSource.PlayClipAtPoint(clip, new Vector3(0f, 0f, 1f), 1f);
                GameObject? temp = GameObject.Find("One shot audio");
                Check.That("PlayClipAtPoint creates One shot audio GameObject", temp != null);
                Check.That(
                    "PlayClipAtPoint temp AudioSource is playing",
                    temp!.GetComponent<AudioSource>() != null
                        && temp.GetComponent<AudioSource>()!.isPlaying);

                float[] mixed = host.MixAudio(ClipFrames / 2);
                float peak = Peak(mixed);
                Check.That(
                    "PlayClipAtPoint mix carries clip energy at the play position",
                    peak > 0.05f);

                UnityEngine.Object.DestroyImmediate(temp);
            }
        }

        private static void TestPositionAffectsAttenuationAndPan()
        {
            using (BridgeHost host = new BridgeHost())
            {
                AudioClip clip = AudioClip.Create("ClipAtPointSpatial", ClipFrames, 1, SampleRate);

                AudioSource.PlayClipAtPoint(clip, new Vector3(0f, 0f, 1f), 1f);
                GameObject? nearGo = GameObject.Find("One shot audio");
                Check.That("near PlayClipAtPoint creates a temp object", nearGo != null);
                AudioSource nearSource = nearGo!.GetComponent<AudioSource>()!;
                nearSource.minDistance = 1f;
                nearSource.maxDistance = 50f;
                float nearPeak = Peak(host.MixAudio(8));
                UnityEngine.Object.DestroyImmediate(nearGo);

                AudioSource.PlayClipAtPoint(clip, new Vector3(0f, 0f, 40f), 1f);
                GameObject? farGo = GameObject.Find("One shot audio");
                Check.That("far PlayClipAtPoint creates a temp object", farGo != null);
                AudioSource farSource = farGo!.GetComponent<AudioSource>()!;
                farSource.minDistance = 1f;
                farSource.maxDistance = 50f;
                float farPeak = Peak(host.MixAudio(8));
                UnityEngine.Object.DestroyImmediate(farGo);
                Check.That(
                    "farther PlayClipAtPoint attenuates vs near control",
                    farPeak < nearPeak * 0.5f);

                AudioSource.PlayClipAtPoint(clip, new Vector3(-5f, 0f, 0f), 1f);
                GameObject? leftGo = GameObject.Find("One shot audio");
                Check.That("left PlayClipAtPoint creates a temp object", leftGo != null);
                float[] leftMix = host.MixAudio(8);
                float leftL = ChannelEnergy(leftMix, 0);
                float leftR = ChannelEnergy(leftMix, 1);
                UnityEngine.Object.DestroyImmediate(leftGo);
                Check.That(
                    "left PlayClipAtPoint pans toward the left channel",
                    leftL > leftR);
            }
        }

        private static void TestTempVoiceAbsentAfterClipEnds()
        {
            using (BridgeHost host = new BridgeHost())
            {
                AudioClip clip = AudioClip.Create("ClipAtPointCleanup", ClipFrames, 1, SampleRate);
                float lifetime = clip.length;
                AudioSource.PlayClipAtPoint(clip, new Vector3(0f, 0f, 1f), 1f);
                Check.That(
                    "temp One shot audio exists while playing",
                    GameObject.Find("One shot audio") != null);

                host.MixAudio(ClipFrames + 4);
                host.Tick(lifetime + 0.05);
                Check.That(
                    "temp One shot audio is destroyed after playback ends",
                    GameObject.Find("One shot audio") == null);
                AudioSource[] remaining = UnityEngine.Object.FindObjectsOfType<AudioSource>();
                Check.Equal(
                    "no AudioSource remains after PlayClipAtPoint cleanup",
                    0,
                    remaining.Length);
            }
        }

        private static void TestPendingDestroyDoesNotLeakIntoNextHost()
        {
            GameObject leftover = new GameObject("Dead host audio");
            AudioSource leftoverSource = leftover.AddComponent<AudioSource>();
            using (BridgeHost host = new BridgeHost())
            {
                UnityEngine.Object.Destroy(leftoverSource, 0.5f);
                host.Tick(0.1f);
            }

            Check.That(
                "a destroy queued by a dead host dies with that host",
                leftoverSource == null);

            using (BridgeHost host = new BridgeHost())
            {
                host.Tick(1.0f);
                Check.That(
                    "the next host keeps no AudioSource of the dead host",
                    UnityEngine.Object.FindObjectsOfType<AudioSource>().Length == 0);

                UnityEngine.Object.DestroyImmediate(leftover);
                int before = UnityEngine.Object.FindObjectsOfType<AudioSource>().Length;
                AudioClip clip = AudioClip.Create("ClipAtPointAfterDeadHost", ClipFrames, 1, SampleRate);
                AudioSource.PlayClipAtPoint(clip, new Vector3(0f, 0f, 1f), 1f);
                host.MixAudio(ClipFrames + 4);
                host.Tick(clip.length + 0.05);
                Check.That(
                    "the next host destroys its own one shot audio",
                    GameObject.Find("One shot audio") == null);
                Check.Equal(
                    "the next host's one shot cleanup leaves no AudioSource behind",
                    before,
                    UnityEngine.Object.FindObjectsOfType<AudioSource>().Length);
            }
        }

        private static float Peak(float[] samples)
        {
            float peak = 0f;
            for (int i = 0; i < samples.Length; i++)
            {
                float abs = Math.Abs(samples[i]);
                if (abs > peak)
                {
                    peak = abs;
                }
            }

            return peak;
        }

        private static float ChannelEnergy(float[] interleaved, int channel)
        {
            float sum = 0f;
            for (int i = channel; i < interleaved.Length; i += 2)
            {
                sum += Math.Abs(interleaved[i]);
            }

            return sum;
        }
    }
}
