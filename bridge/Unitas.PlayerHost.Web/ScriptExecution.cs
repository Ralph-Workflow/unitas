using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.Loader;
using Unitas.Bridge;
using Unitas.Bridge.Scripting;
using UnityEngine;

namespace Unitas.PlayerHost.Web
{
    /// <summary>
    /// The outcome of loading the packaged game scripts in the browser and running the
    /// engine's script machinery over the packaged scene's script entities.
    /// </summary>
    public sealed class ScriptExecutionResult
    {
        public ScriptExecutionResult(int initializedScriptCount, int sceneBoundScriptCount, int lifecycleFaultCount, string failureReason, string lifecycleFailureReason)
        {
            InitializedScriptCount = initializedScriptCount;
            SceneBoundScriptCount = sceneBoundScriptCount;
            LifecycleFaultCount = lifecycleFaultCount;
            FailureReason = failureReason ?? string.Empty;
            LifecycleFailureReason = lifecycleFailureReason ?? string.Empty;
        }

        /// <summary>
        /// The packaged scripts whose lifecycle callback actually ran in the browser.
        /// </summary>
        public int InitializedScriptCount { get; }

        /// <summary>
        /// The packaged scripts the scene bound to a native scene entity.
        /// </summary>
        public int SceneBoundScriptCount { get; }

        /// <summary>
        /// The packaged scripts whose lifecycle callback faulted. A faulting script does not
        /// stop the other scripts, so this count never fails the load.
        /// </summary>
        public int LifecycleFaultCount { get; }

        /// <summary>
        /// The first fault a packaged script's lifecycle callback raised.
        /// </summary>
        public string LifecycleFailureReason { get; }

        /// <summary>
        /// Empty when the payload loaded; otherwise the reason the browser could not load
        /// the packaged game scripts. A script that faults during its lifecycle does not
        /// fail the load; its fault is reported through the lifecycle facts.
        /// </summary>
        public string FailureReason { get; }

        public bool Loaded => FailureReason.Length == 0;
    }

    /// <summary>
    /// Loads the packaged game assembly and its generated glue into the browser runtime so
    /// the engine's script machinery can bind the packaged scene's script entities to
    /// managed scripts, and runs the engine's lifecycle over them.
    /// </summary>
    public sealed class ScriptExecution
    {
        /// <summary>The staged game assembly of the packaged bundle.</summary>
        public const string GameAssemblyFileName = "Assembly-CSharp.dll";

        /// <summary>The generated glue assembly that binds the game scripts to the engine.</summary>
        public const string GlueAssemblyFileName = "Unitas.Generated.dll";

        private readonly ScriptLifecycleHost _host = new ScriptLifecycleHost();

        // The packaged scripts the browser dispatches the window messages to.
        private readonly List<MonoBehaviour> _scripts = new List<MonoBehaviour>();

        /// <summary>
        /// The lifecycle host the packaged scripts are bound to.
        /// </summary>
        public ScriptLifecycleHost LifecycleHost => _host;
        /// <summary>
        /// The script the last created native script entity produced.
        /// </summary>
        public MonoBehaviour? LastCreatedScript { get; private set; }

        /// <summary>
        /// The lifecycle facts observed since the packaged payload loaded.
        /// </summary>
        public ScriptExecutionResult Result =>
            new ScriptExecutionResult(
                _host.InitializedScriptCount,
                _host.SceneBoundScriptCount,
                _host.LifecycleFaultCount,
                _host.FailureReason,
                _host.LifecycleFailureReason);

        /// <summary>
        /// Loads the packaged payload. A payload that cannot be loaded yields a failure
        /// reason instead of a count.
        /// </summary>
        public void Load(byte[] gameAssembly, byte[] glueAssembly)
        {
            try
            {
                string managedDirectory = StageManagedPayload(gameAssembly, glueAssembly);
                AssemblyLoadContext context = ScriptGlueRegistry.CreateCollectibleContext(
                    "UnitasWebHost",
                    managedDirectory);
                ScriptGlueRegistry.LoadAssemblyIntoContext(
                    Path.Combine(managedDirectory, GameAssemblyFileName),
                    context);
                ScriptGlueRegistry.LoadGlueAssembly(
                    Path.Combine(managedDirectory, GlueAssemblyFileName),
                    context);
            }
            catch (Exception ex)
            {
                _host.RecordFailure(ex.Message);
            }
        }

        /// <summary>
        /// Creates the managed script for a native scene entity of the packaged scene.
        /// </summary>
        public ulong CreateScript(ulong entity, ulong guidHi, ulong guidLo)
        {
            ulong handle = _host.CreateScript(entity, guidHi, guidLo);
            if (handle != 0UL && _host.TryGetScript(handle, out MonoBehaviour script))
            {
                LastCreatedScript = script;
                _scripts.Add(script);
            }
            return handle;
        }

        /// <summary>
        /// Delivers the window focus state to the packaged scripts and reports how many of
        /// them received it.
        /// </summary>
        public int DispatchApplicationFocus(bool hasFocus)
        {
            return DispatchApplicationCallback(script => script.OnApplicationFocus(hasFocus));
        }

        /// <summary>
        /// Delivers the window pause state to the packaged scripts and reports how many of
        /// them received it.
        /// </summary>
        public int DispatchApplicationPause(bool isPaused)
        {
            return DispatchApplicationCallback(script => script.OnApplicationPause(isPaused));
        }

        // The engine dispatches the window messages to every bound script; a script that
        // faults is contained so the other scripts still receive the message.
        private int DispatchApplicationCallback(Action<MonoBehaviour> callback)
        {
            int delivered = 0;
            for (int index = 0; index < _scripts.Count; index++)
            {
                MonoBehaviour script = _scripts[index];
                if (script == null || !script.isActiveAndEnabled)
                {
                    continue;
                }

                try
                {
                    ScriptLifecycle.InvokeWithOrigin(script, null, callback);
                    delivered++;
                }
                catch (Exception ex) when (ex is not OutOfMemoryException)
                {
                    RecordLifecycleFault("application callback: " + ex.Message);
                }
            }

            return delivered;
        }

        /// <summary>
        /// Records a failure that stopped the packaged scripts from running.
        /// </summary>
        public void RecordFailure(string reason)
        {
            _host.RecordFailure(reason);
        }

        /// <summary>
        /// Records a fault one packaged script raised; the other scripts keep running.
        /// </summary>
        public void RecordLifecycleFault(string reason)
        {
            _host.RecordLifecycleFault(reason);
        }

        /// <summary>Runs the engine's Awake callback for a bound script.</summary>
        public void Awake(ulong handle)
        {
            _host.Awake(handle);
        }

        /// <summary>Runs the engine's OnEnable callback for a bound script.</summary>
        public void OnEnable(ulong handle)
        {
            _host.OnEnable(handle);
        }

        /// <summary>Runs the engine's Start callback for a bound script.</summary>
        public void Start(ulong handle)
        {
            _host.Start(handle);
        }

        /// <summary>Runs the engine's FixedUpdate callback for a bound script.</summary>
        public void FixedUpdate(ulong handle)
        {
            _host.FixedUpdate(handle);
        }

        /// <summary>Runs the engine's Update callback for a bound script.</summary>
        public void Update(ulong handle)
        {
            _host.Update(handle);
        }

        /// <summary>Runs the engine's LateUpdate callback for a bound script.</summary>
        public void LateUpdate(ulong handle)
        {
            _host.LateUpdate(handle);
        }

        /// <summary>Runs the engine's OnDisable callback for a bound script.</summary>
        public void OnDisable(ulong handle)
        {
            _host.OnDisable(handle);
        }

        /// <summary>Runs the engine's OnDestroy callback for a bound script.</summary>
        public void Destroy(ulong handle)
        {
            _host.Destroy(handle);
        }

        /// <summary>
        /// Runs the engine's collision callbacks for the scripts bound to the two entities.
        /// </summary>
        public void Collision(ulong entityA, ulong entityB, uint phase)
        {
            _host.Collision(entityA, entityB, phase);
        }

        /// <summary>
        /// Runs the engine's trigger callbacks for the scripts bound to the two entities.
        /// </summary>
        public void Trigger(ulong entityA, ulong entityB, uint phase)
        {
            _host.Trigger(entityA, entityB, phase);
        }

        /// <summary>
        /// Writes the packaged payload where the engine's script machinery reads it from.
        /// </summary>
        private static string StageManagedPayload(byte[] gameAssembly, byte[] glueAssembly)
        {
            string managedDirectory = Path.Combine(Path.GetTempPath(), "unitas-web-managed");
            Directory.CreateDirectory(managedDirectory);
            File.WriteAllBytes(Path.Combine(managedDirectory, GameAssemblyFileName), gameAssembly);
            File.WriteAllBytes(Path.Combine(managedDirectory, GlueAssemblyFileName), glueAssembly);
            return managedDirectory;
        }
    }
}
