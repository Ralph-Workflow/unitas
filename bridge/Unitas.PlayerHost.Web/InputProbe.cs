using System;

namespace Unitas.PlayerHost.Web
{
    /// The browser player's input probe. The runtime queues an input event and
    /// applies it when the frame processes the input system, so the state can
    /// only be observed after a frame ran.
    public static class InputProbe
    {
        public static bool Observe(
            Action injectEvent,
            Func<bool> stepFrame,
            Func<double> readState,
            out double stateBefore,
            out double stateAfter)
        {
            stateBefore = readState();
            injectEvent();
            bool framed = stepFrame();
            stateAfter = readState();
            return framed;
        }
    }
}
