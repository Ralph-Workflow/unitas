using System;
using System.IO;
using UnityEngine;
namespace Unitas.Bridge.Tests
{
    public static class PhysicsSettingsTests
    {
        private const float MovedX = 5f;
        private const string MovedCrateName = "MovedCrate";
        private const string MovedCrate2DName = "MovedCrate2D";
        private const string TriggerCrateName = "TriggerCrate";

        private const string SceneYaml = @"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  serializedVersion: 6
  m_Component:
  - component: {fileID: 101}
  - component: {fileID: 102}
  - component: {fileID: 103}
  m_Layer: 0
  m_Name: MovedCrate
  m_TagString: Untagged
  m_Icon: {fileID: 0}
  m_NavMeshLayer: 0
  m_StaticEditorFlags: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 100}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!54 &102
Rigidbody:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 100}
  serializedVersion: 4
  m_Mass: 1
  m_Drag: 0
  m_AngularDrag: 0.05
  m_UseGravity: 0
  m_IsKinematic: 0
  m_Interpolate: 0
  m_Constraints: 0
  m_CollisionDetection: 0
--- !u!135 &103
SphereCollider:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 100}
  m_Material: {fileID: 0}
  m_IsTrigger: 0
  m_Enabled: 1
  serializedVersion: 3
  m_Radius: 0.5
  m_Center: {x: 0, y: 0, z: 0}
--- !u!1 &200
GameObject:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  serializedVersion: 6
  m_Component:
  - component: {fileID: 201}
  - component: {fileID: 202}
  m_Layer: 0
  m_Name: TriggerCrate
  m_TagString: Untagged
  m_Icon: {fileID: 0}
  m_NavMeshLayer: 0
  m_StaticEditorFlags: 0
  m_IsActive: 1
--- !u!4 &201
Transform:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 200}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 5, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!135 &202
SphereCollider:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 200}
  m_Material: {fileID: 0}
  m_IsTrigger: 1
  m_Enabled: 1
  serializedVersion: 3
  m_Radius: 0.5
  m_Center: {x: 0, y: 0, z: 0}
--- !u!1 &300
GameObject:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  serializedVersion: 6
  m_Component:
  - component: {fileID: 301}
  - component: {fileID: 302}
  - component: {fileID: 303}
  m_Layer: 0
  m_Name: MovedCrate2D
  m_TagString: Untagged
  m_Icon: {fileID: 0}
  m_NavMeshLayer: 0
  m_StaticEditorFlags: 0
  m_IsActive: 1
--- !u!4 &301
Transform:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 300}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!50 &302
Rigidbody2D:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 300}
  serializedVersion: 4
  m_BodyType: 0
  m_Simulated: 1
  m_UseFullKinematicContacts: 0
  m_UseAutoMass: 0
  m_Mass: 1
  m_Drag: 0
  m_AngularDrag: 0.05
  m_GravityScale: 0
  m_IsKinematic: 0
  m_Interpolate: 0
  m_SleepingMode: 1
  m_CollisionDetection: 0
  m_Constraints: 0
--- !u!61 &303
BoxCollider2D:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 300}
  m_Enabled: 1
  m_Density: 1
  m_Material: {fileID: 0}
  m_IsTrigger: 0
  m_UsedByEffector: 0
  m_UsedByComposite: 0
  m_Offset: {x: 0, y: 0}
  serializedVersion: 2
  m_Size: {x: 1, y: 1}
  m_EdgeRadius: 0
--- !u!1 &400
GameObject:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  serializedVersion: 6
  m_Component:
  - component: {fileID: 401}
  - component: {fileID: 402}
  m_Layer: 0
  m_Name: StaticCrate2D
  m_TagString: Untagged
  m_Icon: {fileID: 0}
  m_NavMeshLayer: 0
  m_StaticEditorFlags: 0
  m_IsActive: 1
--- !u!4 &401
Transform:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 400}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 8, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!61 &402
BoxCollider2D:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 400}
  m_Enabled: 1
  m_Density: 1
  m_Material: {fileID: 0}
  m_IsTrigger: 0
  m_UsedByEffector: 0
  m_UsedByComposite: 0
  m_Offset: {x: 0, y: 0}
  serializedVersion: 2
  m_Size: {x: 1, y: 1}
  m_EdgeRadius: 0
--- !u!1 &500
GameObject:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  serializedVersion: 6
  m_Component:
  - component: {fileID: 501}
  - component: {fileID: 502}
  - component: {fileID: 503}
  m_Layer: 0
  m_Name: TriggerCrate2D
  m_TagString: Untagged
  m_Icon: {fileID: 0}
  m_NavMeshLayer: 0
  m_StaticEditorFlags: 0
  m_IsActive: 1
--- !u!4 &501
Transform:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 500}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: -3, y: 3, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!50 &502
Rigidbody2D:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 500}
  serializedVersion: 4
  m_BodyType: 0
  m_Simulated: 1
  m_UseFullKinematicContacts: 0
  m_UseAutoMass: 0
  m_Mass: 1
  m_Drag: 0
  m_AngularDrag: 0.05
  m_GravityScale: 0
  m_IsKinematic: 0
  m_Interpolate: 0
  m_SleepingMode: 1
  m_CollisionDetection: 0
  m_Constraints: 0
--- !u!61 &503
BoxCollider2D:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 500}
  m_Enabled: 1
  m_Density: 1
  m_Material: {fileID: 0}
  m_IsTrigger: 1
  m_UsedByEffector: 0
  m_UsedByComposite: 0
  m_Offset: {x: 0, y: 0}
  serializedVersion: 2
  m_Size: {x: 1, y: 1}
  m_EdgeRadius: 0
        ";

        // Unity-written project settings: both auto sync transforms and trigger
        // queries are off for 3D and 2D.
        private const string DynamicsManagerYaml = @"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!55 &1
PhysicsManager:
  m_ObjectHideFlags: 0
  serializedVersion: 13
  m_Gravity: {x: 0, y: -9.81, z: 0}
  m_AutoSyncTransforms: 0
  m_QueriesHitTriggers: 0
  m_DefaultMaxAngluarSpeed: 7
";

        private const string Physics2DSettingsYaml = @"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!196 &1
Physics2DSettings:
  m_ObjectHideFlags: 0
  serializedVersion: 4
  m_Gravity: {x: 0, y: -9.81}
  m_AutoSyncTransforms: 0
  m_QueriesHitTriggers: 0
";

        private static bool s_ran;
        public static void Run()
        {
            if (s_ran)
            {
                return;
            }
            s_ran = true;
            TestProjectSettingsReachTheManagedSurface();
            TestMoved3DColliderStaysInvisibleUntilSyncTransforms();
            TestTriggerGlobalDefaultComesFromTheProject();
            TestMoved2DColliderStaysInvisibleUntilSyncTransforms();
            Test2DTriggerGlobalDefaultFollowsTheProjectAndTheLiveOverride();
        }

        private static string WriteProject(out string scenePath)
        {
            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_physics_settings_" + Guid.NewGuid().ToString("N"));
            string scenesDir = Path.Combine(tempDir, "Assets", "Scenes");
            string settingsDir = Path.Combine(tempDir, "ProjectSettings");
            Directory.CreateDirectory(scenesDir);
            Directory.CreateDirectory(settingsDir);
            scenePath = Path.Combine(scenesDir, "PhysicsSettings.unity");
            File.WriteAllText(scenePath, SceneYaml);
            File.WriteAllText(Path.Combine(settingsDir, "DynamicsManager.asset"), DynamicsManagerYaml);
            File.WriteAllText(Path.Combine(settingsDir, "Physics2DSettings.asset"), Physics2DSettingsYaml);
            return tempDir;
        }

        private static void TestProjectSettingsReachTheManagedSurface()
        {
            string tempDir = WriteProject(out string scenePath);
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    Check.That("3D auto sync follows m_AutoSyncTransforms 0", !Physics.autoSyncTransforms);
                    Check.That("the project's m_QueriesHitTriggers 0 reaches Physics.queriesHitTriggers", !Physics.queriesHitTriggers);
                    Check.That("the project's 2D m_AutoSyncTransforms 0 reaches Physics2D.autoSyncTransforms", !Physics2D.autoSyncTransforms);
                    Check.That("the project's 2D m_QueriesHitTriggers 0 reaches Physics2D.queriesHitTriggers", !Physics2D.queriesHitTriggers);
                    host.Shutdown();
                }
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void TestMoved3DColliderStaysInvisibleUntilSyncTransforms()
        {
            string tempDir = WriteProject(out string scenePath);
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(0.02);
                    Transform moved = FindTransform(MovedCrateName);
                    Vector3 right = Vector3.right;
                    Check.That("baseline query sees the crate at its authored position",
                        Physics.Raycast(new Vector3(-5f, 0f, 0f), right, out RaycastHit baselineHit, 5f, -1)
                        && baselineHit.collider != null
                        && baselineHit.collider.gameObject.name == MovedCrateName);

                    moved.position = new Vector3(MovedX, 0f, 0f);

                    Check.That("with auto sync off the moved collider is invisible at its new position",
                        !Physics.Raycast(new Vector3(2.5f, 0f, 0f), right, out _, 2f, -1));
                    Check.That("with auto sync off the moved collider still sits at its old position",
                        Physics.Raycast(new Vector3(-5f, 0f, 0f), right, out RaycastHit staleHit, 5f, -1)
                        && staleHit.collider != null
                        && staleHit.collider.gameObject.name == MovedCrateName);

                    Physics.SyncTransforms();

                    Check.That("after Physics.SyncTransforms the moved collider is visible at its new position",
                        Physics.Raycast(new Vector3(2.5f, 0f, 0f), right, out RaycastHit afterHit, 3f, -1)
                        && afterHit.collider != null
                        && afterHit.collider.gameObject.name == MovedCrateName);
                    Check.That("after Physics.SyncTransforms the old position is empty",
                        !Physics.Raycast(new Vector3(-5f, 0f, 0f), right, out _, 5f, -1));
                    host.Shutdown();
                }
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void TestTriggerGlobalDefaultComesFromTheProject()
        {
            string tempDir = WriteProject(out string scenePath);
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(0.02);
                    Vector3 origin = new Vector3(-5f, 5f, 0f);
                    Vector3 right = Vector3.right;
                    Check.That("UseGlobal honours the project's m_QueriesHitTriggers 0 and misses the trigger",
                        !Physics.Raycast(origin, right, out _, 100f, -1, QueryTriggerInteraction.UseGlobal));
                    Check.That("a query without an explicit interaction misses the trigger too",
                        !Physics.Raycast(origin, right, out _, 100f, -1));
                    Check.That("an explicit Collide argument overrides the project default",
                        Physics.Raycast(origin, right, out RaycastHit collideHit, 100f, -1, QueryTriggerInteraction.Collide)
                        && collideHit.collider != null
                        && collideHit.collider.gameObject.name == TriggerCrateName);
                    Check.That("an explicit Ignore argument also skips the trigger",
                        !Physics.Raycast(origin, right, out _, 100f, -1, QueryTriggerInteraction.Ignore));
                    host.Shutdown();
                }
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void TestMoved2DColliderStaysInvisibleUntilSyncTransforms()
        {
            string tempDir = WriteProject(out string scenePath);
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(0.02);
                    Rigidbody2D moved = FindRigidBody2D(MovedCrate2DName);
                    Check.That("baseline 2D overlap sees the crate at its authored position",
                        Physics2D.OverlapPoint(Vector2.zero, -1).Length == 1);

                    moved.MovePosition(new Vector2(MovedX, 0f));

                    Check.That("with auto sync off the moved 2D collider is invisible at its new position",
                        Physics2D.OverlapPoint(new Vector2(MovedX, 0f), -1).Length == 0);
                    Check.That("with auto sync off the moved 2D collider still sits at its old position",
                        Physics2D.OverlapPoint(Vector2.zero, -1).Length == 1);

                    Physics2D.SyncTransforms();

                    Collider2D[] after = Physics2D.OverlapPoint(new Vector2(MovedX, 0f), -1);
                    Check.That("after Physics2D.SyncTransforms the moved 2D collider is visible at its new position",
                        after.Length == 1 && after[0].gameObject.name == MovedCrate2DName);
                    Check.That("after Physics2D.SyncTransforms the old 2D position is empty",
                        Physics2D.OverlapPoint(Vector2.zero, -1).Length == 0);
                    host.Shutdown();
                }
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void Test2DTriggerGlobalDefaultFollowsTheProjectAndTheLiveOverride()
        {
            string tempDir = WriteProject(out string scenePath);
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(0.02);
                    Vector2 origin = new Vector2(-3f, 3f);
                    Vector2 right = Vector2.right;
                    Check.That("the project's 2D m_QueriesHitTriggers 0 reads back through the getter",
                        !Physics2D.queriesHitTriggers);
                    Check.That("2D UseGlobal honours the project default and misses the trigger",
                        !Physics2D.Raycast(origin, right, out RaycastHit2D globalHit, 2f, -1));
                    Check.That("the missed query reports no collider", globalHit.collider == null);

                    Physics2D.queriesHitTriggers = true;

                    Check.That("the script override reaches the native 2D world",
                        Physics2D.queriesHitTriggers);
                    Check.That("the same query now hits the trigger through the live global",
                        Physics2D.Raycast(origin, right, out RaycastHit2D overrideHit, 2f, -1)
                        && overrideHit.collider != null
                        && overrideHit.collider.gameObject.name == "TriggerCrate2D");

                    Physics2D.queriesHitTriggers = false;

                    Check.That("clearing the override restores the project default",
                        !Physics2D.queriesHitTriggers
                        && !Physics2D.Raycast(origin, right, out _, 2f, -1));
                    host.Shutdown();
                }
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }
        private static Transform FindTransform(string name)
        {
            GameObject? found = GameObject.Find(name);
            if (found == null)
            {
                throw new InvalidOperationException("scene object not found: " + name);
            }
            return found.transform;
        }

        private static Rigidbody2D FindRigidBody2D(string name)
        {
            Transform root = FindTransform(name);
            Rigidbody2D? body = root.GetComponent<Rigidbody2D>();
            if (body == null)
            {
                throw new InvalidOperationException("no Rigidbody2D on: " + name);
            }
            return body;
        }
    }
}
