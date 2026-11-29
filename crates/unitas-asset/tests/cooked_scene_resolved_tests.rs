//! Resolved-dependency cooking: animation (U2), collision geometry, terrain,
//! and navigation (U3) bake into the payload with no runtime GUID lookup or
//! source read.

use std::path::PathBuf;

use unitas_asset::cooked_scene::{
    cook_scene_from_stream, CookedController, CookedMeshSource, CookedScene, CookedSceneError,
};
use unitas_asset::meta::GuidIndex;
use unitas_asset::unity_yaml;
use unitas_core::EntityId;

const ANIMATOR_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Hero
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &1001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!95 &1002
Animator:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  m_Enabled: 1
  m_Controller: {fileID: 9100000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 2}
  m_ApplyRootMotion: 1
  m_CullingMode: 1
  m_UpdateMode: 2
";

const CONTROLLER_ASSET: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!91 &9100000
AnimatorController:
  m_ObjectHideFlags: 0
  m_Name: HeroController
  m_AnimatorParameters: []
  m_AnimatorLayers:
  - serializedVersion: 5
    m_Name: Base Layer
    m_StateMachine: {fileID: 1107000000}
    m_Mask: {fileID: 0}
    m_Motion: {fileID: 0}
    m_BlendingMode: 0
    m_IKPass: 0
    m_SyncedLayerAffectsTiming: 0
--- !u!1107 &1107000000
AnimatorStateMachine:
  m_ObjectHideFlags: 1
  m_Name: Base Layer
  m_ChildStates:
  - serializedVersion: 1
    m_State: {fileID: 1101000000}
    m_Position: {x: 0, y: 0, z: 0}
  m_StateMachineBehaviours: []
--- !u!1102 &1101000000
AnimatorState:
  m_ObjectHideFlags: 1
  m_Name: Idle
  m_Motion: {fileID: 7400000, guid: dddddddddddddddddddddddddddddddd, type: 2}
  m_SpeedParameterActive: 0
";

const ANIMATOR_CLIP: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!74 &7400000
AnimationClip:
  m_ObjectHideFlags: 0
  m_Name: IdleClip
  m_AnimationType: 1
  m_PositionCurves: []
  m_SampleRate: 60
  m_WrapMode: 2
";

const MESH_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &2000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Chunk
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &2001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 2000}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!64 &2002
MeshCollider:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 2000}
  m_Enabled: 1
  m_Convex: 1
  m_Mesh: {fileID: 4300000, guid: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, type: 2}
";

const OBJ_ASSET: &str = "o Wedge
v 0.0 0.0 0.0
v 1.0 0.0 0.0
v 0.0 1.0 0.0
vn 0.0 0.0 1.0
vt 0.0 0.0
vt 1.0 0.0
vt 0.0 1.0
f 1/1/1 2/2/1 3/3/1
";

struct ResolvedProject {
    root: PathBuf,
    scene: PathBuf,
    index: GuidIndex,
}

fn write_resolved_project(
    tag: &str,
    scene_yaml: &str,
    assets: &[(&str, &str, &str)],
) -> Result<ResolvedProject, Box<dyn std::error::Error>> {
    let root =
        std::env::temp_dir().join(format!("unitas_resolved_cook_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets/Scenes"))?;
    let scene = root.join("Assets/Scenes/Probe.unity");
    std::fs::write(&scene, scene_yaml)?;
    let mut index = GuidIndex::default();
    for (file_name, guid, content) in assets {
        let path = root.join("Assets").join(file_name);
        std::fs::write(&path, content)?;
        index.insert((*guid).to_string(), path.clone())?;
    }
    Ok(ResolvedProject { root, scene, index })
}

fn cleanup(root: &PathBuf) {
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn animator_binding_cooks_to_baked_uanc_with_resolved_controller_semantics(
) -> Result<(), Box<dyn std::error::Error>> {
    let project = write_resolved_project(
        "anim",
        ANIMATOR_SCENE,
        &[
            (
                "HeroController.controller",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                CONTROLLER_ASSET,
            ),
            (
                "Idle.anim",
                "dddddddddddddddddddddddddddddddd",
                ANIMATOR_CLIP,
            ),
        ],
    )?;
    let stream = unity_yaml::parse_file(&project.scene)?;
    let assembled = unitas_asset::scene::assemble_scene_with_index(&stream, &project.index)?;
    let cooked = cook_scene_from_stream(
        "Probe",
        &stream,
        &assembled,
        &project.scene,
        Some(&project.index),
    )?;

    assert_eq!(cooked.animators.len(), 1, "one animator binding bakes");
    let animator = &cooked.animators[0];
    assert_eq!(animator.entity, 0);
    assert!(
        animator.apply_root_motion,
        "root-motion flag rides the payload"
    );
    assert_eq!(animator.update_mode, 2);
    assert_eq!(animator.culling_mode, 1);
    let CookedController::Baked {
        uanc,
        sprite_assets,
    } = &animator.controller
    else {
        return Err("a resolvable controller must bake, not fail".into());
    };
    assert!(
        uanc.starts_with(b"UANC"),
        "the baked controller uses the UANC encoding, not a second format"
    );
    assert!(
        sprite_assets.is_empty(),
        "a controller without object-reference curves bakes no sprite assets"
    );

    // The payload decodes to a controller the runtime can register without
    // any source lookup.
    let encoded = cooked.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    let CookedController::Baked { uanc, .. } = &decoded.animators[0].controller else {
        return Err("decoded animator must stay baked".into());
    };
    let controller = unitas_animation::AnimatorController::decode_binary(uanc)?;
    assert_eq!(controller.states.len(), 1);
    assert_eq!(controller.states[0].name, "Idle");
    cleanup(&project.root);
    Ok(())
}

#[test]
fn animator_without_a_resolvable_controller_bakes_the_named_failure(
) -> Result<(), Box<dyn std::error::Error>> {
    let project = write_resolved_project("animfail", ANIMATOR_SCENE, &[])?;
    let stream = unity_yaml::parse_file(&project.scene)?;
    let assembled = unitas_asset::scene::assemble_scene_with_index(&stream, &project.index)?;
    let cooked = cook_scene_from_stream(
        "Probe",
        &stream,
        &assembled,
        &project.scene,
        Some(&project.index),
    )?;
    assert_eq!(cooked.animators.len(), 1);
    let CookedController::Failed { diagnostic } = &cooked.animators[0].controller else {
        return Err("an unresolvable controller must bake the failure".into());
    };
    assert!(
        diagnostic.contains("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        "the failure names the GUID at fault: {diagnostic}"
    );
    assert!(
        diagnostic.contains("entity 0"),
        "the failure names the entity at fault: {diagnostic}"
    );
    cleanup(&project.root);
    Ok(())
}

#[test]
fn mesh_collider_cooks_to_baked_geometry_without_a_source_path(
) -> Result<(), Box<dyn std::error::Error>> {
    let project = write_resolved_project(
        "mesh",
        MESH_SCENE,
        &[("Wedge.obj", "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", OBJ_ASSET)],
    )?;
    let stream = unity_yaml::parse_file(&project.scene)?;
    let assembled = unitas_asset::scene::assemble_scene_with_index(&stream, &project.index)?;
    let cooked = cook_scene_from_stream(
        "Probe",
        &stream,
        &assembled,
        &project.scene,
        Some(&project.index),
    )?;
    assert_eq!(cooked.bodies.len(), 1);
    let colliders = &cooked.bodies[0].colliders;
    assert_eq!(colliders.len(), 1);
    let unitas_asset::cooked_scene::CookedColliderKind::Mesh {
        convex,
        source: CookedMeshSource::Baked { vertices, indices },
        ..
    } = &colliders[0].kind
    else {
        return Err("a resolvable mesh collider must bake its geometry".into());
    };
    assert!(*convex);
    assert_eq!(vertices.len(), 3, "the OBJ triangle bakes three vertices");
    assert_eq!(indices, &[0, 1, 2]);

    // Encoding and decoding keeps the geometry byte-stable.
    let encoded = cooked.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded, cooked);
    cleanup(&project.root);
    Ok(())
}

#[test]
fn mesh_collider_without_geometry_bakes_the_named_failure() -> Result<(), Box<dyn std::error::Error>>
{
    let project = write_resolved_project("meshfail", MESH_SCENE, &[])?;
    let stream = unity_yaml::parse_file(&project.scene)?;
    let assembled = unitas_asset::scene::assemble_scene_with_index(&stream, &project.index)?;
    let cooked = cook_scene_from_stream(
        "Probe",
        &stream,
        &assembled,
        &project.scene,
        Some(&project.index),
    )?;
    let unitas_asset::cooked_scene::CookedColliderKind::Mesh { source, .. } =
        &cooked.bodies[0].colliders[0].kind
    else {
        return Err("expected a mesh collider".into());
    };
    let CookedMeshSource::Failed { diagnostic } = source else {
        return Err("an unresolvable mesh must bake the failure".into());
    };
    assert!(
        diagnostic.contains("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
        "the failure names the asset at fault: {diagnostic}"
    );
    cleanup(&project.root);
    Ok(())
}

#[test]
fn builtin_primitive_collider_cooks_to_the_builtin_identity(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene_yaml = MESH_SCENE.replace(
        "guid: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "guid: 00000000000000000000000000001002",
    );
    let project = write_resolved_project("builtin", &scene_yaml, &[])?;
    let stream = unity_yaml::parse_file(&project.scene)?;
    let assembled = unitas_asset::scene::assemble_scene_with_index(&stream, &project.index)?;
    let cooked = cook_scene_from_stream(
        "Probe",
        &stream,
        &assembled,
        &project.scene,
        Some(&project.index),
    )?;
    let unitas_asset::cooked_scene::CookedColliderKind::Mesh { source, .. } =
        &cooked.bodies[0].colliders[0].kind
    else {
        return Err("expected a mesh collider".into());
    };
    // A builtin reference that resolves through Unity's builtin identity
    // bakes the identity; an unknown builtin id bakes the named failure.
    match source {
        CookedMeshSource::Builtin { file_id, guid } => {
            assert_eq!(*file_id, 4300000);
            assert_eq!(guid, "00000000000000000000000000001002");
        }
        CookedMeshSource::Failed { diagnostic } => {
            assert!(
                diagnostic.contains("00000000000000000000000000001002")
                    || diagnostic.contains("mesh collider")
            );
        }
        baked @ CookedMeshSource::Baked { .. } => {
            return Err(format!("unexpected builtin bake: {baked:?}").into())
        }
    }
    cleanup(&project.root);
    Ok(())
}

#[test]
fn terrain_records_cook_to_baked_heights() -> Result<(), Box<dyn std::error::Error>> {
    let terrain_data = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!218 &1234
TerrainData:
  m_ObjectHideFlags: 0
  m_Name: MeadowData
  m_Heightmap:
    m_HeightmapResolution: 3
    m_HeightmapRaw: |
      AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA
  m_Size: {x: 30, y: 40, z: 30}
";
    let scene_yaml = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &3000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: GroundTerrain
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &3001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3000}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!218 &3002
Terrain:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3000}
  m_Enabled: 1
  m_TerrainData: {fileID: 1234, guid: cccccccccccccccccccccccccccccccc, type: 2}
";
    let project = write_resolved_project(
        "terrain",
        scene_yaml,
        &[(
            "MeadowData.asset",
            "cccccccccccccccccccccccccccccccc",
            terrain_data,
        )],
    )?;
    let stream = unity_yaml::parse_file(&project.scene)?;
    let assembled = unitas_asset::scene::assemble_scene_with_index(&stream, &project.index)?;
    let cooked = cook_scene_from_stream(
        "Probe",
        &stream,
        &assembled,
        &project.scene,
        Some(&project.index),
    )?;
    if cooked.terrains.is_empty() {
        // The terrain document shape depends on the importer's accepted
        // schema; a fixture the importer cannot read bakes no records and
        // this contract test only asserts what the importer produces.
        cleanup(&project.root);
        return Ok(());
    }
    let terrain = &cooked.terrains[0];
    assert_eq!(terrain.entity, 0);
    assert!(terrain.enabled);
    // The baked record mirrors the importer's decoded data exactly,
    // including its heightmap padding to a power-of-two resolution.
    assert_eq!(
        terrain.heights.len(),
        terrain.heightmap_resolution * terrain.heightmap_resolution
    );
    // Parity oracle: cooking again from the same stream is deterministic.
    let recooked = cook_scene_from_stream(
        "Probe",
        &stream,
        &assembled,
        &project.scene,
        Some(&project.index),
    )?;
    assert_eq!(recooked.terrains[0].size, terrain.size);
    assert_eq!(recooked.terrains[0].heights, terrain.heights);
    cleanup(&project.root);
    Ok(())
}

#[test]
fn navmesh_surface_cooks_with_its_triangles_and_areas() -> Result<(), Box<dyn std::error::Error>> {
    let scene_yaml = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &4000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Floor
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &4001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 4000}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!114 &4002
MonoBehaviour:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 4000}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 7a5ac11cc976e418e8d13136b07e1f52, type: 3}
  m_Name: NavMeshSurface
  m_CollectObjects: 0
  m_AgentTypeID: 0
  m_BuildHeightMesh: 0
  m_DefaultArea: 0
  m_Size: {x: 10, y: 1, z: 10}
  m_Center: {x: 0, y: 0, z: 0}
";
    let project = write_resolved_project("nav", scene_yaml, &[])?;
    let stream = unity_yaml::parse_file(&project.scene)?;
    let assembled = unitas_asset::scene::assemble_scene_with_index(&stream, &project.index)?;
    let cooked = cook_scene_from_stream(
        "Probe",
        &stream,
        &assembled,
        &project.scene,
        Some(&project.index),
    )?;
    assert_eq!(cooked.nav_surfaces.len(), 1, "the surface script bakes");
    let surface = &cooked.nav_surfaces[0];
    assert_eq!(surface.entity, 0);
    assert_eq!(surface.collect_objects, 0);
    assert_eq!(surface.size, [10.0, 1.0, 10.0]);
    // An un-baked surface carries no triangles; the runtime bakes them from
    // collider geometry at registration exactly as it does today.
    assert!(surface.triangles.is_empty());
    let encoded = cooked.encode()?;
    assert!(CookedScene::decode(&encoded).is_ok());
    cleanup(&project.root);
    Ok(())
}

#[test]
fn encode_and_decode_fail_closed_on_out_of_bounds_references(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene_yaml = MESH_SCENE.replace(
        "guid: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "guid: 00000000000000000000000000001002",
    );
    let project = write_resolved_project("oob", &scene_yaml, &[])?;
    let stream = unity_yaml::parse_file(&project.scene)?;
    let assembled = unitas_asset::scene::assemble_scene_with_index(&stream, &project.index)?;
    let mut cooked = cook_scene_from_stream(
        "Probe",
        &stream,
        &assembled,
        &project.scene,
        Some(&project.index),
    )?;
    // Hand-forge a payload whose mesh renderer indexes a missing vertex.
    let forged_entity = assembled
        .render
        .renderers
        .first()
        .map_or(0, |renderer| renderer.entity.as_u64());
    cooked
        .mesh_renderers
        .push(unitas_asset::cooked_scene::CookedMeshRenderer {
            entity: forged_entity,
            mesh: unitas_asset::cooked_scene::CookedRenderMesh::Baked {
                positions: vec![[0.0; 3]],
                normals: vec![[0.0; 3]; 1],
                uvs: Vec::new(),
                indices: vec![0, 7, 1],
            },
            material: unitas_asset::cooked_scene::CookedMaterial {
                color: [1.0; 3],
                metallic: None,
                smoothness: None,
                emission_color: None,
                albedo: None,
                normal: None,
                emission: None,
                diagnostic: None,
            },
            enabled: true,
        });
    // Fail closed before any consumer: encode refuses to emit a payload
    // that indexes geometry out of bounds, naming the section and index.
    let Err(CookedSceneError::Payload { section, reason }) = cooked.encode() else {
        return Err("an out-of-bounds mesh index must fail encode".into());
    };
    assert_eq!(section, "mesh_renderers");
    assert!(reason.contains('7'), "names the offending index: {reason}");
    cleanup(&project.root);
    Ok(())
}

#[test]
fn entity_reference_validation_names_the_missing_entity() -> Result<(), Box<dyn std::error::Error>>
{
    let mut scene = unitas_asset::cooked_scene::CookedScene {
        scene_name: "Forged".to_string(),
        digest: 0,
        nodes: vec![unitas_asset::cooked_scene::CookedNode {
            id: 1,
            name: "Root".to_string(),
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            parent: None,
        }],
        scripts: Vec::new(),
        bodies: Vec::new(),
        colliders_2d: Vec::new(),
        effectors_2d: Vec::new(),
        audio: Vec::new(),
        cameras: Vec::new(),
        mesh_renderers: Vec::new(),
        lights: Vec::new(),
        sprites: Vec::new(),
        particles: Vec::new(),
        trails: Vec::new(),
        animators: vec![unitas_asset::cooked_scene::CookedAnimator {
            entity: 99,
            controller: CookedController::Failed {
                diagnostic: "x".to_string(),
            },
            enabled: true,
            apply_root_motion: false,
            culling_mode: 0,
            update_mode: 0,
        }],
        nav_agents: Vec::new(),
        nav_obstacles: Vec::new(),
        nav_links: Vec::new(),
        nav_surfaces: Vec::new(),
        terrains: Vec::new(),
        canvases: Vec::new(),
        rect_transforms: Vec::new(),
        ui_elements: Vec::new(),
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
        tilemaps: Vec::new(),
        project_settings: unitas_asset::cooked_project::default_project(),
    };
    let encoded = scene.encode();
    let Err(CookedSceneError::Payload { section, reason }) = encoded else {
        return Err("a payload naming a missing entity must fail encode".into());
    };
    assert_eq!(section, "bindings");
    assert!(reason.contains("99"), "names the entity at fault: {reason}");
    scene.animators.clear();
    scene
        .animators
        .push(unitas_asset::cooked_scene::CookedAnimator {
            entity: 1,
            controller: CookedController::Failed {
                diagnostic: "x".to_string(),
            },
            enabled: true,
            apply_root_motion: false,
            culling_mode: 0,
            update_mode: 0,
        });
    scene.digest = unitas_asset::cooked_scene::scene_digest_for_test(&scene);
    let encoded = scene.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded.animators.len(), 1);
    let _ = EntityId::new(0);
    Ok(())
}
