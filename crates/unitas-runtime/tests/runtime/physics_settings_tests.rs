use std::error::Error;

use unitas_core::EntityId;
use unitas_runtime::Runtime;

/// A static crate: a collider with no rigidbody, so its body role is static and
/// a transform change is a transform change, not a simulation result.
const CRATE_SCENE: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Component:
  - component: {fileID: 101}
  - component: {fileID: 102}
  m_Layer: 0
  m_Name: Crate
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!65 &102
BoxCollider:
  m_GameObject: {fileID: 100}
  m_IsTrigger: 0
  m_Size: {x: 1, y: 1, z: 1}
  m_Center: {x: 0, y: 0, z: 0}
";

/// A Unity-written `DynamicsManager.asset` with auto sync transforms off.
const DYNAMICS_MANAGER_AUTO_SYNC_OFF: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!55 &1
PhysicsManager:
  m_ObjectHideFlags: 0
  serializedVersion: 13
  m_Gravity: {x: 0, y: -9.81, z: 0}
  m_AutoSyncTransforms: 0
  m_QueriesHitTriggers: 1
  m_DefaultMaxAngluarSpeed: 7
";

const LAYER_ZERO_MASK: u32 = 1;
const QUERY_RADIUS: f64 = 0.5;
const MOVED_X: f64 = 5.0;

fn load_project_with_auto_sync_off() -> Result<Runtime, Box<dyn Error>> {
    let temp_dir = std::env::temp_dir().join(format!(
        "unitas_runtime_physics_settings_{}",
        std::process::id()
    ));
    let settings_dir = temp_dir.join("ProjectSettings");
    std::fs::create_dir_all(&settings_dir)?;
    std::fs::write(
        settings_dir.join("DynamicsManager.asset"),
        DYNAMICS_MANAGER_AUTO_SYNC_OFF,
    )?;
    let scenes_dir = temp_dir.join("Assets").join("Scenes");
    std::fs::create_dir_all(&scenes_dir)?;
    let scene_path = scenes_dir.join("Crate.unity");
    std::fs::write(&scene_path, CRATE_SCENE)?;
    let mut runtime = Runtime::new()?;
    let load_res = runtime.load_scene(&scene_path);
    let _ = std::fs::remove_dir_all(&temp_dir);
    load_res?;
    Ok(runtime)
}

fn entity_handle(runtime: &Runtime, name: &str) -> Result<u64, Box<dyn Error>> {
    let graph = match runtime.scene_graph() {
        Some(graph) => graph,
        None => return Err(String::from("no scene graph loaded").into()),
    };
    for id in graph.breadth_first_order() {
        if let Some(entity) = graph.entity(id)
            && entity.name == name
        {
            return Ok(entity.id.as_u64());
        }
    }
    Err(format!("no entity named {name}").into())
}

#[test]
fn phy_002_moved_3d_collider_stays_invisible_to_queries_until_sync_transforms()
-> Result<(), Box<dyn Error>> {
    let mut runtime = load_project_with_auto_sync_off()?;
    let crate_entity = EntityId::new(entity_handle(&runtime, "Crate")?);

    assert!(
        !runtime.physics_mut().world_3d().auto_sync_transforms(),
        "m_AutoSyncTransforms: 0 must leave the 3D auto sync off"
    );

    runtime
        .physics_mut()
        .world_3d_mut()
        .set_position(crate_entity, [MOVED_X, 0.0, 0.0])?;

    let world = runtime.physics_mut().world_3d();
    assert!(
        world
            .overlap_sphere([0.0, 0.0, 0.0], QUERY_RADIUS, LAYER_ZERO_MASK)
            .contains(&crate_entity),
        "with auto sync transforms off the collider must still be at its old position"
    );
    assert!(
        world
            .overlap_sphere([MOVED_X, 0.0, 0.0], QUERY_RADIUS, LAYER_ZERO_MASK)
            .is_empty(),
        "with auto sync transforms off the moved collider must not be visible at its new position"
    );

    runtime.physics_mut().world_3d_mut().sync_transforms();

    let world = runtime.physics_mut().world_3d();
    assert!(
        world
            .overlap_sphere([MOVED_X, 0.0, 0.0], QUERY_RADIUS, LAYER_ZERO_MASK)
            .contains(&crate_entity),
        "after the transform flush the moved collider must be visible at its new position"
    );
    assert!(
        world
            .overlap_sphere([0.0, 0.0, 0.0], QUERY_RADIUS, LAYER_ZERO_MASK)
            .is_empty(),
        "after the transform flush the collider must no longer be at its old position"
    );
    Ok(())
}

#[test]
fn phy_002_simulation_step_synchronizes_a_moved_3d_collider() -> Result<(), Box<dyn Error>> {
    let mut runtime = load_project_with_auto_sync_off()?;
    let crate_entity = EntityId::new(entity_handle(&runtime, "Crate")?);

    runtime
        .physics_mut()
        .world_3d_mut()
        .set_position(crate_entity, [MOVED_X, 0.0, 0.0])?;
    runtime.physics_mut().world_3d_mut().step(0.02)?;

    assert!(
        runtime
            .physics_mut()
            .world_3d()
            .overlap_sphere([MOVED_X, 0.0, 0.0], QUERY_RADIUS, LAYER_ZERO_MASK)
            .contains(&crate_entity),
        "the next simulation step must synchronize the moved collider for subsequent queries"
    );
    Ok(())
}
