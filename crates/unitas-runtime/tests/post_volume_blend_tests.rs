//! Pins the per-camera post-processing volume blend: the influence of a
//! volume on a camera, the order the volumes blend in, the way the camera
//! layer applies over them, and the change tracking that keeps a blend from
//! running twice for the same inputs.

use unitas_runtime::post_volumes::{
    BlendedPostFields, CameraPostLayer, PostBlendCache, VolumeContribution, VolumeProfileOverrides,
    blend_camera_post,
};

fn base_fields() -> BlendedPostFields {
    BlendedPostFields {
        tonemapping_mode: 1,
        bloom_intensity: 1.0,
        bloom_threshold: 0.5,
        post_exposure: 1.0,
        contrast: 1.0,
        color_filter: [1.0, 0.9, 0.8],
        white_balance_temperature: 6500.0,
        white_balance_tint: 0.0,
        lift: [0.0, 0.0, 0.0],
        gamma: [1.0, 1.0, 1.0],
        gain: [1.0, 1.0, 1.0],
        vignette_intensity: 0.0,
        vignette_smoothness: 0.25,
    }
}

fn global_volume(
    guid: &str,
    priority: f32,
    weight: f32,
    overrides: VolumeProfileOverrides,
) -> VolumeContribution {
    VolumeContribution {
        profile_guid: guid.to_string(),
        is_global: true,
        weight,
        priority,
        blend_distance: 0.0,
        shape_center: [0.0, 0.0, 0.0],
        shape_half_extents: [1.0, 1.0, 1.0],
        overrides,
    }
}

fn local_volume(
    guid: &str,
    priority: f32,
    weight: f32,
    blend_distance: f32,
    center: [f32; 3],
    half_extents: [f32; 3],
    overrides: VolumeProfileOverrides,
) -> VolumeContribution {
    VolumeContribution {
        profile_guid: guid.to_string(),
        is_global: false,
        weight,
        priority,
        blend_distance,
        shape_center: center,
        shape_half_extents: half_extents,
        overrides,
    }
}

fn bloom(value: f32) -> VolumeProfileOverrides {
    VolumeProfileOverrides {
        bloom_intensity: Some(value),
        ..VolumeProfileOverrides::default()
    }
}

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-5,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn higher_priority_global_volume_wins_outright() {
    let base = base_fields();
    let lower = global_volume("low", 0.0, 1.0, bloom(4.0));
    let higher = global_volume("high", 10.0, 1.0, bloom(8.0));

    let blended = blend_camera_post(&base, &[lower, higher], [0.0, 0.0, 0.0], None);

    assert_close(blended.fields.bloom_intensity, 8.0);
    assert!(
        (blended.fields.bloom_intensity - 6.0).abs() > 1e-5,
        "the two volumes must not average"
    );
}

#[test]
fn local_volume_at_half_blend_distance_blends_to_midpoint() {
    let base = base_fields();
    let global = global_volume("global", 0.0, 1.0, bloom(3.0));
    let local = local_volume(
        "local",
        1.0,
        1.0,
        4.0,
        [0.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
        bloom(7.0),
    );

    let blended = blend_camera_post(&base, &[global, local], [3.0, 0.0, 0.0], None);

    assert_close(blended.fields.bloom_intensity, 5.0);
    assert_close(blended.fields.bloom_intensity, (3.0 + 7.0) * 0.5);
}

#[test]
fn camera_layer_at_half_weight_blends_over_volume_result() {
    let base = base_fields();
    let volume = global_volume("global", 0.0, 1.0, bloom(3.0));
    let layer = CameraPostLayer {
        profile_guid: "layer".to_string(),
        weight: 0.5,
        overrides: bloom(9.0),
    };

    let blended = blend_camera_post(&base, &[volume], [0.0, 0.0, 0.0], Some(&layer));

    assert_close(blended.fields.bloom_intensity, 6.0);
    assert_close(blended.fields.bloom_intensity, (3.0 + 9.0) * 0.5);
}

#[test]
fn single_field_override_leaves_other_fields_at_base() {
    let base = base_fields();
    let volume = global_volume("global", 0.0, 1.0, bloom(5.0));

    let blended = blend_camera_post(&base, &[volume], [0.0, 0.0, 0.0], None);

    assert_close(blended.fields.bloom_intensity, 5.0);
    assert_close(blended.fields.contrast, base.contrast);
    assert_close(blended.fields.post_exposure, base.post_exposure);
    assert_close(blended.fields.vignette_smoothness, base.vignette_smoothness);
    assert_eq!(blended.fields.color_filter, base.color_filter);
    assert_eq!(blended.fields.lift, base.lift);
    assert_eq!(blended.fields.gamma, base.gamma);
    assert_eq!(blended.fields.gain, base.gain);
    assert_eq!(blended.fields.tonemapping_mode, base.tonemapping_mode);
}

#[test]
fn no_contributions_returns_base_unchanged() {
    let base = base_fields();

    let blended = blend_camera_post(&base, &[], [0.0, 0.0, 0.0], None);

    assert_eq!(blended.fields, base);
    assert!(blended.contributors.is_empty());
}

#[test]
fn cache_reuses_result_until_inputs_change() {
    let base = base_fields();
    let contributions = vec![global_volume("global", 0.0, 1.0, bloom(3.0))];
    let mut cache = PostBlendCache::new();

    let first = cache
        .evaluate(1, [0.0, 0.0, 0.0], 0, &base, &contributions, None)
        .fields
        .bloom_intensity;
    assert_close(first, 3.0);
    assert_eq!(cache.evaluation_count(), 1);

    cache.evaluate(1, [0.0, 0.0, 0.0], 0, &base, &contributions, None);
    assert_eq!(cache.evaluation_count(), 1);

    cache.evaluate(1, [4.0, 0.0, 0.0], 0, &base, &contributions, None);
    assert_eq!(cache.evaluation_count(), 2);

    cache.evaluate(1, [4.0, 0.0, 0.0], 7, &base, &contributions, None);
    assert_eq!(cache.evaluation_count(), 3);

    let mut changed = contributions.clone();
    changed[0].weight = 0.5;
    cache.evaluate(1, [4.0, 0.0, 0.0], 7, &base, &changed, None);
    assert_eq!(cache.evaluation_count(), 4);

    cache.evaluate(2, [4.0, 0.0, 0.0], 7, &base, &changed, None);
    assert_eq!(cache.evaluation_count(), 5);
}

#[test]
fn equal_priority_ties_break_by_effective_weight() {
    let base = base_fields();
    let local = local_volume(
        "local",
        0.0,
        1.0,
        4.0,
        [0.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
        bloom(5.0),
    );
    let global = global_volume("global", 0.0, 1.0, bloom(9.0));

    let blended = blend_camera_post(&base, &[local, global], [3.0, 0.0, 0.0], None);

    assert_close(blended.fields.bloom_intensity, 9.0);
    let local_report = blended
        .contributors
        .iter()
        .find(|report| report.profile_guid == "local")
        .map(|report| report.influence);
    assert_close(local_report.unwrap_or_default(), 0.5);
}

#[test]
fn zero_influence_volume_is_reported_but_not_applied() {
    let base = base_fields();
    let far = local_volume(
        "far",
        0.0,
        1.0,
        4.0,
        [0.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
        bloom(5.0),
    );

    let blended = blend_camera_post(&base, &[far], [100.0, 0.0, 0.0], None);

    assert_close(blended.fields.bloom_intensity, base.bloom_intensity);
    assert_eq!(blended.contributors.len(), 1);
    assert_close(blended.contributors[0].weight, 0.0);
    assert!(!blended.contributors[0].applied);
}

#[test]
fn global_volume_ignores_shape_and_blend_distance() {
    let base = base_fields();
    let global = local_volume(
        "global",
        0.0,
        1.0,
        0.0,
        [0.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
        bloom(5.0),
    );
    let mut global = global;
    global.is_global = true;

    let blended = blend_camera_post(&base, &[global], [100.0, 0.0, 0.0], None);

    assert_close(blended.fields.bloom_intensity, 5.0);
    assert_close(blended.contributors[0].influence, 1.0);
    assert!(blended.contributors[0].applied);
}
