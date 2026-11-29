using System;
using System.Diagnostics;
using System.Globalization;
using Unitas.Bridge;

namespace Unitas.BindingCostProbe
{
    public static class Program
    {
        private const int WarmupCalls = 100000;
        private const int MeasuredCalls = 1000000;
        private const uint ProbeKey = 0;

        public static int Main(string[] args)
        {
            if (args.Length != 2 || args[0] != "binding_call_overhead")
            {
                Console.Error.WriteLine(
                    "usage: Unitas.BindingCostProbe binding_call_overhead <ceiling_ms>");
                return 2;
            }

            double ceilingMs = double.Parse(args[1], CultureInfo.InvariantCulture);
            ulong handle = RuntimeInterop.unitas_runtime_new();
            Check.That("The native runtime handle is created", handle != 0);
            if (handle == 0)
            {
                return 1;
            }

            try
            {
                uint observed = 0;
                for (int index = 0; index < WarmupCalls; index++)
                {
                    observed += RuntimeInterop.unitas_runtime_input_key_state(handle, ProbeKey);
                }

                Stopwatch stopwatch = Stopwatch.StartNew();
                for (int index = 0; index < MeasuredCalls; index++)
                {
                    observed += RuntimeInterop.unitas_runtime_input_key_state(handle, ProbeKey);
                }

                stopwatch.Stop();
                double valueMs = stopwatch.Elapsed.TotalMilliseconds / MeasuredCalls;
                Console.WriteLine(
                    "binding_call_overhead calls: " + MeasuredCalls.ToString(CultureInfo.InvariantCulture) +
                    ", observed key state mask: " + observed.ToString(CultureInfo.InvariantCulture));
                Console.WriteLine(
                    "measurement=binding_call_overhead value_ms=" + Format(valueMs) +
                    " ceiling_ms=" + Format(ceilingMs));
                return Check.FailureCount == 0 ? 0 : 1;
            }
            finally
            {
                RuntimeInterop.unitas_runtime_destroy(handle);
            }
        }

        private static string Format(double value)
        {
            return value.ToString("0.000000", CultureInfo.InvariantCulture);
        }
    }
}
