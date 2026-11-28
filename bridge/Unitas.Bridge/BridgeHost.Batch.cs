using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using UnityEngine;

[assembly: InternalsVisibleTo("Unitas.Bridge.Tests")]

namespace Unitas.Bridge
{
    /// <summary>
    /// Managed side of contract C2: one native call dispatches a whole script phase batch.
    /// The native export unitas_runtime_set_script_batch_dispatch may be absent on older
    /// runtimes; registration failure leaves the per-script callback path fully active.
    /// </summary>
    public sealed partial class BridgeHost
    {
        private const uint ScriptBatchKindFixedUpdate = 0;
        private const uint ScriptBatchKindUpdate = 1;
        private const uint ScriptBatchKindLateUpdate = 2;

        private static BridgeHost? _scriptBatchDispatchHost;

        // Roots the delegate so the native function pointer stays callable for the process lifetime.
        private static readonly RuntimeInterop.ScriptBatchDispatchCallback BatchDispatchCallback = ScriptBatchDispatch;

        internal static IntPtr ScriptBatchDispatchFunctionPointer => Marshal.GetFunctionPointerForDelegate(BatchDispatchCallback);

        internal static void ScriptBatchDispatch(uint kind, IntPtr handles, IntPtr deltas, ulong len)
        {
            try
            {
                _scriptBatchDispatchHost?.DispatchScriptBatch(kind, handles, deltas, len);
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.LogException(ex);
            }
        }

        private void RegisterScriptBatchDispatch()
        {
            _scriptBatchDispatchHost = this;
            try
            {
                RuntimeInterop.unitas_runtime_set_script_batch_dispatch(
                    _runtimeHandle,
                    Marshal.GetFunctionPointerForDelegate(BatchDispatchCallback));
            }
            catch (EntryPointNotFoundException)
            {
            }
            catch (DllNotFoundException)
            {
            }
        }

        // Mirrors OnFixedUpdate/OnUpdate/OnLateUpdate: input sync once per batch, scripts run in
        // effective execution order with the native handle order breaking ties, per-script faults
        // stay inside InvokeWithOrigin, and the phase pump runs after the batch. deltas is the
        // per-script wall-clock delta reserved for future use; managed phase methods take no
        // delta argument today.
        internal void DispatchScriptBatch(uint kind, IntPtr handles, IntPtr deltas, ulong len)
        {
            if (len == 0)
            {
                return;
            }

            EnsureInputSystemUpdatedForTick();
            SyncSimulatedTransforms();
            int count = len > (ulong)int.MaxValue ? int.MaxValue : (int)len;
            List<ulong> phaseHandles = new List<ulong>(count);
            for (int index = 0; index < count; index++)
            {
                ulong handle = (ulong)Marshal.ReadInt64(handles, index * sizeof(ulong));
                if (_scripts.TryGetValue(handle, out MonoBehaviour? script) && IsEligible(script))
                {
                    phaseHandles.Add(handle);
                }
            }

            switch (kind)
            {
                case ScriptBatchKindFixedUpdate:
                    DispatchPhaseInExecutionOrder(phaseHandles, script => script.FixedUpdate());
                    PumpFixedSafely();
                    break;
                case ScriptBatchKindUpdate:
                    DispatchPhaseInExecutionOrder(phaseHandles, script => script.Update());
                    break;
                case ScriptBatchKindLateUpdate:
                    DispatchPhaseInExecutionOrder(phaseHandles, script => script.LateUpdate());
                    PumpFrameSafely();
                    break;
                default:
                    return;
            }
        }

        // Managed-only construction for batch-dispatch unit tests; never boots the native
        // runtime, so the native-wired fields stay unset and unused on this path.
        private BridgeHost(bool managedOnly)
        {
            _ = managedOnly;
            _scriptBatchDispatchHost = this;
            _runtimeHandle = 0;
            _defaultSceneProvider = default!;
            _defaultSceneBackend = default!;
            _animationProvider = default!;
            _renderProvider = default!;
            _uiProvider = default!;
            _trailProvider = default!;
            _particleSystemProvider = default!;
            _spriteProvider = default!;
            _scriptableObjectProvider = default!;
            _cinemachineProvider = default!;
            _sceneProvider = default!;
            _sceneBackend = default!;
            _isDomainReloadDisabled = false;
            _createScriptCallback = OnCreateScript;
            _awakeCallback = OnAwake;
            _onEnableCallback = OnOnEnable;
            _startCallback = OnStart;
            _fixedUpdateCallback = OnFixedUpdate;
            _updateCallback = OnUpdate;
            _lateUpdateCallback = OnLateUpdate;
            _onDisableCallback = OnOnDisable;
            _destroyCallback = OnDestroy;
            _collisionCallback = OnCollision;
            _triggerCallback = OnTrigger;
        }

        internal static BridgeHost CreateManagedOnlyForBatchDispatch()
        {
            return new BridgeHost(managedOnly: true);
        }

        internal ulong RegisterScriptForManagedDispatch(MonoBehaviour script)
        {
            ulong handle = _nextScriptHandle++;
            _scripts[handle] = script;
            return handle;
        }
    }
}
