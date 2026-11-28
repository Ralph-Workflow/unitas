using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using UnityEngine;
using Unitas.Bridge;

namespace Unitas.Bridge.Tests
{
    public class BatchRecordingScript : MonoBehaviour
    {
        public string Label = string.Empty;

        public List<string> Log = new List<string>();

        public string ThrowInPhase = string.Empty;

        public override void FixedUpdate()
        {
            Record("FixedUpdate");
        }

        public override void Update()
        {
            Record("Update");
        }

        public override void LateUpdate()
        {
            Record("LateUpdate");
        }

        private void Record(string phase)
        {
            Log.Add(Label + ":" + phase);
            if (ThrowInPhase == phase)
            {
                throw new InvalidOperationException(Label + " " + phase + " failure");
            }
        }
    }

    public sealed class BatchHighOrderScript : BatchRecordingScript
    {
        public override int DefaultExecutionOrderValue => 100;
    }

    public sealed class BatchMidOrderScript : BatchRecordingScript
    {
        public override int DefaultExecutionOrderValue => 0;
    }

    public sealed class BatchLowOrderScript : BatchRecordingScript
    {
        public override int DefaultExecutionOrderValue => -100;
    }

    public static class ScriptBatchDispatchTests
    {
        public static void Run()
        {
            EqualOrdersKeepStableHandleOrderAcrossKinds();
            ExplicitExecutionOrderWinsOverHandleOrder();
            FaultIsolatedAndReportedWithScriptOrigin();
            EmptyBatchIsNoOp();
        }

        private static void EqualOrdersKeepStableHandleOrderAcrossKinds()
        {
            LogRecorder.Clear();
            List<string> log = new List<string>();
            using (BridgeHost host = BridgeHost.CreateManagedOnlyForBatchDispatch())
            using (HostScope scope = new HostScope(host, log))
            {
                Dispatch(scope, kind: 0, delta: 0.02);
                Check.Equal("batch fixed-update keeps stable handle order for equal orders", "a:FixedUpdate,b:FixedUpdate,c:FixedUpdate", JoinedLog(log));
                Dispatch(scope, kind: 2, delta: 0.016);
                Check.Equal("batch late-update keeps stable handle order for equal orders", "a:FixedUpdate,b:FixedUpdate,c:FixedUpdate,a:LateUpdate,b:LateUpdate,c:LateUpdate", JoinedLog(log));
            }

            Check.Equal("no errors recorded for a clean batch", 0, LogRecorder.OfSeverity(LogSeverity.Error).Count);
        }

        private static void ExplicitExecutionOrderWinsOverHandleOrder()
        {
            LogRecorder.Clear();
            List<string> log = new List<string>();
            using (BridgeHost host = BridgeHost.CreateManagedOnlyForBatchDispatch())
            using (HostScope scope = new HostScope(host, log, ordered: true))
            {
                Dispatch(scope, kind: 1, delta: 0.016);
                Check.Equal(
                    "batch update dispatch honors effective execution order over handle order",
                    "c:Update,b:Update,a:Update",
                    JoinedLog(log));
            }

            Check.Equal("no errors recorded for the ordered batch", 0, LogRecorder.OfSeverity(LogSeverity.Error).Count);
        }

        private static void FaultIsolatedAndReportedWithScriptOrigin()
        {
            LogRecorder.Clear();
            List<string> log = new List<string>();
            BatchRecordingScript middle;
            using (BridgeHost host = BridgeHost.CreateManagedOnlyForBatchDispatch())
            using (HostScope scope = new HostScope(host, log, middleThrows: true))
            {
                middle = scope.Middle;
                Dispatch(scope, kind: 1, delta: 0.016);
                Check.That("faulting script ran before throwing", JoinedLog(log).Contains("b:Update", StringComparison.Ordinal));
                Check.That("script after the fault still ran", JoinedLog(log).Contains("c:Update", StringComparison.Ordinal));
                Check.That("later script ran after the faulting one", JoinedLog(log).IndexOf("c:Update", StringComparison.Ordinal) > JoinedLog(log).IndexOf("b:Update", StringComparison.Ordinal));
            }

            IReadOnlyList<LogEntry> errors = LogRecorder.OfSeverity(LogSeverity.Error);
            Check.Equal("one error recorded for the throwing script", 1, errors.Count);
            Check.That("error entry carries the throwing script as origin", errors.Count == 1 && ReferenceEquals(errors[0].Origin, middle));
            Check.That("error entry names the failure", errors.Count == 1 && errors[0].Message.Contains("b Update failure", StringComparison.Ordinal));
        }

        private static void EmptyBatchIsNoOp()
        {
            LogRecorder.Clear();
            List<string> log = new List<string>();
            using (BridgeHost host = BridgeHost.CreateManagedOnlyForBatchDispatch())
            using (HostScope scope = new HostScope(host, log))
            {
                Dispatch(scope, kind: 1, delta: 0.016, count: 0);
            }

            Check.Equal("empty batch invokes no scripts", string.Empty, JoinedLog(log));
            Check.Equal("empty batch records no errors", 0, LogRecorder.OfSeverity(LogSeverity.Error).Count);
        }

        // Invoke through a function pointer: the native runtime reaches the batch entry the same
        // way, so the test exercises the marshalled boundary instead of a direct method call.
        private static void Dispatch(HostScope scope, uint kind, double delta, int count = 3)
        {
            ulong[] handles = scope.Handles;
            double[] deltas = new double[count];
            for (int index = 0; index < count; index++)
            {
                deltas[index] = delta;
            }

            RuntimeInterop.ScriptBatchDispatchCallback dispatch =
                Marshal.GetDelegateForFunctionPointer<RuntimeInterop.ScriptBatchDispatchCallback>(
                    BridgeHost.ScriptBatchDispatchFunctionPointer);

            GCHandle handlesPin = GCHandle.Alloc(handles, GCHandleType.Pinned);
            try
            {
                GCHandle deltasPin = GCHandle.Alloc(deltas, GCHandleType.Pinned);
                try
                {
                    dispatch(kind, handlesPin.AddrOfPinnedObject(), deltasPin.AddrOfPinnedObject(), (ulong)count);
                }
                finally
                {
                    deltasPin.Free();
                }
            }
            finally
            {
                handlesPin.Free();
            }
        }

        private static string JoinedLog(List<string> log)
        {
            return string.Join(",", log);
        }

        private sealed class HostScope : IDisposable
        {
            private readonly BridgeHost _host;
            private readonly List<GameObject> _owners = new List<GameObject>();

            public HostScope(BridgeHost host, List<string> log, bool middleThrows = false, bool ordered = false)
            {
                _host = host;
                if (ordered)
                {
                    // Handle order is a, b, c while the effective execution order is c (-100),
                    // b (0), a (100), so the batch must run them c, b, a.
                    First = Attach<BatchHighOrderScript>("a", log);
                    Middle = Attach<BatchMidOrderScript>("b", log);
                    Last = Attach<BatchLowOrderScript>("c", log);
                }
                else
                {
                    First = Attach<BatchRecordingScript>("a", log);
                    Middle = Attach<BatchRecordingScript>("b", log);
                    Last = Attach<BatchRecordingScript>("c", log);
                }

                Middle.ThrowInPhase = middleThrows ? "Update" : string.Empty;
                Handles = new ulong[3];
                Handles[0] = _host.RegisterScriptForManagedDispatch(First);
                Handles[1] = _host.RegisterScriptForManagedDispatch(Middle);
                Handles[2] = _host.RegisterScriptForManagedDispatch(Last);
            }

            public BatchRecordingScript First { get; }

            public BatchRecordingScript Middle { get; }

            public BatchRecordingScript Last { get; }

            public ulong[] Handles { get; }

            public void Dispose()
            {
                for (int i = 0; i < _owners.Count; i++)
                {
                    UnityEngine.Object.Destroy(_owners[i]);
                }
            }

            private T Attach<T>(string label, List<string> log)
                where T : BatchRecordingScript, new()
            {
                GameObject owner = new GameObject("batch-" + label);
                T script = owner.AddComponent<T>();
                script.Label = label;
                script.Log = log;
                _owners.Add(owner);
                return script;
            }
        }
    }
}
