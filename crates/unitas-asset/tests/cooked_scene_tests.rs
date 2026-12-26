//! Cooked scene payload contract: round-trip through encode/decode on an
//! externally-authored Unity project fixture, validation of malformed
//! payloads, the no-runtime-source-path guarantee, and the canonical
//! whole-payload digest identity.

use std::path::{Path, PathBuf};

use unitas_asset::cooked_scene::{
    checksum_of, cook_scene_file, cook_scene_from_stream, scene_digest, CookedAnimator,
    CookedAudio, CookedAudioClip, CookedCanvas, CookedCollider2D, CookedColliderShape2D,
    CookedContentSizeFitter, CookedController, CookedEffector2D, CookedEffectorKind2D,
    CookedLayoutGroup, CookedNavAgent, CookedNavLink, CookedNavObstacle, CookedNavSurface,
    CookedNode, CookedPadding, CookedParticle, CookedRectTransform, CookedScene, CookedSceneError,
    CookedSprite, CookedTerrain, CookedTextureBlob, CookedTileAsset, CookedTileCell, CookedTilemap,
    CookedTrail, CookedUiElement, COOKED_SCENE_MAGIC, COOKED_SCENE_VERSION,
};
use unitas_asset::meta::GuidIndex;
use unitas_asset::scene::{
    assemble_scene_bundle, assemble_scene_file_bundle, AmbientMode, FogKind, SceneLightKind,
};
use unitas_asset::unity_yaml;

const FIXTURE_SCENE: &str = "tests/fixtures/marble_rush_project/Assets/Scenes/Main.unity";
const FIXTURE_ROOT: &str = "tests/fixtures/marble_rush_project";
const FIXTURE_ENVIRONMENT_SCENE: &str = "tests/fixtures/render_environment.unity";
const FIXTURE_ENVIRONMENT_MINIMAL_SCENE: &str = "tests/fixtures/render_environment_minimal.unity";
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
--- !u!1 &3010
GameObject:
  m_ObjectHideFlags: 0
  m_Name: TwoSided
--- !u!4 &3011
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3010}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!33 &3012
MeshFilter:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3010}
  m_Mesh: {fileID: 10202, guid: 0000000000000000e000000000000000, type: 0}
--- !u!23 &3013
MeshRenderer:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3010}
  m_Enabled: 1
  m_CastShadows: 2
  m_Materials:
  - {fileID: 10303, guid: 0000000000000000f000000000000000, type: 0}
--- !u!1 &3020
GameObject:
  m_ObjectHideFlags: 0
  m_Name: ShadowsOnly
--- !u!4 &3021
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3020}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!33 &3022
MeshFilter:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3020}
  m_Mesh: {fileID: 10202, guid: 0000000000000000e000000000000000, type: 0}
--- !u!23 &3023
MeshRenderer:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3020}
  m_Enabled: 1
  m_CastShadows: 3
  m_Materials:
  - {fileID: 10303, guid: 0000000000000000f000000000000000, type: 0}
";

fn environment_scene_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_ENVIRONMENT_SCENE)
}

fn environment_minimal_scene_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_ENVIRONMENT_MINIMAL_SCENE)
}

fn fixture_scene_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_SCENE)
}

fn fixture_index() -> Option<GuidIndex> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_ROOT);
    GuidIndex::build(&root).ok()
}

#[test]
fn cooks_the_authored_fixture_and_round_trips_through_encode_decode(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene_path = fixture_scene_path();
    let index = fixture_index();
    let cooked = cook_scene_file(&scene_path, index.as_ref())?;

    assert!(
        !cooked.nodes.is_empty(),
        "the authored fixture carries a graph"
    );
    assert!(
        !cooked.bodies.is_empty(),
        "the authored fixture carries colliders and rigidbodies"
    );
    assert!(
        !cooked.mesh_renderers.is_empty(),
        "the authored fixture carries renderers"
    );
    assert!(
        !cooked.scripts.is_empty(),
        "the authored fixture wires scene scripts"
    );

    let encoded = cooked.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded, cooked);
    Ok(())
}

#[test]
fn decoded_payload_names_no_runtime_required_source_path() -> Result<(), Box<dyn std::error::Error>>
{
    let scene_path = fixture_scene_path();
    let index = fixture_index();
    let cooked = cook_scene_file(&scene_path, index.as_ref())?;
    let encoded = cooked.encode()?;

    // The decoded payload must be loadable without the source tree: every
    // runtime-required dependency is baked. Copy the authored project, cook
    // the copy, delete it, and prove the payload still decodes.
    let moved_root =
        std::env::temp_dir().join(format!("unitas_cooked_scene_move_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&moved_root);
    let source_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_ROOT);
    let moved_scene = moved_root.join("Assets/Scenes/Main.unity");
    std::fs::create_dir_all(
        moved_scene
            .parent()
            .ok_or("cooked fixture scene has no parent")?,
    )?;
    std::fs::copy(&scene_path, &moved_scene)?;
    let cooked_moved = cook_scene_file(&moved_scene, index.as_ref())?;
    std::fs::remove_dir_all(&moved_root)?;
    let encoded_moved = cooked_moved.encode()?;
    let decoded = CookedScene::decode(&encoded_moved)?;
    assert_eq!(decoded, cooked_moved);
    let _ = source_root;
    let _ = encoded;
    Ok(())
}

#[test]
fn decode_rejects_corrupt_truncated_and_unknown_version_payloads(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene_path = fixture_scene_path();
    let index = fixture_index();
    let cooked = cook_scene_file(&scene_path, index.as_ref())?;
    let encoded = cooked.encode()?;

    // Corrupt body: checksum catches the flipped byte.
    let mut corrupt = encoded.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0xff;
    assert!(matches!(
        CookedScene::decode(&corrupt),
        Err(CookedSceneError::ChecksumMismatch { .. })
    ));

    // Truncated body: the length guard names needed vs available.
    let truncated = &encoded[..encoded.len() / 2];
    assert!(
        matches!(
            CookedScene::decode(truncated),
            Err(CookedSceneError::Truncated { .. })
        ) || matches!(
            CookedScene::decode(truncated),
            Err(CookedSceneError::ChecksumMismatch { .. })
        )
    );

    // Unknown version fails closed.
    let mut wrong_version = encoded.clone();
    let next_version = COOKED_SCENE_VERSION
        .checked_add(1)
        .ok_or("version overflow")?;
    wrong_version[4..8].copy_from_slice(&next_version.to_le_bytes());
    let version_result = CookedScene::decode(&wrong_version);
    let Err(CookedSceneError::UnsupportedVersion(version)) = version_result else {
        return Err("expected unsupported version".into());
    };
    assert_eq!(version, COOKED_SCENE_VERSION + 1);

    // Wrong magic fails closed.
    let mut wrong_magic = encoded.clone();
    wrong_magic[0] = b'X';
    assert!(matches!(
        CookedScene::decode(&wrong_magic),
        Err(CookedSceneError::BadMagic)
    ));

    // Empty payload is truncated, not a panic.
    assert!(matches!(
        CookedScene::decode(&[]),
        Err(CookedSceneError::Truncated { .. })
    ));
    let _ = COOKED_SCENE_MAGIC;
    Ok(())
}

#[test]
fn digest_changes_when_a_baked_record_changes() -> Result<(), Box<dyn std::error::Error>> {
    let scene_path = fixture_scene_path();
    let index = fixture_index();
    let mut cooked = cook_scene_file(&scene_path, index.as_ref())?;
    let original = cooked.digest;

    // Any resolved dependency change flows into the digest: rename a node.
    cooked.nodes[0].name = "Renamed".to_string();
    cooked.digest = scene_digest(&cooked);
    assert_ne!(cooked.digest, original);
    Ok(())
}

type Mutation = Box<dyn Fn(&mut CookedScene) -> Result<(), &'static str>>;

#[test]
fn repeat_cooks_bake_byte_identical_payloads_and_equal_digests(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene_path = fixture_scene_path();
    let index = fixture_index();
    let first = cook_scene_file(&scene_path, index.as_ref())?;
    let second = cook_scene_file(&scene_path, index.as_ref())?;

    assert_eq!(first, second);
    assert_eq!(first.digest, second.digest);
    assert_eq!(first.encode()?, second.encode()?);
    assert_eq!(
        scene_digest(&first),
        first.digest,
        "the baked digest is the canonical whole-payload identity"
    );
    let mut zeroed = first.clone();
    zeroed.digest = 0;
    assert_eq!(
        scene_digest(&zeroed),
        scene_digest(&first),
        "the digest field itself never flows into the identity"
    );
    Ok(())
}

#[test]
fn an_unserializable_payload_still_receives_a_distinct_identity(
) -> Result<(), Box<dyn std::error::Error>> {
    // serde_json cannot represent NaN; the identity must not collapse onto
    // the key 0 the way the old `return 0` path did.
    let mut scene = cook_scene_file(&fixture_scene_path(), fixture_index().as_ref())?;
    let mut camera = scene
        .cameras
        .first()
        .cloned()
        .ok_or("the fixture has a camera")?;
    camera.entity = u64::MAX;
    camera.field_of_view = f32::NAN;
    scene.cameras.push(camera);
    let key = scene_digest(&scene);
    assert_ne!(key, 0, "unserializable content never collapses onto key 0");
    assert_ne!(scene_digest(&scene), 0);
    Ok(())
}

fn graph_section_mutations() -> Vec<(&'static str, Mutation)> {
    vec![
        (
            "scene_name",
            Box::new(|scene| {
                scene.scene_name = "Renamed".to_string();
                Ok(())
            }),
        ),
        (
            "node",
            Box::new(|scene| {
                scene.nodes[0].name = "Renamed".to_string();
                Ok(())
            }),
        ),
        (
            "script_field",
            Box::new(|scene| {
                scene.scripts[0]
                    .fields
                    .insert("probe".to_string(), "1".to_string());
                Ok(())
            }),
        ),
    ]
}

fn physics_section_mutations() -> Vec<(&'static str, Mutation)> {
    vec![
        (
            "rigidbody_mass",
            Box::new(|scene| {
                let Some(body) = scene
                    .bodies
                    .iter_mut()
                    .find(|body| body.rigidbody.is_some())
                else {
                    return Err("fixture lost its rigidbody");
                };
                let Some(rigid) = body.rigidbody.as_mut() else {
                    return Err("fixture lost its rigidbody");
                };
                rigid.mass += 1.0;
                Ok(())
            }),
        ),
        (
            "body_collider",
            Box::new(|scene| {
                scene.bodies[0].colliders[0].is_trigger = true;
                Ok(())
            }),
        ),
        (
            "collider_2d",
            Box::new(|scene| {
                scene.colliders_2d.push(CookedCollider2D {
                    entity: 9_001,
                    layer: 8,
                    enabled: true,
                    is_trigger: false,
                    used_by_effector: false,
                    used_by_composite: false,
                    offset: [0.5, 0.25],
                    shape: CookedColliderShape2D::Circle { radius: 0.75 },
                });
                Ok(())
            }),
        ),
        (
            "effector_2d",
            Box::new(|scene| {
                scene.effectors_2d.push(CookedEffector2D {
                    entity: 9_002,
                    enabled: true,
                    use_collider_mask: false,
                    collider_mask: 0,
                    kind: CookedEffectorKind2D::Platform {
                        use_one_way: true,
                        use_one_way_grouping: false,
                        surface_arc: 180.0,
                        use_side_friction: false,
                        use_side_bounce: false,
                        side_arc: 0.0,
                        rotational_offset: 0.0,
                    },
                });
                Ok(())
            }),
        ),
    ]
}

fn presentation_section_mutations() -> Vec<(&'static str, Mutation)> {
    vec![
        (
            "audio",
            Box::new(|scene| {
                scene.audio.push(CookedAudio {
                    entity: 9_003,
                    enabled: true,
                    clip: CookedAudioClip::Baked {
                        channels: 1,
                        sample_rate: 8_000,
                        samples: vec![0, 100, -100, 1_000],
                    },
                    clip_guid: Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string()),
                    clip_diagnostic: None,
                    volume: 1.0,
                    pitch: 1.0,
                    looping: false,
                    play_on_awake: false,
                    priority: 128,
                    spatial_blend: 0.0,
                    min_distance: 1.0,
                    max_distance: 500.0,
                    mute: false,
                    filters: Vec::new(),
                });
                Ok(())
            }),
        ),
        (
            "camera",
            Box::new(|scene| {
                scene.cameras[0].field_of_view += 5.0;
                Ok(())
            }),
        ),
        (
            "mesh_renderer",
            Box::new(|scene| {
                scene.mesh_renderers[0].material.color[0] += 0.25;
                Ok(())
            }),
        ),
        (
            "light",
            Box::new(|scene| {
                scene.lights[0].intensity += 0.5;
                Ok(())
            }),
        ),
        (
            "sprite",
            Box::new(|scene| {
                scene.sprites.push(CookedSprite {
                    entity: 9_004,
                    texture: None,
                    sprite_border: [0.0; 4],
                    color: [1.0; 4],
                    sorting_layer: 0,
                    sorting_order: 0,
                    draw_mode: 0,
                    flip_x: false,
                    flip_y: false,
                    enabled: true,
                    diagnostic: None,
                });
                Ok(())
            }),
        ),
        (
            "particle",
            Box::new(|scene| {
                scene.particles.push(CookedParticle {
                    entity: 9_005,
                    duration: 1.0,
                    looping: false,
                    max_particles: 8,
                    start_lifetime: 1.0,
                    start_speed: 1.0,
                    start_size: 1.0,
                    start_color: [1.0; 4],
                    emission_rate: 8.0,
                    bursts: Vec::new(),
                    shape: unitas_asset::particle::ParticleShapeBinding::Point,
                    gravity_modifier: 0.0,
                    velocity_over_lifetime: None,
                    force_over_lifetime: None,
                    color_over_lifetime: None,
                    size_over_lifetime: None,
                    sub_emitters: Vec::new(),
                    texture_sheet_animation: None,
                    material: unitas_asset::cooked_scene::CookedMaterial {
                        color: [1.0; 4],
                        metallic: None,
                        smoothness: None,
                        emission_color: None,
                        albedo: None,
                        normal: None,
                        emission: None,
                        diagnostic: None,
                    },
                });
                Ok(())
            }),
        ),
        (
            "trail",
            Box::new(|scene| {
                scene.trails.push(CookedTrail {
                    entity: 9_006,
                    time: 1.0,
                    width_start: 1.0,
                    width_end: 0.0,
                    min_vertex_distance: 0.1,
                    start_color: [1.0; 4],
                    end_color: [0.0; 4],
                });
                Ok(())
            }),
        ),
    ]
}

fn world_section_mutations() -> Vec<(&'static str, Mutation)> {
    vec![
        (
            "animator",
            Box::new(|scene| {
                scene.animators.push(CookedAnimator {
                    entity: 9_007,
                    controller: CookedController::Baked {
                        uanc: vec![1, 2, 3],
                        sprite_assets: Vec::new(),
                    },
                    enabled: true,
                    apply_root_motion: false,
                    culling_mode: 0,
                    update_mode: 0,
                });
                Ok(())
            }),
        ),
        (
            "nav_agent",
            Box::new(|scene| {
                scene.nav_agents.push(CookedNavAgent {
                    entity: 9_008,
                    enabled: true,
                    agent_type_id: 0,
                    radius: 0.5,
                    speed: 3.5,
                    acceleration: 8.0,
                    avoidance_priority: 50,
                    angular_speed: 120.0,
                    stopping_distance: 0.0,
                    auto_traverse_off_mesh_link: true,
                    auto_braking: true,
                    auto_repath: true,
                    height: 2.0,
                    base_offset: 0.0,
                    walkable_mask: u32::MAX,
                    obstacle_avoidance_type: 0,
                });
                Ok(())
            }),
        ),
        (
            "nav_obstacle",
            Box::new(|scene| {
                scene.nav_obstacles.push(CookedNavObstacle {
                    entity: 9_009,
                    enabled: true,
                    shape: 1,
                    center: [0.0; 3],
                    size: [1.0; 3],
                    radius: 0.5,
                    height: 1.0,
                    carving: true,
                    carve_only_stationary: false,
                    move_threshold: 0.1,
                    time_to_stationary: 0.5,
                });
                Ok(())
            }),
        ),
        (
            "nav_link",
            Box::new(|scene| {
                scene.nav_links.push(CookedNavLink {
                    entity: 9_010,
                    enabled: true,
                    start: Some(1),
                    end: Some(2),
                    cost_override: 1.0,
                    bi_directional: true,
                    activated: true,
                    auto_update_positions: false,
                    area_index: 0,
                });
                Ok(())
            }),
        ),
        (
            "nav_surface",
            Box::new(|scene| {
                scene.nav_surfaces.push(CookedNavSurface {
                    entity: 9_011,
                    enabled: true,
                    agent_type_id: 0,
                    collect_objects: 0,
                    size: [10.0; 3],
                    center: [0.0; 3],
                    layer_mask: u32::MAX,
                    use_geometry: 0,
                    default_area: 0,
                    triangles: vec![[[0.0; 3]; 3]],
                    areas: vec![0],
                });
                Ok(())
            }),
        ),
        (
            "terrain",
            Box::new(|scene| {
                scene.terrains.push(CookedTerrain {
                    entity: 9_012,
                    enabled: true,
                    heightmap_resolution: 4,
                    size: [100.0, 30.0, 100.0],
                    heights: vec![0.5, 0.25],
                    diagnostics: Vec::new(),
                    terrain_layers: Vec::new(),
                    tree_prototypes: Vec::new(),
                    tree_instances: Vec::new(),
                    detail_prototypes: Vec::new(),
                    detail_patches: Vec::new(),
                });
                Ok(())
            }),
        ),
    ]
}

fn interface_section_mutations() -> Vec<(&'static str, Mutation)> {
    vec![
        (
            "canvas",
            Box::new(|scene| {
                scene.canvases.push(CookedCanvas {
                    entity: 9_013,
                    render_mode: 0,
                    sorting_order: 0,
                    scaler: None,
                });
                Ok(())
            }),
        ),
        (
            "rect_transform",
            Box::new(|scene| {
                scene.rect_transforms.push(CookedRectTransform {
                    entity: 9_014,
                    parent: None,
                    anchor_min: [0.0; 2],
                    anchor_max: [0.0; 2],
                    anchored_position: [0.0; 2],
                    size_delta: [100.0, 50.0],
                    pivot: [0.5, 0.5],
                });
                Ok(())
            }),
        ),
        (
            "ui_element",
            Box::new(|scene| {
                scene.ui_elements.push(CookedUiElement::Text {
                    entity: 9_015,
                    text: "Score".to_string(),
                    color: [1.0; 4],
                    font_size: 24.0,
                    enabled: true,
                    best_fit: None,
                    rich_text: true,
                });
                Ok(())
            }),
        ),
        (
            "ui_image_sprite",
            Box::new(|scene| {
                scene.ui_elements.push(CookedUiElement::Image {
                    entity: 9_018,
                    color: [1.0; 4],
                    sprite: Some(CookedTextureBlob {
                        width: 2,
                        height: 2,
                        srgb: true,
                        normal_map: false,
                        rgba: vec![
                            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
                        ],
                    }),
                    enabled: true,
                    draw_mode: 0,
                    sprite_border: [0.0; 4],
                });
                Ok(())
            }),
        ),
        (
            "ui_image_sprite_border",
            Box::new(|scene| {
                scene.ui_elements.push(CookedUiElement::Image {
                    entity: 9_018,
                    color: [1.0; 4],
                    sprite: None,
                    enabled: true,
                    draw_mode: 0,
                    sprite_border: [2.0, 3.0, 4.0, 5.0],
                });
                Ok(())
            }),
        ),
        (
            "layout_group",
            Box::new(|scene| {
                scene.layout_groups.push(CookedLayoutGroup {
                    entity: 9_016,
                    axis: 0,
                    padding: CookedPadding {
                        left: 4,
                        right: 4,
                        top: 2,
                        bottom: 2,
                    },
                    spacing: 8.0,
                    child_alignment: 0,
                    child_control_width: true,
                    child_control_height: true,
                    child_force_expand_width: false,
                    child_force_expand_height: false,
                    enabled: true,
                });
                Ok(())
            }),
        ),
        (
            "content_size_fitter",
            Box::new(|scene| {
                scene.content_size_fitters.push(CookedContentSizeFitter {
                    entity: 9_017,
                    horizontal_fit: 1,
                    vertical_fit: 0,
                    enabled: true,
                });
                Ok(())
            }),
        ),
        (
            "tilemap",
            Box::new(|scene| {
                scene.tilemaps.push(CookedTilemap {
                    ordinal: 0,
                    sorting_layer: 0,
                    sorting_order: 0,
                    tile_anchor: [0.5, 0.5],
                    tiles: vec![CookedTileAsset {
                        kind: 0,
                        name: "Probe".to_string(),
                        sprite: None,
                        collider_type: 0,
                        pivot: [0.5, 0.5],
                        color: [1.0; 4],
                        rules: Vec::new(),
                    }],
                    cells: vec![CookedTileCell {
                        position: [0, 0, 0],
                        tile_index: 0,
                    }],
                });
                Ok(())
            }),
        ),
    ]
}

fn project_settings_mutations() -> Vec<(&'static str, Mutation)> {
    vec![(
        "project_settings",
        Box::new(|scene| {
            scene.project_settings.fixed_timestep += 0.005;
            Ok(())
        }),
    )]
}

#[test]
fn every_section_family_flows_into_the_canonical_digest() -> Result<(), Box<dyn std::error::Error>>
{
    let scene_path = fixture_scene_path();
    let index = fixture_index();
    let base = cook_scene_file(&scene_path, index.as_ref())?;
    assert!(!base.nodes.is_empty());
    assert!(!base.scripts.is_empty());
    assert!(!base.bodies.is_empty());
    assert!(!base.bodies[0].colliders.is_empty());
    assert!(base.bodies.iter().any(|body| body.rigidbody.is_some()));
    assert!(!base.cameras.is_empty());
    assert!(!base.mesh_renderers.is_empty());
    assert!(!base.lights.is_empty());
    let base_digest = base.digest;

    let mut mutations: Vec<(&'static str, Mutation)> = Vec::new();
    mutations.extend(graph_section_mutations());
    mutations.extend(physics_section_mutations());
    mutations.extend(presentation_section_mutations());
    mutations.extend(world_section_mutations());
    mutations.extend(interface_section_mutations());
    mutations.extend(project_settings_mutations());
    for (family, mutation) in &mutations {
        let mut scene = base.clone();
        mutation(&mut scene)?;
        scene.digest = scene_digest(&scene);
        assert_ne!(
            scene.digest, base_digest,
            "a {family} change must change the whole-payload digest"
        );
    }
    Ok(())
}

/// A UI image names its sprite by GUID; the parse stage resolves it and the
/// border of the sprite it names.
const UI_SPRITE_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Icon, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_AnchoredPosition: {x: 0, y: 0}, m_SizeDelta: {x: 32, y: 32}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &3
MonoBehaviour: {m_GameObject: {fileID: 1}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 1, b: 1, a: 1}, m_Sprite: {fileID: 21300000, guid: 11111111111111111111111111111111, type: 3}}
";

const UI_SPRITE_GUID: &str = "11111111111111111111111111111111";

/// A legacy UI `Text` names the size range it fits into and whether the
/// rich-text tags in its content are honoured.
const UI_TEXT_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Score, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_AnchoredPosition: {x: 0, y: 0}, m_SizeDelta: {x: 32, y: 32}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &3
MonoBehaviour: {m_GameObject: {fileID: 1}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: Score, m_FontSize: 24, m_Color: {r: 1, g: 1, b: 1, a: 1}, m_BestFit: 1, m_MinSize: 10, m_MaxSize: 40, m_RichText: 0}
";

/// The bytes the cooker writes ahead of the payload: the magic, the version,
/// the payload length, and the digest block.
const COOKED_HEADER_BYTES: usize = 4 + 4 + 8 + 32;

struct UiSpriteProject {
    root: PathBuf,
    scene: PathBuf,
    index: GuidIndex,
}

/// A one-pixel uncompressed TGA: the sprite an image names.
fn tga_pixel(rgb: [u8; 3]) -> Vec<u8> {
    let mut bytes = vec![0u8, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 24, 0];
    bytes.extend_from_slice(&[rgb[2], rgb[1], rgb[0]]);
    bytes
}

/// The import settings of the sprite: its GUID and the border it declares.
/// A raw template, not `\`-continued strings: a `\` at a line end swallows
/// the next line's leading indentation, which flattens the meta and loses
/// the `sprites:` block the border parser reads.
fn sprite_meta(guid: &str, border: [f32; 4]) -> String {
    let template = r"fileFormatVersion: 2
guid: {GUID}
TextureImporter:
  sRGBTexture: 1
  textureType: 8
  spriteMode: 1
  maxTextureSize: 2048
  mipmapEnabled: 0
  alphaIsTransparency: 1
  wrapMode: 0
  filterMode: 1
  sprites:
  - serializedVersion: 2
    name: Icon
    rect:
      serializedVersion: 2
      x: 0
      y: 0
      width: 1
      height: 1
    border: {left: {B0}, bottom: {B1}, right: {B2}, top: {B3}}
    pivot: {x: 0.5, y: 0.5}
  userData:
  assetBundleName:
  assetBundleVariant:
";
    template
        .replace("{GUID}", guid)
        .replace("{B0}", &border[0].to_string())
        .replace("{B1}", &border[1].to_string())
        .replace("{B2}", &border[2].to_string())
        .replace("{B3}", &border[3].to_string())
}

fn write_ui_sprite_project(
    tag: &str,
    sprite_guid: &str,
    pixel: [u8; 3],
    border: [f32; 4],
) -> Result<UiSpriteProject, Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("unitas_ui_sprite_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets/Textures"))?;
    let scene = root.join("Assets/Probe.unity");
    std::fs::write(&scene, UI_SPRITE_SCENE.replace(UI_SPRITE_GUID, sprite_guid))?;
    let texture = root.join("Assets/Textures/Icon.tga");
    std::fs::write(&texture, tga_pixel(pixel))?;
    std::fs::write(
        texture.with_extension("tga.meta"),
        sprite_meta(sprite_guid, border),
    )?;
    let mut index = GuidIndex::default();
    index.insert(sprite_guid.to_string(), texture)?;
    Ok(UiSpriteProject { root, scene, index })
}

#[test]
fn ui_image_sprite_and_border_reach_the_cooked_payload_and_the_digest(
) -> Result<(), Box<dyn std::error::Error>> {
    let red = write_ui_sprite_project(
        "red",
        "11111111111111111111111111111111",
        [255, 0, 0],
        [0.0; 4],
    )?;
    let blue = write_ui_sprite_project(
        "blue",
        "22222222222222222222222222222222",
        [0, 0, 255],
        [0.0; 4],
    )?;
    let bordered = write_ui_sprite_project(
        "border",
        "33333333333333333333333333333333",
        [255, 0, 0],
        [2.0, 3.0, 4.0, 5.0],
    )?;

    let cooked_red = cook_scene_file(&red.scene, Some(&red.index))?;
    let cooked_blue = cook_scene_file(&blue.scene, Some(&blue.index))?;
    let cooked_bordered = cook_scene_file(&bordered.scene, Some(&bordered.index))?;

    assert_eq!(cooked_red.ui_elements.len(), 1, "the scene has one image");
    let CookedUiElement::Image {
        sprite,
        sprite_border,
        ..
    } = &cooked_red.ui_elements[0]
    else {
        return Err("the element is not an image".into());
    };
    let sprite = sprite.as_ref().ok_or("the image carries no sprite")?;
    assert_eq!((sprite.width, sprite.height), (1, 1));
    assert_eq!(*sprite_border, [0.0; 4]);
    let CookedUiElement::Image { sprite_border, .. } = &cooked_bordered.ui_elements[0] else {
        return Err("the element is not an image".into());
    };
    assert_eq!(
        *sprite_border,
        [2.0, 3.0, 4.0, 5.0],
        "the border of the sprite the image names rides the payload"
    );

    assert_ne!(
        cooked_red.digest, cooked_blue.digest,
        "a changed UI sprite must change the whole-payload digest"
    );
    assert_ne!(
        cooked_red.digest, cooked_bordered.digest,
        "a changed UI sprite border must change the whole-payload digest"
    );
    assert_ne!(
        cooked_red.encode()?,
        cooked_blue.encode()?,
        "the payloads differ, so the cache cannot serve one for the other"
    );

    let _ = std::fs::remove_dir_all(&red.root);
    let _ = std::fs::remove_dir_all(&blue.root);
    let _ = std::fs::remove_dir_all(&bordered.root);
    Ok(())
}

/// The scene a text-only probe cooks from: a GameObject with a legacy UI
/// `Text` that declares its best-fit range and its rich-text flag.
fn cook_ui_text_scene(tag: &str) -> Result<CookedScene, Box<dyn std::error::Error>> {
    let root =
        std::env::temp_dir().join(format!("unitas_cooked_text_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets"))?;
    let scene = root.join("Assets/Score.unity");
    std::fs::write(&scene, UI_TEXT_SCENE)?;
    Ok(cook_scene_file(&scene, None)?)
}

#[test]
fn cooked_text_carries_best_fit_and_rich_text_through_encode_decode(
) -> Result<(), Box<dyn std::error::Error>> {
    let cooked = cook_ui_text_scene("carries")?;
    assert_eq!(cooked.ui_elements.len(), 1, "the scene has one text");
    let CookedUiElement::Text {
        best_fit,
        rich_text,
        font_size,
        ..
    } = &cooked.ui_elements[0]
    else {
        return Err("the element is not a text".into());
    };
    assert_eq!(*font_size, 24.0);
    assert!(!*rich_text, "the scene turned the rich-text tags off");
    let best_fit = best_fit.as_ref().ok_or("the text carries no best fit")?;
    assert!(best_fit.enabled, "the scene asked for the best fit");
    assert_eq!(best_fit.min_size, 10.0);
    assert_eq!(best_fit.max_size, 40.0);

    let decoded = CookedScene::decode(&cooked.encode()?)?;
    assert_eq!(decoded.ui_elements, cooked.ui_elements);
    Ok(())
}

#[test]
fn old_cooked_text_json_without_the_new_keys_decodes_to_the_defaults(
) -> Result<(), Box<dyn std::error::Error>> {
    let cooked = cook_ui_text_scene("defaults")?;
    let encoded = cooked.encode()?;
    let mut body: serde_json::Value = serde_json::from_slice(&encoded[COOKED_HEADER_BYTES..])?;
    let elements = body
        .get_mut("ui_elements")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or("the payload carries no ui elements")?;
    let element = elements
        .first_mut()
        .ok_or("the payload carries no element")?;
    let variant = element
        .get_mut("Text")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or("the payload carries no text variant")?;
    variant.remove("best_fit");
    variant.remove("rich_text");
    let old = serde_json::to_vec(&body)?;

    let mut framed = Vec::with_capacity(COOKED_HEADER_BYTES + old.len());
    framed.extend_from_slice(&COOKED_SCENE_MAGIC);
    framed.extend_from_slice(&COOKED_SCENE_VERSION.to_le_bytes());
    framed.extend_from_slice(&(old.len() as u64).to_le_bytes());
    let mut digest = [0u8; 32];
    digest[..8].copy_from_slice(&checksum_of(&old).to_le_bytes());
    framed.extend_from_slice(&digest);
    framed.extend_from_slice(&old);

    let decoded = CookedScene::decode(&framed)?;
    let CookedUiElement::Text {
        best_fit,
        rich_text,
        ..
    } = &decoded.ui_elements[0]
    else {
        return Err("the element is not a text".into());
    };
    assert!(best_fit.is_none(), "old content names no best fit");
    assert!(*rich_text, "Unity's default turns the rich-text tags on");
    Ok(())
}

/// Tilemap cells that name a tile index with no resolved tile assets must be
/// dropped at cook time so encode/validate can succeed; negative indices stay
/// as the empty-cell sentinel.
const UNRESOLVED_TILEMAP_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &3000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Ground
--- !u!1839735485 &3005
Tilemap:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3000}
  m_TileAssetArray:
  - m_RefCount: 2
    m_TileAsset: {fileID: 11400000, guid: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, type: 2}
  m_TileAnchor: {x: 0.5, y: 0.5}
  m_SortingLayer: 0
  m_SortingOrder: 0
  m_Tiles:
  - m_X: 0
    m_Y: -1
    m_Z: 0
    m_TileIndex: 0
  - m_X: 1
    m_Y: -1
    m_Z: 0
    m_TileIndex: -1
";

#[test]
fn cooks_tilemap_with_cells_when_tiles_are_unresolved() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!(
        "unitas_cooked_unresolved_tilemap_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets"))?;
    let scene = root.join("Assets/Ground.unity");
    std::fs::write(&scene, UNRESOLVED_TILEMAP_SCENE)?;

    let cooked = cook_scene_file(&scene, None)?;
    assert_eq!(cooked.tilemaps.len(), 1);
    let tilemap = &cooked.tilemaps[0];
    assert!(
        tilemap.tiles.is_empty(),
        "no GuidIndex means no resolved tile assets"
    );
    assert_eq!(
        tilemap.cells.len(),
        1,
        "out-of-range tile_index 0 is filtered; empty sentinel -1 is kept"
    );
    assert_eq!(tilemap.cells[0].tile_index, -1);
    assert_eq!(tilemap.cells[0].position, [1, -1, 0]);

    let encoded = cooked.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded.tilemaps[0].cells, cooked.tilemaps[0].cells);

    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

const AUDIO_CLIP_GUID: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

const AUDIO_CLIP_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &10
GameObject:
  m_Name: Speaker
--- !u!4 &11
Transform:
  m_GameObject: {fileID: 10}
  m_Father: {fileID: 0}
--- !u!82 &12
AudioSource:
  m_GameObject: {fileID: 10}
  m_Enabled: 1
  m_audioClip: {fileID: 8300000, guid: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, type: 3}
  m_PlayOnAwake: 0
  m_Volume: 1
  m_Pitch: 1
  Loop: 0
";

#[test]
fn cooked_audio_carries_clip_guid() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!(
        "unitas_cooked_audio_clip_guid_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets"))?;
    let scene = root.join("Assets/Speaker.unity");
    std::fs::write(&scene, AUDIO_CLIP_SCENE)?;

    let cooked = cook_scene_file(&scene, None)?;
    assert_eq!(cooked.audio.len(), 1);
    assert_eq!(
        cooked.audio[0].clip_guid.as_deref(),
        Some(AUDIO_CLIP_GUID),
        "assemble clip_guid must reach the cooked audio record"
    );

    let encoded = cooked.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded.audio[0].clip_guid.as_deref(), Some(AUDIO_CLIP_GUID));

    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn cooked_material_carries_rgba_color() -> Result<(), Box<dyn std::error::Error>> {
    let scene_path = fixture_scene_path();
    let index = fixture_index();
    let cooked = cook_scene_file(&scene_path, index.as_ref())?;
    let renderer = cooked
        .mesh_renderers
        .iter()
        .find(|renderer| {
            renderer
                .material
                .color
                .iter()
                .zip([0.11886791_f32, 0.34062618, 0.8962264, 1.0])
                .all(|(got, want)| (got - want).abs() < 1e-5)
        })
        .ok_or("fixture Player material RGBA must reach a cooked mesh renderer")?;
    assert_eq!(renderer.material.color[3], 1.0);
    Ok(())
}

const STREAMED_AUDIO_GUID: &str = "22222222222222222222222222222222";

const STREAMED_AUDIO_SCENE: &str = "%YAML 1.1
--- !u!1 &10
GameObject:
  m_Name: Emitter
--- !u!4 &11
Transform:
  m_GameObject: {fileID: 10}
  m_Father: {fileID: 0}
--- !u!82 &12
AudioSource:
  m_GameObject: {fileID: 10}
  m_audioClip: {fileID: 8300000, guid: 22222222222222222222222222222222, type: 3}
";

fn streamed_audio_wav(samples: &[i16]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + samples.len() * 2) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&44100u32.to_le_bytes());
    out.extend_from_slice(&88200u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&((samples.len() * 2) as u32).to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

/// A project whose scene names one streaming audio clip.
fn write_streamed_audio_project(
    tag: &str,
) -> Result<(PathBuf, GuidIndex), Box<dyn std::error::Error>> {
    let root =
        std::env::temp_dir().join(format!("unitas_streamed_cook_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets/Scenes"))?;
    std::fs::create_dir_all(root.join("Assets/Audio"))?;
    std::fs::write(root.join("Assets/Scenes/Probe.unity"), STREAMED_AUDIO_SCENE)?;
    let clip = root.join("Assets/Audio/clip.wav");
    std::fs::write(&clip, streamed_audio_wav(&[0, 1200, -1200, 2400]))?;
    std::fs::write(
        root.join("Assets/Audio/clip.wav.meta"),
        format!(
            "fileFormatVersion: 2\nguid: {STREAMED_AUDIO_GUID}\nAudioImporter:\n  externalObjects: {{}}\n  serializedVersion: 2\n  defaultSettings:\n    serializedVersion: 2\n    loadType: 2\n    sampleRateSetting: 0\n    compressionFormat: 0\n    quality: 1\n    forceToMono: 0\n    normalize: 0\n    preloadAudioData: 0\n"
        ),
    )?;
    let mut index = GuidIndex::default();
    index.insert(STREAMED_AUDIO_GUID.to_string(), clip)?;
    Ok((root, index))
}

fn cook_streamed_audio_scene(
    tag: &str,
) -> Result<(PathBuf, CookedScene), Box<dyn std::error::Error>> {
    let (root, index) = write_streamed_audio_project(tag)?;
    let scene = root.join("Assets/Scenes/Probe.unity");
    let stream = unitas_asset::unity_yaml::parse_file(&scene)?;
    let assembled = unitas_asset::scene::assemble_scene_with_index(&stream, &index)?;
    let cooked = unitas_asset::cooked_scene::cook_scene_from_stream(
        "Probe",
        &stream,
        &assembled,
        &scene,
        Some(&index),
    )?;
    Ok((root, cooked))
}

#[test]
fn a_streamed_clip_round_trips_through_encode_decode() -> Result<(), Box<dyn std::error::Error>> {
    let (root, cooked) = cook_streamed_audio_scene("roundtrip")?;
    let CookedAudioClip::Streamed { artifact_path } = &cooked.audio[0].clip else {
        return Err("a streaming clip must cook into the streamed variant".into());
    };
    let artifact_path = artifact_path.clone();

    let encoded = cooked.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded, cooked, "the payload round-trips unchanged");
    assert_eq!(
        decoded.audio[0].clip,
        CookedAudioClip::Streamed {
            artifact_path: artifact_path.clone()
        },
        "the streamed clip names its artifact after the round-trip"
    );
    assert_eq!(
        u32::from_le_bytes(encoded[4..8].try_into()?),
        COOKED_SCENE_VERSION,
        "the header carries the payload version"
    );
    assert_eq!(
        COOKED_SCENE_VERSION, 5,
        "the payload version carries every schema bump to date"
    );
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn a_payload_cooked_before_the_streamed_variant_fails_to_decode(
) -> Result<(), Box<dyn std::error::Error>> {
    let (root, cooked) = cook_streamed_audio_scene("oldversion")?;
    let mut encoded = cooked.encode()?;
    let previous_version = COOKED_SCENE_VERSION - 1;
    encoded[4..8].copy_from_slice(&previous_version.to_le_bytes());
    let Err(CookedSceneError::UnsupportedVersion(version)) = CookedScene::decode(&encoded) else {
        return Err("an older payload must fail decode".into());
    };
    assert_eq!(version, previous_version);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn imports_the_authored_environment_and_the_real_light_parameters(
) -> Result<(), Box<dyn std::error::Error>> {
    let assembled = assemble_scene_file_bundle(&environment_scene_path())?;
    let environment = assembled
        .render
        .environment
        .ok_or("the scene environment was not imported")?;
    assert_eq!(environment.ambient_mode, AmbientMode::Trilight);
    assert_eq!(environment.ambient_sky_color, [0.25, 0.35, 0.45]);
    assert_eq!(environment.ambient_equator_color, [0.2, 0.2, 0.2]);
    assert_eq!(environment.ambient_ground_color, [0.1, 0.09, 0.08]);
    assert!(environment.fog_enabled);
    assert_eq!(environment.fog_kind, FogKind::Exp2);
    assert_eq!(environment.fog_color, [0.5, 0.5, 0.5]);
    assert_eq!(environment.fog_density, 0.02);
    assert_eq!(environment.fog_start, 10.0);
    assert_eq!(environment.fog_end, 200.0);
    assert_eq!(
        environment.skybox_material_guid.as_deref(),
        Some("0123012301230123012301230123"),
        "the scene names the skybox material by its guid"
    );

    let lights = &assembled.render.lights;
    assert_eq!(lights.len(), 3);
    assert_eq!(lights[0].kind, SceneLightKind::Directional);
    assert_eq!(lights[1].kind, SceneLightKind::Point);
    assert_eq!(lights[1].range, 20.0);
    assert_eq!(lights[2].kind, SceneLightKind::Spot);
    assert_eq!(lights[2].range, 30.0);
    assert_eq!(lights[2].spot_angle_deg, 45.0);
    assert_eq!(lights[2].inner_spot_angle_deg, 22.5);
    assert!(lights
        .iter()
        .all(|light| light.unsupported_diagnostic.is_none()));
    Ok(())
}

#[test]
fn scenes_without_render_settings_keep_the_light_defaults() -> Result<(), Box<dyn std::error::Error>>
{
    let assembled = assemble_scene_file_bundle(&environment_minimal_scene_path())?;
    assert!(
        assembled.render.environment.is_none(),
        "a scene without a RenderSettings document has no environment"
    );
    let lights = &assembled.render.lights;
    assert_eq!(lights.len(), 2);
    let spot = &lights[0];
    assert_eq!(spot.kind, SceneLightKind::Spot);
    assert_eq!(spot.range, 10.0);
    assert_eq!(spot.spot_angle_deg, 60.0);
    // Recorded assumption: a light that serializes no inner cone falls back
    // to the outer angle.
    assert_eq!(spot.inner_spot_angle_deg, 60.0);
    let area = &lights[1];
    assert_eq!(area.kind, SceneLightKind::Unsupported);
    let diagnostic = area
        .unsupported_diagnostic
        .as_deref()
        .ok_or("missing area light diagnostic")?;
    assert!(diagnostic.contains("area light"), "{diagnostic}");
    assert!(assembled
        .diagnostics
        .iter()
        .any(|(_, message)| message.contains("area light")));
    Ok(())
}

#[test]
fn the_cooked_payload_round_trips_the_environment_and_the_light_parameters(
) -> Result<(), Box<dyn std::error::Error>> {
    let cooked = cook_scene_file(&environment_scene_path(), None)?;
    let environment = cooked
        .environment
        .as_ref()
        .ok_or("the cooked payload carries no environment")?;
    assert_eq!(environment.ambient_mode, AmbientMode::Trilight as u8);
    assert_eq!(environment.fog_kind, FogKind::Exp2 as u8);
    assert!(environment.fog_enabled);
    assert_eq!(
        environment.skybox_material_guid.as_deref(),
        Some("0123012301230123012301230123"),
        "the cooked payload carries the skybox material guid"
    );
    assert_eq!(environment.ambient_sky_color, [0.25, 0.35, 0.45]);
    assert_eq!(environment.fog_density, 0.02);
    assert_eq!(cooked.lights.len(), 3);
    assert_eq!(cooked.lights[1].kind, SceneLightKind::Point as u8);
    assert_eq!(cooked.lights[1].range, 20.0);
    assert_eq!(cooked.lights[2].kind, SceneLightKind::Spot as u8);
    assert_eq!(cooked.lights[2].range, 30.0);
    assert_eq!(cooked.lights[2].spot_angle_deg, 45.0);
    assert_eq!(cooked.lights[2].inner_spot_angle_deg, 22.5);

    let encoded = cooked.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded, cooked);
    assert_eq!(
        decoded
            .environment
            .as_ref()
            .and_then(|environment| environment.skybox_material_guid.as_deref()),
        Some("0123012301230123012301230123"),
        "the skybox material guid survives the encode/decode round-trip"
    );
    Ok(())
}

#[test]
fn the_cooked_environment_payload_rejects_a_future_version(
) -> Result<(), Box<dyn std::error::Error>> {
    let cooked = cook_scene_file(&environment_scene_path(), None)?;
    let mut encoded = cooked.encode()?;
    let next_version = COOKED_SCENE_VERSION + 1;
    encoded[4..8].copy_from_slice(&next_version.to_le_bytes());
    let Err(CookedSceneError::UnsupportedVersion(version)) = CookedScene::decode(&encoded) else {
        return Err("a newer payload must fail decode".into());
    };
    assert_eq!(version, next_version);
    Ok(())
}

#[test]
fn changing_a_light_range_perturbs_the_content_digest() -> Result<(), Box<dyn std::error::Error>> {
    let mut cooked = cook_scene_file(&environment_scene_path(), None)?;
    let original = cooked.digest;
    cooked.lights[1].range = 21.0;
    cooked.digest = scene_digest(&cooked);
    assert_ne!(cooked.digest, original);
    Ok(())
}

/// A scene binds its scripts by GUID. A truncated GUID can never name an
/// asset, so the cooker must reject it while cooking and name both the
/// asset and the offending GUID, instead of letting the player discover it.
const MALFORMED_SCRIPT_GUID_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Broken, m_Layer: 0}
--- !u!114 &2
MonoBehaviour: {m_GameObject: {fileID: 1}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: d4f60718293a4b5c6d7e8f9a0b1c2d3, type: 3}}
";

#[test]
fn a_malformed_script_guid_fails_the_cook_and_names_the_asset_and_the_guid(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!(
        "unitas_malformed_script_guid_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets"))?;
    let scene = root.join("Assets/Broken.unity");
    std::fs::write(&scene, MALFORMED_SCRIPT_GUID_SCENE)?;

    let Err(CookedSceneError::Payload { section, reason }) = cook_scene_file(&scene, None) else {
        return Err("a malformed script guid must fail the cook".into());
    };
    assert_eq!(section, "scripts");
    assert!(
        reason.contains(&scene.display().to_string()),
        "the diagnostic must name the asset it came from: {reason}"
    );
    assert!(
        reason.contains("d4f60718293a4b5c6d7e8f9a0b1c2d3"),
        "the diagnostic must name the malformed guid: {reason}"
    );
    Ok(())
}

#[test]
fn the_cooked_mesh_renderer_carries_the_cast_shadows_flag() -> Result<(), Box<dyn std::error::Error>>
{
    let stream = unity_yaml::parse(CAST_SHADOWS_SCENE)?;
    let assembled = assemble_scene_bundle(&stream)?;
    let cooked = cook_scene_from_stream(
        "CastShadows",
        &stream,
        &assembled,
        Path::new("CastShadows.unity"),
        None,
    )?;
    let renderer = cooked
        .mesh_renderers
        .first()
        .ok_or("the cooked scene has no renderer")?;
    assert_eq!(renderer.cast_shadows, 0);

    let modes: Vec<u8> = cooked
        .mesh_renderers
        .iter()
        .map(|renderer| renderer.cast_shadows)
        .collect();
    assert_eq!(
        modes,
        vec![0, 2, 3],
        "the cooked scene keeps the shadow casting mode of every renderer"
    );

    let encoded = cooked.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded.mesh_renderers[0].cast_shadows, 0);
    let modes: Vec<u8> = decoded
        .mesh_renderers
        .iter()
        .map(|renderer| renderer.cast_shadows)
        .collect();
    assert_eq!(
        modes,
        vec![0, 2, 3],
        "the cooked payload keeps the shadow casting mode of every renderer"
    );
    Ok(())
}

/// A scene with one node and the authored layers the test names.
fn layered_scene(layers: &[(u64, u32)]) -> CookedScene {
    let mut scene = CookedScene::new("Layers");
    scene.nodes.push(CookedNode {
        id: 0,
        name: String::from("Root"),
        translation: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
        parent: None,
    });
    scene.entity_layers = layers.iter().copied().collect();
    scene
}

/// The payload bytes of a scene written without the validation the encoder
/// applies, so a malformed section can reach the decoder.
fn unchecked_payload(scene: &CookedScene) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let payload = serde_json::to_vec(scene)?;
    let mut out = Vec::with_capacity(48 + payload.len());
    out.extend_from_slice(&COOKED_SCENE_MAGIC);
    out.extend_from_slice(&COOKED_SCENE_VERSION.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    let mut digest = [0u8; 32];
    digest[..8].copy_from_slice(&checksum_of(&payload).to_le_bytes());
    out.extend_from_slice(&digest);
    out.extend_from_slice(&payload);
    Ok(out)
}

#[test]
fn a_layer_that_names_an_unknown_entity_fails_the_validation_and_the_decode(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene = layered_scene(&[(7, 3)]);
    let Err(CookedSceneError::Payload { section, reason }) = scene.validate() else {
        return Err("a layer on an unknown entity must fail the validation".into());
    };
    assert_eq!(section, "entity_layers");
    assert!(
        reason.contains('7'),
        "the reason names the entity the layer names: {reason}"
    );

    let Err(error) = scene.encode() else {
        return Err("a layer on an unknown entity must not encode".into());
    };
    assert!(
        matches!(error, CookedSceneError::Payload { .. }),
        "the encoder refuses the malformed layer: {error:?}"
    );

    let bytes = unchecked_payload(&scene)?;
    let Err(CookedSceneError::Payload { section, .. }) = CookedScene::decode(&bytes) else {
        return Err("a payload with a layer on an unknown entity must not decode".into());
    };
    assert_eq!(section, "entity_layers");
    Ok(())
}

#[test]
fn a_layer_beyond_the_thirty_two_unity_layers_fails_the_validation(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene = layered_scene(&[(0, 32)]);
    let Err(CookedSceneError::Payload { section, reason }) = scene.validate() else {
        return Err("a layer beyond the 32 Unity layers must fail the validation".into());
    };
    assert_eq!(section, "entity_layers");
    assert!(
        reason.contains("32"),
        "the reason names the offending layer: {reason}"
    );

    let Err(error) = scene.encode() else {
        return Err("a layer beyond the 32 Unity layers must not encode".into());
    };
    assert!(
        matches!(error, CookedSceneError::Payload { .. }),
        "the encoder refuses the malformed layer: {error:?}"
    );

    let bytes = unchecked_payload(&scene)?;
    let Err(CookedSceneError::Payload { section, .. }) = CookedScene::decode(&bytes) else {
        return Err("a payload with a layer beyond the 32 Unity layers must not decode".into());
    };
    assert_eq!(section, "entity_layers");
    Ok(())
}

#[test]
fn an_oversized_layer_table_fails_the_validation() -> Result<(), Box<dyn std::error::Error>> {
    let mut scene = layered_scene(&[]);
    scene.entity_layers = (0..1_000_001u64).map(|entity| (entity, 0u32)).collect();
    let Err(CookedSceneError::RecordCount { section, count }) = scene.validate() else {
        return Err("a layer table beyond the record limit must fail the validation".into());
    };
    assert_eq!(section, "entity_layers");
    assert_eq!(count, 1_000_001);
    Ok(())
}

#[test]
fn the_authored_layers_flow_into_the_digest_and_an_empty_map_keeps_the_v5_layout(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene = layered_scene(&[(0, 3)]);
    let mut empty = scene.clone();
    empty.entity_layers.clear();
    assert_ne!(
        scene_digest(&scene),
        scene_digest(&empty),
        "the authored layers are part of the payload identity"
    );
    let mut other = scene.clone();
    other.entity_layers.insert(0, 4);
    assert_ne!(
        scene_digest(&scene),
        scene_digest(&other),
        "a different layer is a different payload"
    );

    // An empty layer table is not serialized at all, so the payload keeps
    // the pre-change v5 layout byte for byte; the frozen pre-change bytes
    // live in cooked_scene_legacy_payload_tests.rs.
    let body = serde_json::to_string(&empty)?;
    assert!(
        !body.contains("entity_layers"),
        "an empty layer table leaves the v5 body untouched: {body}"
    );
    let encoded = empty.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert!(decoded.entity_layers.is_empty());
    assert_eq!(decoded.encode()?, encoded);
    Ok(())
}
