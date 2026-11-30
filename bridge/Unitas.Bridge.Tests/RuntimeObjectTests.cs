using System;
using System.Collections.Generic;
using System.IO;
using Unitas.Bridge.Scripting;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public sealed class RuntimeObjectProbeScript : MonoBehaviour
    {
        public static int ConstructorCallCount { get; set; }

        private readonly List<string> _events = new List<string>();
        private readonly List<Collider?> _triggerColliders = new List<Collider?>();

        public RuntimeObjectProbeScript()
        {
            ConstructorCallCount++;
        }

        public IReadOnlyList<string> Events => _events;

        public string ObservedOrder => string.Join(", ", _events);

        public IReadOnlyList<Collider?> TriggerColliders => _triggerColliders;

        public override void Awake()
        {
            _events.Add("Awake");
        }

        public override void OnEnable()
        {
            _events.Add("OnEnable");
        }

        public override void Start()
        {
            _events.Add("Start");
        }

        public override void Update()
        {
            if (!_events.Contains("Update"))
            {
                _events.Add("Update");
            }
        }

        public override void OnTriggerEnter(Collider? other)
        {
            _events.Add("OnTriggerEnter");
            _triggerColliders.Add(other);
        }
    }

    public static class RuntimeObjectTests
    {
        public static void Run()
        {
            TestRuntimeSetParentAndInstantiateNativeHierarchy();
            TestRuntimeGameObjectAndScriptLifecycle();
            TestRuntimeObjectDestroyFakeNull();
            TestRuntimeTriggerColliderReceivesOnTriggerEnter();
        }

        private static void TestRuntimeGameObjectAndScriptLifecycle()
        {
            string scenePath = ResolveFixture("crates/unitas-runtime/tests/fixtures/scene_with_script.unity");
            Check.That("RuntimeObjectTests scene_with_script exists", File.Exists(scenePath));

            ScriptGlueRegistry.Clear();
            LifecycleScript sceneScript = new LifecycleScript();
            ScriptGlueRegistry.Register(0UL, 1UL, () => sceneScript);

            using (BridgeHost host = new BridgeHost())
            {
                Check.That("BridgeHost installs RuntimeObjectProvider.Current", ReferenceEquals(RuntimeObjectProvider.Current, host));
                host.LoadScene(scenePath);
                host.Tick(0.02);

                GameObject runtimeObject = new GameObject("RuntimeProbe");
                Check.That("Runtime GameObject receives non-zero native entity id", runtimeObject.NativeEntityId != 0UL);

                RuntimeObjectProbeScript.ConstructorCallCount = 0;
                RuntimeObjectProbeScript probe = runtimeObject.AddComponent<RuntimeObjectProbeScript>();
                Check.That("AddComponent returns non-null probe script", probe != null);
                Check.Equal("AddComponent constructs runtime MonoBehaviour once", 1, RuntimeObjectProbeScript.ConstructorCallCount);
                Check.That("Probe script is attached to the runtime GameObject", ReferenceEquals(probe!.gameObject, runtimeObject));
                Check.Equal("Runtime GameObject holds one probe script component", 1, runtimeObject.GetComponents<RuntimeObjectProbeScript>().Length);

                host.Tick(0.02);
                host.Tick(0.02);

                Check.Equal("Runtime probe receives Awake, OnEnable, Start, Update in order", "Awake, OnEnable, Start, Update", probe.ObservedOrder);
                host.Shutdown();
            }

            Check.That("BridgeHost shutdown clears RuntimeObjectProvider.Current", RuntimeObjectProvider.Current == null);
        }

        private static void TestRuntimeTriggerColliderReceivesOnTriggerEnter()
        {
            string scenePath = ResolveFixture("crates/unitas-runtime/tests/fixtures/scene_physics_trigger.unity");
            Check.That("RuntimeObjectTests scene_physics_trigger exists", File.Exists(scenePath));

            ScriptGlueRegistry.Clear();
            TriggerRecorderScript sceneScript = new TriggerRecorderScript();
            ScriptGlueRegistry.Register(0x1111222233334444UL, 0x5555666677778888UL, () => sceneScript);

            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(0.02);

                GameObject runtimeTrigger = new GameObject("RuntimeTrigger");
                Check.That("Runtime trigger object has non-zero native entity id", runtimeTrigger.NativeEntityId != 0UL);
                runtimeTrigger.transform.position = new Vector3(0f, 0f, 0f);

                SphereCollider collider = runtimeTrigger.AddComponent<SphereCollider>();
                collider.isTrigger = true;
                collider.radius = 0.5f;

                RuntimeObjectProbeScript probe = runtimeTrigger.AddComponent<RuntimeObjectProbeScript>();
                Check.That("Runtime trigger probe attached", probe != null);

                for (int tick = 0; tick < 20; tick++)
                {
                    host.Tick(0.02);
                }

                Check.That("Runtime trigger probe received OnTriggerEnter", probe!.TriggerColliders.Count > 0);
                Collider? other = probe.TriggerColliders.Count > 0 ? probe.TriggerColliders[0] : null;
                Check.That("Runtime trigger OnTriggerEnter resolved scene collider", other != null);
                if (other != null)
                {
                    Check.That(
                        "Runtime trigger OnTriggerEnter resolved a scene object collider",
                        other.gameObject.name == "Ball" || other.gameObject.name == "Crate");
                }

                host.Shutdown();
            }
        }

        private static void TestRuntimeObjectDestroyFakeNull()
        {
            string scenePath = ResolveFixture("crates/unitas-runtime/tests/fixtures/scene_with_script.unity");
            Check.That("RuntimeObjectTests destroy scene exists", File.Exists(scenePath));

            ScriptGlueRegistry.Clear();
            LifecycleScript sceneScript = new LifecycleScript();
            ScriptGlueRegistry.Register(0UL, 1UL, () => sceneScript);

            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(0.02);

                GameObject runtimeObject = new GameObject("DoomedRuntimeObject");
                ulong entity = runtimeObject.NativeEntityId;
                Check.That("Doomed runtime object has non-zero native entity id", entity != 0UL);

                RuntimeObjectProbeScript probe = runtimeObject.AddComponent<RuntimeObjectProbeScript>();
                int probeInstanceId = probe.GetInstanceID();
                host.Tick(0.02);

                UnityEngine.Object.Destroy(runtimeObject);
                host.Tick(0.02);

                Check.That("Destroyed runtime GameObject compares equal to null", runtimeObject == null);
                Check.That("Destroyed runtime MonoBehaviour compares equal to null", probe == null);
                Check.That(
                    "Destroyed runtime GameObject does not compare unequal to null",
                    !(runtimeObject != null));
                Check.That("Destroyed runtime MonoBehaviour does not compare unequal to null", !(probe != null));
                Check.That("Destroyed runtime GameObject does not convert to true", !(bool)runtimeObject);
                Check.That("Destroyed runtime MonoBehaviour does not convert to true", !(bool)probe);
                Check.That("Destroyed runtime GameObject keeps its managed reference", runtimeObject is not null);
                Check.That(
                    "Null-conditional access on a destroyed MonoBehaviour still evaluates",
                    probe?.GetInstanceID() == probeInstanceId);

                GameObject liveObject = new GameObject("LiveRuntimeObject");
                Check.That("Live runtime GameObject compares unequal to null", liveObject != null);
                Check.That("Live runtime GameObject converts to true", (bool)liveObject);
                Check.That("Live runtime GameObject keeps its name", liveObject?.name == "LiveRuntimeObject");
                UnityEngine.Object.Destroy(liveObject);
                host.Tick(0.02);
                Check.That("Destroyed live runtime GameObject compares equal to null", liveObject == null);
                host.Shutdown();
            }
        }

        private static void TestRuntimeSetParentAndInstantiateNativeHierarchy()
        {
            string scenePath = ResolveFixture("crates/unitas-runtime/tests/fixtures/scene_with_script.unity");
            Check.That("RuntimeObjectTests hierarchy scene exists", File.Exists(scenePath));

            ScriptGlueRegistry.Clear();
            LifecycleScript sceneScript = new LifecycleScript();
            ScriptGlueRegistry.Register(0UL, 1UL, () => sceneScript);

            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(0.02);

                AssertNonIdentityParentAttachAndDetach(host);
                AssertRejectedParentKeepsManagedAndNativeConsistent(host);
                AssertManagedOnlyParentKeepsManagedReparent(host);
                AssertInstantiateCloneHierarchy(host);

                host.Shutdown();
            }
        }

        private static void AssertNonIdentityParentAttachAndDetach(BridgeHost host)
        {
            GameObject parent = new GameObject("PoseParent");
            GameObject child = new GameObject("PoseChild");
            Check.That("Pose parent has non-zero native entity id", parent.NativeEntityId != 0UL);
            Check.That("Pose child has non-zero native entity id", child.NativeEntityId != 0UL);

            parent.transform.position = new Vector3(10f, -4f, 6f);
            parent.transform.rotation = Quaternion.Euler(0f, 90f, 0f);
            parent.transform.localScale = new Vector3(2f, 3f, 4f);

            child.transform.localPosition = new Vector3(1f, 2f, 3f);
            child.transform.localRotation = Quaternion.Euler(15f, 30f, 45f);
            child.transform.localScale = new Vector3(1.25f, 0.5f, 0.75f);

            Check.That(
                "Pose child creates a native body for transform observation",
                host.CreateRuntimeBody(
                    child.NativeEntityId,
                    RuntimeColliderShape.Sphere,
                    0.5f,
                    Vector3.zero,
                    0f,
                    false));
            child.transform.position = child.transform.position;

            Vector3 expectedLocal = child.transform.localPosition;
            Quaternion expectedLocalRotation = child.transform.localRotation;
            Vector3 expectedLocalScale = child.transform.localScale;
            Vector3 expectedWorld = parent.transform.TransformPoint(expectedLocal);

            child.transform.SetParent(parent.transform, false);
            Check.That(
                "Non-identity SetParent(false) attaches managed child",
                ReferenceEquals(child.transform.parent, parent.transform));
            Check.That(
                "Non-identity SetParent(false) syncs native parent",
                parent.NativeEntityId == host.GetRuntimeParent(child.NativeEntityId));
            Check.Equal("Non-identity SetParent(false) keeps local position x", expectedLocal.x, child.transform.localPosition.x);
            Check.Equal("Non-identity SetParent(false) keeps local position y", expectedLocal.y, child.transform.localPosition.y);
            Check.Equal("Non-identity SetParent(false) keeps local position z", expectedLocal.z, child.transform.localPosition.z);
            Check.That(
                "Non-identity SetParent(false) keeps local rotation",
                Quaternion.Angle(expectedLocalRotation, child.transform.localRotation) < 0.01f);
            Check.Equal("Non-identity SetParent(false) keeps local scale x", expectedLocalScale.x, child.transform.localScale.x);
            Check.Equal("Non-identity SetParent(false) keeps local scale y", expectedLocalScale.y, child.transform.localScale.y);
            Check.Equal("Non-identity SetParent(false) keeps local scale z", expectedLocalScale.z, child.transform.localScale.z);
            Check.Equal("Non-identity SetParent(false) world position x", expectedWorld.x, child.transform.position.x);
            Check.Equal("Non-identity SetParent(false) world position y", expectedWorld.y, child.transform.position.y);
            Check.Equal("Non-identity SetParent(false) world position z", expectedWorld.z, child.transform.position.z);
            Check.That(
                "Non-identity SetParent(false) pushes native body to managed world pose",
                host.TryGetBodyPosition(child.NativeEntityId, out Vector3 attachedBody)
                    && (child.transform.position - attachedBody).sqrMagnitude < 0.0001f);

            Vector3 worldBeforeDetach = child.transform.position;
            child.transform.SetParent(null, true);
            Check.That("Non-identity detach clears managed parent", child.transform.parent == null);
            Check.That(
                "Non-identity detach clears native parent",
                0UL == host.GetRuntimeParent(child.NativeEntityId));
            Check.Equal("Non-identity detach(true) preserves world position x", worldBeforeDetach.x, child.transform.position.x);
            Check.Equal("Non-identity detach(true) preserves world position y", worldBeforeDetach.y, child.transform.position.y);
            Check.Equal("Non-identity detach(true) preserves world position z", worldBeforeDetach.z, child.transform.position.z);
            Check.That(
                "Non-identity detach(true) pushes native body to preserved world pose",
                host.TryGetBodyPosition(child.NativeEntityId, out Vector3 detachedBody)
                    && (child.transform.position - detachedBody).sqrMagnitude < 0.0001f);

            parent.transform.position = new Vector3(-8f, 5f, 2f);
            parent.transform.rotation = Quaternion.Euler(20f, -35f, 10f);
            parent.transform.localScale = new Vector3(0.5f, 2f, 1.5f);
            Vector3 worldBeforeAttach = new Vector3(3f, 7f, -1f);
            child.transform.position = worldBeforeAttach;

            child.transform.SetParent(parent.transform, true);
            Check.That(
                "Non-identity SetParent(true) attaches managed child",
                ReferenceEquals(child.transform.parent, parent.transform));
            Check.That(
                "Non-identity SetParent(true) syncs native parent",
                parent.NativeEntityId == host.GetRuntimeParent(child.NativeEntityId));
            Check.Equal("Non-identity SetParent(true) preserves world position x", worldBeforeAttach.x, child.transform.position.x);
            Check.Equal("Non-identity SetParent(true) preserves world position y", worldBeforeAttach.y, child.transform.position.y);
            Check.Equal("Non-identity SetParent(true) preserves world position z", worldBeforeAttach.z, child.transform.position.z);
            Check.That(
                "Non-identity SetParent(true) pushes native body to preserved world pose",
                host.TryGetBodyPosition(child.NativeEntityId, out Vector3 worldStayBody)
                    && (child.transform.position - worldStayBody).sqrMagnitude < 0.0001f);
        }

        private static void AssertRejectedParentKeepsManagedAndNativeConsistent(BridgeHost host)
        {
            GameObject goodParent = new GameObject("GoodParent");
            GameObject rejectedParent = new GameObject("RejectedParent");
            GameObject child = new GameObject("RejectChild");
            Check.That("Good parent has non-zero native entity id", goodParent.NativeEntityId != 0UL);
            Check.That("Rejected parent has non-zero native entity id", rejectedParent.NativeEntityId != 0UL);
            Check.That("Reject child has non-zero native entity id", child.NativeEntityId != 0UL);

            child.transform.localPosition = new Vector3(4f, 5f, 6f);
            child.transform.localRotation = Quaternion.Euler(10f, 20f, 30f);
            child.transform.localScale = new Vector3(1.5f, 2.5f, 3.5f);
            Vector3 rootLocalPosition = child.transform.localPosition;
            Quaternion rootLocalRotation = child.transform.localRotation;
            Vector3 rootLocalScale = child.transform.localScale;

            Check.That(
                "Destroying rejected parent native entity succeeds",
                host.DestroyRuntimeObject(rejectedParent.NativeEntityId));
            host.Tick(0.02);

            child.transform.SetParent(rejectedParent.transform, false);
            Check.That("Rejected SetParent leaves managed parent null", child.transform.parent == null);
            Check.That(
                "Rejected SetParent leaves native parent at zero",
                0UL == host.GetRuntimeParent(child.NativeEntityId));
            Check.Equal("Rejected SetParent keeps local position x", rootLocalPosition.x, child.transform.localPosition.x);
            Check.Equal("Rejected SetParent keeps local position y", rootLocalPosition.y, child.transform.localPosition.y);
            Check.Equal("Rejected SetParent keeps local position z", rootLocalPosition.z, child.transform.localPosition.z);
            Check.That(
                "Rejected SetParent keeps local rotation",
                Quaternion.Angle(rootLocalRotation, child.transform.localRotation) < 0.01f);
            Check.Equal("Rejected SetParent keeps local scale x", rootLocalScale.x, child.transform.localScale.x);
            Check.Equal("Rejected SetParent keeps local scale y", rootLocalScale.y, child.transform.localScale.y);
            Check.Equal("Rejected SetParent keeps local scale z", rootLocalScale.z, child.transform.localScale.z);

            child.transform.SetParent(goodParent.transform, false);
            Check.That(
                "Accepted SetParent after rejection attaches managed child",
                ReferenceEquals(child.transform.parent, goodParent.transform));
            Check.That(
                "Accepted SetParent after rejection syncs native parent",
                goodParent.NativeEntityId == host.GetRuntimeParent(child.NativeEntityId));

            Vector3 underGoodLocalPosition = child.transform.localPosition;
            Quaternion underGoodLocalRotation = child.transform.localRotation;
            Vector3 underGoodLocalScale = child.transform.localScale;

            GameObject secondRejected = new GameObject("SecondRejectedParent");
            Check.That(
                "Destroying second rejected parent native entity succeeds",
                host.DestroyRuntimeObject(secondRejected.NativeEntityId));
            host.Tick(0.02);
            child.transform.SetParent(secondRejected.transform, true);
            Check.That(
                "Rejected reparent keeps managed parent on good parent",
                ReferenceEquals(child.transform.parent, goodParent.transform));
            Check.That(
                "Rejected reparent keeps native parent on good parent",
                goodParent.NativeEntityId == host.GetRuntimeParent(child.NativeEntityId));
            Check.Equal(
                "Rejected reparent keeps local position x under good parent",
                underGoodLocalPosition.x,
                child.transform.localPosition.x);
            Check.Equal(
                "Rejected reparent keeps local position y under good parent",
                underGoodLocalPosition.y,
                child.transform.localPosition.y);
            Check.Equal(
                "Rejected reparent keeps local position z under good parent",
                underGoodLocalPosition.z,
                child.transform.localPosition.z);
            Check.That(
                "Rejected reparent keeps local rotation under good parent",
                Quaternion.Angle(underGoodLocalRotation, child.transform.localRotation) < 0.01f);
            Check.Equal(
                "Rejected reparent keeps local scale x under good parent",
                underGoodLocalScale.x,
                child.transform.localScale.x);
            Check.Equal(
                "Rejected reparent keeps local scale y under good parent",
                underGoodLocalScale.y,
                child.transform.localScale.y);
            Check.Equal(
                "Rejected reparent keeps local scale z under good parent",
                underGoodLocalScale.z,
                child.transform.localScale.z);
        }

        private static void AssertManagedOnlyParentKeepsManagedReparent(BridgeHost host)
        {
            GameObject child = new GameObject("ManagedOnlyParentChild");
            Check.That("Managed-only parent child has non-zero native entity id", child.NativeEntityId != 0UL);

            GameObject managedOnlyParent;
            using (GameObject.SuppressRuntimeCreation())
            {
                managedOnlyParent = new GameObject("ManagedOnlyParent");
            }

            Check.That("Managed-only parent has zero native entity id", managedOnlyParent.NativeEntityId == 0UL);

            child.transform.SetParent(managedOnlyParent.transform, false);
            Check.That(
                "Managed-only SetParent attaches the managed child",
                ReferenceEquals(child.transform.parent, managedOnlyParent.transform));
            Check.That(
                "Managed-only SetParent detaches the native child",
                0UL == host.GetRuntimeParent(child.NativeEntityId));
        }

        private static void AssertInstantiateCloneHierarchy(BridgeHost host)
        {
            GameObject root = new GameObject("InstantiateRoot");
            GameObject nested = new GameObject("InstantiateNested");
            nested.transform.SetParent(root.transform, false);
            nested.transform.localPosition = new Vector3(1f, 2f, 3f);
            Check.That("Instantiate source root has non-zero native entity id", root.NativeEntityId != 0UL);
            Check.That("Instantiate source nested has non-zero native entity id", nested.NativeEntityId != 0UL);
            Check.That(
                "Instantiate source nested native parent matches root",
                root.NativeEntityId == host.GetRuntimeParent(nested.NativeEntityId));

            GameObject clone = UnityEngine.Object.Instantiate(root);
            Check.That("Instantiate returns a distinct clone root", !ReferenceEquals(clone, root));
            Check.That("Instantiate clone root has non-zero native entity id", clone.NativeEntityId != 0UL);
            Check.Equal("Instantiate clone keeps one child", 1, clone.transform.childCount);

            Transform cloneChild = clone.transform.GetChild(0);
            Check.That(
                "Instantiate clone child has non-zero native entity id",
                cloneChild.gameObject.NativeEntityId != 0UL);
            Check.That(
                "Instantiate clone child managed parent is the clone root",
                ReferenceEquals(cloneChild.parent, clone.transform));
            Check.That(
                "Instantiate clone child native parent matches clone root",
                clone.NativeEntityId == host.GetRuntimeParent(cloneChild.gameObject.NativeEntityId));
            Check.Equal(
                "Instantiate clone child keeps local position x",
                1f,
                cloneChild.localPosition.x);
            Check.Equal(
                "Instantiate clone child keeps local position y",
                2f,
                cloneChild.localPosition.y);
            Check.Equal(
                "Instantiate clone child keeps local position z",
                3f,
                cloneChild.localPosition.z);

            cloneChild.SetParent(null);
            Check.That("Instantiate clone detach clears managed parent", cloneChild.parent == null);
            Check.That(
                "Instantiate clone detach clears native parent to zero",
                0UL == host.GetRuntimeParent(cloneChild.gameObject.NativeEntityId));
        }

        private static string ResolveFixture(string relativePath)
        {
            return File.Exists(relativePath)
                ? Path.GetFullPath(relativePath)
                : Path.GetFullPath("../../../../../" + relativePath);
        }
    }
}
