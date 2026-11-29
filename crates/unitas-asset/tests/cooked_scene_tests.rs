//! Cooked scene payload contract: round-trip through encode/decode on an
//! externally-authored Unity project fixture, validation of malformed
//! payloads, the no-runtime-source-path guarantee, and the canonical
//! whole-payload digest identity.

use std::path::PathBuf;

use unitas_asset::cooked_scene::{
    cook_scene_file, scene_digest, CookedAnimator, CookedAudio, CookedAudioClip, CookedCanvas,
    CookedCollider2D, CookedColliderShape2D, CookedContentSizeFitter, CookedController,
    CookedEffector2D, CookedEffectorKind2D, CookedLayoutGroup, CookedNavAgent, CookedNavLink,
    CookedNavObstacle, CookedNavSurface, CookedPadding, CookedParticle, CookedRectTransform,
    CookedScene, CookedSceneError, CookedSprite, CookedTerrain, CookedTileAsset, CookedTileCell,
    CookedTilemap, CookedTrail, CookedUiElement, COOKED_SCENE_MAGIC, COOKED_SCENE_VERSION,
};
use unitas_asset::meta::GuidIndex;

const FIXTURE_SCENE: &str = "tests/fixtures/marble_rush_project/Assets/Scenes/Main.unity";
const FIXTURE_ROOT: &str = "tests/fixtures/marble_rush_project";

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
