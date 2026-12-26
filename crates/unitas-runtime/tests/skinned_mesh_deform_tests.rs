use std::error::Error;

use unitas_asset::cooked_skinned::{CookedSkinnedMesh, VertexSkinInfluences};
use unitas_core::EntityId;
use unitas_runtime::{LoadSceneMode, Runtime};

type TestResult = Result<(), Box<dyn Error>>;

const SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  serializedVersion: 6
  m_Component:
  - component: {fileID: 11}
  m_Layer: 0
  m_Name: Character
  m_TagString: Untagged
  m_IsActive: 1
--- !u!4 &11
Transform:
  m_GameObject: {fileID: 1}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!1 &2
GameObject:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  serializedVersion: 6
  m_Component:
  - component: {fileID: 12}
  m_Layer: 0
  m_Name: BoneA
  m_TagString: Untagged
  m_IsActive: 1
--- !u!4 &12
Transform:
  m_GameObject: {fileID: 2}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!1 &3
GameObject:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  serializedVersion: 6
  m_Component:
  - component: {fileID: 13}
  m_Layer: 0
  m_Name: BoneB
  m_TagString: Untagged
  m_IsActive: 1
--- !u!4 &13
Transform:
  m_GameObject: {fileID: 3}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
";

/// A triangle bound to two bones: the first vertex follows BoneA, the second
/// BoneB, and the third sits between them.
fn cooked_skinned_mesh() -> CookedSkinnedMesh {
    let identity = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    CookedSkinnedMesh {
        name: "Triangle".to_string(),
        positions: vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        normals: vec![[0.0, 0.0, 1.0]; 3],
        uvs: vec![[0.0, 0.0]; 3],
        indices: vec![0, 1, 2],
        bone_paths: vec!["BoneA".to_string(), "BoneB".to_string()],
        inverse_bind_matrices: vec![identity, identity],
        blend_shape_names: Vec::new(),
        blend_shape_deltas: Vec::new(),
        blend_shape_names: Vec::new(),
        blend_shape_deltas: Vec::new(),
        influences: vec![
            VertexSkinInfluences {
                bone_indices: [0, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            },
            VertexSkinInfluences {
                bone_indices: [1, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            },
            VertexSkinInfluences {
                bone_indices: [0, 1, 0, 0],
                weights: [0.5, 0.5, 0.0, 0.0],
            },
        ],
    }
}

fn load_rigged_runtime() -> Result<(Runtime, EntityId, EntityId, EntityId), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_scene_bytes_with_hook(SCENE.as_bytes(), LoadSceneMode::Single, |_, f| f())?;
    let character = runtime
        .find_entity_by_name("Character")
        .ok_or("the character entity")?;
    let bone_a = runtime
        .find_entity_by_name("BoneA")
        .ok_or("the first bone")?;
    let bone_b = runtime
        .find_entity_by_name("BoneB")
        .ok_or("the second bone")?;
    Ok((runtime, character, bone_a, bone_b))
}

/// The positions the render mesh of the character holds.
fn rendered_positions(runtime: &Runtime, character: EntityId) -> Vec<[f32; 3]> {
    runtime
        .scene_renderables()
        .into_iter()
        .find(|renderable| renderable.entity == character)
        .map(|renderable| {
            renderable
                .mesh
                .positions
                .iter()
                .map(|position| [position.x, position.y, position.z])
                .collect()
        })
        .unwrap_or_default()
}

fn move_bone(runtime: &mut Runtime, bone: EntityId, translation: [f32; 3]) -> TestResult {
    let graph = runtime.scene_graph_mut().ok_or("the loaded scene")?;
    let transform = graph.transform_mut(bone).ok_or("the bone transform")?;
    transform.translation = translation;
    Ok(())
}

fn assert_position(actual: &[f32; 3], expected: [f32; 3], what: &str) {
    let delta = [
        (actual[0] - expected[0]).abs(),
        (actual[1] - expected[1]).abs(),
        (actual[2] - expected[2]).abs(),
    ];
    assert!(
        delta[0] < 1e-5 && delta[1] < 1e-5 && delta[2] < 1e-5,
        "{what}: expected {expected:?}, got {actual:?}"
    );
}

#[test]
fn a_skinned_mesh_follows_its_bones_at_two_poses() -> TestResult {
    let (mut runtime, character, bone_a, bone_b) = load_rigged_runtime()?;
    runtime.create_skinned_mesh(character, cooked_skinned_mesh());

    runtime.tick(0.016)?;
    let bind_pose = rendered_positions(&runtime, character);
    assert_eq!(bind_pose.len(), 3);
    assert_position(&bind_pose[0], [1.0, 0.0, 0.0], "the bind pose");
    assert_position(&bind_pose[1], [0.0, 1.0, 0.0], "the bind pose");
    assert_position(&bind_pose[2], [0.0, 0.0, 1.0], "the bind pose");

    move_bone(&mut runtime, bone_a, [5.0, 2.0, 0.0])?;
    runtime.tick(0.016)?;
    let first_pose = rendered_positions(&runtime, character);
    assert_position(
        &first_pose[0],
        [6.0, 2.0, 0.0],
        "the vertex bound to the moved bone",
    );
    assert_position(
        &first_pose[1],
        [0.0, 1.0, 0.0],
        "the vertex bound to the bone that stood still",
    );
    // The vertex bound to both bones lands at the weighted mean of the two
    // bone positions: half of [0, 0, 1] moved by the bone that moved, and
    // half of [0, 0, 1] still where the other bone holds it.
    assert_position(
        &first_pose[2],
        [2.5, 1.0, 1.0],
        "the vertex between the two bones",
    );

    move_bone(&mut runtime, bone_b, [0.0, 0.0, 3.0])?;
    runtime.tick(0.016)?;
    let second_pose = rendered_positions(&runtime, character);
    assert_position(
        &second_pose[0],
        [6.0, 2.0, 0.0],
        "the vertex bound to the bone that stood still",
    );
    assert_position(
        &second_pose[1],
        [0.0, 1.0, 3.0],
        "the vertex bound to the moved bone",
    );
    assert_position(
        &second_pose[2],
        [2.5, 1.0, 2.5],
        "the vertex between the two bones",
    );
    Ok(())
}

#[test]
fn a_skinned_mesh_is_deformed_only_when_its_bones_move() -> TestResult {
    let (mut runtime, character, bone_a, _bone_b) = load_rigged_runtime()?;
    runtime.create_skinned_mesh(character, cooked_skinned_mesh());

    runtime.tick(0.016)?;
    let updates = runtime.skinned_mesh_update_count();
    assert!(updates > 0, "the first frame deforms the mesh");

    runtime.tick(0.016)?;
    assert_eq!(
        runtime.skinned_mesh_update_count(),
        updates,
        "a frame without a moved bone leaves the mesh alone"
    );

    move_bone(&mut runtime, bone_a, [0.0, 0.0, 1.0])?;
    runtime.tick(0.016)?;
    assert_eq!(
        runtime.skinned_mesh_update_count(),
        updates + 1,
        "a moved bone deforms the mesh again"
    );
    Ok(())
}
