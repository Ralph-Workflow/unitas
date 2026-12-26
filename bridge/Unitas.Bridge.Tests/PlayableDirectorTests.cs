using System;
using Unitas.Bridge;
using UnityEngine;
using UnityEngine.Playables;

namespace Unitas.Bridge.Tests
{
    public static class PlayableDirectorTests
    {
        public static void Run()
        {
            using (BridgeHost host = new BridgeHost())
            {
                if (!ReferenceEquals(PlayableDirector.Provider, host))
                {
                    throw new InvalidOperationException("BridgeHost did not register as PlayableDirector.Provider.");
                }

                GameObject go = new GameObject("DirectorOwner");
                PlayableDirector director = go.AddComponent<PlayableDirector>();

                if (director.state != PlayState.Paused)
                {
                    throw new InvalidOperationException($"Expected initial state Paused, got {director.state}.");
                }

                director.wrapMode = DirectorWrapMode.Loop;
                if (director.wrapMode != DirectorWrapMode.Loop)
                {
                    throw new InvalidOperationException($"Expected wrapMode Loop, got {director.wrapMode}.");
                }

                director.time = 1.25;
                if (director.duration <= 0.0 && Math.Abs(director.time) > 1e-6)
                {
                    throw new InvalidOperationException($"Expected clamped time 0 for empty director, got {director.time}.");
                }

                director.Play();
                if (director.state != PlayState.Playing)
                {
                    throw new InvalidOperationException($"Expected state Playing, got {director.state}.");
                }

                director.Pause();
                if (director.state != PlayState.Paused)
                {
                    throw new InvalidOperationException($"Expected state Paused after Pause(), got {director.state}.");
                }

                director.Evaluate();
                director.Stop();
                if (director.state != PlayState.Paused)
                {
                    throw new InvalidOperationException($"Expected state Paused after Stop(), got {director.state}.");
                }
            }

            if (PlayableDirector.Provider != null)
            {
                throw new InvalidOperationException("BridgeHost.Dispose did not clear PlayableDirector.Provider.");
            }
        }
    }
}
