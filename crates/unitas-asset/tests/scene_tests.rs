use std::error::Error;
use std::f32::consts::FRAC_1_SQRT_2;
use std::path::{Path, PathBuf};

use unitas_asset::meta::GuidIndex;
use unitas_asset::scene::{
    assemble_scene, assemble_scene_bundle, assemble_scene_bundle_with_guids, assemble_scene_file,
    assemble_scene_file_bundle, assemble_scene_file_bundle_with_guids,
    assemble_scene_file_with_guids, assemble_scene_file_with_index,
    assemble_scene_file_with_physics, assemble_scene_with_guids, assemble_scene_with_physics,
    AssembledScene, AudioBinding, AudioSourceComponent, BounceCombine, BoxColliderComponent,
    CameraComponent, CapsuleColliderComponent, CharacterControllerComponent, ColliderComponent,
    FrictionCombine, LightComponent, MaterialValues, MeshRendererComponent, PhysicsBinding,
    RenderBinding, SceneError, SceneLightKind, SphereColliderComponent, AUDIO_CLIP_CLASS,
    AUDIO_SOURCE_CLASS, CAMERA_CLASS, DEFAULT_CAST_SHADOWS, LIGHT_CLASS, MESH_FILTER_CLASS,
    MESH_RENDERER_CLASS,
};
use unitas_asset::unity_yaml;
use unitas_core::{EntityId, SceneGraph};

const SCENE_FIXTURE: &str = "tests/fixtures/scene.unity";
const PREFAB_FIXTURE: &str = "tests/fixtures/prefab.prefab";
const PHYSICS_FIXTURE: &str = "tests/fixtures/physics.unity";
const PHYSICS_CAPSULE_FIXTURE: &str = "tests/fixtures/physics_capsule.unity";
const PHYSICS_TRIGGER_FIXTURE: &str = "tests/fixtures/physics_trigger.unity";
const PHYSICS_KINEMATIC_FIXTURE: &str = "tests/fixtures/physics_kinematic.unity";
const PHYSICS_LAYER_FIXTURE: &str = "tests/fixtures/physics_layer.unity";
const RENDER_FIXTURE: &str = "tests/fixtures/render.unity";
const RENDER_UNSUPPORTED_FIXTURE: &str = "tests/fixtures/render_unsupported.unity";
const RENDER_MATERIAL_FIXTURE: &str = "tests/fixtures/render_material.unity";
const CAST_SHADOWS_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &3000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Cube
--- !u!4 &3001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3000}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!33 &3002
MeshFilter:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3000}
  m_Mesh: {fileID: 10202, guid: 0000000000000000e000000000000000, type: 0}
--- !u!23 &3003
MeshRenderer:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3000}
  m_Enabled: 1
  m_CastShadows: 0
  m_Materials:
  - {fileID: 10303, guid: 0000000000000000f000000000000000, type: 0}
";
const SHADOW_CASTING_MODES_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &3000
GameObject: {m_Name: TwoSided}
--- !u!1 &3010
GameObject: {m_Name: ShadowsOnly}
--- !u!1 &3020
GameObject: {m_Name: Default}
--- !u!23 &3003
MeshRenderer: {m_GameObject: {fileID: 3000}, m_CastShadows: 2}
--- !u!23 &3013
MeshRenderer: {m_GameObject: {fileID: 3010}, m_CastShadows: 3}
--- !u!23 &3023
MeshRenderer: {m_GameObject: {fileID: 3020}}
";
const RENDER_ENVIRONMENT_FIXTURE: &str = "tests/fixtures/render_environment.unity";
const RENDER_ENVIRONMENT_BUILTIN_SKYBOX_FIXTURE: &str =
    "tests/fixtures/render_environment_builtin_skybox.unity";
const RENDER_ENVIRONMENT_NO_SKYBOX_FIXTURE: &str =
    "tests/fixtures/render_environment_no_skybox.unity";
const BUILTIN_MESH_GUID: &str = "0000000000000000e000000000000000";
const BUILTIN_MATERIAL_GUID: &str = "0000000000000000f000000000000000";
const PROJECT_MATERIAL_GUID: &str = "1a2b3c4d5e6f708192a3b4c5d6e7f809";
const PROJECT_DIR: &str = "tests/fixtures/project";
const PREFAB_SCENE_FIXTURE: &str = "tests/fixtures/prefab_project/Assets/Scenes/PrefabScene.unity";
const PREFAB_CYCLE_FIXTURE: &str = "tests/fixtures/prefab_project/Assets/Scenes/CycleScene.unity";
const PREFAB_UNKNOWN_FIXTURE: &str =
    "tests/fixtures/prefab_project/Assets/Scenes/UnknownScene.unity";
const PREFAB_UNITY_SCENE_FIXTURE: &str =
    "tests/fixtures/prefab_project/Assets/Scenes/UnityPrefabScene.unity";
const PREFAB_NO_SOURCE_FIXTURE: &str =
    "tests/fixtures/prefab_project/Assets/Scenes/NoSourceScene.unity";
const PREFAB_SCRIPT_GUID: &str = "11111111111111111111111111110004";

const NEGATIVE_LAYER: &str = "%YAML 1.1
--- !u!1 &1
GameObject:
  m_Name: Negative
  m_Layer: -3
--- !u!54 &2
Rigidbody:
  m_GameObject: {fileID: 1}
";

const MISSING_GAME_OBJECT: &str = "%YAML 1.1
--- !u!4 &10
Transform:
  m_GameObject: {fileID: 99}
  m_Father: {fileID: 0}
";

const DUPLICATE_TRANSFORM_OWNER: &str = "%YAML 1.1
--- !u!1 &1
GameObject:
  m_Name: Shared
--- !u!4 &2
Transform:
  m_GameObject: {fileID: 1}
  m_Father: {fileID: 0}
--- !u!4 &3
Transform:
  m_GameObject: {fileID: 1}
  m_Father: {fileID: 0}
";

const MISSING_FATHER: &str = "%YAML 1.1
--- !u!1 &1
GameObject:
  m_Name: Child
--- !u!4 &2
Transform:
  m_GameObject: {fileID: 1}
  m_Father: {fileID: 77}
";

const MISSING_CHILD: &str = "%YAML 1.1
--- !u!1 &1
GameObject:
  m_Name: Root
--- !u!4 &2
Transform:
  m_GameObject: {fileID: 1}
  m_Children:
  - {fileID: 88}
  m_Father: {fileID: 0}
";

const MALFORMED_FILE_ID: &str = "%YAML 1.1
--- !u!1 &1
GameObject:
  m_Name: Root
--- !u!4 &2
Transform:
  m_GameObject: {fileID: nope}
  m_Father: {fileID: 0}
";

const PHYSICS_MISSING_GAME_OBJECT: &str = "%YAML 1.1
--- !u!1 &1
GameObject:
  m_Name: Ball
--- !u!54 &2
Rigidbody:
  m_GameObject: {fileID: 99}
";

const CHARACTER_CONTROLLER_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Player
  m_Layer: 0
--- !u!4 &2
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Father: {fileID: 0}
--- !u!136 &3
CapsuleCollider:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1}
  m_Radius: 0.4
  m_Height: 1.6
  m_Direction: 1
  m_Center: {x: 0, y: 0.8, z: 0}
--- !u!143 &4
CharacterController:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1}
  m_Enabled: 0
  m_Height: 1.8
  m_Radius: 0.35
  m_SlopeLimit: 50
  m_StepOffset: 0.4
  m_SkinWidth: 0.05
  m_MinMoveDistance: 0.1
  m_Center: {x: 0, y: 0.9, z: 0}
--- !u!1 &5
GameObject:
  m_ObjectHideFlags: 0
  m_Name: DefaultCharacter
--- !u!4 &6
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 5}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Father: {fileID: 0}
--- !u!143 &7
CharacterController:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 5}
--- !u!1 &10
GameObject:
  m_ObjectHideFlags: 0
  m_Name: BuiltInCharacter
--- !u!4 &11
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 10}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Father: {fileID: 0}
--- !u!114 &12
MonoBehaviour:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 10}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 0000000000000000e000000000000000, type: 0}
  m_Name:
  m_EditorClassIdentifier:
  m_Radius: notanumber
  m_Height: -2
  m_SlopeLimit: 120
  m_StepOffset: -1
  m_SkinWidth: nan
  m_MinMoveDistance: -3
  m_Center: {x: bad, y: 0, z: 0}
--- !u!1 &15
GameObject:
  m_ObjectHideFlags: 0
  m_Name: MonoCharacter
--- !u!4 &16
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 15}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Father: {fileID: 0}
--- !u!114 &17
MonoBehaviour:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 15}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 0000000000000000e000000000000000, type: 0}
  m_Name:
  m_EditorClassIdentifier: UnityEngine::CharacterController
  m_Radius: 0.45
  m_Height: 1.9
  m_SlopeLimit: 40
  m_StepOffset: 0.25
  m_SkinWidth: 0.06
  m_MinMoveDistance: 0.01
  m_Center: {x: 0.1, y: 0.95, z: -0.1}
";

type TestResult = Result<(), Box<dyn Error>>;

fn scene_with_local_rotation(rotation: Option<&str>) -> String {
    let rotation_line = match rotation {
        Some(rotation) => format!("  m_LocalRotation: {rotation}\n"),
        None => String::new(),
    };
    format!(
        "%YAML 1.1
--- !u!1 &1
GameObject:
  m_Name: Rotated
--- !u!4 &2
Transform:
  m_GameObject: {{fileID: 1}}
{rotation_line}  m_Father: {{fileID: 0}}
"
    )
}

fn entity_named(graph: &SceneGraph, name: &str) -> Result<EntityId, Box<dyn Error>> {
    for id in graph.breadth_first_order() {
        if let Some(entity) = graph.entity(id) {
            if entity.name == name {
                return Ok(id);
            }
        }
    }
    Err(format!("no entity named {name}").into())
}

fn find_box_collider(binding: &PhysicsBinding) -> Option<&BoxColliderComponent> {
    binding
        .colliders
        .iter()
        .find_map(|collider| match collider {
            ColliderComponent::Box(value) => Some(value),
            _ => None,
        })
}

fn find_sphere_collider(binding: &PhysicsBinding) -> Option<&SphereColliderComponent> {
    binding
        .colliders
        .iter()
        .find_map(|collider| match collider {
            ColliderComponent::Sphere(value) => Some(value),
            _ => None,
        })
}

fn find_capsule_collider(binding: &PhysicsBinding) -> Option<&CapsuleColliderComponent> {
    binding
        .colliders
        .iter()
        .find_map(|collider| match collider {
            ColliderComponent::Capsule(value) => Some(value),
            _ => None,
        })
}

fn entity_names(graph: &SceneGraph) -> Vec<String> {
    let mut names = Vec::new();
    for id in graph.breadth_first_order() {
        if let Some(entity) = graph.entity(id) {
            names.push(entity.name.clone());
        }
    }
    names
}

#[test]
fn scene_game_objects_become_named_entities() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(SCENE_FIXTURE))?;
    let graph = assemble_scene(&stream)?;
    assert_eq!(
        entity_names(&graph),
        vec![
            String::from("Root"),
            String::from("Child"),
            String::from("Sibling"),
            String::from("Grandchild"),
        ]
    );
    Ok(())
}

#[test]
fn scene_transforms_form_the_parent_child_hierarchy() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(SCENE_FIXTURE))?;
    let graph = assemble_scene(&stream)?;
    let root = entity_named(&graph, "Root")?;
    let child = entity_named(&graph, "Child")?;
    let grandchild = entity_named(&graph, "Grandchild")?;
    let sibling = entity_named(&graph, "Sibling")?;
    assert_eq!(graph.parent(root), None);
    assert_eq!(graph.parent(child), Some(root));
    assert_eq!(graph.parent(grandchild), Some(child));
    assert_eq!(graph.parent(sibling), Some(root));
    assert_eq!(graph.children(root), &[child, sibling][..]);
    assert_eq!(graph.children(child), &[grandchild][..]);
    assert_eq!(graph.roots(), vec![root]);
    Ok(())
}

#[test]
fn scene_local_position_and_scale_are_applied() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(SCENE_FIXTURE))?;
    let graph = assemble_scene(&stream)?;
    let root = entity_named(&graph, "Root")?;
    let child = entity_named(&graph, "Child")?;
    let transform = graph.transform(root).ok_or("root has no transform")?;
    assert_eq!(transform.translation, [1.0, 2.0, 3.0]);
    assert_eq!(transform.scale, [2.0, 2.0, 2.0]);
    let transform = graph.transform(child).ok_or("child has no transform")?;
    assert_eq!(transform.translation, [0.5, 0.0, -1.0]);
    assert_eq!(transform.scale, [1.0, 1.0, 1.0]);
    Ok(())
}

#[test]
fn scene_rotation_stays_at_the_default_value() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(SCENE_FIXTURE))?;
    let graph = assemble_scene(&stream)?;
    for id in graph.breadth_first_order() {
        let transform = graph.transform(id).ok_or("entity has no transform")?;
        assert_eq!(transform.rotation, [0.0, 0.0, 0.0, 1.0]);
    }
    Ok(())
}

#[test]
fn scene_local_rotation_is_applied() -> TestResult {
    let stream = unity_yaml::parse(&scene_with_local_rotation(Some(
        "{x: 0, y: 0, z: 0.70710678, w: 0.70710678}",
    )))?;
    let graph = assemble_scene(&stream)?;
    let rotated = entity_named(&graph, "Rotated")?;
    let transform = graph.transform(rotated).ok_or("entity has no transform")?;
    assert_eq!(transform.rotation, [0.0, 0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2]);
    Ok(())
}

#[test]
fn scene_unnormalized_local_rotation_stays_at_the_identity() -> TestResult {
    let stream = unity_yaml::parse(&scene_with_local_rotation(Some(
        "{x: 0.5, y: -0.5, z: 0.25, w: 0.707}",
    )))?;
    let graph = assemble_scene(&stream)?;
    let rotated = entity_named(&graph, "Rotated")?;
    let transform = graph.transform(rotated).ok_or("entity has no transform")?;
    assert_eq!(transform.rotation, [0.0, 0.0, 0.0, 1.0]);
    Ok(())
}

#[test]
fn scene_missing_local_rotation_stays_at_the_identity() -> TestResult {
    let stream = unity_yaml::parse(&scene_with_local_rotation(None))?;
    let graph = assemble_scene(&stream)?;
    let rotated = entity_named(&graph, "Rotated")?;
    let transform = graph.transform(rotated).ok_or("entity has no transform")?;
    assert_eq!(transform.rotation, [0.0, 0.0, 0.0, 1.0]);
    Ok(())
}

#[test]
fn scene_malformed_local_rotation_stays_at_the_identity() -> TestResult {
    let stream = unity_yaml::parse(&scene_with_local_rotation(Some(
        "{x: 0.5, y: -0.5, z: 0.25}",
    )))?;
    let graph = assemble_scene(&stream)?;
    let rotated = entity_named(&graph, "Rotated")?;
    let transform = graph.transform(rotated).ok_or("entity has no transform")?;
    assert_eq!(transform.rotation, [0.0, 0.0, 0.0, 1.0]);
    Ok(())
}

#[test]
fn scene_non_finite_local_rotation_stays_at_the_identity() -> TestResult {
    let stream = unity_yaml::parse(&scene_with_local_rotation(Some(
        "{x: inf, y: 0, z: 0, w: 1}",
    )))?;
    let graph = assemble_scene(&stream)?;
    let rotated = entity_named(&graph, "Rotated")?;
    let transform = graph.transform(rotated).ok_or("entity has no transform")?;
    assert_eq!(transform.rotation, [0.0, 0.0, 0.0, 1.0]);
    Ok(())
}

#[test]
fn scene_depth_first_order_follows_the_hierarchy() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(SCENE_FIXTURE))?;
    let graph = assemble_scene(&stream)?;
    let root = entity_named(&graph, "Root")?;
    let child = entity_named(&graph, "Child")?;
    let grandchild = entity_named(&graph, "Grandchild")?;
    let sibling = entity_named(&graph, "Sibling")?;
    assert_eq!(
        graph.depth_first_order(),
        vec![root, child, grandchild, sibling]
    );
    Ok(())
}

#[test]
fn scene_missing_game_object_is_an_error() -> TestResult {
    let stream = unity_yaml::parse(MISSING_GAME_OBJECT)?;
    let result = assemble_scene(&stream);
    assert!(matches!(result, Err(SceneError::MissingGameObject { .. })));
    Ok(())
}

#[test]
fn scene_two_transforms_claiming_one_game_object_is_an_error() -> TestResult {
    let stream = unity_yaml::parse(DUPLICATE_TRANSFORM_OWNER)?;
    let result = assemble_scene(&stream);
    assert!(matches!(
        result,
        Err(SceneError::DuplicateTransformOwner { .. })
    ));
    Ok(())
}

#[test]
fn scene_missing_father_is_an_error() -> TestResult {
    let stream = unity_yaml::parse(MISSING_FATHER)?;
    let result = assemble_scene(&stream);
    assert!(matches!(result, Err(SceneError::MissingFather { .. })));
    Ok(())
}

#[test]
fn scene_missing_child_is_an_error() -> TestResult {
    let stream = unity_yaml::parse(MISSING_CHILD)?;
    let result = assemble_scene(&stream);
    assert!(matches!(result, Err(SceneError::MissingChild { .. })));
    Ok(())
}

#[test]
fn scene_malformed_file_id_is_an_error() -> TestResult {
    let stream = unity_yaml::parse(MALFORMED_FILE_ID)?;
    let result = assemble_scene(&stream);
    assert!(matches!(result, Err(SceneError::InvalidFileId { .. })));
    Ok(())
}

#[test]
fn prefab_game_objects_are_assembled_like_a_scene() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(PREFAB_FIXTURE))?;
    let graph = assemble_scene(&stream)?;
    assert_eq!(entity_names(&graph), vec![String::from("Cube")]);
    Ok(())
}

#[test]
fn prefab_source_reference_resolves_against_the_guid_index() -> TestResult {
    let index = GuidIndex::build(Path::new(PROJECT_DIR))?;
    let stream = unity_yaml::parse_file(Path::new(PREFAB_FIXTURE))?;
    let graph = assemble_scene_with_guids(&stream, &index)?;
    assert_eq!(entity_names(&graph), vec![String::from("Cube")]);
    Ok(())
}

#[test]
fn prefab_source_reference_without_a_match_is_an_error() -> TestResult {
    let index = GuidIndex::default();
    let stream = unity_yaml::parse_file(Path::new(PREFAB_FIXTURE))?;
    let result = assemble_scene_with_guids(&stream, &index);
    assert!(matches!(
        result,
        Err(SceneError::UnresolvedExternalReference { .. })
    ));
    Ok(())
}

#[test]
fn physics_components_bind_to_their_game_object_entity() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(PHYSICS_FIXTURE))?;
    let (graph, scripts, bindings) = assemble_scene_with_physics(&stream)?;
    let ball = entity_named(&graph, "Ball")?;
    let crate_entity = entity_named(&graph, "Crate")?;
    let defaults = entity_named(&graph, "Defaults")?;
    assert!(scripts.is_empty());
    assert_eq!(
        bindings
            .iter()
            .map(|binding| binding.entity)
            .collect::<Vec<_>>(),
        vec![ball, crate_entity, defaults]
    );
    let ball_binding = &bindings[0];
    let rigidbody = ball_binding
        .rigidbody
        .as_ref()
        .ok_or("Ball has no rigidbody")?;
    assert_eq!(rigidbody.mass, 2.5);
    assert!(!rigidbody.use_gravity);
    let sphere = find_sphere_collider(ball_binding).ok_or("Ball has no sphere collider")?;
    assert_eq!(sphere.radius, 0.75);
    assert_eq!(sphere.center, [0.0, 1.0, 0.0]);
    assert!(find_box_collider(ball_binding).is_none());
    let crate_binding = &bindings[1];
    let box_collider = find_box_collider(crate_binding).ok_or("Crate has no box collider")?;
    assert_eq!(box_collider.size, [2.0, 3.0, 4.0]);
    assert_eq!(box_collider.center, [0.5, 0.0, -0.5]);
    assert!(crate_binding.rigidbody.is_none());
    assert!(find_sphere_collider(crate_binding).is_none());
    Ok(())
}

#[test]
fn physics_defaults_apply_when_a_field_is_absent() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(PHYSICS_FIXTURE))?;
    let (graph, _scripts, bindings) = assemble_scene_with_physics(&stream)?;
    let defaults = entity_named(&graph, "Defaults")?;
    let binding = bindings
        .iter()
        .find(|binding| binding.entity == defaults)
        .ok_or("no physics binding for Defaults")?;
    let rigidbody = binding
        .rigidbody
        .as_ref()
        .ok_or("Defaults has no rigidbody")?;
    assert_eq!(rigidbody.mass, 1.0);
    assert!(rigidbody.use_gravity);
    assert!(!rigidbody.is_trigger);
    assert!(!rigidbody.is_kinematic);
    let box_collider = find_box_collider(binding).ok_or("Defaults has no box collider")?;
    assert_eq!(box_collider.size, [1.0, 1.0, 1.0]);
    assert_eq!(box_collider.center, [0.0, 0.0, 0.0]);
    assert!(!box_collider.is_trigger);
    let sphere = find_sphere_collider(binding).ok_or("Defaults has no sphere collider")?;
    assert_eq!(sphere.radius, 0.5);
    assert_eq!(sphere.center, [0.0, 0.0, 0.0]);
    assert!(!sphere.is_trigger);
    Ok(())
}

#[test]
fn physics_is_trigger_flag_parses_from_scene_components() -> TestResult {
    let (graph, _scripts, bindings) =
        assemble_scene_file_with_physics(Path::new(PHYSICS_TRIGGER_FIXTURE))?;
    let trigger_zone = entity_named(&graph, "TriggerZone")?;
    let ball = entity_named(&graph, "Ball")?;
    let trigger_rig = entity_named(&graph, "TriggerRig")?;

    let zone_binding = bindings
        .iter()
        .find(|binding| binding.entity == trigger_zone)
        .ok_or("no physics binding for TriggerZone")?;
    let zone_box = find_box_collider(zone_binding).ok_or("TriggerZone has no box collider")?;
    assert!(zone_box.is_trigger);

    let ball_binding = bindings
        .iter()
        .find(|binding| binding.entity == ball)
        .ok_or("no physics binding for Ball")?;
    let ball_rb = ball_binding
        .rigidbody
        .as_ref()
        .ok_or("Ball has no rigidbody")?;
    let ball_sphere = find_sphere_collider(ball_binding).ok_or("Ball has no sphere collider")?;
    assert!(!ball_rb.is_trigger);
    assert!(!ball_sphere.is_trigger);

    let rig_binding = bindings
        .iter()
        .find(|binding| binding.entity == trigger_rig)
        .ok_or("no physics binding for TriggerRig")?;
    let rig_rb = rig_binding
        .rigidbody
        .as_ref()
        .ok_or("TriggerRig has no rigidbody")?;
    let rig_sphere =
        find_sphere_collider(rig_binding).ok_or("TriggerRig has no sphere collider")?;
    assert!(rig_rb.is_trigger);
    assert!(rig_sphere.is_trigger);
    Ok(())
}

#[test]
fn physics_is_kinematic_flag_parses_from_rigidbody_components() -> TestResult {
    let (graph, _scripts, bindings) =
        assemble_scene_file_with_physics(Path::new(PHYSICS_KINEMATIC_FIXTURE))?;
    let kinematic_body = entity_named(&graph, "KinematicBody")?;
    let dynamic_body = entity_named(&graph, "DynamicBody")?;
    let legacy_body = entity_named(&graph, "LegacyBody")?;

    let kinematic_binding = bindings
        .iter()
        .find(|binding| binding.entity == kinematic_body)
        .ok_or("no physics binding for KinematicBody")?;
    let kinematic_rb = kinematic_binding
        .rigidbody
        .as_ref()
        .ok_or("KinematicBody has no rigidbody")?;
    assert!(kinematic_rb.is_kinematic);

    let dynamic_binding = bindings
        .iter()
        .find(|binding| binding.entity == dynamic_body)
        .ok_or("no physics binding for DynamicBody")?;
    let dynamic_rb = dynamic_binding
        .rigidbody
        .as_ref()
        .ok_or("DynamicBody has no rigidbody")?;
    assert!(!dynamic_rb.is_kinematic);

    let legacy_binding = bindings
        .iter()
        .find(|binding| binding.entity == legacy_body)
        .ok_or("no physics binding for LegacyBody")?;
    let legacy_rb = legacy_binding
        .rigidbody
        .as_ref()
        .ok_or("LegacyBody has no rigidbody")?;
    assert!(!legacy_rb.is_kinematic);
    Ok(())
}

#[test]
fn physics_layer_parses_from_the_game_object() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(PHYSICS_LAYER_FIXTURE))?;
    let (graph, _scripts, bindings) = assemble_scene_with_physics(&stream)?;
    let layered = entity_named(&graph, "Layered")?;
    let binding = bindings
        .iter()
        .find(|binding| binding.entity == layered)
        .ok_or("no physics binding for Layered")?;
    assert_eq!(binding.layer, 5);
    Ok(())
}

#[test]
fn physics_layer_defaults_to_zero_when_absent() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(PHYSICS_LAYER_FIXTURE))?;
    let (graph, _scripts, bindings) = assemble_scene_with_physics(&stream)?;
    let unlayered = entity_named(&graph, "Unlayered")?;
    let binding = bindings
        .iter()
        .find(|binding| binding.entity == unlayered)
        .ok_or("no physics binding for Unlayered")?;
    assert_eq!(binding.layer, 0);
    Ok(())
}

#[test]
fn physics_negative_layer_falls_back_to_zero() -> TestResult {
    let stream = unity_yaml::parse(NEGATIVE_LAYER)?;
    let (_graph, _scripts, bindings) = assemble_scene_with_physics(&stream)?;
    assert_eq!(bindings.len(), 1);
    assert_eq!(bindings[0].layer, 0);
    Ok(())
}

#[test]
fn physics_documents_do_not_change_the_plain_scene_assembly() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(PHYSICS_FIXTURE))?;
    let graph = assemble_scene(&stream)?;
    assert_eq!(
        entity_names(&graph),
        vec![
            String::from("Ball"),
            String::from("Crate"),
            String::from("Defaults")
        ]
    );
    Ok(())
}

#[test]
fn physics_reference_to_an_unknown_game_object_is_an_error() -> TestResult {
    let stream = unity_yaml::parse(PHYSICS_MISSING_GAME_OBJECT)?;
    let result = assemble_scene_with_physics(&stream);
    assert!(matches!(result, Err(SceneError::MissingGameObject { .. })));
    Ok(())
}

#[test]
fn physics_file_entry_point_assembles_the_fixture() -> TestResult {
    let (graph, scripts, bindings) = assemble_scene_file_with_physics(Path::new(PHYSICS_FIXTURE))?;
    assert!(scripts.is_empty());
    assert_eq!(bindings.len(), 3);
    assert_eq!(entity_names(&graph).len(), 3);
    Ok(())
}

#[test]
fn scene_file_entry_points_assemble_the_fixtures() -> TestResult {
    let graph = assemble_scene_file(Path::new(SCENE_FIXTURE))?;
    assert_eq!(entity_names(&graph).len(), 4);
    let index = GuidIndex::build(Path::new(PROJECT_DIR))?;
    let graph = assemble_scene_file_with_guids(Path::new(PREFAB_FIXTURE), &index)?;
    assert_eq!(
        entity_names(&graph),
        vec![String::from("Cube"), String::from("Camera")]
    );
    Ok(())
}

#[test]
fn prefab_instance_is_expanded_into_the_scene_graph() -> TestResult {
    let graph = assemble_scene_file(Path::new(PREFAB_SCENE_FIXTURE))?;
    assert_eq!(
        entity_names(&graph),
        vec![
            String::from("Stage"),
            String::from("GuardTower"),
            String::from("Barrel"),
            String::from("BigCannon"),
        ]
    );
    let stage = entity_named(&graph, "Stage")?;
    let guard = entity_named(&graph, "GuardTower")?;
    let barrel = entity_named(&graph, "Barrel")?;
    let cannon = entity_named(&graph, "BigCannon")?;
    assert_eq!(graph.parent(guard), Some(stage));
    assert_eq!(graph.parent(barrel), Some(guard));
    assert_eq!(graph.parent(cannon), Some(barrel));
    assert_eq!(graph.children(stage), &[guard][..]);
    assert_eq!(graph.children(guard), &[barrel][..]);
    assert_eq!(graph.roots(), vec![stage]);
    Ok(())
}

#[test]
fn prefab_instance_applies_name_and_transform_modifications() -> TestResult {
    let graph = assemble_scene_file(Path::new(PREFAB_SCENE_FIXTURE))?;
    let guard = entity_named(&graph, "GuardTower")?;
    let transform = graph
        .transform(guard)
        .ok_or("prefab root has no transform")?;
    assert_eq!(transform.translation, [5.0, 2.0, 0.0]);
    assert_eq!(transform.scale, [1.0, 1.0, 4.0]);
    Ok(())
}

#[test]
fn prefab_instance_merges_script_and_physics_records() -> TestResult {
    let (graph, scripts, bindings) =
        assemble_scene_file_with_physics(Path::new(PREFAB_SCENE_FIXTURE))?;
    let guard = entity_named(&graph, "GuardTower")?;
    let barrel = entity_named(&graph, "Barrel")?;
    assert_eq!(scripts.len(), 1);
    assert_eq!(scripts[0].entity, guard);
    assert_eq!(scripts[0].guid, PREFAB_SCRIPT_GUID);
    let guard_binding = bindings
        .iter()
        .find(|binding| binding.entity == guard)
        .ok_or("no physics binding for GuardTower")?;
    let rigidbody = guard_binding
        .rigidbody
        .as_ref()
        .ok_or("GuardTower has no rigidbody")?;
    assert_eq!(rigidbody.mass, 3.5);
    assert!(!rigidbody.use_gravity);
    let barrel_binding = bindings
        .iter()
        .find(|binding| binding.entity == barrel)
        .ok_or("no physics binding for Barrel")?;
    let collider = find_box_collider(barrel_binding).ok_or("Barrel has no box collider")?;
    assert_eq!(collider.size, [1.0, 2.0, 3.0]);
    assert_eq!(collider.center, [0.0, 0.5, 0.0]);
    Ok(())
}

#[test]
fn cyclic_prefab_reference_is_an_error() -> TestResult {
    let result = assemble_scene_file(Path::new(PREFAB_CYCLE_FIXTURE));
    assert!(matches!(
        result,
        Err(SceneError::CyclicPrefabReference { .. })
    ));
    Ok(())
}

#[test]
fn prefab_instance_with_an_unknown_source_is_an_error() -> TestResult {
    let result = assemble_scene_file(Path::new(PREFAB_UNKNOWN_FIXTURE));
    assert!(matches!(
        result,
        Err(SceneError::UnresolvedExternalReference { .. })
    ));
    Ok(())
}

#[test]
fn in_memory_assembly_does_not_expand_prefab_instances() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(PREFAB_SCENE_FIXTURE))?;
    let graph = assemble_scene(&stream)?;
    assert_eq!(entity_names(&graph), vec![String::from("Stage")]);
    Ok(())
}

#[test]
fn unity_prefab_instance_root_is_assembled_once() -> TestResult {
    let graph = assemble_scene_file(Path::new(PREFAB_UNITY_SCENE_FIXTURE))?;
    assert_eq!(
        entity_names(&graph),
        vec![
            String::from("Stage"),
            String::from("GuardTower"),
            String::from("Barrel"),
            String::from("BigCannon"),
        ]
    );
    let stage = entity_named(&graph, "Stage")?;
    let guard = entity_named(&graph, "GuardTower")?;
    assert_eq!(graph.parent(guard), Some(stage));
    assert_eq!(graph.roots(), vec![stage]);
    Ok(())
}

#[test]
fn prefab_instance_without_a_source_is_an_error() -> TestResult {
    let result = assemble_scene_file(Path::new(PREFAB_NO_SOURCE_FIXTURE));
    assert!(matches!(
        result,
        Err(SceneError::MissingPrefabSource { .. })
    ));
    Ok(())
}

#[test]
fn collider_resolves_physic_material_from_project_meta_index() -> TestResult {
    let temp = std::env::temp_dir().join(format!(
        "unitas_physic_material_resolve_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp);
    let settings = temp.join("ProjectSettings");
    let assets = temp.join("Assets");
    std::fs::create_dir_all(&settings)?;
    std::fs::create_dir_all(&assets)?;

    let mat_guid = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let default_mat_guid = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    std::fs::write(
        assets.join("Bouncy.physicMaterial"),
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!134 &13400000\nPhysicMaterial:\n  m_Name: Bouncy\n  m_DynamicFriction: 0.25\n  m_StaticFriction: 0.4\n  m_Bounciness: 0.8\n",
    )?;
    std::fs::write(
        assets.join("Bouncy.physicMaterial.meta"),
        format!("fileFormatVersion: 2\nguid: {mat_guid}\n"),
    )?;

    std::fs::write(
        assets.join("DefaultValues.physicMaterial"),
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!134 &13400000\nPhysicMaterial:\n  m_Name: DefaultValues\n",
    )?;
    std::fs::write(
        assets.join("DefaultValues.physicMaterial.meta"),
        format!("fileFormatVersion: 2\nguid: {default_mat_guid}\n"),
    )?;

    let scene_path = assets.join("TestScene.unity");
    std::fs::write(
        &scene_path,
        format!(
            "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &10\nGameObject:\n  m_Name: BouncyBall\n--- !u!4 &11\nTransform:\n  m_GameObject: {{fileID: 10}}\n  m_Father: {{fileID: 0}}\n--- !u!135 &12\nSphereCollider:\n  m_GameObject: {{fileID: 10}}\n  m_Material: {{fileID: 13400000, guid: {mat_guid}, type: 2}}\n  m_Radius: 0.5\n--- !u!1 &20\nGameObject:\n  m_Name: DefaultCrate\n--- !u!4 &21\nTransform:\n  m_GameObject: {{fileID: 20}}\n  m_Father: {{fileID: 0}}\n--- !u!65 &22\nBoxCollider:\n  m_GameObject: {{fileID: 20}}\n  m_Material: {{fileID: 13400000, guid: {default_mat_guid}, type: 2}}\n"
        ),
    )?;

    let result = assemble_scene_file_with_physics(&scene_path);
    let _ = std::fs::remove_dir_all(&temp);
    let (graph, _scripts, bindings) = result?;

    let ball = entity_named(&graph, "BouncyBall")?;
    let ball_binding = bindings
        .iter()
        .find(|binding| binding.entity == ball)
        .ok_or("missing BouncyBall binding")?;
    let sphere = find_sphere_collider(ball_binding).ok_or("missing SphereCollider")?;
    assert_eq!(
        sphere.material,
        Some(MaterialValues {
            friction: 0.25,
            restitution: 0.8,
            friction_combine: FrictionCombine::Average,
            bounce_combine: BounceCombine::Average,
        })
    );
    assert_eq!(sphere.material_diagnostic, None);

    let crate_entity = entity_named(&graph, "DefaultCrate")?;
    let crate_binding = bindings
        .iter()
        .find(|binding| binding.entity == crate_entity)
        .ok_or("missing DefaultCrate binding")?;
    let box_collider = find_box_collider(crate_binding).ok_or("missing BoxCollider")?;
    assert_eq!(
        box_collider.material,
        Some(MaterialValues {
            friction: 0.6,
            restitution: 0.0,
            friction_combine: FrictionCombine::Average,
            bounce_combine: BounceCombine::Average,
        })
    );
    assert_eq!(box_collider.material_diagnostic, None);

    Ok(())
}

#[test]
fn collider_reports_diagnostic_for_unresolved_or_invalid_physic_material() -> TestResult {
    let dangling_guid = "deadbeefdeadbeefdeadbeefdeadbeef";
    let stream = unity_yaml::parse(&format!(
        "%YAML 1.1\n--- !u!1 &10\nGameObject:\n  m_Name: SlipperyBox\n--- !u!4 &11\nTransform:\n  m_GameObject: {{fileID: 10}}\n  m_Father: {{fileID: 0}}\n--- !u!65 &12\nBoxCollider:\n  m_GameObject: {{fileID: 10}}\n  m_Material: {{fileID: 13400000, guid: {dangling_guid}, type: 2}}\n"
    ))?;
    let (_graph, _scripts, bindings) = assemble_scene_with_physics(&stream)?;
    assert_eq!(bindings.len(), 1);
    let box_collider = find_box_collider(&bindings[0]).ok_or("missing BoxCollider")?;
    assert_eq!(box_collider.material, None);
    let diag = box_collider
        .material_diagnostic
        .as_ref()
        .ok_or("expected material_diagnostic for dangling guid")?;
    assert!(diag.contains("BoxCollider"));
    assert!(diag.contains("SlipperyBox"));
    assert!(diag.contains(dangling_guid));

    let temp = std::env::temp_dir().join(format!(
        "unitas_physic_material_invalid_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp);
    let settings = temp.join("ProjectSettings");
    let assets = temp.join("Assets");
    std::fs::create_dir_all(&settings)?;
    std::fs::create_dir_all(&assets)?;

    let bad_guid = "cccccccccccccccccccccccccccccccc";
    std::fs::write(
        assets.join("Bad.physicMaterial"),
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!134 &13400000\nPhysicMaterial:\n  m_DynamicFriction: -0.5\n  m_Bounciness: 1.5\n",
    )?;
    std::fs::write(
        assets.join("Bad.physicMaterial.meta"),
        format!("fileFormatVersion: 2\nguid: {bad_guid}\n"),
    )?;

    let scene_path = assets.join("BadScene.unity");
    std::fs::write(
        &scene_path,
        format!(
            "%YAML 1.1\n--- !u!1 &10\nGameObject:\n  m_Name: BadSphere\n--- !u!4 &11\nTransform:\n  m_GameObject: {{fileID: 10}}\n  m_Father: {{fileID: 0}}\n--- !u!135 &12\nSphereCollider:\n  m_GameObject: {{fileID: 10}}\n  m_Material: {{fileID: 13400000, guid: {bad_guid}, type: 2}}\n"
        ),
    )?;

    let result = assemble_scene_file_with_physics(&scene_path);
    let _ = std::fs::remove_dir_all(&temp);
    let (_graph, _scripts, bindings) = result?;
    let sphere = find_sphere_collider(&bindings[0]).ok_or("missing SphereCollider")?;
    assert_eq!(sphere.material, None);
    let bad_diag = sphere
        .material_diagnostic
        .as_ref()
        .ok_or("expected material_diagnostic for invalid material values")?;
    assert!(bad_diag.contains("SphereCollider"));
    assert!(bad_diag.contains("BadSphere"));
    assert!(bad_diag.contains(bad_guid));

    Ok(())
}

#[test]
fn collider_without_material_or_zero_file_id_has_no_material_and_no_diagnostic() -> TestResult {
    let stream = unity_yaml::parse(
        "%YAML 1.1\n--- !u!1 &10\nGameObject:\n  m_Name: PlainBox\n--- !u!4 &11\nTransform:\n  m_GameObject: {fileID: 10}\n  m_Father: {fileID: 0}\n--- !u!65 &12\nBoxCollider:\n  m_GameObject: {fileID: 10}\n  m_Material: {fileID: 0}\n--- !u!1 &20\nGameObject:\n  m_Name: PlainSphere\n--- !u!4 &21\nTransform:\n  m_GameObject: {fileID: 20}\n  m_Father: {fileID: 0}\n--- !u!135 &22\nSphereCollider:\n  m_GameObject: {fileID: 20}\n",
    )?;
    let (graph, _scripts, bindings) = assemble_scene_with_physics(&stream)?;

    let plain_box = entity_named(&graph, "PlainBox")?;
    let box_binding = bindings
        .iter()
        .find(|binding| binding.entity == plain_box)
        .ok_or("missing PlainBox binding")?;
    let box_collider = find_box_collider(box_binding).ok_or("missing BoxCollider")?;
    assert_eq!(box_collider.material, None);
    assert_eq!(box_collider.material_diagnostic, None);

    let plain_sphere = entity_named(&graph, "PlainSphere")?;
    let sphere_binding = bindings
        .iter()
        .find(|binding| binding.entity == plain_sphere)
        .ok_or("missing PlainSphere binding")?;
    let sphere_collider = find_sphere_collider(sphere_binding).ok_or("missing SphereCollider")?;
    assert_eq!(sphere_collider.material, None);
    assert_eq!(sphere_collider.material_diagnostic, None);

    Ok(())
}

#[test]
fn capsule_collider_parses_from_scene_fixture_with_explicit_and_default_values() -> TestResult {
    let (graph, scripts, bindings) =
        assemble_scene_file_with_physics(Path::new(PHYSICS_CAPSULE_FIXTURE))?;
    assert!(scripts.is_empty());
    let pillar = entity_named(&graph, "Pillar")?;
    let default_capsule = entity_named(&graph, "DefaultCapsule")?;

    let pillar_binding = bindings
        .iter()
        .find(|binding| binding.entity == pillar)
        .ok_or("no physics binding for Pillar")?;
    let pillar_rb = pillar_binding
        .rigidbody
        .as_ref()
        .ok_or("Pillar has no rigidbody")?;
    assert_eq!(pillar_rb.mass, 1.5);
    assert!(pillar_rb.use_gravity);
    assert!(find_box_collider(pillar_binding).is_none());
    assert!(find_sphere_collider(pillar_binding).is_none());
    let pillar_capsule: &CapsuleColliderComponent =
        find_capsule_collider(pillar_binding).ok_or("Pillar has no capsule collider")?;
    assert_eq!(pillar_capsule.radius, 0.25);
    assert_eq!(pillar_capsule.height, 2.0);
    assert_eq!(pillar_capsule.direction, 2);
    assert_eq!(pillar_capsule.center, [0.1, 0.2, -0.3]);
    assert!(pillar_capsule.is_trigger);
    assert_eq!(pillar_capsule.material, None);
    assert_eq!(pillar_capsule.material_diagnostic, None);
    assert_eq!(pillar_capsule.geometry_diagnostic, None);

    let default_binding = bindings
        .iter()
        .find(|binding| binding.entity == default_capsule)
        .ok_or("no physics binding for DefaultCapsule")?;
    assert!(default_binding.rigidbody.is_none());
    assert!(find_box_collider(default_binding).is_none());
    assert!(find_sphere_collider(default_binding).is_none());
    let capsule =
        find_capsule_collider(default_binding).ok_or("DefaultCapsule has no capsule collider")?;
    assert_eq!(capsule.radius, 0.5);
    assert_eq!(capsule.height, 2.0);
    assert_eq!(capsule.direction, 1);
    assert_eq!(capsule.center, [0.0, 0.0, 0.0]);
    assert!(!capsule.is_trigger);
    assert_eq!(capsule.material, None);
    assert_eq!(capsule.material_diagnostic, None);
    assert_eq!(capsule.geometry_diagnostic, None);

    Ok(())
}

#[test]
fn capsule_collider_resolves_physic_material_and_reports_material_diagnostics() -> TestResult {
    let temp = std::env::temp_dir().join(format!(
        "unitas_capsule_material_resolve_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp);
    let settings = temp.join("ProjectSettings");
    let assets = temp.join("Assets");
    std::fs::create_dir_all(&settings)?;
    std::fs::create_dir_all(&assets)?;

    let mat_guid = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let dangling_guid = "deadbeefdeadbeefdeadbeefdeadbeef";

    std::fs::write(
        assets.join("Bouncy.physicMaterial"),
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!134 &13400000\nPhysicMaterial:\n  m_Name: Bouncy\n  m_DynamicFriction: 0.35\n  m_StaticFriction: 0.4\n  m_Bounciness: 0.75\n",
    )?;
    std::fs::write(
        assets.join("Bouncy.physicMaterial.meta"),
        format!("fileFormatVersion: 2\nguid: {mat_guid}\n"),
    )?;

    let scene_path = assets.join("CapsuleMaterialScene.unity");
    std::fs::write(
        &scene_path,
        format!(
            "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &10\nGameObject:\n  m_Name: BouncyCapsule\n--- !u!4 &11\nTransform:\n  m_GameObject: {{fileID: 10}}\n  m_Father: {{fileID: 0}}\n--- !u!136 &12\nCapsuleCollider:\n  m_GameObject: {{fileID: 10}}\n  m_Material: {{fileID: 13400000, guid: {mat_guid}, type: 2}}\n  m_Radius: 0.5\n  m_Height: 2.0\n--- !u!1 &20\nGameObject:\n  m_Name: DanglingCapsule\n--- !u!4 &21\nTransform:\n  m_GameObject: {{fileID: 20}}\n  m_Father: {{fileID: 0}}\n--- !u!136 &22\nCapsuleCollider:\n  m_GameObject: {{fileID: 20}}\n  m_Material: {{fileID: 13400000, guid: {dangling_guid}, type: 2}}\n"
        ),
    )?;

    let result = assemble_scene_file_with_physics(&scene_path);
    let _ = std::fs::remove_dir_all(&temp);
    let (graph, _scripts, bindings) = result?;

    let bouncy = entity_named(&graph, "BouncyCapsule")?;
    let bouncy_binding = bindings
        .iter()
        .find(|binding| binding.entity == bouncy)
        .ok_or("missing BouncyCapsule binding")?;
    let bouncy_capsule =
        find_capsule_collider(bouncy_binding).ok_or("missing CapsuleCollider on BouncyCapsule")?;
    assert_eq!(
        bouncy_capsule.material,
        Some(MaterialValues {
            friction: 0.35,
            restitution: 0.75,
            friction_combine: FrictionCombine::Average,
            bounce_combine: BounceCombine::Average,
        })
    );
    assert_eq!(bouncy_capsule.material_diagnostic, None);

    let dangling = entity_named(&graph, "DanglingCapsule")?;
    let dangling_binding = bindings
        .iter()
        .find(|binding| binding.entity == dangling)
        .ok_or("missing DanglingCapsule binding")?;
    let dangling_capsule = find_capsule_collider(dangling_binding)
        .ok_or("missing CapsuleCollider on DanglingCapsule")?;
    assert_eq!(dangling_capsule.material, None);
    let diag = dangling_capsule
        .material_diagnostic
        .as_ref()
        .ok_or("expected material_diagnostic for DanglingCapsule")?;
    assert!(diag.contains("CapsuleCollider"));
    assert!(diag.contains("DanglingCapsule"));
    assert!(diag.contains(dangling_guid));

    Ok(())
}

#[test]
fn capsule_collider_clamps_and_reports_diagnostic_for_invalid_radius_height_or_direction(
) -> TestResult {
    let stream = unity_yaml::parse(
        "%YAML 1.1\n--- !u!1 &10\nGameObject:\n  m_Name: ShortCapsule\n--- !u!4 &11\nTransform:\n  m_GameObject: {fileID: 10}\n  m_Father: {fileID: 0}\n--- !u!136 &12\nCapsuleCollider:\n  m_GameObject: {fileID: 10}\n  m_Radius: 1.5\n  m_Height: 2.0\n--- !u!1 &20\nGameObject:\n  m_Name: NegativeRadiusCapsule\n--- !u!4 &21\nTransform:\n  m_GameObject: {fileID: 20}\n  m_Father: {fileID: 0}\n--- !u!136 &22\nCapsuleCollider:\n  m_GameObject: {fileID: 20}\n  m_Radius: -0.5\n  m_Height: 2.0\n--- !u!1 &30\nGameObject:\n  m_Name: NegativeHeightCapsule\n--- !u!4 &31\nTransform:\n  m_GameObject: {fileID: 30}\n  m_Father: {fileID: 0}\n--- !u!136 &32\nCapsuleCollider:\n  m_GameObject: {fileID: 30}\n  m_Radius: 0.5\n  m_Height: 0.0\n--- !u!1 &40\nGameObject:\n  m_Name: BadDirectionCapsule\n--- !u!4 &41\nTransform:\n  m_GameObject: {fileID: 40}\n  m_Father: {fileID: 0}\n--- !u!136 &42\nCapsuleCollider:\n  m_GameObject: {fileID: 40}\n  m_Radius: 0.5\n  m_Height: 2.0\n  m_Direction: 7\n",
    )?;
    let (graph, _scripts, bindings) = assemble_scene_with_physics(&stream)?;

    let short = entity_named(&graph, "ShortCapsule")?;
    let short_capsule = bindings
        .iter()
        .find(|binding| binding.entity == short)
        .and_then(find_capsule_collider)
        .ok_or("missing ShortCapsule")?;
    assert_eq!(short_capsule.radius, 1.0);
    assert_eq!(short_capsule.height, 2.0);
    let short_diag = short_capsule
        .geometry_diagnostic
        .as_ref()
        .ok_or("expected diagnostic for ShortCapsule")?;
    assert!(short_diag.contains("CapsuleCollider"));
    assert!(short_diag.contains("ShortCapsule"));

    let neg_rad = entity_named(&graph, "NegativeRadiusCapsule")?;
    let neg_rad_capsule = bindings
        .iter()
        .find(|binding| binding.entity == neg_rad)
        .and_then(find_capsule_collider)
        .ok_or("missing NegativeRadiusCapsule")?;
    assert!(neg_rad_capsule.radius > 0.0);
    assert!(neg_rad_capsule.height >= 2.0 * neg_rad_capsule.radius);
    let neg_rad_diag = neg_rad_capsule
        .geometry_diagnostic
        .as_ref()
        .ok_or("expected diagnostic for NegativeRadiusCapsule")?;
    assert!(neg_rad_diag.contains("CapsuleCollider"));
    assert!(neg_rad_diag.contains("NegativeRadiusCapsule"));

    let neg_height = entity_named(&graph, "NegativeHeightCapsule")?;
    let neg_height_capsule = bindings
        .iter()
        .find(|binding| binding.entity == neg_height)
        .and_then(find_capsule_collider)
        .ok_or("missing NegativeHeightCapsule")?;
    assert!(neg_height_capsule.radius > 0.0);
    assert!(neg_height_capsule.height >= 2.0 * neg_height_capsule.radius);
    let neg_height_diag = neg_height_capsule
        .geometry_diagnostic
        .as_ref()
        .ok_or("expected diagnostic for NegativeHeightCapsule")?;
    assert!(neg_height_diag.contains("CapsuleCollider"));
    assert!(neg_height_diag.contains("NegativeHeightCapsule"));

    let bad_dir = entity_named(&graph, "BadDirectionCapsule")?;
    let bad_dir_capsule = bindings
        .iter()
        .find(|binding| binding.entity == bad_dir)
        .and_then(find_capsule_collider)
        .ok_or("missing BadDirectionCapsule")?;
    assert_eq!(bad_dir_capsule.direction, 1);
    let bad_dir_diag = bad_dir_capsule
        .geometry_diagnostic
        .as_ref()
        .ok_or("expected diagnostic for BadDirectionCapsule")?;
    assert!(bad_dir_diag.contains("CapsuleCollider"));
    assert!(bad_dir_diag.contains("BadDirectionCapsule"));

    Ok(())
}

#[test]
fn character_controller_parses_from_scene_with_explicit_and_default_values() -> TestResult {
    let stream = unity_yaml::parse(CHARACTER_CONTROLLER_SCENE)?;
    let (graph, scripts, bindings) = assemble_scene_with_physics(&stream)?;
    assert!(scripts.is_empty());
    let player = entity_named(&graph, "Player")?;
    let default_character = entity_named(&graph, "DefaultCharacter")?;

    let player_binding = bindings
        .iter()
        .find(|binding| binding.entity == player)
        .ok_or("no physics binding for Player")?;
    let capsule = find_capsule_collider(player_binding).ok_or("Player has no capsule collider")?;
    assert_eq!(capsule.radius, 0.4);
    let controller: &CharacterControllerComponent = player_binding
        .character_controller
        .as_ref()
        .ok_or("Player has no character controller")?;
    assert!(!controller.enabled);
    assert_eq!(controller.radius, 0.35);
    assert_eq!(controller.height, 1.8);
    assert_eq!(controller.center, [0.0, 0.9, 0.0]);
    assert_eq!(controller.slope_limit, 50.0);
    assert_eq!(controller.step_offset, 0.4);
    assert_eq!(controller.skin_width, 0.05);
    assert_eq!(controller.min_move_distance, 0.1);

    let default_binding = bindings
        .iter()
        .find(|binding| binding.entity == default_character)
        .ok_or("no physics binding for DefaultCharacter")?;
    let default_controller = default_binding
        .character_controller
        .as_ref()
        .ok_or("DefaultCharacter has no character controller")?;
    assert!(default_controller.enabled);
    assert_eq!(default_controller.radius, 0.5);
    assert_eq!(default_controller.height, 2.0);
    assert_eq!(default_controller.center, [0.0, 0.0, 0.0]);
    assert_eq!(default_controller.slope_limit, 45.0);
    assert_eq!(default_controller.step_offset, 0.3);
    assert_eq!(default_controller.skin_width, 0.08);
    assert_eq!(default_controller.min_move_distance, 0.0);

    let mono_character = entity_named(&graph, "MonoCharacter")?;
    let mono_binding = bindings
        .iter()
        .find(|binding| binding.entity == mono_character)
        .ok_or("no physics binding for MonoCharacter")?;
    let mono_controller = mono_binding
        .character_controller
        .as_ref()
        .ok_or("MonoCharacter has no character controller")?;
    assert!(mono_controller.enabled);
    assert_eq!(mono_controller.radius, 0.45);
    assert_eq!(mono_controller.height, 1.9);
    assert_eq!(mono_controller.center, [0.1, 0.95, -0.1]);
    assert_eq!(mono_controller.slope_limit, 40.0);
    assert_eq!(mono_controller.step_offset, 0.25);
    assert_eq!(mono_controller.skin_width, 0.06);
    assert_eq!(mono_controller.min_move_distance, 0.01);

    Ok(())
}

#[test]
fn character_controller_invalid_values_fall_back_to_defaults() -> TestResult {
    let stream = unity_yaml::parse(CHARACTER_CONTROLLER_SCENE)?;
    let (graph, _scripts, bindings) = assemble_scene_with_physics(&stream)?;
    let built_in = entity_named(&graph, "BuiltInCharacter")?;
    let binding = bindings
        .iter()
        .find(|binding| binding.entity == built_in)
        .ok_or("no physics binding for BuiltInCharacter")?;
    let controller = binding
        .character_controller
        .as_ref()
        .ok_or("BuiltInCharacter has no character controller")?;
    assert!(controller.enabled);
    assert_eq!(controller.radius, 0.5);
    assert_eq!(controller.height, 2.0);
    assert_eq!(controller.center, [0.0, 0.0, 0.0]);
    assert_eq!(controller.slope_limit, 45.0);
    assert_eq!(controller.step_offset, 0.3);
    assert_eq!(controller.skin_width, 0.08);
    assert_eq!(controller.min_move_distance, 0.0);
    Ok(())
}

#[test]
fn audio_source_parses_explicit_and_default_fields_and_ignores_audio_clip_documents() -> TestResult
{
    assert_eq!(AUDIO_SOURCE_CLASS, 82);
    assert_eq!(AUDIO_CLIP_CLASS, 83);
    let clip_guid = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let alt_guid = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let stream = unity_yaml::parse(&format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &10\nGameObject:\n  m_Name: Speaker\n--- !u!4 &11\nTransform:\n  m_GameObject: {{fileID: 10}}\n  m_Father: {{fileID: 0}}\n--- !u!82 &12\nAudioSource:\n  m_GameObject: {{fileID: 10}}\n  m_Enabled: 0\n  m_audioClip: {{fileID: 8300000, guid: {clip_guid}, type: 3}}\n  m_PlayOnAwake: 0\n  m_Volume: 0.75\n  m_Pitch: 1.25\n  Loop: 1\n  Mute: 1\n  Priority: 64\n  m_SpatialBlend: 0.5\n  MinDistance: 2.5\n  MaxDistance: 250.0\n--- !u!1 &20\nGameObject:\n  m_Name: DefaultSpeaker\n--- !u!4 &21\nTransform:\n  m_GameObject: {{fileID: 20}}\n  m_Father: {{fileID: 0}}\n--- !u!82 &22\nAudioSource:\n  m_GameObject: {{fileID: 20}}\n  m_AudioClip: {{fileID: 0}}\n--- !u!1 &30\nGameObject:\n  m_Name: AltKeysSpeaker\n--- !u!4 &31\nTransform:\n  m_GameObject: {{fileID: 30}}\n  m_Father: {{fileID: 0}}\n--- !u!82 &32\nAudioSource:\n  m_GameObject: {{fileID: 30}}\n  m_AudioClip: {{fileID: 8300000, guid: {alt_guid}, type: 3}}\n  m_Loop: 1\n  m_Mute: 1\n  m_Priority: 200\n  m_MinDistance: 3.0\n  m_MaxDistance: 100.0\n--- !u!83 &8300000\nAudioClip:\n  m_Name: InlineBeep\n"
    ))?;

    let mut index = GuidIndex::default();
    index.insert(
        clip_guid.to_string(),
        PathBuf::from("Assets/Audio/beep.wav"),
    )?;
    index.insert(alt_guid.to_string(), PathBuf::from("Assets/Audio/alt.WAV"))?;

    let assembled: AssembledScene = assemble_scene_bundle_with_guids(&stream, &index)?;
    let speaker = entity_named(&assembled.graph, "Speaker")?;
    let default_speaker = entity_named(&assembled.graph, "DefaultSpeaker")?;
    let alt_speaker = entity_named(&assembled.graph, "AltKeysSpeaker")?;

    assert_eq!(assembled.audio_bindings.len(), 3);
    assert!(assembled.diagnostics.is_empty());

    let (_, speaker_audio): &(EntityId, AudioSourceComponent) = assembled
        .audio_bindings
        .iter()
        .find(|(entity, _)| *entity == speaker)
        .ok_or("missing Speaker audio binding")?;
    assert!(!speaker_audio.enabled);
    assert_eq!(speaker_audio.clip_guid.as_deref(), Some(clip_guid));
    assert_eq!(
        speaker_audio.clip_path.as_deref(),
        Some(Path::new("Assets/Audio/beep.wav"))
    );
    assert_eq!(speaker_audio.clip_diagnostic, None);
    assert_eq!(speaker_audio.volume, 0.75);
    assert_eq!(speaker_audio.pitch, 1.25);
    assert!(speaker_audio.looping);
    assert!(!speaker_audio.play_on_awake);
    assert_eq!(speaker_audio.priority, 64);
    assert_eq!(speaker_audio.spatial_blend, 0.5);
    assert_eq!(speaker_audio.min_distance, 2.5);
    assert_eq!(speaker_audio.max_distance, 250.0);
    assert!(speaker_audio.mute);

    let (_, default_audio) = assembled
        .audio_bindings
        .iter()
        .find(|(entity, _)| *entity == default_speaker)
        .ok_or("missing DefaultSpeaker audio binding")?;
    assert!(default_audio.enabled);
    assert_eq!(default_audio.clip_guid, None);
    assert_eq!(default_audio.clip_path, None);
    assert_eq!(default_audio.clip_diagnostic, None);
    assert_eq!(default_audio.volume, 1.0);
    assert_eq!(default_audio.pitch, 1.0);
    assert!(!default_audio.looping);
    assert!(default_audio.play_on_awake);
    assert_eq!(default_audio.priority, 128);
    assert_eq!(default_audio.spatial_blend, 0.0);
    assert_eq!(default_audio.min_distance, 1.0);
    assert_eq!(default_audio.max_distance, 500.0);
    assert!(!default_audio.mute);

    let (_, alt_audio) = assembled
        .audio_bindings
        .iter()
        .find(|(entity, _)| *entity == alt_speaker)
        .ok_or("missing AltKeysSpeaker audio binding")?;
    assert!(alt_audio.enabled);
    assert_eq!(alt_audio.clip_guid.as_deref(), Some(alt_guid));
    assert_eq!(
        alt_audio.clip_path.as_deref(),
        Some(Path::new("Assets/Audio/alt.WAV"))
    );
    assert!(alt_audio.looping);
    assert!(alt_audio.mute);
    assert_eq!(alt_audio.priority, 200);
    assert_eq!(alt_audio.min_distance, 3.0);
    assert_eq!(alt_audio.max_distance, 100.0);

    let binding_check: AudioBinding = (speaker, speaker_audio.clone());
    assert_eq!(binding_check.0, speaker);

    Ok(())
}

#[test]
fn audio_source_resolves_clip_from_project_meta_index_and_reports_missing_or_unsupported_clips(
) -> TestResult {
    let temp =
        std::env::temp_dir().join(format!("unitas_audio_clip_resolve_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    let settings = temp.join("ProjectSettings");
    let assets = temp.join("Assets");
    std::fs::create_dir_all(&settings)?;
    std::fs::create_dir_all(&assets)?;

    let wav_guid = "11111111111111111111111111111111";
    let ogg_guid = "22222222222222222222222222222222";
    let missing_guid = "33333333333333333333333333333333";

    let wav_path = assets.join("Tone.wav");
    std::fs::write(&wav_path, b"RIFF")?;
    std::fs::write(
        assets.join("Tone.wav.meta"),
        format!("fileFormatVersion: 2\nguid: {wav_guid}\n"),
    )?;

    let ogg_path = assets.join("Music.ogg");
    std::fs::write(&ogg_path, b"OggS")?;
    std::fs::write(
        assets.join("Music.ogg.meta"),
        format!("fileFormatVersion: 2\nguid: {ogg_guid}\n"),
    )?;

    let flac_guid = "44444444444444444444444444444444";
    let flac_path = assets.join("Lossless.flac");
    std::fs::write(&flac_path, b"fLaC")?;
    std::fs::write(
        assets.join("Lossless.flac.meta"),
        format!("fileFormatVersion: 2\nguid: {flac_guid}\n"),
    )?;

    let scene_path = assets.join("AudioScene.unity");
    std::fs::write(
        &scene_path,
        format!(
            "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &10\nGameObject:\n  m_Name: WavEmitter\n--- !u!4 &11\nTransform:\n  m_GameObject: {{fileID: 10}}\n  m_Father: {{fileID: 0}}\n--- !u!82 &12\nAudioSource:\n  m_GameObject: {{fileID: 10}}\n  m_audioClip: {{fileID: 8300000, guid: {wav_guid}, type: 3}}\n--- !u!1 &20\nGameObject:\n  m_Name: OggEmitter\n--- !u!4 &21\nTransform:\n  m_GameObject: {{fileID: 20}}\n  m_Father: {{fileID: 0}}\n--- !u!82 &22\nAudioSource:\n  m_GameObject: {{fileID: 20}}\n  m_audioClip: {{fileID: 8300000, guid: {ogg_guid}, type: 3}}\n--- !u!1 &30\nGameObject:\n  m_Name: MissingEmitter\n--- !u!4 &31\nTransform:\n  m_GameObject: {{fileID: 30}}\n  m_Father: {{fileID: 0}}\n--- !u!82 &32\nAudioSource:\n  m_GameObject: {{fileID: 30}}\n  m_audioClip: {{fileID: 8300000, guid: {missing_guid}, type: 3}}\n--- !u!1 &40\nGameObject:\n  m_Name: FlacEmitter\n--- !u!4 &41\nTransform:\n  m_GameObject: {{fileID: 40}}\n  m_Father: {{fileID: 0}}\n--- !u!82 &42\nAudioSource:\n  m_GameObject: {{fileID: 40}}\n  m_audioClip: {{fileID: 8300000, guid: {flac_guid}, type: 3}}\n"
        ),
    )?;

    let result = assemble_scene_file_bundle(&scene_path);
    let index_result = GuidIndex::build(&assets).and_then(|idx| {
        assemble_scene_file_bundle_with_guids(&scene_path, &idx).map_err(|_| {
            unitas_asset::MetaError::MissingGuid {
                path: scene_path.clone(),
            }
        })
    });
    let _ = std::fs::remove_dir_all(&temp);
    let assembled = result?;
    let assembled_with_index = index_result?;
    assert_eq!(
        assembled.audio_bindings.len(),
        assembled_with_index.audio_bindings.len()
    );

    let wav_entity = entity_named(&assembled.graph, "WavEmitter")?;
    let ogg_entity = entity_named(&assembled.graph, "OggEmitter")?;
    let missing_entity = entity_named(&assembled.graph, "MissingEmitter")?;
    let flac_entity = entity_named(&assembled.graph, "FlacEmitter")?;

    let (_, wav_audio) = assembled
        .audio_bindings
        .iter()
        .find(|(e, _)| *e == wav_entity)
        .ok_or("missing WavEmitter binding")?;
    assert_eq!(wav_audio.clip_guid.as_deref(), Some(wav_guid));
    assert_eq!(wav_audio.clip_path.as_deref(), Some(wav_path.as_path()));
    assert_eq!(wav_audio.clip_diagnostic, None);

    let (_, ogg_audio) = assembled
        .audio_bindings
        .iter()
        .find(|(e, _)| *e == ogg_entity)
        .ok_or("missing OggEmitter binding")?;
    assert_eq!(ogg_audio.clip_guid.as_deref(), Some(ogg_guid));
    assert_eq!(ogg_audio.clip_path.as_deref(), Some(ogg_path.as_path()));
    assert_eq!(ogg_audio.clip_diagnostic, None);

    let (_, flac_audio) = assembled
        .audio_bindings
        .iter()
        .find(|(e, _)| *e == flac_entity)
        .ok_or("missing FlacEmitter binding")?;
    assert_eq!(flac_audio.clip_guid.as_deref(), Some(flac_guid));
    assert_eq!(flac_audio.clip_path.as_deref(), Some(flac_path.as_path()));
    let flac_diag = flac_audio
        .clip_diagnostic
        .as_ref()
        .ok_or("expected diagnostic for unsupported .flac AudioClip")?;
    assert!(flac_diag.contains("AudioSource"));
    assert!(flac_diag.contains("FlacEmitter"));
    assert!(flac_diag.contains(flac_guid));

    let (_, missing_audio) = assembled
        .audio_bindings
        .iter()
        .find(|(e, _)| *e == missing_entity)
        .ok_or("missing MissingEmitter binding")?;
    assert_eq!(missing_audio.clip_guid.as_deref(), Some(missing_guid));
    assert_eq!(missing_audio.clip_path, None);
    let missing_diag = missing_audio
        .clip_diagnostic
        .as_ref()
        .ok_or("expected diagnostic for unresolved AudioClip guid")?;
    assert!(missing_diag.contains("AudioSource"));
    assert!(missing_diag.contains("MissingEmitter"));
    assert!(missing_diag.contains(missing_guid));

    assert!(assembled
        .diagnostics
        .iter()
        .any(|(entity, msg)| *entity == flac_entity && msg.contains(flac_guid)));
    assert!(assembled
        .diagnostics
        .iter()
        .any(|(entity, msg)| *entity == missing_entity && msg.contains(missing_guid)));

    Ok(())
}

#[test]
fn audio_source_missing_game_object_is_an_error_and_in_memory_bundle_reports_unindexed_clip(
) -> TestResult {
    let bad_stream = unity_yaml::parse(
        "%YAML 1.1\n--- !u!1 &1\nGameObject:\n  m_Name: Alone\n--- !u!82 &2\nAudioSource:\n  m_GameObject: {fileID: 99}\n",
    )?;
    let bad_result = assemble_scene_bundle(&bad_stream);
    assert!(matches!(
        bad_result,
        Err(SceneError::MissingGameObject { .. })
    ));

    let guid = "deadbeefdeadbeefdeadbeefdeadbeef";
    let stream = unity_yaml::parse(&format!(
        "%YAML 1.1\n--- !u!1 &10\nGameObject:\n  m_Name: UnindexedSpeaker\n--- !u!4 &11\nTransform:\n  m_GameObject: {{fileID: 10}}\n  m_Father: {{fileID: 0}}\n--- !u!82 &12\nAudioSource:\n  m_GameObject: {{fileID: 10}}\n  m_audioClip: {{fileID: 8300000, guid: {guid}, type: 3}}\n"
    ))?;
    let assembled = assemble_scene_bundle(&stream)?;
    assert_eq!(assembled.audio_bindings.len(), 1);
    let (entity, audio) = &assembled.audio_bindings[0];
    assert_eq!(audio.clip_guid.as_deref(), Some(guid));
    assert_eq!(audio.clip_path, None);
    assert!(audio.clip_diagnostic.is_some());
    assert_eq!(assembled.diagnostics.len(), 1);
    assert_eq!(assembled.diagnostics[0].0, *entity);
    assert!(assembled.diagnostics[0].1.contains(guid));

    let curve_stream = unity_yaml::parse(
        "%YAML 1.1\n--- !u!1 &10\nGameObject:\n  m_Name: CurveSpeaker\n--- !u!4 &11\nTransform:\n  m_GameObject: {fileID: 10}\n  m_Father: {fileID: 0}\n--- !u!82 &12\nAudioSource:\n  m_GameObject: {fileID: 10}\n  panLevelCustomCurve:\n    serializedVersion: 2\n    m_Curve:\n    - serializedVersion: 3\n      time: 0\n      value: 0.8\n",
    )?;
    let curve_assembled = assemble_scene_bundle(&curve_stream)?;
    assert_eq!(curve_assembled.audio_bindings.len(), 1);
    assert_eq!(curve_assembled.audio_bindings[0].1.spatial_blend, 0.8);

    Ok(())
}

#[test]
fn render_fixture_parses_camera_values() -> TestResult {
    let assembled = assemble_scene_file_bundle(Path::new(RENDER_FIXTURE))?;
    let camera = assembled
        .render
        .cameras
        .first()
        .ok_or("missing camera component")?;
    let name = assembled
        .graph
        .entity(camera.entity)
        .map(|entity| entity.name.clone())
        .ok_or("missing camera entity")?;
    assert_eq!(name, "MainCamera");
    assert!(!camera.orthographic);
    assert!((camera.field_of_view as f64 - 60.0).abs() < 1e-6);
    assert!((camera.near_clip_plane as f64 - 0.3).abs() < 1e-6);
    assert!((camera.far_clip_plane as f64 - 1000.0).abs() < 1e-3);
    assert!((camera.orthographic_size as f64 - 5.0).abs() < 1e-6);
    assert!((camera.background_color[0] as f64 - 0.19215687).abs() < 1e-6);
    assert!((camera.background_color[1] as f64 - 0.3019608).abs() < 1e-6);
    assert!((camera.background_color[2] as f64 - 0.4745098).abs() < 1e-6);
    Ok(())
}

#[test]
fn render_fixture_parses_directional_light() -> TestResult {
    let assembled = assemble_scene_file_bundle(Path::new(RENDER_FIXTURE))?;
    let light = assembled
        .render
        .lights
        .first()
        .ok_or("missing light component")?;
    let name = assembled
        .graph
        .entity(light.entity)
        .map(|entity| entity.name.clone())
        .ok_or("missing light entity")?;
    assert_eq!(name, "KeyLight");
    assert_eq!(light.kind, SceneLightKind::Directional);
    assert!((light.intensity as f64 - 1.0).abs() < 1e-6);
    assert!((light.color[0] as f64 - 1.0).abs() < 1e-6);
    assert!((light.color[1] as f64 - 0.95686275).abs() < 1e-6);
    assert!((light.color[2] as f64 - 0.8392157).abs() < 1e-6);
    assert_eq!(light.unsupported_diagnostic, None);
    Ok(())
}

#[test]
fn render_fixture_parses_mesh_renderer() -> TestResult {
    let assembled = assemble_scene_file_bundle(Path::new(RENDER_FIXTURE))?;
    let renderer = assembled
        .render
        .renderers
        .first()
        .ok_or("missing renderer component")?;
    let name = assembled
        .graph
        .entity(renderer.entity)
        .map(|entity| entity.name.clone())
        .ok_or("missing renderer entity")?;
    assert_eq!(name, "Cube");
    assert_eq!(renderer.mesh_guid.as_deref(), Some(BUILTIN_MESH_GUID));
    assert_eq!(
        renderer.material_guid.as_deref(),
        Some(BUILTIN_MATERIAL_GUID)
    );
    assert_eq!(renderer.mesh_path, None);
    assert_eq!(renderer.material_path, None);
    assert_eq!(renderer.mesh_diagnostic, None);
    assert_eq!(renderer.material_diagnostic, None);
    assert!(renderer.enabled);
    assert!((renderer.material_color[0] as f64 - 0.5).abs() < 1e-6);
    assert!((renderer.material_color[1] as f64 - 0.5).abs() < 1e-6);
    assert!((renderer.material_color[2] as f64 - 0.5).abs() < 1e-6);
    assert!((renderer.material_color[3] as f64 - 1.0).abs() < 1e-6);
    Ok(())
}

#[test]
fn a_renderer_parses_its_cast_shadows_flag() -> TestResult {
    let stream = unity_yaml::parse(CAST_SHADOWS_SCENE)?;
    let assembled = assemble_scene_bundle(&stream)?;
    let renderer = assembled
        .render
        .renderers
        .first()
        .ok_or("missing renderer component")?;
    assert_eq!(renderer.cast_shadows, 0);
    Ok(())
}

#[test]
fn a_renderer_without_a_cast_shadows_key_casts_shadows() -> TestResult {
    let assembled = assemble_scene_file_bundle(Path::new(RENDER_FIXTURE))?;
    let renderer = assembled
        .render
        .renderers
        .first()
        .ok_or("missing renderer component")?;
    assert_eq!(renderer.cast_shadows, 1);
    Ok(())
}

#[test]
fn a_renderer_parses_its_shadow_casting_mode() -> TestResult {
    let stream = unity_yaml::parse(SHADOW_CASTING_MODES_SCENE)?;
    let assembled = assemble_scene_bundle(&stream)?;
    let modes: Vec<u8> = assembled
        .render
        .renderers
        .iter()
        .map(|renderer| renderer.cast_shadows)
        .collect();
    assert_eq!(
        modes,
        vec![2, 3, DEFAULT_CAST_SHADOWS],
        "a renderer parses the shadow casting mode it names and casts shadows by default"
    );
    Ok(())
}

#[test]
fn point_and_spot_lights_are_supported_kinds() -> TestResult {
    let assembled = assemble_scene_file_bundle(Path::new(RENDER_UNSUPPORTED_FIXTURE))?;
    assert_eq!(assembled.render.lights.len(), 2);
    let point = &assembled.render.lights[0];
    let spot = &assembled.render.lights[1];
    assert_eq!(point.kind, SceneLightKind::Point);
    assert_eq!(spot.kind, SceneLightKind::Spot);
    assert_eq!(point.unsupported_diagnostic, None);
    assert_eq!(spot.unsupported_diagnostic, None);
    assert!(!assembled
        .diagnostics
        .iter()
        .any(|(_, message)| message.contains("light on entity")));
    Ok(())
}

#[test]
fn renderer_without_mesh_filter_produces_diagnostic() -> TestResult {
    let assembled = assemble_scene_file_bundle(Path::new(RENDER_UNSUPPORTED_FIXTURE))?;
    let renderer = assembled
        .render
        .renderers
        .first()
        .ok_or("missing renderer component")?;
    let name = assembled
        .graph
        .entity(renderer.entity)
        .map(|entity| entity.name.clone())
        .ok_or("missing renderer entity")?;
    assert_eq!(name, "Meshless");
    let diagnostic = renderer
        .mesh_diagnostic
        .as_deref()
        .ok_or("missing mesh diagnostic")?;
    assert!(diagnostic.contains("no MeshFilter"), "{diagnostic}");
    assert_eq!(renderer.mesh_guid, None);
    assert_eq!(renderer.mesh_path, None);
    assert!(assembled
        .diagnostics
        .iter()
        .any(|(_, message)| message.contains("no MeshFilter")));
    Ok(())
}

#[test]
fn scene_without_render_components_yields_empty_binding() -> TestResult {
    let assembled = assemble_scene_file_bundle(Path::new(SCENE_FIXTURE))?;
    assert!(assembled.render.cameras.is_empty());
    assert!(assembled.render.renderers.is_empty());
    assert!(assembled.render.lights.is_empty());
    assert!(assembled.diagnostics.is_empty());
    Ok(())
}

#[test]
fn render_binding_exposes_camera_renderer_and_light_components() -> TestResult {
    let assembled = assemble_scene_file_bundle(Path::new(RENDER_FIXTURE))?;
    let binding: &RenderBinding = &assembled.render;
    let camera: &CameraComponent = binding.cameras.first().ok_or("missing camera")?;
    let renderer: &MeshRendererComponent = binding.renderers.first().ok_or("missing renderer")?;
    let light: &LightComponent = binding.lights.first().ok_or("missing light")?;
    assert_eq!(binding.cameras.len(), 1);
    assert_eq!(binding.renderers.len(), 1);
    assert_eq!(binding.lights.len(), 1);
    assert_ne!(camera.entity, renderer.entity);
    assert_ne!(renderer.entity, light.entity);
    Ok(())
}

#[test]
fn render_fixture_uses_the_expected_unity_class_ids() -> TestResult {
    let stream = unity_yaml::parse_file(Path::new(RENDER_FIXTURE))?;
    let classes: Vec<u32> = stream
        .documents
        .iter()
        .map(|document| document.class_id)
        .collect();
    assert!(classes.contains(&CAMERA_CLASS));
    assert!(classes.contains(&MESH_RENDERER_CLASS));
    assert!(classes.contains(&MESH_FILTER_CLASS));
    assert!(classes.contains(&LIGHT_CLASS));
    Ok(())
}

#[test]
fn renderer_material_color_comes_from_the_project_material() -> TestResult {
    let assembled = assemble_scene_file_bundle(Path::new(RENDER_MATERIAL_FIXTURE))?;
    let renderer = assembled
        .render
        .renderers
        .first()
        .ok_or("missing renderer component")?;
    assert_eq!(
        renderer.material_guid.as_deref(),
        Some(PROJECT_MATERIAL_GUID)
    );
    assert!(!renderer.enabled);
    let path = renderer
        .material_path
        .as_deref()
        .ok_or("missing material path")?;
    assert!(path.ends_with("Material.mat"));
    assert!((renderer.material_color[0] as f64 - 1.0).abs() < 1e-6);
    assert!((renderer.material_color[1] as f64 - 0.5).abs() < 1e-6);
    assert!((renderer.material_color[2] as f64 - 0.25).abs() < 1e-6);
    assert!((renderer.material_color[3] as f64 - 1.0).abs() < 1e-6);
    Ok(())
}

#[test]
fn a_duplicate_asset_guid_fails_the_assembly_instead_of_resolving_nothing() -> TestResult {
    let temp = std::env::temp_dir().join(format!(
        "unitas_duplicate_asset_guid_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp)?;

    let guid = "cccccccccccccccccccccccccccccccc";
    for name in ["Material.mat.meta", "Copy.mat.meta"] {
        std::fs::write(
            temp.join(name),
            format!("fileFormatVersion: 2\nguid: {guid}\n"),
        )?;
    }
    let scene_path = temp.join("Duplicated.unity");
    std::fs::write(
        &scene_path,
        format!(
            "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &1000\nGameObject:\n  m_Name: PaintedCube\n--- !u!4 &1001\nTransform:\n  m_GameObject: {{fileID: 1000}}\n  m_Father: {{fileID: 0}}\n--- !u!23 &1003\nMeshRenderer:\n  m_GameObject: {{fileID: 1000}}\n  m_Materials:\n  - {{fileID: 2100000, guid: {guid}, type: 2}}\n"
        ),
    )?;

    let error = match assemble_scene_file_bundle(&scene_path) {
        Ok(_) => return Err("a duplicated asset guid must not assemble".into()),
        Err(error) => error,
    };
    assert!(
        error.to_string().contains(guid),
        "the duplicate guid must be named: {error}"
    );
    Ok(())
}

fn sample_project_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/marble-rush")
}

#[test]
fn sample_physics_lab_scene_carries_the_edge_marble_settings() -> TestResult {
    let root = sample_project_root();
    let scene_path = root.join("Assets/Scenes/PhysicsLab.unity");
    let index = GuidIndex::build(&root)?;
    let assembled = assemble_scene_file_with_index(&scene_path, &index)?;
    let edge_marble = entity_named(&assembled.graph, "EdgeMarble")?;
    let binding = assembled
        .physics
        .iter()
        .find(|binding| binding.entity == edge_marble)
        .ok_or("no physics binding for EdgeMarble")?;
    let rigidbody = binding
        .rigidbody
        .as_ref()
        .ok_or("EdgeMarble has no rigidbody")?;
    assert_eq!(rigidbody.mass, 2.0);
    assert_eq!(rigidbody.drag, 0.5);
    assert_eq!(rigidbody.angular_drag, 0.05);
    assert_eq!(
        rigidbody.interpolation,
        unitas_asset::scene::RigidbodyInterpolation::Interpolate
    );
    assert_eq!(
        rigidbody.collision_detection,
        unitas_asset::scene::RigidbodyCollisionDetection::ContinuousDynamic
    );
    let sphere = find_sphere_collider(binding).ok_or("EdgeMarble has no sphere collider")?;
    assert_eq!(sphere.radius, 0.5);
    assert!(!sphere.is_trigger);
    Ok(())
}

#[test]
fn sample_physics_lab_scene_carries_the_arena_bumper_material() -> TestResult {
    let root = sample_project_root();
    let scene_path = root.join("Assets/Scenes/PhysicsLab.unity");
    let index = GuidIndex::build(&root)?;
    let assembled = assemble_scene_file_with_index(&scene_path, &index)?;
    let arena_bumper = entity_named(&assembled.graph, "ArenaBumper")?;
    let binding = assembled
        .physics
        .iter()
        .find(|binding| binding.entity == arena_bumper)
        .ok_or("no physics binding for ArenaBumper")?;
    assert!(binding.rigidbody.is_none());
    let sphere = find_sphere_collider(binding).ok_or("ArenaBumper has no sphere collider")?;
    let material = sphere
        .material
        .as_ref()
        .ok_or("ArenaBumper has no physic material")?;
    assert_eq!(material.restitution, 1.4);
    assert_eq!(material.friction, 0.2);
    assert_eq!(
        material.bounce_combine,
        unitas_asset::scene::BounceCombine::Maximum
    );
    assert_eq!(
        material.friction_combine,
        unitas_asset::scene::FrictionCombine::Average
    );
    Ok(())
}

#[test]
fn sample_physics_lab_scene_carries_the_trigger_pair_and_the_push_bodies() -> TestResult {
    let root = sample_project_root();
    let scene_path = root.join("Assets/Scenes/PhysicsLab.unity");
    let index = GuidIndex::build(&root)?;
    let assembled = assemble_scene_file_with_index(&scene_path, &index)?;
    for name in ["TriggerPairA", "TriggerPairB"] {
        let entity = entity_named(&assembled.graph, name)?;
        let binding = assembled
            .physics
            .iter()
            .find(|binding| binding.entity == entity)
            .ok_or("no physics binding for trigger pair")?;
        assert!(binding.rigidbody.is_none());
        let sphere =
            find_sphere_collider(binding).ok_or("trigger pair member has no sphere collider")?;
        assert!(sphere.is_trigger);
    }
    let pushed = entity_named(&assembled.graph, "PushedMarble")?;
    let pushed_binding = assembled
        .physics
        .iter()
        .find(|binding| binding.entity == pushed)
        .ok_or("no physics binding for PushedMarble")?;
    let pushed_rigidbody = pushed_binding
        .rigidbody
        .as_ref()
        .ok_or("PushedMarble has no rigidbody")?;
    assert!(!pushed_rigidbody.is_kinematic);
    let pusher = entity_named(&assembled.graph, "Pusher")?;
    let pusher_binding = assembled
        .physics
        .iter()
        .find(|binding| binding.entity == pusher)
        .ok_or("no physics binding for Pusher")?;
    let pusher_rigidbody = pusher_binding
        .rigidbody
        .as_ref()
        .ok_or("Pusher has no rigidbody")?;
    assert!(pusher_rigidbody.is_kinematic);
    assert!(find_box_collider(pusher_binding).is_some());
    Ok(())
}

#[test]
fn a_mesh_collider_naming_an_unknown_mesh_reports_a_diagnostic() -> TestResult {
    let temp = std::env::temp_dir().join(format!(
        "unitas_mesh_collider_diagnostic_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp);
    let assets = temp.join("Assets");
    std::fs::create_dir_all(&assets)?;
    let scene_path = assets.join("TestScene.unity");
    std::fs::write(
        &scene_path,
        "%YAML 1.1\n--- !u!1 &10\nGameObject:\n  m_Name: Frame\n--- !u!4 &11\nTransform:\n  m_GameObject: {fileID: 10}\n  m_Father: {fileID: 0}\n--- !u!64 &12\nMeshCollider:\n  m_GameObject: {fileID: 10}\n  m_Mesh: {fileID: 4300000, guid: cccccccccccccccccccccccccccccccc, type: 3}\n",
    )?;

    let result = assemble_scene_file_bundle(&scene_path);
    let _ = std::fs::remove_dir_all(&temp);
    let assembled = result?;
    let messages: Vec<&String> = assembled
        .diagnostics
        .iter()
        .map(|(_, message)| message)
        .collect();
    assert_eq!(
        messages.len(),
        1,
        "the unresolved mesh must be reported once: {messages:?}"
    );
    assert!(
        messages[0].contains("Frame"),
        "the diagnostic must name the game object: {}",
        messages[0]
    );
    assert!(
        messages[0].contains("cccccccccccccccccccccccccccccccc"),
        "the diagnostic must name the asset: {}",
        messages[0]
    );
    Ok(())
}

#[test]
fn a_scene_naming_a_skybox_material_carries_its_guid() -> Result<(), Box<dyn Error>> {
    let assembled = assemble_scene_file_bundle(Path::new(RENDER_ENVIRONMENT_FIXTURE))?;
    let environment = assembled
        .render
        .environment
        .ok_or("the scene environment was not imported")?;
    assert_eq!(
        environment.skybox_material_guid.as_deref(),
        Some("0123012301230123012301230123"),
        "the scene names the skybox material by its guid"
    );
    Ok(())
}

#[test]
fn a_scene_naming_the_built_in_default_skybox_names_no_material() -> Result<(), Box<dyn Error>> {
    let assembled =
        assemble_scene_file_bundle(Path::new(RENDER_ENVIRONMENT_BUILTIN_SKYBOX_FIXTURE))?;
    let environment = assembled
        .render
        .environment
        .ok_or("the scene environment was not imported")?;
    assert_eq!(
        environment.skybox_material_guid, None,
        "the built-in default skybox wants the procedural sky, not a diagnostic"
    );
    Ok(())
}

#[test]
fn a_scene_without_a_skybox_material_names_no_material() -> Result<(), Box<dyn Error>> {
    let assembled = assemble_scene_file_bundle(Path::new(RENDER_ENVIRONMENT_NO_SKYBOX_FIXTURE))?;
    let environment = assembled
        .render
        .environment
        .ok_or("the scene environment was not imported")?;
    assert_eq!(
        environment.skybox_material_guid, None,
        "a scene that names no skybox material has nothing to report"
    );
    Ok(())
}
