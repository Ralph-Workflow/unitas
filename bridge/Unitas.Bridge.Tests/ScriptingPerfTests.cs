using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using Unitas.Bridge.Scripting;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public sealed class ScriptingPerfProbeBehaviour : MonoBehaviour
    {
        public int UpdateCount { get; private set; }

        public override void Update()
        {
            UpdateCount++;
        }
    }

    public static class ScriptingPerfTests
    {
        private const int CallCostWarmupCalls = 20000;
        private const int CallCostMeasuredCalls = 200000;
        private const int BindingWarmupCalls = 100000;
        private const int BindingMeasuredCalls = 1000000;
        private const uint BindingProbeKey = 0;
        private const int PhysicsBindingWarmupCalls = 100000;
        private const int PhysicsBindingMeasuredCalls = 1000000;
        private const int FrameWarmupTicks = 20;
        private const int FrameMeasuredTicks = 200;
        private const double FrameDeltaSeconds = 0.02;
        private const double CallCostCeilingMs = 0.000446;
        private const double BindingCallOverheadCeilingMs = 0.00023;
        private const double PhysicsBindingCallOverheadCeilingMs = 0.001;
        private const double FrameAllocationCeilingBytes = 6566.88;

        public static void Run()
        {
            MeasureScriptingCallCost();
            MeasurePlayerLoopFrameAllocations();
            MeasureBindingCallOverhead();
            MeasurePhysicsBindingCallOverhead();
        }

        private static void MeasureScriptingCallCost()
        {
            ulong handle = RuntimeInterop.unitas_runtime_new();
            Check.That("Scripting perf native runtime handle is created", handle != 0);
            if (handle == 0)
            {
                return;
            }

            try
            {
                double observed = 0.0;
                for (int index = 0; index < CallCostWarmupCalls; index++)
                {
                    observed += RuntimeInterop.unitas_runtime_time_scale(handle);
                }

                Stopwatch stopwatch = Stopwatch.StartNew();
                for (int index = 0; index < CallCostMeasuredCalls; index++)
                {
                    observed += RuntimeInterop.unitas_runtime_time_scale(handle);
                }

                stopwatch.Stop();
                double valueMs = stopwatch.Elapsed.TotalMilliseconds / CallCostMeasuredCalls;
                Console.WriteLine(
                    "scripting_call_cost calls: " + CallCostMeasuredCalls.ToString(CultureInfo.InvariantCulture) +
                    ", observed time scale: " + observed.ToString(CultureInfo.InvariantCulture));
                Console.WriteLine(
                    "measurement=scripting_call_cost value_ms=" + Format(valueMs) +
                    " ceiling_ms=" + Format(CallCostCeilingMs));
            }
            finally
            {
                RuntimeInterop.unitas_runtime_destroy(handle);
            }
        }

        private static void MeasurePlayerLoopFrameAllocations()
        {
            string scenePath = ResolveFixture("crates/unitas-runtime/tests/fixtures/scene_physics_collision.unity");
            Check.That("PlayerLoop allocation scene file exists", File.Exists(scenePath));

            ScriptGlueRegistry.Clear();
            ScriptingPerfProbeBehaviour probe = new ScriptingPerfProbeBehaviour();
            ScriptGlueRegistry.Register(0x1111222233334444UL, 0x5555666677778888UL, () => probe);

            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                for (int index = 0; index < FrameWarmupTicks; index++)
                {
                    host.Tick(FrameDeltaSeconds);
                }

                long before = GC.GetAllocatedBytesForCurrentThread();
                for (int index = 0; index < FrameMeasuredTicks; index++)
                {
                    host.Tick(FrameDeltaSeconds);
                }

                long after = GC.GetAllocatedBytesForCurrentThread();
                Check.That("PlayerLoop dispatch reaches the measured script", probe.UpdateCount > 0);

                long allocatedBytes = after - before;
                double valueBytes = (double)allocatedBytes / FrameMeasuredTicks;
                Console.WriteLine(
                    "playerloop_frame_allocations ticks: " + FrameMeasuredTicks.ToString(CultureInfo.InvariantCulture) +
                    ", allocated bytes: " + allocatedBytes.ToString(CultureInfo.InvariantCulture));
                Console.WriteLine(
                    "measurement=playerloop_frame_allocations value_bytes=" + Format(valueBytes) +
                    " ceiling_bytes=" + Format(FrameAllocationCeilingBytes));
            }
        }

        private static void MeasureBindingCallOverhead()
        {
            ulong handle = RuntimeInterop.unitas_runtime_new();
            Check.That("Binding call overhead native runtime handle is created", handle != 0);
            if (handle == 0)
            {
                return;
            }

            try
            {
                uint observed = 0;
                for (int index = 0; index < BindingWarmupCalls; index++)
                {
                    observed += RuntimeInterop.unitas_runtime_input_key_state(handle, BindingProbeKey);
                }

                Stopwatch stopwatch = Stopwatch.StartNew();
                for (int index = 0; index < BindingMeasuredCalls; index++)
                {
                    observed += RuntimeInterop.unitas_runtime_input_key_state(handle, BindingProbeKey);
                }

                stopwatch.Stop();
                double valueMs = stopwatch.Elapsed.TotalMilliseconds / BindingMeasuredCalls;
                Console.WriteLine(
                    "binding_call_overhead calls: " + BindingMeasuredCalls.ToString(CultureInfo.InvariantCulture) +
                    ", observed key state mask: " + observed.ToString(CultureInfo.InvariantCulture));
                Console.WriteLine(
                    "measurement=binding_call_overhead value_ms=" + Format(valueMs) +
                    " ceiling_ms=" + Format(BindingCallOverheadCeilingMs));
            }
            finally
            {
                RuntimeInterop.unitas_runtime_destroy(handle);
            }
        }

        private static void MeasurePhysicsBindingCallOverhead()
        {
            ulong handle = RuntimeInterop.unitas_runtime_new();
            Check.That("Physics binding call overhead native runtime handle is created", handle != 0);
            if (handle == 0)
            {
                return;
            }

            try
            {
                ulong entity = RuntimeInterop.unitas_runtime_object_create(handle, 0, 0);
                Check.That("Physics binding call probe entity is created", entity != 0);
                int created = RuntimeInterop.unitas_runtime_object_create_body(handle, entity, 0, 0.45, 0.0, 0.0, 0.0, 0.0, 0);
                Check.Equal("Physics binding call probe body is created", 0, created);
                IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(handle, 24);
                Check.That("Physics binding call probe path buffer is available", buffer != IntPtr.Zero);
                if (entity == 0 || created != 0 || buffer == IntPtr.Zero)
                {
                    return;
                }

                int status = 0;
                for (int index = 0; index < PhysicsBindingWarmupCalls; index++)
                {
                    status = RuntimeInterop.unitas_runtime_body_velocity(handle, entity, buffer);
                }

                Check.Equal("Physics binding call probe reads the body velocity", 0, status);
                if (status != 0)
                {
                    return;
                }

                Stopwatch stopwatch = Stopwatch.StartNew();
                for (int index = 0; index < PhysicsBindingMeasuredCalls; index++)
                {
                    status = RuntimeInterop.unitas_runtime_body_velocity(handle, entity, buffer);
                }

                stopwatch.Stop();
                double valueMs = stopwatch.Elapsed.TotalMilliseconds / PhysicsBindingMeasuredCalls;
                byte[] velocityBytes = new byte[24];
                Marshal.Copy(buffer, velocityBytes, 0, velocityBytes.Length);
                Console.WriteLine(
                    "physics_binding_call_overhead calls: " + PhysicsBindingMeasuredCalls.ToString(CultureInfo.InvariantCulture) +
                    ", observed body velocity x: " + BitConverter.ToDouble(velocityBytes, 0).ToString(CultureInfo.InvariantCulture) +
                    ", observed call status: " + status.ToString(CultureInfo.InvariantCulture));
                Console.WriteLine(
                    "measurement=physics_binding_call_overhead value_ms=" + Format(valueMs) +
                    " ceiling_ms=" + Format(PhysicsBindingCallOverheadCeilingMs));
            }
            finally
            {
                RuntimeInterop.unitas_runtime_destroy(handle);
            }
        }

        private static string ResolveFixture(string relativePath)
        {
            return File.Exists(relativePath)
                ? Path.GetFullPath(relativePath)
                : Path.GetFullPath("../../../../../" + relativePath);
        }

        private static string Format(double value)
        {
            return value.ToString("0.000000", CultureInfo.InvariantCulture);
        }
    }
}
