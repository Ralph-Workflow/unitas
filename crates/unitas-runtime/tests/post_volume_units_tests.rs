//! The post-processing volumes the runtime hands the blend carry the
//! renderer's units, not Unity's: an authored colour adjustment must not
//! crush the frame to black.

use std::error::Error;

use unitas_asset::cooked_project::default_project;
use unitas_asset::cooked_scene::{CookedNode, CookedScene, scene_digest};
use unitas_asset::{CookedVolume, CookedVolumeProfile, VolumeComponentKind, VolumeOverride};
use unitas_render::PostSettings;
use unitas_runtime::Runtime;
use unitas_runtime::post_volumes::{VolumeContribution, blend_camera_post};
use unitas_runtime::presenter::blended_fields_from_post;

const VOLUME_ENTITY: u64 = 7;
const PROFILE_GUID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn node(id: u64, name: &str) -> CookedNode {
    CookedNode {
        id,
        name: name.to_string(),
        translation: [0.0, 0.0, 0.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
        parent: None,
    }
}

/// The profile the authored probe scene carries, in Unity's units.
fn authored_profile() -> CookedVolumeProfile {
    CookedVolumeProfile {
        guid: PROFILE_GUID.to_string(),
        overrides: vec![
            VolumeOverride::Tonemapping { mode: 2 },
            VolumeOverride::Bloom {
                intensity: 1.2,
                threshold: 0.85,
            },
            VolumeOverride::ColorAdjustments {
                post_exposure: 0.25,
                contrast: 12.0,
                color_filter: [1.0, 0.95, 0.88, 1.0],
                color_temperature: 6500.0,
                color_tint: 0.0,
                lift: [0.0, 0.0, 0.0],
                gamma: [1.0, 1.0, 1.0],
                gain: [1.0, 1.0, 1.0],
            },
            VolumeOverride::Vignette {
                intensity: 0.35,
                smoothness: 0.4,
            },
        ],
        diagnostics: Vec::new(),
    }
}

/// The same profile with every colour adjustment at its neutral value.
fn neutral_profile() -> CookedVolumeProfile {
    CookedVolumeProfile {
        guid: PROFILE_GUID.to_string(),
        overrides: vec![VolumeOverride::ColorAdjustments {
            post_exposure: 0.0,
            contrast: 0.0,
            color_filter: [1.0, 1.0, 1.0, 1.0],
            color_temperature: 6500.0,
            color_tint: 0.0,
            lift: [0.0, 0.0, 0.0],
            gamma: [1.0, 1.0, 1.0],
            gain: [1.0, 1.0, 1.0],
        }],
        diagnostics: Vec::new(),
    }
}

/// A cooked scene with one global volume that references the profile.
fn cooked_scene(profile: CookedVolumeProfile) -> CookedScene {
    CookedScene {
        scene_name: String::from("PostVolumeUnits"),
        digest: 0,
        nodes: vec![node(VOLUME_ENTITY, "GlobalVolume")],
        scripts: Vec::new(),
        bodies: Vec::new(),
        colliders_2d: Vec::new(),
        effectors_2d: Vec::new(),
        rigidbodies_2d: Vec::new(),
        audio: Vec::new(),
        volume_profiles: vec![profile.clone()],
        volumes: vec![CookedVolume {
            entity: VOLUME_ENTITY,
            kind: VolumeComponentKind::PostProcessVolume,
            profile_guid: Some(profile.guid),
            is_global: true,
            weight: 1.0,
            priority: 0.0,
            blend_distance: 0.0,
            antialiasing: None,
            rendering_layer_mask: None,
        }],
        reverb_zones: Vec::new(),
        cameras: Vec::new(),
        mesh_renderers: Vec::new(),
        lights: Vec::new(),
        lights_2d: Vec::new(),
        environment: None,
        sprites: Vec::new(),
        particles: Vec::new(),
        trails: Vec::new(),
        animators: Vec::new(),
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
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
        tilemaps: Vec::new(),
        cloths: Vec::new(),
        entity_layers: std::collections::BTreeMap::new(),
        project_settings: default_project(),
    }
}

/// The contribution the runtime makes for the profile, in the units the
/// runtime hands the blend.
fn contribution_for(profile: CookedVolumeProfile) -> Result<VolumeContribution, Box<dyn Error>> {
    let mut scene = cooked_scene(profile);
    scene.digest = scene_digest(&scene);
    let bytes = scene.encode()?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_bytes(&bytes)?;

    let contributions = runtime.post_volume_contributions();
    let contribution = contributions
        .first()
        .ok_or("the volume contributed nothing")?
        .contribution
        .clone();
    Ok(contribution)
}

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-5,
        "expected {expected}, got {actual}"
    );
}

fn assert_close_all(actual: [f32; 3], expected: [f32; 3]) {
    assert_close(actual[0], expected[0]);
    assert_close(actual[1], expected[1]);
    assert_close(actual[2], expected[2]);
}

fn field<T>(value: Option<T>, name: &str) -> Result<T, Box<dyn Error>> {
    value.ok_or_else(|| format!("the profile carries no {name}").into())
}

#[test]
fn authored_color_adjustments_convert_to_renderer_units() -> Result<(), Box<dyn Error>> {
    let overrides = contribution_for(authored_profile())?.overrides;

    assert_close(field(overrides.contrast, "contrast")?, 1.12);
    assert_close(
        field(overrides.post_exposure, "post exposure")?,
        2.0f32.powf(0.25),
    );
    assert_close(field(overrides.post_exposure, "post exposure")?, 1.189_207);
    assert_close(
        field(overrides.white_balance_temperature, "temperature")?,
        0.0,
    );
    assert_close(field(overrides.white_balance_tint, "tint")?, 0.0);
    assert_close_all(field(overrides.lift, "lift")?, [1.0, 1.0, 1.0]);
    assert_close_all(field(overrides.gamma, "gamma")?, [1.0, 1.0, 1.0]);
    assert_close_all(field(overrides.gain, "gain")?, [1.0, 1.0, 1.0]);

    assert_eq!(
        field(overrides.color_filter, "colour filter")?,
        [1.0, 0.95, 0.88]
    );
    assert_eq!(field(overrides.tonemapping_mode, "tonemapping mode")?, 2);
    assert_close(field(overrides.bloom_intensity, "bloom intensity")?, 1.2);
    assert_close(field(overrides.bloom_threshold, "bloom threshold")?, 0.85);
    assert_close(
        field(overrides.vignette_intensity, "vignette intensity")?,
        0.35,
    );
    assert_close(
        field(overrides.vignette_smoothness, "vignette smoothness")?,
        0.4,
    );
    Ok(())
}

#[test]
fn neutral_authored_profile_leaves_the_frame_unchanged() -> Result<(), Box<dyn Error>> {
    let contribution = contribution_for(neutral_profile())?;
    let overrides = &contribution.overrides;

    assert_close(field(overrides.contrast, "contrast")?, 1.0);
    assert_close(field(overrides.post_exposure, "post exposure")?, 1.0);
    assert_close(
        field(overrides.white_balance_temperature, "temperature")?,
        0.0,
    );
    assert_close(field(overrides.white_balance_tint, "tint")?, 0.0);
    assert_close_all(field(overrides.lift, "lift")?, [1.0, 1.0, 1.0]);
    assert_close_all(field(overrides.gamma, "gamma")?, [1.0, 1.0, 1.0]);
    assert_close_all(field(overrides.gain, "gain")?, [1.0, 1.0, 1.0]);
    assert_eq!(
        field(overrides.color_filter, "colour filter")?,
        [1.0, 1.0, 1.0]
    );

    let base = blended_fields_from_post(&PostSettings::default());
    let blended = blend_camera_post(&base, &[contribution], [0.0, 0.0, 0.0], None);
    assert_eq!(blended.fields, base);
    Ok(())
}
