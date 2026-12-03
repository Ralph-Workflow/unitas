using System;
using UnityEngine;

namespace Unitas.PlayerHost.Web.Tests
{
    /// <summary>
    /// The browser host's managed frame path: the clock advances every frame and the
    /// capture framerate branch takes the same delta the desktop host takes.
    /// </summary>
    public static class WebFramePathTests
    {
        public static void Run()
        {
            ClockAdvancesEveryFrame();
            CaptureFramerateBranchTakesTheCaptureDelta();
        }

        private static void ClockAdvancesEveryFrame()
        {
            int before = Time.frameCount;
            double delta = WebFrameClock.TickDelta(0.016);
            Check.That("the frame step returns the wall delta", Math.Abs(delta - 0.016) < 1e-9);
            Check.Equal("the clock counts the frame", before + 1, Time.frameCount);
            Check.That("the clock reports the frame delta", Time.deltaTime > 0f);
            WebFrameClock.TickDelta(0.016);
            Check.Equal("the clock counts the next frame", before + 2, Time.frameCount);
        }

        private static void CaptureFramerateBranchTakesTheCaptureDelta()
        {
            Time.captureFramerate = 30;
            double delta = WebFrameClock.TickDelta(0.016);
            Check.That(
                "the capture framerate picks the capture delta",
                Math.Abs(delta - (1.0 / 30.0)) < 1e-6);
            Time.captureFramerate = 0;
        }
    }
}
