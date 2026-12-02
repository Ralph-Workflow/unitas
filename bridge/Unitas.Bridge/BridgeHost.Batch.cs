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

        // Providers reject handle 0 and the managed-only path never reaches the native runtime.
        private const ulong ManagedOnlyRuntimeHandle = 1;

        private static BridgeHost? _scriptBatchDispatchHost;

        // Rooted for the lifetime of the process: the native runtime keeps the function pointer.
        internal static readonly RuntimeInterop.ScriptBatchDispatchCallback ScriptBatchDispatchCallback =
            ScriptBatchDispatch;

        // Reused across batches so the dispatch path does not allocate per call.
        private long[] _scriptBatchHandles = Array.Empty<long>();

        // Reused across batches so the dispatch path does not allocate per call.
        private readonly List<ulong> _scriptBatch = new List<ulong>();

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
                RuntimeInterop.unitas_runtime_set_script_batch_dispatch(_runtimeHandle, ScriptBatchDispatchCallback);
            }
            catch (EntryPointNotFoundException)
            {
            }
            catch (DllNotFoundException)
            {
            }
        }

        // Mirrors OnFixedUpdate/OnUpdate/OnLateUpdate: input sync once per batch, scripts run
        // sorted by effective execution order exactly like the per-script phase path, per-script
        // faults stay inside InvokeWithOrigin, and the phase pump runs after the batch. deltas is
        // the per-script wall-clock delta reserved for future use; managed phase methods take no
        // delta argument today.
        internal void DispatchScriptBatch(uint kind, IntPtr handles, IntPtr deltas, ulong len)
        {
            if (len == 0)
            {
                return;
            }

            EnsureInputSystemUpdatedForTick();
            SyncSimulatedTransforms();

            int count = checked((int)len);
            EnsureScriptBatchHandleCapacity(count);
            EnsureScriptBatchCapacity(count);
            Marshal.Copy(handles, _scriptBatchHandles, 0, count);

            List<ulong> batch = _scriptBatch;
            batch.Clear();
            for (int index = 0; index < count; index++)
            {
                batch.Add((ulong)_scriptBatchHandles[index]);
            }

            switch (kind)
            {
                case ScriptBatchKindFixedUpdate:
                    DispatchPhaseInExecutionOrder(batch, script => script.FixedUpdate());
                    PumpFixedSafely();
                    break;
                case ScriptBatchKindUpdate:
                    DispatchPhaseInExecutionOrder(batch, script => script.Update());
                    break;
                case ScriptBatchKindLateUpdate:
                    DispatchPhaseInExecutionOrder(batch, script => script.LateUpdate());
                    PumpFrameSafely();
                    break;
            }
        }

        private void EnsureScriptBatchHandleCapacity(int count)
        {
            if (count <= _scriptBatchHandles.Length)
            {
                return;
            }

            _scriptBatchHandles = new long[Math.Max(count, _scriptBatchHandles.Length * 2)];
        }

        private void EnsureScriptBatchCapacity(int count)
        {
            if (count <= _scriptBatch.Capacity)
            {
                return;
            }

            _scriptBatch.Capacity = Math.Max(count, _scriptBatch.Capacity * 2);
        }

        private BridgeHost(bool managedOnly)
        {
            _ = managedOnly;
            _scriptBatchDispatchHost = this;

            _defaultSceneProvider = new LoadedSceneFileProvider();
            _defaultSceneBackend = new NativeSceneBackend(ManagedOnlyRuntimeHandle);
            _animationProvider = new RuntimeAnimationProvider(ManagedOnlyRuntimeHandle);
            _renderProvider = new RuntimeRenderProvider(ManagedOnlyRuntimeHandle);
            _uiProvider = new RuntimeUiProvider(ManagedOnlyRuntimeHandle);
            _trailProvider = new RuntimeTrailProvider(ManagedOnlyRuntimeHandle);
            _particleSystemProvider = new RuntimeParticleSystemProvider(ManagedOnlyRuntimeHandle);
            _spriteProvider = new RuntimeSpriteProvider(ManagedOnlyRuntimeHandle, () => DataPath);
            _scriptableObjectProvider = new ScriptableObjectProvider(ManagedOnlyRuntimeHandle);
            _cinemachineProvider = new RuntimeCinemachineProvider();
            _navigationProvider = new RuntimeNavigationProvider(ManagedOnlyRuntimeHandle);
            _terrainProvider = new RuntimeTerrainProvider(ManagedOnlyRuntimeHandle);
            _sceneProvider = _defaultSceneProvider;
            _sceneBackend = _defaultSceneBackend;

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
