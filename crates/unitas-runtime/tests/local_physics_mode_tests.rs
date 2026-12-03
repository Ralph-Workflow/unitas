//! A scene loaded with a local physics mode owns its world: it simulates
//! apart from the default physics scene, which never sees its bodies.

use std::error::Error;
use std::path::PathBuf;

use unitas_core::EntityId;
use unitas_physics::simulate::SimulationMode;
use unitas_runtime::Runtime;
use unitas_runtime::physics::LocalPhysicsMode;

const DYNAMIC_NAME: &str = "LocalMarble";
const DYNAMIC_POSITION: [f64; 3] = [0.0, 5.0, 0.0];
const TOLERANCE: f64 = 1e-6;
const STEP: f64 = 0.25;

const LOCAL_SCENE_YAML: &str = r"--- !u!1 &200
GameObject:
  m_Component:
  - component: {fileID: 201}
  - component: {fileID: 202}
  - component: {fileID: 203}
  m_Layer: 0
  m_Name: LocalMarble
  m_IsActive: 1
--- !u!4 &201
Transform:
  m_GameObject: {fileID: 200}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 5, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!54 &202
Rigidbody:
  m_GameObject: {fileID: 200}
  m_Mass: 1
  m_UseGravity: 1
  m_IsKinematic: 0
  m_IsTrigger: 0
--- !u!135 &203
SphereCollider:
  m_GameObject: {fileID: 200}
  m_IsTrigger: 0
  m_Radius: 0.5
  m_Center: {x: 0, y: 0, z: 0}
";

fn write_scene(name: &str) -> Result<(PathBuf, PathBuf), Box<dyn Error>> {
    let temp_dir = std::env::temp_dir().join(format!(
        "unitas_runtime_local_physics_{}_{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&temp_dir)?;
    let scene_path = temp_dir.join("local_physics.unity");
    std::fs::write(&scene_path, LOCAL_SCENE_YAML)?;
    Ok((temp_dir, scene_path))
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
    Err(String::from("entity not found in scene graph").into())
}

fn body_position(runtime: &Runtime, entity: EntityId) -> Result<[f64; 3], Box<dyn Error>> {
    match runtime.body_position(entity) {
        Some(position) => Ok(position),
        None => Err(String::from("entity has no physics body").into()),
    }
}

#[test]
fn a_scene_loaded_with_a_local_physics_mode_simulates_independently_of_the_default_scene()
-> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("independent")?;
    let mut runtime = Runtime::new()?;
    let local_scene = runtime.create_local_physics_scene(LocalPhysicsMode::Physics3D);
    assert!(
        runtime.set_pending_local_physics_scene(local_scene),
        "the local physics scene must bind to the next scene load"
    );
    let load_res = runtime.load_cooked_scene_file(&scene_path);
    let _ = std::fs::remove_dir_all(&temp_dir);
    load_res?;

    let marble = EntityId::new(entity_handle(&runtime, DYNAMIC_NAME)?);
    let start = body_position(&runtime, marble)?;
    assert!(
        (start[1] - DYNAMIC_POSITION[1]).abs() <= TOLERANCE,
        "the marble must start at its authored pose, got {start:?}"
    );

    runtime.set_simulation_mode_3d(SimulationMode::Script);
    runtime.simulate_3d(STEP)?;
    let after_default = body_position(&runtime, marble)?;
    assert!(
        (after_default[1] - start[1]).abs() <= TOLERANCE,
        "the default physics scene must not advance a local physics scene, got {after_default:?}"
    );

    let default_hits = runtime.overlap_sphere(start, 2.0, 0, false);
    assert!(
        !default_hits.iter().any(|hit| hit.entity == marble.as_u64()),
        "a local physics scene must not appear in the queries of the default scene"
    );

    let mut hook = |_runtime: &mut Runtime, callback: &mut dyn FnMut()| {
        callback();
    };
    runtime.simulate_local_physics_scene(local_scene, STEP, &mut hook)?;
    let after_local = body_position(&runtime, marble)?;
    assert!(
        after_local[1] < after_default[1] - TOLERANCE,
        "the local physics scene must advance on its own step, got {after_local:?}"
    );

    let default_hits = runtime.overlap_sphere(start, 2.0, 0, false);
    assert!(
        !default_hits.iter().any(|hit| hit.entity == marble.as_u64()),
        "a local physics scene must not appear in the queries of the default scene"
    );
    Ok(())
}

#[test]
fn a_scene_without_a_local_physics_mode_keeps_its_bodies_in_the_default_scene()
-> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("default")?;
    let mut runtime = Runtime::new()?;
    let load_res = runtime.load_cooked_scene_file(&scene_path);
    let _ = std::fs::remove_dir_all(&temp_dir);
    load_res?;

    let marble = EntityId::new(entity_handle(&runtime, DYNAMIC_NAME)?);
    runtime.set_simulation_mode_3d(SimulationMode::Script);
    runtime.simulate_3d(STEP)?;
    let after_default = body_position(&runtime, marble)?;
    assert!(
        after_default[1] < DYNAMIC_POSITION[1] - TOLERANCE,
        "the default physics scene must advance its own bodies, got {after_default:?}"
    );
    Ok(())
}
