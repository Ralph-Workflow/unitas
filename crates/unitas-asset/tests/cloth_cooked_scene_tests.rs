//! Unity `Cloth` components (class 183) parse into the asset crate and cook
//! into `CookedScene.cloths` with their capsule colliders resolved to the
//! nodes they name.

use std::path::{Path, PathBuf};

use unitas_asset::cooked_scene::{cook_scene_file, CookedScene};
use unitas_asset::scene::assemble_scene_bundle;
use unitas_asset::scene::scene_physics::CLOTH_CLASS;
use unitas_asset::unity_yaml;

const CLOTH_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Stage
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &1001
Transform:
  m_GameObject: {fileID: 1000}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children:
  - {fileID: 1002}
  - {fileID: 1004}
  m_Father: {fileID: 0}
--- !u!1 &1003
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Banner
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &1002
Transform:
  m_GameObject: {fileID: 1003}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 1, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 1001}
--- !u!183 &1005
Cloth:
  m_GameObject: {fileID: 1003}
  m_Enabled: 1
  m_Width: 2.5
  m_Height: 1.5
  m_Resolution: {x: 8, y: 6}
  m_Mass: 0.75
  m_Damping: 0.4
  m_ParticleRadius: 0.02
  m_CapsuleColliders:
  - {fileID: 1006}
--- !u!1 &1007
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Pole
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &1004
Transform:
  m_GameObject: {fileID: 1007}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0.5, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 1001}
--- !u!136 &1006
CapsuleCollider:
  m_GameObject: {fileID: 1007}
  m_Radius: 0.25
  m_Height: 2
  m_Direction: 1
";

/// A scene with no cloth at all: the payload must carry no cloth section.
const BARE_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Stage
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &1001
Transform:
  m_GameObject: {fileID: 1000}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
";

fn write_scene(tag: &str, yaml: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("unitas_cloth_cook_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets"))?;
    let scene = root.join("Assets/Cloth.unity");
    std::fs::write(&scene, yaml)?;
    Ok(scene)
}

fn cleanup(scene: &Path) {
    if let Some(root) = scene.parent().and_then(|assets| assets.parent()) {
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn a_cloth_component_parses_into_the_physics_binding() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(CLOTH_CLASS, 183, "Unity's cloth class id");
    let stream = unity_yaml::parse(CLOTH_SCENE)?;
    let assembled = assemble_scene_bundle(&stream)?;

    let cloth = assembled
        .physics
        .iter()
        .find_map(|binding| binding.cloth.as_ref())
        .ok_or("the scene's cloth component must bind")?;
    assert_eq!(cloth.width, 2.5);
    assert_eq!(cloth.height, 1.5);
    assert_eq!(cloth.resolution_x, 8);
    assert_eq!(cloth.resolution_y, 6);
    assert_eq!(cloth.mass, 0.75);
    assert_eq!(cloth.damping, 0.4);
    assert_eq!(cloth.particle_radius, 0.02);
    assert_eq!(
        cloth.capsule_collider_file_ids,
        vec![1006],
        "the cloth names the capsule collider it collides with"
    );
    Ok(())
}

#[test]
fn the_cloth_cooks_into_the_payload_with_resolved_collider_nodes(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene = write_scene("cook", CLOTH_SCENE)?;
    let cooked = cook_scene_file(&scene, None)?;

    assert_eq!(cooked.cloths.len(), 1, "one cloth cooks into the payload");
    let cloth = &cooked.cloths[0];
    assert_eq!(cloth.width, 2.5);
    assert_eq!(cloth.height, 1.5);
    assert_eq!(cloth.resolution_x, 8);
    assert_eq!(cloth.resolution_y, 6);
    assert_eq!(cloth.mass, 0.75);
    assert_eq!(cloth.damping, 0.4);
    assert_eq!(cloth.particle_radius, 0.02);
    assert_eq!(
        cooked.nodes[cloth.entity].name, "Banner",
        "the cloth rides the node of the game object it is on"
    );

    assert_eq!(cloth.colliders.len(), 1, "one capsule collider resolves");
    let collider = &cloth.colliders[0];
    assert_eq!(
        cooked.nodes[collider.entity].name, "Pole",
        "the collider resolves to the node of the game object that owns it"
    );
    assert_eq!(collider.radius, 0.25);
    assert_eq!(collider.height, 2.0);
    assert_eq!(collider.direction, 1);

    // The payload carries the cloth through its own encode/decode round trip.
    let decoded = CookedScene::decode(&cooked.encode()?)?;
    assert_eq!(decoded.cloths, cooked.cloths);
    cleanup(&scene);
    Ok(())
}

#[test]
fn a_scene_without_a_cloth_cooks_no_cloth_section() -> Result<(), Box<dyn std::error::Error>> {
    let scene = write_scene("bare", BARE_SCENE)?;
    let cooked = cook_scene_file(&scene, None)?;
    assert!(cooked.cloths.is_empty(), "a scene without a cloth has none");
    let encoded = cooked.encode()?;
    let payload = String::from_utf8_lossy(&encoded);
    assert!(
        !payload.contains("cloths"),
        "an empty cloth section stays out of the payload"
    );
    cleanup(&scene);
    Ok(())
}
