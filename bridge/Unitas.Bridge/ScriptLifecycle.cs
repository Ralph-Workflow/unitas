using System;
using System.Collections.Generic;
using Unitas.Bridge.Scripting;
using Unity.Netcode;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace Unitas.Bridge
{
    /// <summary>
    /// Watches the lifecycle callbacks a script actually executed. The engine dispatches a
    /// script's Unity-style lifecycle through the script's message handler, so a handler
    /// that accepted a lifecycle message proves the script's own callback body ran.
    /// </summary>
    public sealed class ScriptLifecycleProbe : IUnitasMessageHandler
    {
        private static readonly string[] LifecyclePhases = { "Awake", "OnEnable", "Start" };

        private readonly IUnitasMessageHandler? _inner;
        private readonly HashSet<string> _observed = new HashSet<string>(StringComparer.Ordinal);

        private readonly HashSet<string> _invoked = new HashSet<string>(StringComparer.Ordinal);

        private ScriptLifecycleProbe(IUnitasMessageHandler? inner)
        {
            _inner = inner;
        }

        /// <summary>
        /// Wraps the script's message handler so the lifecycle it runs becomes observable.
        /// </summary>
        public static ScriptLifecycleProbe Install(MonoBehaviour script)
        {
            ScriptLifecycleProbe probe = new ScriptLifecycleProbe(script.MessageHandler);
            script.MessageHandler = probe;
            return probe;
        }

        /// <summary>
        /// True when the script's own callback for <paramref name="phase"/> ran.
        /// </summary>
        public bool ObservedPhase(string phase)
        {
            return _observed.Contains(phase);
        }

        /// <summary>
        /// True when the engine's own lifecycle body dispatched the phase. The engine's
        /// body runs only when the script does not declare its own override of the
        /// callback, so a phase the probe never saw means the script's override ran.
        /// </summary>
        public bool InvokedPhase(string phase)
        {
            return _invoked.Contains(phase);
        }

        public bool Dispatch(string message)
        {
            MarkInvoked(message);
            try
            {
                IUnitasMessageHandler? inner = _inner;
                bool handled = inner != null && inner.Dispatch(message);
                if (handled)
                {
                    Record(message);
                }

                return handled;
            }
            catch
            {
                // The script's callback ran and faulted; the lifecycle still happened.
                Record(message);
                throw;
            }
        }

        public bool Dispatch<T>(string message, T argument)
        {
            MarkInvoked(message);
            try
            {
                IUnitasMessageHandler? inner = _inner;
                bool handled = inner != null && inner.Dispatch<T>(message, argument);
                if (handled)
                {
                    Record(message);
                }

                return handled;
            }
            catch
            {
                Record(message);
                throw;
            }
        }

        private void Record(string message)
        {
            if (IsLifecyclePhase(message))
            {
                _observed.Add(message);
            }
        }

        private void MarkInvoked(string message)
        {
            if (IsLifecyclePhase(message))
            {
                _invoked.Add(message);
            }
        }

        private static bool IsLifecyclePhase(string message)
        {
            for (int i = 0; i < LifecyclePhases.Length; i++)
            {
                if (string.Equals(LifecyclePhases[i], message, StringComparison.Ordinal))
                {
                    return true;
                }
            }

            return false;
        }
    }

    /// <summary>
    /// Runs a script callback with the script as the log origin and inside the engine's
    /// callback scope, so a throwing script never leaves the engine's scope open.
    /// </summary>
    public static class ScriptLifecycle
    {
        public static void InvokeWithOrigin(MonoBehaviour script, Action? callback, Action<MonoBehaviour>? scriptCallback)
        {
            UnityEngine.Object? previousOrigin = LogRecorder.CurrentOrigin;
            LogRecorder.CurrentOrigin = script;
            SceneManager.EnterCallbackScope();
            try
            {
                if (scriptCallback != null)
                {
                    scriptCallback(script);
                }
                else
                {
                    callback!();
                }
            }
            finally
            {
                SceneManager.ExitCallbackScope();
                LogRecorder.CurrentOrigin = previousOrigin;
            }
        }
    }

    /// <summary>
    /// Binds the native scene's script entities to managed scripts, runs the engine's
    /// lifecycle over them, and records the scripts whose lifecycle callback actually ran.
    /// </summary>
    public sealed class ScriptLifecycleHost
    {
        private const uint CollisionPhaseEnter = 0;
        private const uint CollisionPhaseStay = 1;
        private const uint CollisionPhaseExit = 2;
        private const uint ContactPhase2DFlag = 0x100;

        private readonly Dictionary<ulong, LifecycleEntry> _scripts = new Dictionary<ulong, LifecycleEntry>();
        private readonly Dictionary<ulong, List<ulong>> _entityScriptHandles = new Dictionary<ulong, List<ulong>>();

        // The game objects the browser host materialized for the entities of a contact that
        // carry no script.
        private readonly Dictionary<ulong, GameObject> _entityGameObjects = new Dictionary<ulong, GameObject>();
        private ulong _nextHandle = 1;

        /// <summary>
        /// The packaged scripts the native scene bound to a managed script.
        /// </summary>
        public int SceneBoundScriptCount { get; private set; }

        /// <summary>
        /// The packaged scripts whose lifecycle callback actually executed script code.
        /// </summary>
        public int InitializedScriptCount { get; private set; }

        /// <summary>
        /// The first fault that stopped the packaged scripts from running; empty when none did.
        /// </summary>
        public string FailureReason { get; private set; } = string.Empty;

        /// <summary>
        /// The packaged scripts whose lifecycle callback faulted. A faulting script does not
        /// stop the other scripts; the count and the reason report it.
        /// </summary>
        public int LifecycleFaultCount { get; private set; }

        /// <summary>
        /// The first fault a packaged script's lifecycle callback raised; empty when none did.
        /// </summary>
        public string LifecycleFailureReason { get; private set; } = string.Empty;

        /// <summary>
        /// Creates the managed script for a native scene entity and attaches it to that
        /// entity. Returns zero when the packaged payload bound no script to the guid.
        /// </summary>
        public ulong CreateScript(ulong entity, ulong guidHi, ulong guidLo)
        {
            try
            {
                return CreateScriptCore(entity, guidHi, guidLo);
            }
            catch (Exception ex) when (ex is not OutOfMemoryException)
            {
                // The native runtime calls this across the unmanaged boundary, where an
                // exception would abort the player; a faulting script is reported instead.
                RecordLifecycleFault("create script: " + ex.Message);
                return 0UL;
            }
        }

        private ulong CreateScriptCore(ulong entity, ulong guidHi, ulong guidLo)
        {
            if (!ScriptGlueRegistry.TryCreate(guidHi, guidLo, out MonoBehaviour? created, out _))
            {
                return 0UL;
            }

            if (created is null)
            {
                return 0UL;
            }

            string scriptName = ScriptTypeName(created);
            SceneAttachment.AttachScriptToEntity(created, entity, scriptName);
            if (!SceneAttachment.HasSceneEntity(created.gameObject))
            {
                RecordLifecycleFault(scriptName + ": the script did not bind to a native scene entity");
            }

            ScriptLifecycleProbe probe = ScriptLifecycleProbe.Install(created);
            ulong handle = _nextHandle++;
            _scripts[handle] = new LifecycleEntry(created, probe, entity);
            if (!_entityScriptHandles.TryGetValue(entity, out List<ulong>? handles))
            {
                handles = new List<ulong>();
                _entityScriptHandles[entity] = handles;
            }

            handles.Add(handle);
            SceneBoundScriptCount++;
            return handle;
        }

        /// <summary>
        /// The script bound to a lifecycle handle.
        /// </summary>
        public bool TryGetScript(ulong handle, out MonoBehaviour script)
        {
            script = null!;
            if (!_scripts.TryGetValue(handle, out LifecycleEntry? entry) || entry == null)
            {
                return false;
            }
            script = entry.Script;
            return true;
        }
        /// <summary>
        /// The game object the native entity's script lives on.
        /// </summary>
        public bool TryGetScriptOwner(ulong entity, out GameObject owner)
        {
            owner = null!;
            if (!_entityScriptHandles.TryGetValue(entity, out List<ulong>? handles)
                || handles.Count == 0
                || !_scripts.TryGetValue(handles[0], out LifecycleEntry? entry)
                || entry == null)
            {
                return false;
            }
            GameObject? candidate = entry.Script.gameObject;
            if (candidate == null || candidate.IsDestroyed)
            {
                return false;
            }
            owner = candidate;
            return true;
        }
        /// <summary>
        /// The game objects the native scene bound to a script, keyed by the native entity.
        /// </summary>
        public List<KeyValuePair<ulong, GameObject>> GetBoundOwners()
        {
            List<KeyValuePair<ulong, GameObject>> owners = new List<KeyValuePair<ulong, GameObject>>();
            foreach (KeyValuePair<ulong, List<ulong>> entry in _entityScriptHandles)
            {
                if (entry.Value.Count == 0
                    || !_scripts.TryGetValue(entry.Value[0], out LifecycleEntry? lifecycle)
                    || lifecycle == null)
                {
                    continue;
                }
                GameObject? owner = lifecycle.Script.gameObject;
                if (owner == null || owner.IsDestroyed)
                {
                    continue;
                }
                owners.Add(new KeyValuePair<ulong, GameObject>(entry.Key, owner));
            }
            return owners;
        }
        /// <summary>
        /// Seeds the owner's transform from the position the physics provider reports for
        /// the native body, so a script reads the simulated position and not its spawn point.
        /// </summary>
        public bool SeedTransformFromBody(GameObject owner, ulong entity)
        {
            IPhysicsProvider? provider = Physics.Provider;
            if (provider == null || owner == null || owner.IsDestroyed)
            {
                return false;
            }
            if (!provider.TryGetBodyPosition(entity, out Vector3 position))
            {
                return false;
            }
            owner.transform.SeedPositionFromNative(position);
            return true;
        }
        /// <summary>Runs the engine's Awake callback for a bound script.</summary>
        public void Awake(ulong handle)
        {
            RunLifecycle(handle, "Awake", static script => script.Awake());
        }

        /// <summary>Runs the engine's OnEnable callback for a bound script.</summary>
        public void OnEnable(ulong handle)
        {
            RunLifecycle(handle, "OnEnable", static script => script.OnEnable());
        }

        /// <summary>Runs the engine's Start callback for a bound script.</summary>
        public void Start(ulong handle)
        {
            RunLifecycle(handle, "Start", static script => script.Start());
        }

        /// <summary>Runs the engine's FixedUpdate callback for a bound script.</summary>
        public void FixedUpdate(ulong handle)
        {
            RunPhase(handle, "FixedUpdate", static script => script.FixedUpdate());
        }

        /// <summary>Runs the engine's Update callback for a bound script.</summary>
        public void Update(ulong handle)
        {
            RunPhase(handle, "Update", static script => script.Update());
        }

        /// <summary>Runs the engine's LateUpdate callback for a bound script.</summary>
        public void LateUpdate(ulong handle)
        {
            RunPhase(handle, "LateUpdate", static script => script.LateUpdate());
        }

        /// <summary>Runs the engine's OnDisable callback for a bound script.</summary>
        public void OnDisable(ulong handle)
        {
            RunPhase(handle, "OnDisable", static script => script.OnDisable());
        }

        /// <summary>
        /// Runs the engine's OnDestroy callback for a bound script and forgets the script:
        /// the native runtime does not reach a script again after it destroyed it.
        /// </summary>
        public void Destroy(ulong handle)
        {
            RunPhase(handle, "OnDestroy", static script => script.OnDestroy());
            if (!_scripts.TryGetValue(handle, out LifecycleEntry? entry))
            {
                return;
            }

            ForgetScript(handle, entry);
        }

        /// <summary>
        /// Runs the engine's collision callbacks for the scripts bound to the two entities.
        /// </summary>
        public void Collision(ulong entityA, ulong entityB, uint phase)
        {
            DispatchContact(entityA, entityB, phase, isTrigger: false);
        }

        /// <summary>
        /// Runs the engine's trigger callbacks for the scripts bound to the two entities.
        /// </summary>
        public void Trigger(ulong entityA, ulong entityB, uint phase)
        {
            DispatchContact(entityA, entityB, phase, isTrigger: true);
        }

        /// <summary>
        /// Runs the network spawn callback for the script bound to a lifecycle handle.
        /// </summary>
        public void OnNetworkSpawn(ulong handle)
        {
            RunNetCallback(handle, "OnNetworkSpawn");
        }

        /// <summary>
        /// Runs the network despawn callback for the script bound to a lifecycle handle.
        /// </summary>
        public void OnNetworkDespawn(ulong handle)
        {
            RunNetCallback(handle, "OnNetworkDespawn");
        }

        /// <summary>
        /// Runs the gained ownership callback for the script bound to a lifecycle handle.
        /// </summary>
        public void OnGainedOwnership(ulong handle)
        {
            RunNetCallback(handle, "OnGainedOwnership");
        }

        /// <summary>
        /// Runs the lost ownership callback for the script bound to a lifecycle handle.
        /// </summary>
        public void OnLostOwnership(ulong handle)
        {
            RunNetCallback(handle, "OnLostOwnership");
        }

        /// <summary>
        /// Runs the value changed callback for the script bound to a lifecycle handle.
        /// </summary>
        public void OnValueChanged<T>(ulong handle, T previousValue, T newValue)
        {
            if (!_scripts.TryGetValue(handle, out LifecycleEntry? entry))
            {
                return;
            }

            IUnitasMessageHandler? handler = entry.Script.MessageHandler;
            if (handler == null)
            {
                return;
            }

            try
            {
                handler.Dispatch("OnValueChanged", new NetworkValueChange<T>(previousValue, newValue));
            }
            catch (Exception ex) when (ex is not OutOfMemoryException)
            {
                Debug.LogException(ex, entry.Script);
                RecordLifecycleFault(ScriptTypeName(entry.Script) + ".OnValueChanged: " + ex.Message);
            }
        }

        // The network callbacks reach the script through the message handler the script
        // already owns, so a script that declares the callback receives it without the
        // bridge knowing the script's type.
        private void RunNetCallback(ulong handle, string phase)
        {
            if (!_scripts.TryGetValue(handle, out LifecycleEntry? entry))
            {
                return;
            }

            IUnitasMessageHandler? handler = entry.Script.MessageHandler;
            if (handler == null)
            {
                return;
            }

            try
            {
                handler.Dispatch(phase);
            }
            catch (Exception ex) when (ex is not OutOfMemoryException)
            {
                Debug.LogException(ex, entry.Script);
                RecordLifecycleFault(ScriptTypeName(entry.Script) + "." + phase + ": " + ex.Message);
            }
        }

        /// <summary>Records a failure that stopped the packaged scripts from running.</summary>
        public void RecordFailure(string reason)
        {
            if (FailureReason.Length == 0 && !string.IsNullOrEmpty(reason))
            {
                FailureReason = reason;
            }
        }

        /// <summary>
        /// Records a fault one packaged script raised; the other scripts keep running.
        /// </summary>
        public void RecordLifecycleFault(string reason)
        {
            LifecycleFaultCount++;
            if (LifecycleFailureReason.Length == 0 && !string.IsNullOrEmpty(reason))
            {
                LifecycleFailureReason = reason;
            }
        }

        private void RunLifecycle(ulong handle, string phase, Action<MonoBehaviour> callback)
        {
            if (!_scripts.TryGetValue(handle, out LifecycleEntry? entry))
            {
                return;
            }

            InvokeScript(entry, phase, callback);

            // The script initialized when its own callback body ran: the engine dispatched
            // the phase and the script's handler ran it, or the script overrode the
            // callback, so the engine's dispatch never happened and the override ran.
            if (!entry.Counted && (entry.Probe.ObservedPhase(phase) || !entry.Probe.InvokedPhase(phase)))
            {
                entry.Counted = true;
                InitializedScriptCount++;
            }
        }

        // The per-frame phases run the script's own callback without initializing it: the
        // engine's initialization phases are Awake, OnEnable and Start.
        private void RunPhase(ulong handle, string phase, Action<MonoBehaviour> callback)
        {
            if (!_scripts.TryGetValue(handle, out LifecycleEntry? entry))
            {
                return;
            }

            InvokeScript(entry, phase, callback);
        }

        // Runs the script's own callback with the script as the log origin and contains the
        // fault it raises, so one script never stops the other scripts.
        private void InvokeScript(LifecycleEntry entry, string phase, Action<MonoBehaviour> callback)
        {
            try
            {
                ScriptLifecycle.InvokeWithOrigin(entry.Script, null, callback);
            }
            catch (Exception ex) when (ex is not OutOfMemoryException)
            {
                Debug.LogException(ex, entry.Script);
                // The wrapper a script's own glue can raise around the callback derives from
                // ApplicationException; the inner exception carries the script's own fault.
                Exception cause = ex is ApplicationException && ex.InnerException != null
                    ? ex.InnerException
                    : ex;
                RecordLifecycleFault(ScriptTypeName(entry.Script) + "." + phase + ": " + cause.Message);
            }
        }

        private void ForgetScript(ulong handle, LifecycleEntry entry)
        {
            if (_entityScriptHandles.TryGetValue(entry.Entity, out List<ulong>? handles))
            {
                handles.Remove(handle);
                if (handles.Count == 0)
                {
                    _entityScriptHandles.Remove(entry.Entity);
                }
            }

            _scripts.Remove(handle);
        }

        // The native runtime dispatches a contact to the scripts bound to both entities; the
        // browser host resolves the recipients through the entities the scripts bound to.
        private void DispatchContact(ulong entityA, ulong entityB, uint phase, bool isTrigger)
        {
            bool is2d = (phase & ContactPhase2DFlag) != 0;
            uint phaseCode = phase & ~ContactPhase2DFlag;
            DispatchContactToEntity(entityA, entityA, entityB, phaseCode, is2d, isTrigger);
            if (entityB != entityA)
            {
                DispatchContactToEntity(entityB, entityA, entityB, phaseCode, is2d, isTrigger);
            }
        }

        private void DispatchContactToEntity(ulong recipient, ulong entityA, ulong entityB, uint phase, bool is2d, bool isTrigger)
        {
            if (!_entityScriptHandles.TryGetValue(recipient, out List<ulong>? handles))
            {
                return;
            }

            ulong counterpart = recipient == entityA ? entityB : entityA;
            GameObject? counterpartObject = GameObjectForEntity(counterpart);
            ulong[] snapshot = handles.ToArray();
            for (int i = 0; i < snapshot.Length; i++)
            {
                if (!_scripts.TryGetValue(snapshot[i], out LifecycleEntry? entry))
                {
                    continue;
                }

                if (isTrigger)
                {
                    DispatchTrigger(entry, phase, is2d);
                }
                else
                {
                    DispatchCollision(entry, counterpartObject, entityA, entityB, phase, is2d);
                }
            }
        }

        private void DispatchCollision(LifecycleEntry entry, GameObject? counterpart, ulong entityA, ulong entityB, uint phase, bool is2d)
        {
            if (is2d)
            {
                Collision2D contact = new Collision2D(counterpart, entityA, entityB);
                switch (phase)
                {
                    case CollisionPhaseEnter:
                        InvokeScript(entry, "OnCollisionEnter2D", script => script.OnCollisionEnter2D(contact));
                        break;
                    case CollisionPhaseStay:
                        InvokeScript(entry, "OnCollisionStay2D", script => script.OnCollisionStay2D(contact));
                        break;
                    case CollisionPhaseExit:
                        InvokeScript(entry, "OnCollisionExit2D", script => script.OnCollisionExit2D(contact));
                        break;
                }

                return;
            }

            Collision collision = new Collision(counterpart, entityA, entityB);
            switch (phase)
            {
                case CollisionPhaseEnter:
                    InvokeScript(entry, "OnCollisionEnter", script => script.OnCollisionEnter(collision));
                    break;
                case CollisionPhaseStay:
                    InvokeScript(entry, "OnCollisionStay", script => script.OnCollisionStay(collision));
                    break;
                case CollisionPhaseExit:
                    InvokeScript(entry, "OnCollisionExit", script => script.OnCollisionExit(collision));
                    break;
            }
        }

        // The browser host holds no collider for the counterpart entity, so the managed
        // callback takes the null counterpart the desktop host also passes when it cannot
        // resolve one.
        private void DispatchTrigger(LifecycleEntry entry, uint phase, bool is2d)
        {
            if (is2d)
            {
                switch (phase)
                {
                    case CollisionPhaseEnter:
                        InvokeScript(entry, "OnTriggerEnter2D", script => script.OnTriggerEnter2D(null));
                        break;
                    case CollisionPhaseStay:
                        InvokeScript(entry, "OnTriggerStay2D", script => script.OnTriggerStay2D(null));
                        break;
                    case CollisionPhaseExit:
                        InvokeScript(entry, "OnTriggerExit2D", script => script.OnTriggerExit2D(null));
                        break;
                }

                return;
            }

            switch (phase)
            {
                case CollisionPhaseEnter:
                    InvokeScript(entry, "OnTriggerEnter", script => script.OnTriggerEnter(null));
                    break;
                case CollisionPhaseStay:
                    InvokeScript(entry, "OnTriggerStay", script => script.OnTriggerStay(null));
                    break;
                case CollisionPhaseExit:
                    InvokeScript(entry, "OnTriggerExit", script => script.OnTriggerExit(null));
                    break;
            }
        }

        // The browser host only knows the game objects the bound scripts live on; the
        // counterpart entity of a contact gets the same fallback object the desktop host
        // materializes when it has no parsed name for the entity, so the managed callback
        // never sees a contact without a counterpart.
        private GameObject? GameObjectForEntity(ulong entity)
        {
            if (_entityScriptHandles.TryGetValue(entity, out List<ulong>? handles)
                && handles.Count > 0
                && _scripts.TryGetValue(handles[0], out LifecycleEntry? entry))
            {
                return entry.Script.gameObject;
            }

            if (_entityGameObjects.TryGetValue(entity, out GameObject? existing) && existing != null && !existing.IsDestroyed)
            {
                return existing;
            }

            GameObject created;
            using (GameObject.SuppressRuntimeCreation())
            {
                created = new GameObject("GameObject");
            }

            created.AssignNativeEntityId(entity);
            _entityGameObjects[entity] = created;
            return created;
        }

        /// <summary>
        /// The script's own type name for diagnostics, taken from the registry instead of
        /// reflection; the GameObject's name is the fallback when no type is attached.
        /// </summary>
        private static string ScriptTypeName(MonoBehaviour script)
        {
            return ScriptGlueRegistry.GetAttachedRuntimeType(script)?.Name ?? script.name;
        }

        private sealed class LifecycleEntry
        {
            public LifecycleEntry(MonoBehaviour script, ScriptLifecycleProbe probe, ulong entity)
            {
                Script = script;
                Probe = probe;
                Entity = entity;
            }

            public MonoBehaviour Script { get; }

            public ScriptLifecycleProbe Probe { get; }

            public ulong Entity { get; }

            public bool Counted { get; set; }
        }
    }
}
