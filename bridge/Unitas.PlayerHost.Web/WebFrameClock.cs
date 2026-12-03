using UnityEngine;

namespace Unitas.PlayerHost.Web
{
    /// <summary>
    /// The managed clock step of the browser host's frame path. The desktop host advances
    /// the clock before it ticks the runtime, and takes the tick delta from the capture
    /// framerate when one is set; the browser host takes the same step.
    /// </summary>
    public static class WebFrameClock
    {
        /// <summary>
        /// Advances the managed clock by one frame and returns the delta the runtime tick
        /// runs with.
        /// </summary>
        public static double TickDelta(double deltaSeconds)
        {
            Time.Advance(deltaSeconds);
            return Time.captureFramerate > 0 ? Time.unscaledDeltaTime : deltaSeconds;
        }
    }
}
