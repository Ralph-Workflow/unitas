use std::error::Error;
use std::path::PathBuf;

use unitas_core::EntityId;
use unitas_physics::BodyRole;
use unitas_runtime::Runtime;

const KINEMATIC_NAME: &str = "KinematicPlatform";
const AUTHORED: [f64; 3] = [-10.0, 0.25, 0.0];
const DIVERGED: [f64; 3] = [-70.0, 0.25, 0.0];
const STALE_ORIGIN: [f64; 3] = [0.0, 0.0, 0.0];
const TOLERANCE: f64 = 1e-6;

const SCENE_YAML: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Component:
  - component: {fileID: 101}
  - component: {fileID: 102}
  - component: {fileID: 103}
  m_Layer: 0
  m_Name: KinematicPlatform
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: -10, y: 0.25, z: 0}
  m_LocalScale: {x: 4, y: 0.5, z: 4}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!54 &102
Rigidbody:
  m_GameObject: {fileID: 100}
  m_Mass: 1
  m_UseGravity: 0
  m_IsKinematic: 1
  m_IsTrigger: 0
--- !u!65 &103
BoxCollider:
  m_GameObject: {fileID: 100}
  m_IsTrigger: 0
  m_Size: {x: 4, y: 0.5, z: 4}
  m_Center: {x: 0, y: 0, z: 0}
";

fn write_scene(name: &str) -> Result<(PathBuf, PathBuf), Box<dyn Error>> {
    // Unique suffix so parallel tests in this binary never share a temp dir.
    let temp_dir = std::env::temp_dir().join(format!(
        "unitas_runtime_kinematic_hosted_pose_{}_{name}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&temp_dir)?;
    let scene_path = temp_dir.join("kinematic_hosted_pose.unity");
    std::fs::write(&scene_path, SCENE_YAML)?;
    Ok((temp_dir, scene_path))
}

fn entity_handle(runtime: &Runtime, name: &str) -> Result<u64, Box<dyn Error>> {
    let graph = runtime
        .scene_graph()
        .ok_or_else(|| String::from("no scene graph loaded"))?;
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
    runtime
        .body_position(entity)
        .ok_or_else(|| String::from("entity has no physics body").into())
}

fn assert_close(actual: [f64; 3], expected: [f64; 3], label: &str) {
    for axis in 0..3 {
        assert!(
            (actual[axis] - expected[axis]).abs() <= TOLERANCE,
            "{label}: expected {expected:?}, got {actual:?}"
        );
    }
}

fn restore_graph_translation(
    runtime: &mut Runtime,
    entity: EntityId,
    translation: [f32; 3],
) -> Result<(), Box<dyn Error>> {
    let graph = runtime
        .scene_graph_mut()
        .ok_or_else(|| String::from("no scene graph loaded"))?;
    let transform = graph
        .transform_mut(entity)
        .ok_or_else(|| String::from("entity has no transform"))?;
    transform.translation = translation;
    Ok(())
}

fn load_kinematic_platform(case: &str) -> Result<(Runtime, EntityId, PathBuf), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene(case)?;
    let mut runtime = Runtime::new()?;
    let load_res = runtime.load_cooked_scene_file(&scene_path);
    if let Err(error) = load_res {
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err(error.into());
    }
    let kinematic = EntityId::new(entity_handle(&runtime, KINEMATIC_NAME)?);
    assert_eq!(runtime.body_role(kinematic), Some(BodyRole::Kinematic));
    assert_close(
        body_position(&runtime, kinematic)?,
        AUTHORED,
        "authored kinematic body pose after load",
    );
    Ok((runtime, kinematic, temp_dir))
}

#[test]
fn kinematic_set_body_position_ignores_stale_origin_snap() -> Result<(), Box<dyn Error>> {
    let (mut runtime, kinematic, temp_dir) = load_kinematic_platform("stale_origin")?;
    let run = (|| -> Result<(), Box<dyn Error>> {
        runtime.set_body_position(kinematic, STALE_ORIGIN)?;
        assert_close(
            body_position(&runtime, kinematic)?,
            AUTHORED,
            "stale origin snap must leave the authored kinematic body in place",
        );
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&temp_dir);
    run
}

#[test]
fn kinematic_set_body_position_teleports_when_request_matches_graph_after_divergence()
-> Result<(), Box<dyn Error>> {
    let (mut runtime, kinematic, temp_dir) = load_kinematic_platform("graph_align")?;
    let run = (|| -> Result<(), Box<dyn Error>> {
        runtime.teleport_body_position(kinematic, DIVERGED)?;
        restore_graph_translation(
            &mut runtime,
            kinematic,
            [AUTHORED[0] as f32, AUTHORED[1] as f32, AUTHORED[2] as f32],
        )?;
        assert_close(
            body_position(&runtime, kinematic)?,
            DIVERGED,
            "diverged kinematic body pose before hosted recovery",
        );

        runtime.set_body_position(kinematic, AUTHORED)?;
        assert_close(
            body_position(&runtime, kinematic)?,
            AUTHORED,
            "graph-aligned Transform.position recovery must restore the authored pose",
        );
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&temp_dir);
    run
}

#[test]
fn hosted_rotating_platform_pose_recovers_from_world_local_divergence() -> Result<(), Box<dyn Error>>
{
    let (mut runtime, kinematic, temp_dir) = load_kinematic_platform("hosted_rotator")?;
    let run = (|| -> Result<(), Box<dyn Error>> {
        runtime.teleport_body_position(kinematic, DIVERGED)?;
        restore_graph_translation(
            &mut runtime,
            kinematic,
            [AUTHORED[0] as f32, AUTHORED[1] as f32, AUTHORED[2] as f32],
        )?;

        runtime.set_body_position(kinematic, AUTHORED)?;
        assert_close(
            body_position(&runtime, kinematic)?,
            AUTHORED,
            "hosted RotatingPlatform recovery from world -70 / local -10 divergence",
        );
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&temp_dir);
    run
}
