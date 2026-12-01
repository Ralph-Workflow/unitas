namespace Unitas.Bridge.Playtest
{
    public sealed class EditorOpTiming
    {
        public EditorOpTiming(string op, double durationMs, bool ok)
        {
            Op = op;
            DurationMs = durationMs;
            Ok = ok;
        }

        public string Op { get; }

        public double DurationMs { get; }

        public bool Ok { get; }
    }
}
