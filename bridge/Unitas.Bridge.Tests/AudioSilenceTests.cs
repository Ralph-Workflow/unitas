using System;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The inspectable silence reason surface: a listener pause reports the
    /// gameplay paused reason, the listener never pauses the application, and
    /// unpausing restores the audible reason.
    /// </summary>
    public static class AudioSilenceTests
    {
        public static void Run()
        {
            TheListenerPauseReportsTheGameplayPausedReason();
        }

        private static void TheListenerPauseReportsTheGameplayPausedReason()
        {
            bool savedPause = AudioListener.pause;
            AudioListener.pause = false;
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    GameObject listenerGo = new GameObject("SilenceListener");
                    AudioListener listener = listenerGo.AddComponent<AudioListener>();
                    listener.forward = new Vector3(0f, 0f, 1f);

                    GameObject sourceGo = new GameObject("SilenceSource");
                    AudioSource source = sourceGo.AddComponent<AudioSource>();
                    source.playOnAwake = false;
                    source.clip = AudioClip.Create("SilenceTone", 4410, 1, 44100);
                    source.Play();

                    // The runtime opens its player loop on the second tick, so
                    // the source only reports a reason once a frame mixed.
                    host.Tick(0.016);
                    host.Tick(0.016);
                    ulong entityId = source.EnsureNativeEntityId();
                    Check.That("the source has a native entity", entityId != 0UL);
                    Check.Equal(
                        "the source is audible before the listener pauses it",
                        AudioSilenceReason.None.ToString(),
                        source.silenceReason.ToString());

                    AudioListener.pause = true;
                    host.Tick(0.016);
                    Check.Equal(
                        "a listener pause reports the gameplay paused reason",
                        AudioSilenceReason.GameplayPaused.ToString(),
                        source.silenceReason.ToString());
                    Check.Equal(
                        "the native reason agrees with the managed reason",
                        AudioSilenceReason.GameplayPaused.ToString(),
                        host.GetAudioSilenceReason(entityId).ToString());
                    Check.That(
                        "the listener pause does not pause the application",
                        !host.IsPaused);

                    AudioListener.pause = false;
                    host.Tick(0.016);
                    Check.Equal(
                        "unpausing the listener restores the audible reason",
                        AudioSilenceReason.None.ToString(),
                        source.silenceReason.ToString());
                    Check.Equal(
                        "the native reason returns to None after the unpause",
                        AudioSilenceReason.None.ToString(),
                        host.GetAudioSilenceReason(entityId).ToString());
                }
            }
            finally
            {
                AudioListener.pause = savedPause;
            }
        }
    }
}
