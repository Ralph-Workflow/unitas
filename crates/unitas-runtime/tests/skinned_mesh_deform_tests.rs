use std::error::Error;

use unitas_asset::cooked_skinned::{CookedSkinnedMesh, VertexSkinInfluences};
use unitas_core::EntityId;
use unitas_render::Vec3;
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

/// The triangle with a blend shape that lifts every vertex by one unit.
fn cooked_blend_shape_mesh() -> CookedSkinnedMesh {
    let mut mesh = cooked_skinned_mesh();
    mesh.blend_shape_names = vec!["Lift".to_string()];
    mesh.blend_shape_deltas = vec![vec![[0.0, 0.0, 1.0]; 3]];
    mesh
}

/// The triangle whose third vertex no bone moves.
fn cooked_unboned_mesh() -> CookedSkinnedMesh {
    let mut mesh = cooked_skinned_mesh();
    mesh.influences[2] = VertexSkinInfluences {
        bone_indices: [0; 4],
        weights: [0.0; 4],
    };
    mesh
}

/// The triangle with a blend shape and no bone at all.
fn cooked_boneless_mesh() -> CookedSkinnedMesh {
    let mut mesh = cooked_blend_shape_mesh();
    mesh.bone_paths.clear();
    mesh.inverse_bind_matrices.clear();
    mesh.influences.clear();
    mesh
}

/// The triangle the caller names as the shared mesh of a skinned mesh: twice
/// the size of the one the skinned mesh carries.
fn shared_mesh_geometry() -> (Vec<Vec3>, Vec<Vec3>, Vec<u32>) {
    (
        vec![
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(0.0, 0.0, 2.0),
        ],
        vec![Vec3::new(0.0, 0.0, 1.0); 3],
        vec![0, 1, 2],
    )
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

/// The normals the render mesh of the character holds.
fn rendered_normals(runtime: &Runtime, character: EntityId) -> Vec<[f32; 3]> {
    runtime
        .scene_renderables()
        .into_iter()
        .find(|renderable| renderable.entity == character)
        .map(|renderable| {
            renderable
                .mesh
                .normals
                .iter()
                .map(|normal| [normal.x, normal.y, normal.z])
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

#[test]
fn a_blend_shape_weight_moves_a_vertex_by_its_share_of_the_delta() -> TestResult {
    let (mut runtime, character, _bone_a, _bone_b) = load_rigged_runtime()?;
    runtime.create_skinned_mesh(character, cooked_blend_shape_mesh());
    runtime.set_skinned_mesh_blend_shape_weight(character, 0, 75.5);

    runtime.tick(0.016)?;
    let posed = rendered_positions(&runtime, character);
    assert_eq!(posed.len(), 3);
    // The weight is a percentage, so the vertex moves by 75.5 of a hundred
    // of the delta, not by 75.5 times the delta.
    assert_position(
        &posed[0],
        [1.0, 0.0, 0.755],
        "the vertex under the blend shape",
    );
    assert_position(&posed[1], [0.0, 1.0, 0.755], "the second vertex");
    assert_position(&posed[2], [0.0, 0.0, 1.755], "the third vertex");
    Ok(())
}

#[test]
fn a_vertex_no_bone_moves_keeps_its_position_and_its_normal() -> TestResult {
    let (mut runtime, character, _bone_a, _bone_b) = load_rigged_runtime()?;
    runtime.create_skinned_mesh(character, cooked_unboned_mesh());

    runtime.tick(0.016)?;
    let posed = rendered_positions(&runtime, character);
    assert_eq!(posed.len(), 3);
    assert_position(&posed[2], [0.0, 0.0, 1.0], "the vertex no bone moves");
    let normals = rendered_normals(&runtime, character);
    assert_eq!(normals.len(), 3);
    assert_position(&normals[2], [0.0, 0.0, 1.0], "the normal of that vertex");
    Ok(())
}

#[test]
fn a_skinned_mesh_without_bones_keeps_its_positions() -> TestResult {
    let (mut runtime, character, _bone_a, _bone_b) = load_rigged_runtime()?;
    runtime.create_skinned_mesh(character, cooked_boneless_mesh());
    runtime.set_skinned_mesh_blend_shape_weight(character, 0, 0.0);

    runtime.tick(0.016)?;
    let posed = rendered_positions(&runtime, character);
    assert_eq!(posed.len(), 3);
    assert_position(&posed[0], [1.0, 0.0, 0.0], "the first vertex");
    assert_position(&posed[1], [0.0, 1.0, 0.0], "the second vertex");
    assert_position(&posed[2], [0.0, 0.0, 1.0], "the third vertex");
    Ok(())
}

#[test]
fn clearing_the_bones_restores_the_bind_pose() -> TestResult {
    let (mut runtime, character, bone_a, _bone_b) = load_rigged_runtime()?;
    runtime.create_skinned_mesh(character, cooked_skinned_mesh());

    runtime.tick(0.016)?;
    move_bone(&mut runtime, bone_a, [5.0, 2.0, 0.0])?;
    runtime.tick(0.016)?;
    let posed = rendered_positions(&runtime, character);
    assert_position(
        &posed[0],
        [6.0, 2.0, 0.0],
        "the vertex bound to the moved bone",
    );

    runtime.set_skinned_mesh_bones(character, Vec::new());
    runtime.tick(0.016)?;
    let restored = rendered_positions(&runtime, character);
    assert_eq!(restored.len(), 3);
    assert_position(
        &restored[0],
        [1.0, 0.0, 0.0],
        "the vertex back in the bind pose",
    );
    assert_position(
        &restored[1],
        [0.0, 1.0, 0.0],
        "the second vertex back in the bind pose",
    );
    assert_position(
        &restored[2],
        [0.0, 0.0, 1.0],
        "the third vertex back in the bind pose",
    );
    Ok(())
}

#[test]
fn a_swapped_shared_mesh_keeps_the_drawn_mesh_deformed() -> TestResult {
    let (mut runtime, character, bone_a, bone_b) = load_rigged_runtime()?;
    runtime.create_skinned_mesh(character, cooked_skinned_mesh());

    let (positions, normals, indices) = shared_mesh_geometry();
    let shared = runtime.register_render_mesh(positions, normals, indices);
    // A renderer that draws the shared mesh, so the test sees whether the
    // skinning writes into the mesh the caller named.
    runtime.register_render_renderer(Some(bone_b), Some(shared), None);

    assert!(
        runtime.set_skinned_mesh_shared_mesh(character, shared),
        "the shared mesh is adopted"
    );

    move_bone(&mut runtime, bone_a, [5.0, 2.0, 0.0])?;
    runtime.tick(0.016)?;

    // The drawn mesh is the mesh the skinned mesh owns, so it follows the
    // bones even though the caller named another mesh.
    let drawn = rendered_positions(&runtime, character);
    assert_eq!(drawn.len(), 3);
    assert_position(
        &drawn[0],
        [7.0, 2.0, 0.0],
        "the vertex bound to the moved bone",
    );
    assert_position(
        &drawn[1],
        [0.0, 2.0, 0.0],
        "the vertex bound to the bone that stood still",
    );
    assert_position(
        &drawn[2],
        [2.5, 1.0, 2.0],
        "the vertex between the two bones",
    );

    // The mesh the caller named is a shared asset, so the skinning leaves it
    // alone.
    let shared_positions = rendered_positions(&runtime, bone_b);
    assert_eq!(shared_positions.len(), 3);
    assert_position(
        &shared_positions[0],
        [2.0, 0.0, 0.0],
        "the shared mesh keeps its own vertices",
    );
    assert_position(
        &shared_positions[1],
        [0.0, 2.0, 0.0],
        "the shared mesh keeps its own vertices",
    );
    assert_position(
        &shared_positions[2],
        [0.0, 0.0, 2.0],
        "the shared mesh keeps its own vertices",
    );
    Ok(())
}

#[test]
fn destroying_a_skinned_mesh_frees_its_render_resources() -> TestResult {
    let (mut runtime, character, _bone_a, _bone_b) = load_rigged_runtime()?;
    let mesh_handle = runtime.create_skinned_mesh(character, cooked_skinned_mesh());

    runtime.tick(0.016)?;
    assert_eq!(rendered_positions(&runtime, character).len(), 3);
    let renderers = runtime.renderer_record_count();
    assert!(renderers > 0, "the skinned mesh draws through a renderer");

    assert!(
        runtime.destroy_skinned_mesh(character),
        "the mesh is destroyed"
    );
    assert_eq!(
        runtime.renderer_record_count(),
        renderers - 1,
        "the renderer of the skinned mesh is freed"
    );
    assert!(
        rendered_positions(&runtime, character).is_empty(),
        "the render mesh of the skinned mesh is freed"
    );
    assert!(
        !runtime.remove_render_mesh(mesh_handle),
        "the render mesh handle of the skinned mesh resolves to nothing"
    );
    Ok(())
}
