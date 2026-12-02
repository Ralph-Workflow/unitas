using System;
using System.Collections.Generic;
using System.IO;
using Unitas.Bridge;
using Unitas.Bridge.Scripting;
using UnityEngine;

namespace Unitas.PlayerHost.Web.Tests
{
    /// <summary>
    /// A probe whose own Awake callback the engine's lifecycle message reaches. The handler
    /// calls the callback through this contract instead of resolving the method by name.
    /// </summary>
    public interface ILifecycleProbe
    {
        /// <summary>The probe's own Awake callback.</summary>
        Action AwakeCallback { get; }
    }

    /// <summary>
    /// A scene-bound probe whose Awake mutates an observable counter. The probe stands in
    /// for a packaged game script: the engine binds it to a native scene entity and its
    /// Awake callback has to run before the host reports it initialized.
    /// </summary>
    public sealed class LifecycleProbe : MonoBehaviour, ILifecycleProbe
    {
        /// <summary>The guid the probe is packaged under.</summary>
        public const ulong GuidHi = 0x5052000000000000UL;

        public const ulong GuidLo = 0x0000000000000C01UL;

        /// <summary>The marker the probe logs when its Awake callback ran.</summary>
        public const string AwakeMarker = "unitas-web-lifecycle-probe-awake";

        /// <summary>How often the probe's Awake callback ran.</summary>
        public static int AwakeCount
        {
            get => _awakeCount;
            set => _awakeCount = value;
        }

        private static int _awakeCount;

        /// <inheritdoc />
        public Action AwakeCallback => Awake;

        private new void Awake()
        {
            AwakeCount++;
            Debug.Log(AwakeMarker);
        }
    }

    /// <summary>
    /// A script the engine binds but that declares no lifecycle callback: it is
    /// constructed and scene-bound, yet it never initialized.
    /// </summary>
    public sealed class SilentProbe : MonoBehaviour
    {
        public const ulong GuidHi = 0x5052000000000000UL;

        public const ulong GuidLo = 0x0000000000000C02UL;
    }

    /// <summary>
    /// A script whose Awake callback faults; the other scripts must keep running.
    /// </summary>
    public sealed class FaultingProbe : MonoBehaviour, ILifecycleProbe
    {
        public const ulong GuidHi = 0x5052000000000000UL;

        public const ulong GuidLo = 0x0000000000000C03UL;

        /// <inheritdoc />
        public Action AwakeCallback => Awake;

        private new void Awake()
        {
            throw new InvalidOperationException("the probe's Awake callback faulted");
        }
    }

    /// <summary>
    /// Dispatches the engine's lifecycle messages to the probe's own callback, the way the
    /// generated glue binds a packaged game script.
    /// </summary>
    public sealed class LifecycleProbeHandler : IUnitasMessageHandler
    {
        private readonly ILifecycleProbe? _target;

        public LifecycleProbeHandler(MonoBehaviour target)
        {
            _target = target as ILifecycleProbe;
        }

        public bool Dispatch(string message)
        {
            if (!string.Equals(message, "Awake", StringComparison.Ordinal))
            {
                return false;
            }

            ILifecycleProbe? target = _target;
            if (target == null)
            {
                return false;
            }

            target.AwakeCallback();
            return true;
        }

        public bool Dispatch<T>(string message, T argument)
        {
            return Dispatch(message);
        }
    }

    public static class ScriptExecutionTests
    {
        public static void Run()
        {
            // A payload the browser runtime cannot load yields a failure reason, not a count.
            ScriptExecution broken = new ScriptExecution();
            broken.Load(new byte[] { 1, 2, 3 }, new byte[] { 4, 5, 6 });
            Check.That("a broken payload reports a failure reason", broken.Result.FailureReason.Length > 0);
            Check.Equal("a broken payload initializes no script", 0, broken.Result.InitializedScriptCount);
            Check.That("a broken payload is not reported as loaded", !broken.Result.Loaded);

            // A real assembly without packaged game scripts loads and starts no script.
            byte[] engine = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "UnityEngine.dll"));
            ScriptExecution empty = new ScriptExecution();
            empty.Load(engine, engine);
            Check.That("a real assembly loads", empty.Result.Loaded);
            Check.That("a real assembly without game scripts reports no failure", empty.Result.FailureReason.Length == 0);
            Check.Equal("a real assembly without game scripts starts no script", 0, empty.Result.InitializedScriptCount);

            // The scene-bound probe: the engine binds it to a native scene entity and its
            // Awake callback mutates an observable counter. Constructing the script alone
            // leaves the counter at zero, so the host must not report it initialized.
            ScriptExecution probe = new ScriptExecution();
            ScriptGlueRegistry.Register<LifecycleProbe>(
                LifecycleProbe.GuidHi,
                LifecycleProbe.GuidLo,
                () => new LifecycleProbe(),
                instance => new LifecycleProbeHandler(instance));
            LifecycleProbe.AwakeCount = 0;
            ulong probeHandle = probe.CreateScript(4242UL, LifecycleProbe.GuidHi, LifecycleProbe.GuidLo);
            Check.That("the scene-bound probe binds to a native scene entity", probeHandle != 0UL);
            probe.Awake(probeHandle);
            Check.Equal("the scene-bound probe's Awake callback ran", 1, LifecycleProbe.AwakeCount);
            Check.Equal(
                "the scene-bound probe reports one initialized script",
                1,
                probe.Result.InitializedScriptCount);
            Check.Equal(
                "the scene-bound probe reports one script bound to the scene",
                1,
                probe.Result.SceneBoundScriptCount);

            // The negative case: a script that is constructed but never runs a lifecycle
            // callback is not initialized.
            ScriptExecution constructed = new ScriptExecution();
            ScriptGlueRegistry.Register<SilentProbe>(
                SilentProbe.GuidHi,
                SilentProbe.GuidLo,
                () => new SilentProbe());
            ulong constructedHandle = constructed.CreateScript(7UL, SilentProbe.GuidHi, SilentProbe.GuidLo);
            Check.That("a constructed probe binds to a native scene entity", constructedHandle != 0UL);
            Check.Equal(
                "a constructed probe without a lifecycle callback initializes no script",
                0,
                constructed.Result.InitializedScriptCount);
            Check.Equal(
                "a constructed probe still counts as scene-bound",
                1,
                constructed.Result.SceneBoundScriptCount);

            // A faulting script is contained: it reports its own fault, the load still
            // succeeds, and the other scripts keep running.
            ScriptExecution faulted = new ScriptExecution();
            ScriptGlueRegistry.Register<FaultingProbe>(
                FaultingProbe.GuidHi,
                FaultingProbe.GuidLo,
                () => new FaultingProbe(),
                instance => new LifecycleProbeHandler(instance)); ulong faultingHandle = faulted.CreateScript(11UL, FaultingProbe.GuidHi, FaultingProbe.GuidLo);
            Check.That("the faulting probe binds to a native scene entity", faultingHandle != 0UL);
            faulted.Awake(faultingHandle);
            Check.Equal("the faulting script reports one lifecycle fault", 1, faulted.Result.LifecycleFaultCount);
            Check.That("the faulting script reports its fault reason", faulted.Result.LifecycleFailureReason.Length > 0);
            Check.That("a faulting script does not fail the load", faulted.Result.FailureReason.Length == 0);
            Check.That("a faulting script does not stop the host", faulted.Result.Loaded);

            // The packaged game scripts bind to the packaged scene's script entities. The
            // staged player bundle carries the payload; a developer checkout falls back to
            // the sample's own script assemblies. Neither may be missing: the test fails.
            string? bundleDirectory = Environment.GetEnvironmentVariable("UNITAS_PLAYER_BUNDLE_DIR");
            List<string> candidates = new List<string>();
            if (!string.IsNullOrEmpty(bundleDirectory))
            {
                candidates.Add(Path.Combine(bundleDirectory!, "Managed"));
            }

            candidates.Add(Path.Combine(
                AppContext.BaseDirectory,
                "..",
                "..",
                "..",
                "..",
                "..",
                "samples",
                "marble-rush",
                "Library",
                "UnitasScriptAssemblies"));

            string? gamePath = null;
            string? gluePath = null;
            foreach (string candidate in candidates)
            {
                string game = Path.Combine(candidate, "Assembly-CSharp.dll");
                string glue = Path.Combine(candidate, "Unitas.Generated.dll");
                if (File.Exists(game) && File.Exists(glue))
                {
                    gamePath = game;
                    gluePath = glue;
                    break;
                }
            }

            if (gamePath == null || gluePath == null)
            {
                Check.That(
                    "the packaged game assembly and glue exist in one of: "
                    + string.Join(", ", candidates),
                    false);
                return;
            }

            Check.That("packaged game assembly exists: " + gamePath, File.Exists(gamePath));
            Check.That("packaged glue assembly exists: " + gluePath, File.Exists(gluePath));

            ScriptExecution packaged = new ScriptExecution();
            packaged.Load(File.ReadAllBytes(gamePath), File.ReadAllBytes(gluePath));
            Check.That("the packaged game scripts load", packaged.Result.Loaded);
            Check.That("the packaged game scripts report no failure", packaged.Result.FailureReason.Length == 0);

            // The packaged scene binds its script entities to the packaged game scripts.
            ulong playerHandle = packaged.CreateScript(
                9001UL,
                0x1A2B3C4D5E6F7081UL,
                0x92A3B4C5D6E7F809UL);
            Check.That("the packaged scene binds a packaged game script", playerHandle != 0UL);
            packaged.Awake(playerHandle);
            Check.That(
                "the packaged game script runs its Awake callback",
                packaged.Result.InitializedScriptCount >= 1);
            Check.That(
                "the packaged game script is bound to the scene",
                packaged.Result.SceneBoundScriptCount >= 1);

            // The scene-bound script lives on a GameObject that carries the native entity id.
            UnityEngine.MonoBehaviour[] attachedScripts = UnityEngine.Object.FindObjectsOfType<UnityEngine.MonoBehaviour>();
            Check.That(
                "at least one packaged script is attached to a scene-bound GameObject",
                attachedScripts.Length >= 1);
            bool hasSceneBoundOwner = false;
            foreach (UnityEngine.MonoBehaviour script in attachedScripts)
            {
                if (Unitas.Bridge.SceneAttachment.HasSceneEntity(script.gameObject))
                {
                    hasSceneBoundOwner = true;
                    break;
                }
            }
            Check.That("attached script has a scene-bound GameObject with non-zero NativeEntityId", hasSceneBoundOwner);
        }
    }
}
