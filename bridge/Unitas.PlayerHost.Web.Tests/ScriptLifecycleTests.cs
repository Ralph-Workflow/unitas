using System;
using Unitas.Bridge.Scripting;
using UnityEngine;

namespace Unitas.PlayerHost.Web.Tests
{
    /// <summary>
    /// A scene-bound probe whose per-frame callbacks count how often the engine ran them.
    /// It stands in for a packaged game script: the native runtime calls the browser host's
    /// phase slot and the script's own callback body has to run.
    /// </summary>
    public sealed class FrameProbe : MonoBehaviour
    {
        /// <summary>The guid the probe is packaged under.</summary>
        public const ulong GuidHi = 0x5052000000000000UL;

        public const ulong GuidLo = 0x0000000000000C04UL;

        /// <summary>How often the script's FixedUpdate callback ran.</summary>
        public static int FixedUpdateCount { get; set; }

        /// <summary>How often the script's Update callback ran.</summary>
        public static int UpdateCount { get; set; }

        /// <summary>How often the script's LateUpdate callback ran.</summary>
        public static int LateUpdateCount { get; set; }

        /// <summary>How often the script's OnDisable callback ran.</summary>
        public static int OnDisableCount { get; set; }

        /// <summary>How often the script's OnDestroy callback ran.</summary>
        public static int OnDestroyCount { get; set; }

        /// <inheritdoc />
        public override void FixedUpdate()
        {
            FixedUpdateCount++;
        }

        /// <inheritdoc />
        public override void Update()
        {
            UpdateCount++;
        }

        /// <inheritdoc />
        public override void LateUpdate()
        {
            LateUpdateCount++;
        }

        /// <inheritdoc />
        public override void OnDisable()
        {
            OnDisableCount++;
        }

        /// <inheritdoc />
        public override void OnDestroy()
        {
            OnDestroyCount++;
        }
    }

    /// <summary>
    /// A script whose Update callback faults; the fault must not escape the unmanaged
    /// boundary and must not stop the other scripts.
    /// </summary>
    public sealed class FaultingFrameProbe : MonoBehaviour
    {
        /// <summary>The guid the probe is packaged under.</summary>
        public const ulong GuidHi = 0x5052000000000000UL;

        public const ulong GuidLo = 0x0000000000000C05UL;

        /// <summary>How often the script's Update callback ran.</summary>
        public static int UpdateCount { get; set; }

        /// <inheritdoc />
        public override void Update()
        {
            UpdateCount++;
            throw new InvalidOperationException("the probe's Update callback faulted");
        }
    }

    /// <summary>
    /// A scene-bound probe that records the collisions the engine delivered to it.
    /// </summary>
    public sealed class CollisionProbeA : MonoBehaviour
    {
        /// <summary>The guid the probe is packaged under.</summary>
        public const ulong GuidHi = 0x5052000000000000UL;

        public const ulong GuidLo = 0x0000000000000C06UL;

        /// <summary>How often the script's OnCollisionEnter callback ran.</summary>
        public static int CollisionEnterCount { get; set; }

        /// <summary>How often the script's OnCollisionStay callback ran.</summary>
        public static int CollisionStayCount { get; set; }

        /// <summary>How often the script's OnTriggerEnter callback ran.</summary>
        public static int TriggerEnterCount { get; set; }

        /// <summary>The game object the script is bound to.</summary>
        public static GameObject? Owner { get; set; }

        /// <summary>The counterpart game object the last collision carried.</summary>
        public static GameObject? LastCounterpart { get; set; }

        /// <inheritdoc />
        public override void OnCollisionEnter(Collision collision)
        {
            CollisionEnterCount++;
            Owner = gameObject;
            LastCounterpart = collision.gameObject;
        }

        /// <inheritdoc />
        public override void OnCollisionStay(Collision collision)
        {
            CollisionStayCount++;
        }

        /// <inheritdoc />
        public override void OnTriggerEnter(Collider? other)
        {
            TriggerEnterCount++;
        }
    }

    /// <summary>
    /// A scene-bound probe that records the collisions the engine delivered to it. It is the
    /// counterpart of <see cref="CollisionProbeA"/>: the engine delivers a collision to the
    /// scripts bound to both entities.
    /// </summary>
    public sealed class CollisionProbeB : MonoBehaviour
    {
        /// <summary>The guid the probe is packaged under.</summary>
        public const ulong GuidHi = 0x5052000000000000UL;

        public const ulong GuidLo = 0x0000000000000C07UL;

        /// <summary>How often the script's OnCollisionEnter callback ran.</summary>
        public static int CollisionEnterCount { get; set; }

        /// <summary>The game object the script is bound to.</summary>
        public static GameObject? Owner { get; set; }

        /// <summary>The counterpart game object the last collision carried.</summary>
        public static GameObject? LastCounterpart { get; set; }

        /// <inheritdoc />
        public override void OnCollisionEnter(Collision collision)
        {
            CollisionEnterCount++;
            Owner = gameObject;
            LastCounterpart = collision.gameObject;
        }
    }

    /// <summary>
    /// Proves that the browser host forwards the engine's per-frame and event slots to the
    /// managed scripts and that a faulting script never escapes the unmanaged boundary.
    /// </summary>
    public static class ScriptLifecycleTests
    {
        public static void Run()
        {
            FrameProbe.FixedUpdateCount = 0;
            FrameProbe.UpdateCount = 0;
            FrameProbe.LateUpdateCount = 0;
            FrameProbe.OnDisableCount = 0;
            FrameProbe.OnDestroyCount = 0;
            FaultingFrameProbe.UpdateCount = 0;
            CollisionProbeA.CollisionEnterCount = 0;
            CollisionProbeA.CollisionStayCount = 0;
            CollisionProbeA.TriggerEnterCount = 0;
            CollisionProbeA.Owner = null;
            CollisionProbeA.LastCounterpart = null;
            CollisionProbeB.CollisionEnterCount = 0;
            CollisionProbeB.Owner = null;
            CollisionProbeB.LastCounterpart = null;

            ThePerFrameSlotsRunTheScriptsOwnCallbacks();
            TheCollisionAndTriggerSlotsRunTheScriptsOwnCallbacks();
            AFaultingScriptDoesNotEscapeTheUnmanagedBoundary();
        }

        private static void ThePerFrameSlotsRunTheScriptsOwnCallbacks()
        {
            ScriptExecution scripts = new ScriptExecution();
            ScriptGlueRegistry.Register<FrameProbe>(
                FrameProbe.GuidHi,
                FrameProbe.GuidLo,
                () => new FrameProbe());
            ulong handle = scripts.CreateScript(4242UL, FrameProbe.GuidHi, FrameProbe.GuidLo);
            Check.That("the frame probe binds to a native scene entity", handle != 0UL);

            // The native runtime calls the phase slot once per bound script; the browser host
            // forwards the call to the script's own callback body.
            scripts.FixedUpdate(handle);
            Check.Equal("the FixedUpdate slot runs the script's FixedUpdate body", 1, FrameProbe.FixedUpdateCount);
            scripts.Update(handle);
            Check.Equal("the Update slot runs the script's Update body", 1, FrameProbe.UpdateCount);
            scripts.LateUpdate(handle);
            Check.Equal("the LateUpdate slot runs the script's LateUpdate body", 1, FrameProbe.LateUpdateCount);
            scripts.OnDisable(handle);
            Check.Equal("the OnDisable slot runs the script's OnDisable body", 1, FrameProbe.OnDisableCount);
            scripts.Destroy(handle);
            Check.Equal("the Destroy slot runs the script's OnDestroy body", 1, FrameProbe.OnDestroyCount);
            Check.Equal(
                "the per-frame slots do not count as an initialized script",
                0,
                scripts.Result.InitializedScriptCount);
        }

        private static void TheCollisionAndTriggerSlotsRunTheScriptsOwnCallbacks()
        {
            ScriptExecution scripts = new ScriptExecution();
            ScriptGlueRegistry.Register<CollisionProbeA>(
                CollisionProbeA.GuidHi,
                CollisionProbeA.GuidLo,
                () => new CollisionProbeA());
            ScriptGlueRegistry.Register<CollisionProbeB>(
                CollisionProbeB.GuidHi,
                CollisionProbeB.GuidLo,
                () => new CollisionProbeB());
            ulong first = scripts.CreateScript(7001UL, CollisionProbeA.GuidHi, CollisionProbeA.GuidLo);
            ulong second = scripts.CreateScript(7002UL, CollisionProbeB.GuidHi, CollisionProbeB.GuidLo);
            Check.That("the first collision probe binds to a native scene entity", first != 0UL);
            Check.That("the second collision probe binds to a native scene entity", second != 0UL);

            // The native runtime delivers the contact to the scripts bound to both entities.
            scripts.Collision(7001UL, 7002UL, 0U);
            Check.Equal(
                "the collision slot runs the first script's OnCollisionEnter body",
                1,
                CollisionProbeA.CollisionEnterCount);
            Check.Equal(
                "the collision slot runs the second script's OnCollisionEnter body",
                1,
                CollisionProbeB.CollisionEnterCount);
            Check.That(
                "the collision carries the counterpart's game object",
                ReferenceEquals(CollisionProbeA.LastCounterpart, CollisionProbeB.Owner));
            Check.That(
                "the counterpart's collision carries the other game object",
                ReferenceEquals(CollisionProbeB.LastCounterpart, CollisionProbeA.Owner));

            // The contact phase maps to the script's own phase callback.
            scripts.Collision(7001UL, 7002UL, 1U);
            Check.Equal(
                "the collision slot runs the script's OnCollisionStay body",
                1,
                CollisionProbeA.CollisionStayCount);

            scripts.Trigger(7001UL, 7002UL, 0U);
            Check.Equal(
                "the trigger slot runs the script's OnTriggerEnter body",
                1,
                CollisionProbeA.TriggerEnterCount);
        }

        private static void AFaultingScriptDoesNotEscapeTheUnmanagedBoundary()
        {
            FrameProbe.UpdateCount = 0;
            ScriptExecution scripts = new ScriptExecution();
            ScriptGlueRegistry.Register<FaultingFrameProbe>(
                FaultingFrameProbe.GuidHi,
                FaultingFrameProbe.GuidLo,
                () => new FaultingFrameProbe());
            ulong faulting = scripts.CreateScript(11UL, FaultingFrameProbe.GuidHi, FaultingFrameProbe.GuidLo);
            Check.That("the faulting frame probe binds to a native scene entity", faulting != 0UL);

            bool escaped = false;
            try
            {
                scripts.Update(faulting);
            }
            catch (Exception)
            {
                escaped = true;
            }

            Check.That("a faulting script's Update does not escape the unmanaged boundary", !escaped);
            Check.Equal("the faulting script reports one lifecycle fault", 1, scripts.Result.LifecycleFaultCount);
            Check.That("the faulting script reports its fault reason", scripts.Result.LifecycleFailureReason.Length > 0);
            Check.That("a faulting script does not fail the load", scripts.Result.FailureReason.Length == 0);

            // The faulting script does not stop the other scripts.
            ScriptExecution healthy = new ScriptExecution();
            ScriptGlueRegistry.Register<FrameProbe>(
                FrameProbe.GuidHi,
                FrameProbe.GuidLo,
                () => new FrameProbe());
            ulong running = healthy.CreateScript(12UL, FrameProbe.GuidHi, FrameProbe.GuidLo);
            Check.That("the healthy frame probe binds to a native scene entity", running != 0UL);
            healthy.Update(running);
            Check.Equal("a faulting script does not stop the other scripts", 1, FrameProbe.UpdateCount);
        }
    }
}
