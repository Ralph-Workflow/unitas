using System;
using System.Globalization;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using UnityEngine;
using Unitas.Bridge;

namespace Unitas.Bridge.Tests
{
    public sealed class DispatchAllocationProbeScript : MonoBehaviour
    {
        public int CallCount;

        public override void FixedUpdate()
        {
            CallCount++;
        }

        public override void Update()
        {
            CallCount++;
        }

        public override void LateUpdate()
        {
            CallCount++;
        }
    }

    internal static class DispatchAllocationTestEntry
    {
        [ModuleInitializer]
        internal static void RunOnFirstShard()
        {
            string[] args = Environment.GetCommandLineArgs();
            if (IsPerfMode(args) || !IsFirstShard(args))
            {
                return;
            }

            DispatchAllocationTests.Run();
        }

        private static bool IsPerfMode(string[] args)
        {
            for (int i = 0; i < args.Length; i++)
            {
                if (string.Equals(args[i], "--perf", StringComparison.Ordinal))
                {
                    return true;
                }
            }
            return false;
        }

        private static bool IsFirstShard(string[] args)
        {
            for (int i = 0; i < args.Length - 1; i++)
            {
                if (!string.Equals(args[i], "--shard", StringComparison.Ordinal))
                {
                    continue;
                }
                string[] parts = args[i + 1].Split('/');
                return parts.Length == 2 && string.Equals(parts[0], "1", StringComparison.Ordinal);
            }
            return true;
        }
    }

    public static class DispatchAllocationTests
    {
        private const int ScriptCount = 3;
        private const int MeasuredDispatches = 32;

        public static void Run()
        {
            try
            {
                WarmedBatchDispatchDoesNotAllocate();
            }
            catch (Exception error)
            {
                Check.That("Dispatch allocation checks ran without an unexpected failure: " + error.Message, false);
            }
        }

        private static void WarmedBatchDispatchDoesNotAllocate()
        {
            LogRecorder.Clear();
            using (BridgeHost host = BridgeHost.CreateManagedOnlyForBatchDispatch())
            {
                DispatchAllocationProbeScript[] scripts = new DispatchAllocationProbeScript[ScriptCount];
                ulong[] handles = new ulong[ScriptCount];
                for (int index = 0; index < ScriptCount; index++)
                {
                    GameObject owner = new GameObject("dispatch-allocation-" + index);
                    DispatchAllocationProbeScript script = owner.AddComponent<DispatchAllocationProbeScript>();
                    scripts[index] = script;
                    handles[index] = host.RegisterScriptForManagedDispatch(script);
                }

                IntPtr handleBuffer = Marshal.AllocHGlobal(ScriptCount * sizeof(ulong));
                IntPtr deltaBuffer = Marshal.AllocHGlobal(ScriptCount * sizeof(double));
                try
                {
                    for (int index = 0; index < ScriptCount; index++)
                    {
                        Marshal.WriteInt64(handleBuffer, index * sizeof(ulong), (long)handles[index]);
                        Marshal.WriteInt64(deltaBuffer, index * sizeof(double), BitConverter.DoubleToInt64Bits(0.016));
                    }

                    for (uint kind = 0; kind <= 2; kind++)
                    {
                        // Warm up: the first dispatch of a kind pays one-time costs (input sync).
                        Dispatch(kind, handleBuffer, deltaBuffer);

                        long before = GC.GetAllocatedBytesForCurrentThread();
                        for (int index = 0; index < MeasuredDispatches; index++)
                        {
                            Dispatch(kind, handleBuffer, deltaBuffer);
                        }
                        long delta = GC.GetAllocatedBytesForCurrentThread() - before;

                        Console.WriteLine(
                            "measurement=dispatch_batch_allocations kind: " + kind.ToString(CultureInfo.InvariantCulture) +
                            ", dispatches: " + MeasuredDispatches.ToString(CultureInfo.InvariantCulture) +
                            ", allocated bytes: " + delta.ToString(CultureInfo.InvariantCulture));
                        Check.That(
                            "warmed batch dispatch allocates no managed memory for phase kind " +
                            kind.ToString(CultureInfo.InvariantCulture) +
                            " (delta " + delta.ToString(CultureInfo.InvariantCulture) + " bytes)",
                            delta == 0);
                    }

                    for (int index = 0; index < ScriptCount; index++)
                    {
                        Check.That(
                            "probe script " + index.ToString(CultureInfo.InvariantCulture) +
                            " ran every measured dispatch",
                            scripts[index].CallCount == 3 * (MeasuredDispatches + 1));
                    }
                }
                finally
                {
                    Marshal.FreeHGlobal(handleBuffer);
                    Marshal.FreeHGlobal(deltaBuffer);
                }
            }
        }

        private static void Dispatch(uint kind, IntPtr handleBuffer, IntPtr deltaBuffer)
        {
            BridgeHost.ScriptBatchDispatchCallback(kind, handleBuffer, deltaBuffer, (ulong)ScriptCount);
        }
    }
}
