using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class AnimatorScriptingTests
    {
        public static void Run()
        {
            TestStringToHashAndStateInfoHashes();
            TestNullProviderDefaults();
            TestPlayPlayQueuedCrossFade();
            TestRootMotionAndDeltas();
            TestIkGoalsHintsAndLookAt();
            TestAnimatorMessagesAdapterWithoutReflection();
            TestAnimatorScriptEventsReachRegisteredScripts();
        }

        private static void TestStringToHashAndStateInfoHashes()
        {
            int idleHash = Animator.StringToHash("Idle");
            int runHash = Animator.StringToHash("Run");
            Check.That("StringToHash returns non-zero for Idle", idleHash != 0);
            Check.Equal("StringToHash is deterministic", idleHash, Animator.StringToHash("Idle"));
            Check.That("StringToHash distinguishes states", idleHash != runHash);

            AnimatorStateInfo info = new AnimatorStateInfo("Idle", 0, 0.5f, 1f, 1f, 1f, false, Vector3.zero);
            Check.Equal("AnimatorStateInfo shortNameHash matches StringToHash", idleHash, info.shortNameHash);
            Check.Equal("AnimatorStateInfo fullPathHash matches StringToHash(Base Layer.Idle)", Animator.StringToHash("Base Layer.Idle"), info.fullPathHash);
            Check.That("AnimatorStateInfo IsName matches short name", info.IsName("Idle"));
            Check.That("AnimatorStateInfo IsName matches Base Layer.Idle", info.IsName("Base Layer.Idle"));
            Check.That("AnimatorStateInfo IsName rejects other state", !info.IsName("Run"));
        }

        private static void TestNullProviderDefaults()
        {
            IAnimationProvider? saved = Animator.Provider;
            Animator.Provider = null;
            try
            {
                GameObject go = new GameObject("NullAnimatorObj");
                Animator animator = go.AddComponent<Animator>();
                Check.Equal("Default applyRootMotion is false without provider", false, animator.applyRootMotion);
                animator.applyRootMotion = true;
                Check.Equal("applyRootMotion stores true without provider", true, animator.applyRootMotion);
                Check.That("deltaPosition is zero without provider", animator.deltaPosition == Vector3.zero);
                Check.That("deltaRotation is identity without provider", animator.deltaRotation == Quaternion.identity);

                animator.Play("Idle");
                animator.Play(Animator.StringToHash("Idle"));
                animator.PlayQueued("Run");
                animator.CrossFade("Run", 0.25f);
                animator.SetIKPosition(AvatarIKGoal.LeftHand, new Vector3(1f, 2f, 3f));
                animator.SetIKPositionWeight(AvatarIKGoal.LeftHand, 0.5f);
                animator.SetIKRotation(AvatarIKGoal.LeftHand, Quaternion.identity);
                animator.SetIKRotationWeight(AvatarIKGoal.LeftHand, 0.5f);
                animator.SetIKHintPosition(AvatarIKHint.LeftElbow, new Vector3(0f, 1f, 0f));
                animator.SetIKHintPositionWeight(AvatarIKHint.LeftElbow, 0.5f);
                animator.SetLookAtPosition(new Vector3(0f, 1f, 5f));
                animator.SetLookAtWeight(0.8f);

                Check.That("GetIKPosition is zero without provider", animator.GetIKPosition(AvatarIKGoal.LeftHand) == Vector3.zero);
                Check.Equal("GetIKPositionWeight is 0 without provider", 0f, animator.GetIKPositionWeight(AvatarIKGoal.LeftHand));
                Check.That("GetIKRotation is identity without provider", animator.GetIKRotation(AvatarIKGoal.LeftHand) == Quaternion.identity);
                Check.Equal("GetIKRotationWeight is 0 without provider", 0f, animator.GetIKRotationWeight(AvatarIKGoal.LeftHand));
                Check.That("GetIKHintPosition is zero without provider", animator.GetIKHintPosition(AvatarIKHint.LeftElbow) == Vector3.zero);
                Check.Equal("GetIKHintPositionWeight is 0 without provider", 0f, animator.GetIKHintPositionWeight(AvatarIKHint.LeftElbow));
            }
            finally
            {
                Animator.Provider = saved;
            }
        }

        private static void TestPlayPlayQueuedCrossFade()
        {
            float savedScale = Time.timeScale;
            Time.timeScale = 1f;
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    GameObject go = new GameObject("Actor");
                    Animator animator = go.AddComponent<Animator>();
                    animator.runtimeAnimatorController = BuildTwoStateController();

                    host.Tick(0.0);
                    Check.Equal("Starts in Idle", "Idle", animator.GetCurrentAnimatorStateInfo().name);

                    animator.Play("Run");
                    host.Tick(0.1);
                    AnimatorStateInfo runInfo = animator.GetCurrentAnimatorStateInfo();
                    Check.Equal("Play(string) switches to Run", "Run", runInfo.name);
                    Check.That("Play(string) IsName(Run) is true", runInfo.IsName("Run"));

                    animator.Play(Animator.StringToHash("Idle"));
                    host.Tick(0.0);
                    Check.Equal("Play(int hash) switches to Idle", "Idle", animator.GetCurrentAnimatorStateInfo().name);

                    animator.PlayQueued("Run");
                    host.Tick(0.5);
                    Check.Equal("PlayQueued keeps Idle before clip ends", "Idle", animator.GetCurrentAnimatorStateInfo().name);
                    host.Tick(0.6);
                    Check.Equal("PlayQueued advances to Run after clip finishes", "Run", animator.GetCurrentAnimatorStateInfo().name);

                    animator.CrossFade("Idle", 0.5f);
                    host.Tick(0.1);
                    AnimatorStateInfo fadeInfo = animator.GetCurrentAnimatorStateInfo();
                    Check.Equal("CrossFade enters transition", true, fadeInfo.isInTransition);
                    host.Tick(0.5);
                    Check.Equal("CrossFade completes to Idle", "Idle", animator.GetCurrentAnimatorStateInfo().name);

                    host.Shutdown();
                }
            }
            finally
            {
                Time.timeScale = savedScale;
            }
        }

        private static void TestAnimatorMessagesAdapterWithoutReflection()
        {
            List<string> log = new List<string>();
            AnimatorMessages.RegisterHandlerFactory<AnimatorRecordingScript>(script => new AnimatorRecordingScript.Adapter(script, log));
            try
            {
                GameObject go = new GameObject("AnimatorMessagesActor");
                AnimatorRecordingScript script = go.AddComponent<AnimatorRecordingScript>();

                Check.That("a registered factory resolves an adapter for its script type", AnimatorMessages.TryGetHandler(script, out IUnitasAnimatorMessages? resolved) && resolved != null);
                Check.That("an unregistered script resolves no adapter", !AnimatorMessages.TryGetHandler(new GameObject("PlainActor").AddComponent<PlainRecordingScript>(), out IUnitasAnimatorMessages? _));

                AnimatorStateInfo info = new AnimatorStateInfo("Idle", 0, 0.5f, 1f, 1f, 1f, false, Vector3.zero);
                Animator? animator = go.GetComponent<Animator>();
                resolved!.OnStateEnter(animator!, info, 2);
                resolved.OnStateMachineEnter("Base Layer", 0);
                resolved.OnAnimatorIK(3);
                resolved.OnAnimatorMove();
                resolved.OnStateMachineExit("Exit Machine", 1);

                Check.Equal("adapter forwards OnStateEnter", "enter:Idle:2", log[0]);
                Check.Equal("adapter forwards OnStateMachineEnter", "machineEnter:Base Layer:0", log[1]);
                Check.Equal("adapter forwards OnAnimatorIK", "ik:3", log[2]);
                Check.Equal("adapter forwards OnAnimatorMove", "move", log[3]);
                Check.Equal("adapter forwards OnStateMachineExit", "machineExit:Exit Machine:1", log[4]);
            }
            finally
            {
                AnimatorMessages.Clear();
            }
        }

        private static void TestAnimatorScriptEventsReachRegisteredScripts()
        {
            List<string> log = new List<string>();
            AnimatorMessages.RegisterHandlerFactory<AnimatorRecordingScript>(script => new AnimatorRecordingScript.Adapter(script, log));
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    GameObject go = new GameObject("ScriptEventActor");
                    Animator animator = go.AddComponent<Animator>();
                    animator.runtimeAnimatorController = BuildTriggeredTwoStateController();
                    go.AddComponent<AnimatorRecordingScript>();

                    // The first tick only runs Awake/OnEnable/Start, so the
                    // animator is evaluated from the second tick on.
                    host.Tick(0.0);
                    animator.SetTrigger("Go");
                    host.Tick(0.6);
                    host.Tick(0.2);

                    Check.That("OnStateEnter reached the script through the glue adapter", log.Contains("enter:Run:0"));
                    Check.That("OnStateUpdate reached the script through the glue adapter", log.Exists(entry => entry.StartsWith("update:Run", StringComparison.Ordinal)));
                }
            }
            finally
            {
                AnimatorMessages.Clear();
            }
        }

        private sealed class PlainRecordingScript : MonoBehaviour
        {
        }

        private sealed class AnimatorRecordingScript : MonoBehaviour
        {
            private new void OnStateEnter(Animator animator, AnimatorStateInfo stateInfo, int layerIndex)
            {
                Log?.Add("enter:" + stateInfo.name + ":" + layerIndex);
            }

            private new void OnStateUpdate(Animator animator, AnimatorStateInfo stateInfo, int layerIndex)
            {
                Log?.Add("update:" + stateInfo.name + ":" + layerIndex);
            }

            private new void OnStateExit(Animator animator, AnimatorStateInfo stateInfo, int layerIndex)
            {
                Log?.Add("exit:" + stateInfo.name + ":" + layerIndex);
            }

            private new void OnStateMachineEnter(string machineName, int layerIndex)
            {
                Log?.Add("machineEnter:" + machineName + ":" + layerIndex);
            }

            private new void OnStateMachineExit(string machineName, int layerIndex)
            {
                Log?.Add("machineExit:" + machineName + ":" + layerIndex);
            }

            private new void OnAnimatorIK(int layerIndex)
            {
                Log?.Add("ik:" + layerIndex);
            }

            private new void OnAnimatorMove()
            {
                Log?.Add("move");
            }

            public static List<string>? Log { get; set; }

            internal sealed class Adapter : IUnitasAnimatorMessages
            {
                private readonly AnimatorRecordingScript _target;
                private readonly List<string> _log;

                public Adapter(AnimatorRecordingScript target, List<string> log)
                {
                    _target = target;
                    _log = log;
                    AnimatorRecordingScript.Log = log;
                }

                [UnsafeAccessor(UnsafeAccessorKind.Method, Name = "OnStateEnter")]
                private static extern void CallOnStateEnter(AnimatorRecordingScript target, Animator animator, AnimatorStateInfo stateInfo, int layerIndex);

                [UnsafeAccessor(UnsafeAccessorKind.Method, Name = "OnStateUpdate")]
                private static extern void CallOnStateUpdate(AnimatorRecordingScript target, Animator animator, AnimatorStateInfo stateInfo, int layerIndex);

                [UnsafeAccessor(UnsafeAccessorKind.Method, Name = "OnStateExit")]
                private static extern void CallOnStateExit(AnimatorRecordingScript target, Animator animator, AnimatorStateInfo stateInfo, int layerIndex);

                [UnsafeAccessor(UnsafeAccessorKind.Method, Name = "OnStateMachineEnter")]
                private static extern void CallOnStateMachineEnter(AnimatorRecordingScript target, string machineName, int layerIndex);

                [UnsafeAccessor(UnsafeAccessorKind.Method, Name = "OnStateMachineExit")]
                private static extern void CallOnStateMachineExit(AnimatorRecordingScript target, string machineName, int layerIndex);

                [UnsafeAccessor(UnsafeAccessorKind.Method, Name = "OnAnimatorIK")]
                private static extern void CallOnAnimatorIK(AnimatorRecordingScript target, int layerIndex);

                [UnsafeAccessor(UnsafeAccessorKind.Method, Name = "OnAnimatorMove")]
                private static extern void CallOnAnimatorMove(AnimatorRecordingScript target);

                public bool OnStateEnter(Animator animator, AnimatorStateInfo stateInfo, int layerIndex)
                {
                    CallOnStateEnter(_target, animator, stateInfo, layerIndex);
                    return true;
                }

                public bool OnStateUpdate(Animator animator, AnimatorStateInfo stateInfo, int layerIndex)
                {
                    CallOnStateUpdate(_target, animator, stateInfo, layerIndex);
                    return true;
                }

                public bool OnStateExit(Animator animator, AnimatorStateInfo stateInfo, int layerIndex)
                {
                    CallOnStateExit(_target, animator, stateInfo, layerIndex);
                    return true;
                }

                public bool OnStateMachineEnter(string machineName, int layerIndex)
                {
                    CallOnStateMachineEnter(_target, machineName, layerIndex);
                    return true;
                }

                public bool OnStateMachineExit(string machineName, int layerIndex)
                {
                    CallOnStateMachineExit(_target, machineName, layerIndex);
                    return true;
                }

                public bool OnAnimatorIK(int layerIndex)
                {
                    CallOnAnimatorIK(_target, layerIndex);
                    return true;
                }

                public bool OnAnimatorMove()
                {
                    CallOnAnimatorMove(_target);
                    return true;
                }
            }
        }

        private static void TestRootMotionAndDeltas()
        {
            float savedScale = Time.timeScale;
            Time.timeScale = 1f;
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    GameObject go = new GameObject("RootMotionActor");
                    Animator animator = go.AddComponent<Animator>();
                    animator.runtimeAnimatorController = BuildTwoStateController();

                    Check.Equal("applyRootMotion defaults to true on native animator", true, animator.applyRootMotion);
                    animator.applyRootMotion = false;
                    Check.Equal("applyRootMotion round-trips false", false, animator.applyRootMotion);
                    animator.applyRootMotion = true;
                    Check.Equal("applyRootMotion round-trips true", true, animator.applyRootMotion);

                    host.Tick(0.0);
                    host.Tick(0.2);
                    Vector3 deltaPos = animator.deltaPosition;
                    Quaternion deltaRot = animator.deltaRotation;
                    Check.That("deltaPosition.x reflects root motion step (~2.0)", Math.Abs(deltaPos.x - 2f) < 0.01f);
                    Check.That("deltaRotation.w is near 1 for translation-only clip", Math.Abs(deltaRot.w - 1f) < 0.01f);

                    host.Shutdown();
                }
            }
            finally
            {
                Time.timeScale = savedScale;
            }
        }

        private static void TestIkGoalsHintsAndLookAt()
        {
            using (BridgeHost host = new BridgeHost())
            {
                GameObject go = new GameObject("IkActor");
                Animator animator = go.AddComponent<Animator>();
                animator.runtimeAnimatorController = BuildTwoStateController();

                Vector3 goalPos = new Vector3(1.5f, 2.5f, -0.5f);
                Quaternion goalRot = new Quaternion(0f, 0.7071068f, 0f, 0.7071068f);
                Vector3 hintPos = new Vector3(0.5f, 1.25f, -0.25f);
                Vector3 lookPos = new Vector3(0f, 1.7f, 10f);

                animator.SetIKPosition(AvatarIKGoal.RightHand, goalPos);
                animator.SetIKPositionWeight(AvatarIKGoal.RightHand, 0.85f);
                animator.SetIKRotation(AvatarIKGoal.RightHand, goalRot);
                animator.SetIKRotationWeight(AvatarIKGoal.RightHand, 0.65f);
                animator.SetIKHintPosition(AvatarIKHint.RightElbow, hintPos);
                animator.SetIKHintPositionWeight(AvatarIKHint.RightElbow, 0.45f);
                animator.SetLookAtPosition(lookPos);
                animator.SetLookAtWeight(0.9f, 0.25f, 0.75f, 0.1f, 0.5f);

                Vector3 readGoalPos = animator.GetIKPosition(AvatarIKGoal.RightHand);
                Check.Equal("GetIKPosition x", goalPos.x, readGoalPos.x);
                Check.Equal("GetIKPosition y", goalPos.y, readGoalPos.y);
                Check.Equal("GetIKPosition z", goalPos.z, readGoalPos.z);
                Check.Equal("GetIKPositionWeight", 0.85f, animator.GetIKPositionWeight(AvatarIKGoal.RightHand));

                Quaternion readGoalRot = animator.GetIKRotation(AvatarIKGoal.RightHand);
                Check.That("GetIKRotation y matches", Math.Abs(readGoalRot.y - goalRot.y) < 1e-4f);
                Check.That("GetIKRotation w matches", Math.Abs(readGoalRot.w - goalRot.w) < 1e-4f);
                Check.Equal("GetIKRotationWeight", 0.65f, animator.GetIKRotationWeight(AvatarIKGoal.RightHand));

                Vector3 readHintPos = animator.GetIKHintPosition(AvatarIKHint.RightElbow);
                Check.Equal("GetIKHintPosition x", hintPos.x, readHintPos.x);
                Check.Equal("GetIKHintPosition y", hintPos.y, readHintPos.y);
                Check.Equal("GetIKHintPosition z", hintPos.z, readHintPos.z);
                Check.Equal("GetIKHintPositionWeight", 0.45f, animator.GetIKHintPositionWeight(AvatarIKHint.RightElbow));

                host.Shutdown();
            }
        }

        /// <summary>
        /// The two-state locomotion controller with the trigger that moves it
        /// from Idle to Run, so a trigger set on the animator reaches the
        /// state machine.
        /// </summary>
        private static AnimatorController BuildTriggeredTwoStateController()
        {
            AnimatorController controller = BuildTwoStateController();
            controller.AddTriggerParameter("Go");
            controller.AddTransition("Idle", "Run", 0.5f, false, 0f, new AnimatorCondition("Go", AnimatorConditionMode.If));
            return controller;
        }

        private static AnimatorController BuildTwoStateController()
        {
            AnimationClip idleClip = new AnimationClip("IdleClip");
            idleClip.duration = 1f;
            idleClip.sampleRate = 60f;
            idleClip.wrapMode = AnimationWrapMode.Once;
            idleClip.SetCurve(
                string.Empty,
                AnimationPropertyType.Float,
                "localPosition.x",
                new AnimationCurve(
                    new Keyframe(0f, 0f, 0f, 0f, KeyframeInterpolationMode.Linear),
                    new Keyframe(1f, 10f, 0f, 0f, KeyframeInterpolationMode.Linear)));

            AnimationClip runClip = new AnimationClip("RunClip");
            runClip.duration = 1f;
            runClip.sampleRate = 60f;
            runClip.wrapMode = AnimationWrapMode.Once;
            runClip.SetCurve(
                string.Empty,
                AnimationPropertyType.Float,
                "localPosition.x",
                new AnimationCurve(
                    new Keyframe(0f, 100f, 0f, 0f, KeyframeInterpolationMode.Linear),
                    new Keyframe(1f, 110f, 0f, 0f, KeyframeInterpolationMode.Linear)));

            AnimatorController controller = new AnimatorController("Locomotion");
            controller.AddState("Idle", idleClip);
            controller.AddState("Run", runClip);
            controller.SetEntryState("Idle");
            return controller;
        }
    }
}
