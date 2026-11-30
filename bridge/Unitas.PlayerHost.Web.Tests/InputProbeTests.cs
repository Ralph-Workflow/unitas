namespace Unitas.PlayerHost.Web.Tests
{
    public static class InputProbeTests
    {
        public static void Run()
        {
            EventIsInvisibleBeforeTheFrameAndVisibleAfterIt();
        }

        private static void EventIsInvisibleBeforeTheFrameAndVisibleAfterIt()
        {
            bool queued = false;
            int frames = 0;
            double before;
            double after;
            bool framed = InputProbe.Observe(
                () => queued = true,
                () =>
                {
                    frames++;
                    return true;
                },
                () => queued ? 1.0 : 0.0,
                out before,
                out after);

            Check.That("the probe reports that the frame ran", framed);
            Check.That("the state is unchanged before the frame", before == 0.0);
            Check.That("the state shows the event after the frame", after == 1.0);
            Check.Equal("the probe advanced exactly one frame", 1, frames);
        }
    }
}
