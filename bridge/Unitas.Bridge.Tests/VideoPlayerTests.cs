using System;
using UnityEngine;
using UnityEngine.Video;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// Hosted video lifecycle: the host polls the live players so their events
    /// fire, and the managed side never advances a player.
    /// </summary>
    public static class VideoPlayerTests
    {
        private sealed class RecordingProvider : IVideoPlayerProvider
        {
            public int StateReads;
            public int AdvanceCalls;
            public int CreateCalls;
            public uint EventBits;
            public string? ErrorMessage;

            public ulong CreatePlayer(ulong entityId)
            {
                CreateCalls++;
                return 4242UL;
            }

            public void DestroyPlayer(ulong playerHandle)
            {
            }

            public bool LoadClip(ulong playerHandle, string path)
            {
                return true;
            }

            public bool Prepare(ulong playerHandle, bool waitForFirstFrame)
            {
                return true;
            }

            public bool Play(ulong playerHandle, bool waitForFirstFrame)
            {
                return true;
            }

            public void Pause(ulong playerHandle)
            {
            }

            public void Stop(ulong playerHandle)
            {
            }

            public void StepForward(ulong playerHandle)
            {
            }

            public void SetTime(ulong playerHandle, double seconds)
            {
            }

            public void SetFrame(ulong playerHandle, long frameIndex)
            {
            }

            public void SetLooping(ulong playerHandle, bool isLooping)
            {
            }

            public void SetPlaybackSpeed(ulong playerHandle, float speed)
            {
            }

            public void SetVolume(ulong playerHandle, float volume)
            {
            }

            public void SetMute(ulong playerHandle, bool mute)
            {
            }

            public void SetAudioOutputMode(ulong playerHandle, VideoAudioOutputMode mode)
            {
            }

            public void SetSendFrameReadyEvents(ulong playerHandle, bool enabled)
            {
            }

            public void SetTargetEntity(ulong playerHandle, ulong targetEntityId)
            {
            }

            public void Advance(ulong playerHandle, double deltaSeconds)
            {
                AdvanceCalls++;
            }

            public bool TryGetState(ulong playerHandle, out VideoPlayerNativeState state)
            {
                StateReads++;
                state = new VideoPlayerNativeState(
                    64u,
                    64u,
                    30UL,
                    30.0,
                    1.0,
                    0L,
                    0.0,
                    1f,
                    true,
                    true,
                    false,
                    false,
                    false,
                    EventBits,
                    ErrorMessage);
                return true;
            }

            public byte[] GetFrameRgba(ulong playerHandle)
            {
                return Array.Empty<byte>();
            }
        }

        public static void Run()
        {
            TheHostPollsTheLivePlayersWithoutAdvancingThem();
            TheErrorEventFiresFromThePoll();
        }

        private static void TheHostPollsTheLivePlayersWithoutAdvancingThem()
        {
            RecordingProvider provider = new RecordingProvider();
            provider.EventBits = 1u << 0;
            IVideoPlayerProvider? saved = VideoPlayer.Provider;
            VideoPlayer.Provider = provider;
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    GameObject go = new GameObject("ProbeVideoPlayer");
                    VideoPlayer player = go.AddComponent<VideoPlayer>();
                    Check.That("the player got a native handle", player.NativePlayerHandle != 0UL);

                    int prepared = 0;
                    player.prepareCompleted += source => prepared++;
                    int readsBeforeTick = provider.StateReads;

                    host.Tick(0.016);
                    Check.That(
                        "the host polls the live video players every tick",
                        provider.StateReads > readsBeforeTick);
                    Check.Equal(
                        "the managed side never advances a player",
                        0,
                        provider.AdvanceCalls);
                    Check.That(
                        "prepareCompleted fires from the poll without a state getter",
                        prepared > 0);

                    host.Tick(0.016);
                    Check.Equal(
                        "no managed path advances the player per frame",
                        0,
                        provider.AdvanceCalls);
                }
            }
            finally
            {
                VideoPlayer.Provider = saved;
            }
        }

        private static void TheErrorEventFiresFromThePoll()
        {
            RecordingProvider provider = new RecordingProvider();
            provider.EventBits = 1u << 5;
            provider.ErrorMessage = "VideoPlayer playback error for 'corrupt.mp4'";
            IVideoPlayerProvider? saved = VideoPlayer.Provider;
            VideoPlayer.Provider = provider;
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    GameObject go = new GameObject("ProbeFailingVideoPlayer");
                    VideoPlayer player = go.AddComponent<VideoPlayer>();
                    Check.That("the failing player got a native handle", player.NativePlayerHandle != 0UL);
                    string? received = null;
                    player.errorReceived += (source, message) => received = message;

                    host.Tick(0.016);
                    Check.Equal(
                        "errorReceived fires from the poll with the native message",
                        "VideoPlayer playback error for 'corrupt.mp4'",
                        received ?? "<none>");
                }
            }
            finally
            {
                VideoPlayer.Provider = saved;
            }
        }
    }
}
