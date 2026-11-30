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
            TestRuntimeGameObjectAndScriptLifecycle();
            TestRuntimeTriggerColliderReceivesOnTriggerEnter();
            TestRuntimeObjectDestroyFakeNull();
            TestRuntimeSetParentAndInstantiateNativeHierarchy();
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

                GameObject parent = new GameObject("HierarchyParent");
                GameObject child = new GameObject("HierarchyChild");
                Check.That("Hierarchy parent has non-zero native entity id", parent.NativeEntityId != 0UL);
                Check.That("Hierarchy child has non-zero native entity id", child.NativeEntityId != 0UL);

                child.transform.SetParent(parent.transform);
                Check.That(
                    "SetParent attaches managed child under parent",
                    ReferenceEquals(child.transform.parent, parent.transform));
                Check.That(
                    "SetParent syncs native parent to parent's entity id",
                    parent.NativeEntityId == host.GetRuntimeParent(child.NativeEntityId));

                child.transform.SetParent(null);
                Check.That("Detach clears managed parent", child.transform.parent == null);
                Check.That(
                    "Detach clears native parent to zero",
                    0UL == host.GetRuntimeParent(child.NativeEntityId));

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

                host.Shutdown();
            }
        }

        private static string ResolveFixture(string relativePath)
        {
            return File.Exists(relativePath)
                ? Path.GetFullPath(relativePath)
                : Path.GetFullPath("../../../../../" + relativePath);
        }
    }
}
