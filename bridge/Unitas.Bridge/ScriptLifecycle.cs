using System;
using System.Collections.Generic;
using Unitas.Bridge.Scripting;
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
        private readonly Dictionary<ulong, LifecycleEntry> _scripts = new Dictionary<ulong, LifecycleEntry>();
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
            _scripts[handle] = new LifecycleEntry(created, probe);
            SceneBoundScriptCount++;
            return handle;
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

            // The script initialized when its own callback body ran: the engine dispatched
            // the phase and the script's handler ran it, or the script overrode the
            // callback, so the engine's dispatch never happened and the override ran.
            if (!entry.Counted && (entry.Probe.ObservedPhase(phase) || !entry.Probe.InvokedPhase(phase)))
            {
                entry.Counted = true;
                InitializedScriptCount++;
            }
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
            public LifecycleEntry(MonoBehaviour script, ScriptLifecycleProbe probe)
            {
                Script = script;
                Probe = probe;
            }

            public MonoBehaviour Script { get; }

            public ScriptLifecycleProbe Probe { get; }

            public bool Counted { get; set; }
        }
    }
}
