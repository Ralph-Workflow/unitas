//! A cooked scene that carries Unity Rigidbody2D data must materialize real
//! 2D bodies in the native world: the authored body type, mass, gravity
//! scale, drag, interpolation, collision detection and freeze rotation reach
//! the body, and the entity's colliders attach to that body instead of to a
//! static placeholder.

use std::error::Error;
use std::path::{Path, PathBuf};

use unitas_core::EntityId;
use unitas_physics::two_d::{BodyType2D, CollisionDetectionMode2D, RigidbodyInterpolation2D};
use unitas_runtime::{LoadSceneMode, Runtime};

fn write_temp_scene(name: &str, yaml: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!(
        "unitas_u1_cooked_rb2d_{name}_{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{name}.unity"));
    std::fs::write(&path, yaml)?;
    Ok(path)
}

/// A dynamic Rigidbody2D (mass 2, gravity scale 3) with a box collider.
const DYNAMIC_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: FallingBox
  m_Layer: 0
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 5, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!50 &102
Rigidbody2D:
  m_GameObject: {fileID: 100}
  m_BodyType: 0
  m_Simulated: 1
  m_Mass: 2
  m_GravityScale: 3
  m_LinearDrag: 0
  m_AngularDrag: 0.05
  m_Interpolate: 0
  m_CollisionDetection: 0
  m_Constraints: 0
--- !u!61 &103
BoxCollider2D:
  m_GameObject: {fileID: 100}
  m_IsTrigger: 0
  m_UsedByEffector: 0
  m_Offset: {x: 0, y: 0}
  m_Size: {x: 1, y: 1}
";

/// The same body, authored with drag, interpolation, continuous collision
/// detection and a frozen rotation.
const AUTHORED_PARAMETERS_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &200
GameObject:
  m_Name: DriftingBox
  m_Layer: 0
--- !u!4 &201
Transform:
  m_GameObject: {fileID: 200}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 5, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!50 &202
Rigidbody2D:
  m_GameObject: {fileID: 200}
  m_BodyType: 0
  m_Simulated: 1
  m_Mass: 1.5
  m_GravityScale: 1
  m_LinearDrag: 0.5
  m_AngularDrag: 0.25
  m_Interpolate: 1
  m_CollisionDetection: 1
  m_Constraints: 4
--- !u!61 &203
BoxCollider2D:
  m_GameObject: {fileID: 200}
  m_IsTrigger: 0
  m_UsedByEffector: 0
  m_Offset: {x: 0, y: 0}
  m_Size: {x: 1, y: 1}
";

/// A collider with no Rigidbody2D: it keeps the static placeholder body.
const COLLIDER_ONLY_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &300
GameObject:
  m_Name: StaticBlock
  m_Layer: 0
--- !u!4 &301
Transform:
  m_GameObject: {fileID: 300}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!61 &302
BoxCollider2D:
  m_GameObject: {fileID: 300}
  m_IsTrigger: 0
  m_UsedByEffector: 0
  m_Offset: {x: 0, y: 0}
  m_Size: {x: 1, y: 1}
";

fn load_scene(runtime: &mut Runtime, path: &Path) -> Result<(), Box<dyn Error>> {
    runtime.load_cooked_scene_file(path)?;
    Ok(())
}

#[test]
fn cooked_rigidbody2d_builds_a_dynamic_body_with_the_authored_mass_and_gravity_scale()
-> Result<(), Box<dyn Error>> {
    let scene_path = write_temp_scene("dynamic", DYNAMIC_SCENE)?;
    let mut runtime = Runtime::new()?;
    let load = load_scene(&mut runtime, &scene_path);
    let _ = std::fs::remove_file(&scene_path);
    load?;

    let entities = runtime.physics_mut().registered_bodies_2d();
    assert_eq!(
        entities.len(),
        1,
        "the cooked scene must build exactly one 2D body, got {entities:?}"
    );
    let entity = entities[0];
    let body_id = runtime
        .physics_mut()
        .body_id_2d(entity)
        .ok_or("the cooked Rigidbody2D entity must own a 2D body")?;
    let (body_type, mass, gravity_scale, simulated, start_y) = {
        let body = runtime
            .physics_mut()
            .world_2d()
            .body(body_id)
            .ok_or("the cooked Rigidbody2D body must live in the native 2D world")?;
        (
            body.body_type,
            body.mass,
            body.gravity_scale,
            body.simulated,
            body.position[1],
        )
    };

    assert_eq!(
        body_type,
        BodyType2D::Dynamic,
        "an authored dynamic Rigidbody2D must build a dynamic body"
    );
    assert!(
        (mass - 2.0).abs() < 1e-5,
        "the body must carry the authored mass, got {mass}"
    );
    assert!(
        (gravity_scale - 3.0).abs() < 1e-5,
        "the body must carry the authored gravity scale, got {gravity_scale}"
    );
    assert!(simulated, "the authored body must stay simulated");

    let collider_ids = runtime.physics_mut().collider_ids_2d(entity);
    assert_eq!(
        collider_ids.len(),
        1,
        "the cooked collider must be registered for the rigidbody entity"
    );
    let collider_id = collider_ids[0];
    let attached_body = runtime
        .physics_mut()
        .world_2d()
        .collider(collider_id)
        .ok_or("the cooked collider must live in the native 2D world")?
        .attached_body;
    assert_eq!(
        attached_body,
        Some(body_id),
        "the cooked collider must attach to the authored body, not to a static placeholder"
    );

    for _ in 0..10 {
        runtime.physics_mut().step_2d(0.02);
    }
    let end_y = runtime
        .physics_mut()
        .world_2d()
        .body(body_id)
        .ok_or("the cooked body must survive the simulation steps")?
        .position[1];
    assert!(
        end_y < start_y,
        "the dynamic cooked body must fall under its authored gravity scale: start {start_y} end {end_y}"
    );
    Ok(())
}

#[test]
fn cooked_rigidbody2d_applies_the_authored_drag_interpolation_collision_detection_and_freeze_rotation()
-> Result<(), Box<dyn Error>> {
    let scene_path = write_temp_scene("authored", AUTHORED_PARAMETERS_SCENE)?;
    let mut runtime = Runtime::new()?;
    let load = load_scene(&mut runtime, &scene_path);
    let _ = std::fs::remove_file(&scene_path);
    load?;

    let entities = runtime.physics_mut().registered_bodies_2d();
    let entity = *entities
        .first()
        .ok_or("the cooked scene must build a 2D body")?;
    let body_id = runtime
        .physics_mut()
        .body_id_2d(entity)
        .ok_or("the cooked Rigidbody2D entity must own a 2D body")?;
    let body = runtime
        .physics_mut()
        .world_2d()
        .body(body_id)
        .ok_or("the cooked Rigidbody2D body must live in the native 2D world")?;

    assert!(
        (body.linear_drag - 0.5).abs() < 1e-5,
        "the body must carry the authored linear drag, got {}",
        body.linear_drag
    );
    assert!(
        (body.angular_drag - 0.25).abs() < 1e-5,
        "the body must carry the authored angular drag, got {}",
        body.angular_drag
    );
    assert_eq!(
        body.interpolation,
        RigidbodyInterpolation2D::Interpolate,
        "the body must carry the authored interpolation mode"
    );
    assert_eq!(
        body.collision_detection_mode,
        CollisionDetectionMode2D::Continuous,
        "the body must carry the authored collision detection mode"
    );
    assert!(
        body.freeze_rotation,
        "the freeze-rotation constraint must reach the body"
    );
    Ok(())
}

#[test]
fn cooked_collider_without_a_rigidbody2d_keeps_the_static_placeholder_body()
-> Result<(), Box<dyn Error>> {
    let scene_path = write_temp_scene("collider_only", COLLIDER_ONLY_SCENE)?;
    let mut runtime = Runtime::new()?;
    let load = load_scene(&mut runtime, &scene_path);
    let _ = std::fs::remove_file(&scene_path);
    load?;

    let entities = runtime.physics_mut().registered_bodies_2d();
    assert_eq!(
        entities.len(),
        1,
        "a collider without a Rigidbody2D still needs a body, got {entities:?}"
    );
    let entity = entities[0];
    let body_id = runtime
        .physics_mut()
        .body_id_2d(entity)
        .ok_or("the cooked collider entity must own a 2D body")?;
    let body = runtime
        .physics_mut()
        .world_2d()
        .body(body_id)
        .ok_or("the static placeholder body must live in the native 2D world")?;
    assert_eq!(
        body.body_type,
        BodyType2D::Static,
        "a collider without an authored Rigidbody2D keeps the static placeholder body"
    );
    Ok(())
}

#[test]
fn cooked_scene_load_replaces_the_previous_scene_2d_bodies() -> Result<(), Box<dyn Error>> {
    let first_path = write_temp_scene("first", DYNAMIC_SCENE)?;
    let second_path = write_temp_scene("second", DYNAMIC_SCENE)?;
    let mut runtime = Runtime::new()?;
    let load = load_scene(&mut runtime, &first_path);
    let _ = std::fs::remove_file(&first_path);
    load?;

    let first_entities = runtime.physics_mut().registered_bodies_2d();
    let first_entity = *first_entities
        .first()
        .ok_or("the first scene must build a 2D body")?;

    runtime.load_cooked_scene_file_with_mode(&second_path, LoadSceneMode::Additive)?;
    let _ = std::fs::remove_file(&second_path);

    assert!(
        runtime.physics_mut().body_id_2d(first_entity).is_none(),
        "the previous scene's 2D body registration must be gone"
    );
    let owners: Vec<EntityId> = {
        let world = runtime.physics_mut().world_2d();
        world
            .body_ids()
            .filter_map(|id| world.body(id).map(|body| body.game_object))
            .collect()
    };
    assert_eq!(
        owners.len(),
        1,
        "the 2D world must hold only the newly loaded scene's bodies, got {owners:?}"
    );
    assert_ne!(
        owners[0], first_entity,
        "the previous scene's 2D body must not survive the new scene load"
    );
    Ok(())
}
