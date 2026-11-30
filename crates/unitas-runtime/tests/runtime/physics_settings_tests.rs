use std::error::Error;

use unitas_core::EntityId;
use unitas_runtime::{
    Runtime, test_read_query_buffer, test_write_path_buffer, unitas_runtime_body2d_create,
    unitas_runtime_body2d_move_position, unitas_runtime_collider2d_create, unitas_runtime_destroy,
    unitas_runtime_error_message, unitas_runtime_load_cooked_scene_file, unitas_runtime_new,
    unitas_runtime_overlap_point2d, unitas_runtime_overlap_sphere, unitas_runtime_path_buffer,
    unitas_runtime_physics_get_auto_sync_transforms,
    unitas_runtime_physics_get_queries_hit_triggers,
    unitas_runtime_physics2d_get_auto_sync_transforms,
    unitas_runtime_physics2d_get_queries_hit_triggers,
    unitas_runtime_physics2d_set_auto_sync_transforms,
    unitas_runtime_physics2d_set_queries_hit_triggers, unitas_runtime_query_buffer,
    unitas_runtime_set_body_position, unitas_runtime_sync_transforms_2d,
    unitas_runtime_sync_transforms_3d,
};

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

const PHYSICS_2D_SETTINGS_AUTO_SYNC_OFF: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!196 &1
Physics2DSettings:
  m_ObjectHideFlags: 0
  serializedVersion: 4
  m_Gravity: {x: 0, y: -9.81}
  m_AutoSyncTransforms: 0
";

const LAYER_ZERO_MASK: u32 = 1;
const QUERY_RADIUS: f64 = 0.5;
const MOVED_X: f64 = 5.0;
const MOVED_X_2D: f32 = 5.0;
const QUERY_RECORD_SIZE: usize = 64;

fn write_project_with_auto_sync_off(
    label: &str,
) -> Result<(std::path::PathBuf, std::path::PathBuf), Box<dyn Error>> {
    let temp_dir = std::env::temp_dir().join(format!(
        "unitas_runtime_physics_settings_{label}_{}_{}",
        std::process::id(),
        std::thread::current().name().unwrap_or("t")
    ));
    let settings_dir = temp_dir.join("ProjectSettings");
    std::fs::create_dir_all(&settings_dir)?;
    std::fs::write(
        settings_dir.join("DynamicsManager.asset"),
        DYNAMICS_MANAGER_AUTO_SYNC_OFF,
    )?;
    std::fs::write(
        settings_dir.join("Physics2DSettings.asset"),
        PHYSICS_2D_SETTINGS_AUTO_SYNC_OFF,
    )?;
    let scenes_dir = temp_dir.join("Assets").join("Scenes");
    std::fs::create_dir_all(&scenes_dir)?;
    let scene_path = scenes_dir.join("Crate.unity");
    std::fs::write(&scene_path, CRATE_SCENE)?;
    Ok((temp_dir, scene_path))
}

fn load_project_with_auto_sync_off(
    label: &str,
) -> Result<(Runtime, std::path::PathBuf), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_project_with_auto_sync_off(label)?;
    let mut runtime = Runtime::new()?;
    let load_res = runtime.load_cooked_scene_file(&scene_path);
    let _ = std::fs::remove_dir_all(&temp_dir);
    load_res?;
    Ok((runtime, scene_path))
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

/// The query result the ABI returns: the first record's entity id, if any.
fn abi_first_overlap_entity(handle: u64, center: [f64; 3]) -> Result<Option<u64>, Box<dyn Error>> {
    let count = unitas_runtime_overlap_sphere(
        handle,
        center[0],
        center[1],
        center[2],
        QUERY_RADIUS,
        LAYER_ZERO_MASK,
        1,
    );
    if count <= 0 {
        return Ok(None);
    }
    let address = unitas_runtime_query_buffer(handle, (count as u32) * QUERY_RECORD_SIZE as u32);
    if address == 0 {
        return Err(String::from("query buffer allocation failed").into());
    }
    let mut bytes = vec![0u8; (count as usize) * QUERY_RECORD_SIZE];
    test_read_query_buffer(handle, &mut bytes)?;
    Ok(Some(u64::from_le_bytes(bytes[0..8].try_into()?)))
}

/// Writes the world position through the `unitas_runtime_set_body_position`
/// ABI export, the same path the managed transform push takes.
fn entity_id_for_scene(scene_path: &std::path::Path, name: &str) -> Result<u64, Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(scene_path)?;
    entity_handle(&runtime, name)
}

fn abi_write_body_position(
    handle: u64,
    entity: u64,
    position: [f64; 3],
) -> Result<i32, Box<dyn Error>> {
    let mut bytes = vec![0u8; 24];
    bytes[0..8].copy_from_slice(&position[0].to_le_bytes());
    bytes[8..16].copy_from_slice(&position[1].to_le_bytes());
    bytes[16..24].copy_from_slice(&position[2].to_le_bytes());
    test_write_path_buffer(handle, &bytes)?;
    let address = unitas_runtime_path_buffer(handle, 24);
    if address == 0 {
        return Err(String::from("path buffer allocation failed").into());
    }
    Ok(unitas_runtime_set_body_position(
        handle,
        entity,
        address as usize,
    ))
}

#[test]
fn phy_002_moved_3d_collider_stays_invisible_to_queries_until_sync_transforms()
-> Result<(), Box<dyn Error>> {
    let (mut runtime, _scene_path) = load_project_with_auto_sync_off("direct")?;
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
    let (mut runtime, _scene_path) = load_project_with_auto_sync_off("direct")?;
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

#[test]
fn phy_002_abi_set_body_position_stays_invisible_until_sync_transforms_export()
-> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_project_with_auto_sync_off("abi")?;
    let crate_entity = entity_id_for_scene(&scene_path, "Crate")?;

    let handle = unitas_runtime_new();
    if handle == 0 {
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err(String::from("runtime handle creation failed").into());
    }
    let path_bytes = scene_path.to_string_lossy().as_bytes().to_vec();
    let address = unitas_runtime_path_buffer(handle, path_bytes.len() as u64);
    if address == 0 {
        unitas_runtime_destroy(handle);
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err(String::from("path buffer allocation failed").into());
    }
    test_write_path_buffer(handle, &path_bytes)?;
    let load_code = unitas_runtime_load_cooked_scene_file(handle, address, path_bytes.len() as u64);
    assert_eq!(load_code, 0, "the ABI scene load must succeed");
    assert_eq!(unitas_runtime_error_message(handle), 0);

    assert_eq!(
        unitas_runtime_physics_get_auto_sync_transforms(handle),
        0,
        "the ABI getter must report m_AutoSyncTransforms 0"
    );

    let expected = crate_entity;
    assert_eq!(
        abi_first_overlap_entity(handle, [0.0, 0.0, 0.0])?,
        Some(expected),
        "the ABI overlap must see the crate at its authored position"
    );

    assert_eq!(
        abi_write_body_position(handle, crate_entity, [MOVED_X, 0.0, 0.0])?,
        0,
        "the ABI position write must succeed"
    );
    assert_eq!(
        abi_first_overlap_entity(handle, [0.0, 0.0, 0.0])?,
        Some(expected),
        "the old position must still hold the collider"
    );
    assert_eq!(
        abi_first_overlap_entity(handle, [MOVED_X, 0.0, 0.0])?,
        None,
        "the moved collider must be invisible at its new position"
    );

    assert_eq!(
        unitas_runtime_sync_transforms_3d(handle),
        0,
        "the transform flush export must succeed"
    );
    assert_eq!(
        abi_first_overlap_entity(handle, [MOVED_X, 0.0, 0.0])?,
        Some(expected),
        "after the flush the moved collider must be visible at its new position"
    );
    assert_eq!(
        abi_first_overlap_entity(handle, [0.0, 0.0, 0.0])?,
        None,
        "after the flush the old position must be empty"
    );

    unitas_runtime_destroy(handle);
    Ok(())
}

#[test]
fn phy_002_abi_2d_flush_export_flushes_an_abi_created_dynamic_crate() -> Result<(), Box<dyn Error>>
{
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0, "the runtime handle must be allocated");
    assert_eq!(
        unitas_runtime_body2d_create(handle, 42, 0.0, 0.0, 0.0, 1.0, 0.0, 0, 0, 1, 0, 0),
        0,
        "the dynamic 2D body must be created"
    );
    assert_eq!(
        unitas_runtime_collider2d_create(handle, 42, 42, 0, 0.0, 0.0, 1.0, 1.0, 0.0, 0, 0),
        0,
        "the 2D box collider must be created"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.0, 0.0, LAYER_ZERO_MASK),
        1,
        "the 2D overlap must see the crate at its authored position"
    );

    assert_eq!(
        unitas_runtime_physics2d_set_auto_sync_transforms(handle, 0),
        0,
        "turning the 2D auto sync off must mirror a project setting"
    );
    assert_eq!(
        unitas_runtime_body2d_move_position(handle, 42, MOVED_X_2D, 0.0),
        0,
        "the ABI 2D position write must succeed"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.0, 0.0, LAYER_ZERO_MASK),
        1,
        "with auto sync off the moved 2D collider must still sit at its old position"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, MOVED_X_2D, 0.0, LAYER_ZERO_MASK),
        0,
        "with auto sync off the moved 2D collider must be invisible at its new position"
    );

    assert_eq!(
        unitas_runtime_sync_transforms_2d(handle),
        0,
        "the 2D transform flush export must succeed"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, MOVED_X_2D, 0.0, LAYER_ZERO_MASK),
        1,
        "after the flush the moved 2D collider must be visible at its new position"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.0, 0.0, LAYER_ZERO_MASK),
        0,
        "after the flush the old 2D position must be empty"
    );

    unitas_runtime_destroy(handle);
    Ok(())
}

#[test]
fn phy_002_abi_getters_report_the_project_and_live_trigger_settings() -> Result<(), Box<dyn Error>>
{
    let (mut runtime, _scene_path) = load_project_with_auto_sync_off("direct")?;
    assert!(
        runtime.physics_mut().world_3d().queries_hit_triggers(),
        "m_QueriesHitTriggers: 1 must reach the 3D world"
    );
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0, "the runtime handle must be allocated");
    assert_eq!(
        unitas_runtime_physics_get_queries_hit_triggers(handle),
        1,
        "an empty runtime 3D world starts with triggers included, matching Unity's \
         Physics.queriesHitTriggers default and the 2D world below"
    );
    assert_eq!(
        unitas_runtime_physics2d_get_queries_hit_triggers(handle),
        1,
        "an empty runtime 2D world starts with triggers included"
    );
    assert_eq!(
        unitas_runtime_physics2d_set_queries_hit_triggers(handle, 0),
        0
    );
    assert_eq!(
        unitas_runtime_physics2d_get_queries_hit_triggers(handle),
        0,
        "the 2D setter must reach the 2D world"
    );
    unitas_runtime_destroy(handle);
    Ok(())
}

#[test]
fn phy_002_abi_2d_flush_export_runs_on_an_empty_runtime() -> Result<(), Box<dyn Error>> {
    let (mut runtime, _scene_path) = load_project_with_auto_sync_off("direct")?;
    assert!(
        !runtime.physics_mut().world_2d().auto_sync_transforms(),
        "m_AutoSyncTransforms: 0 must leave the 2D auto sync off"
    );
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0, "the runtime handle must be allocated");
    assert_eq!(
        unitas_runtime_physics2d_get_auto_sync_transforms(handle),
        1,
        "a runtime without a scene keeps the 2D default auto sync"
    );
    assert_eq!(unitas_runtime_sync_transforms_2d(handle), 0);
    unitas_runtime_destroy(handle);
    Ok(())
}
