//! Tests for the per-camera post contract: the CPU mirror of the WGSL maths,
//! the per-field gating, and the two-camera offscreen capture.

use crate::camera::Camera;
use crate::gpu::post::{
    PostSettings, TONEMAPPING_ACES, TONEMAPPING_NEUTRAL, TONEMAPPING_NONE, color_filter_apply,
    contrast_adjust, lift_gamma_gain_apply, neutral_tonemap, post_exposure_apply, vignette_factor,
    white_balance_apply, white_balance_scale,
};
use crate::gpu::{GpuMaterialInstance, OffscreenCameraPass, RenderScene, Renderer};
use crate::math::{Mat4, Vec3};
use crate::mesh::{Mesh, cube};
use crate::model::{DEFAULT_MATERIAL, DirectionalLight};
use crate::render_graph::{PostChain, PostPassKind};

const SIZE: (u32, u32) = (64, 64);
const BACKGROUND: [f32; 3] = [0.4, 0.4, 0.4];

fn view() -> Mat4 {
    let mut values = [0.0f32; 16];
    values[0] = 1.0;
    values[5] = 1.0;
    values[10] = 1.0;
    values[14] = -3.0;
    values[15] = 1.0;
    Mat4::from_cols_array(values)
}

fn light() -> DirectionalLight {
    DirectionalLight {
        direction: Vec3::new(0.4, 0.8, 0.5),
        color: [1.0, 1.0, 1.0],
        intensity: 0.85,
    }
}

fn camera(viewport: [f32; 4]) -> Camera {
    let mut camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
    camera.viewport_rect = viewport;
    camera
}

fn instances(mesh: &Mesh) -> Vec<GpuMaterialInstance<'_>> {
    vec![GpuMaterialInstance {
        shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
        mesh,
        attributes: None,
        model: Mat4::from_cols_array([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]),
        color: [1.0, 1.0, 1.0, 1.0],
        material: &DEFAULT_MATERIAL,
        uv_rect: crate::gpu::FULL_UV_RECT,
    }]
}

fn renderer() -> Option<Renderer> {
    Renderer::new().ok()
}

fn pixel(rgba: &crate::image::Rgba8, x: u32, y: u32) -> [u8; 4] {
    rgba.get_pixel(x, y)
}

#[test]
fn the_default_settings_keep_the_identity_values_of_every_effect() {
    let settings = PostSettings::default();
    assert!(!settings.enabled);
    assert_eq!(settings.tonemapping_mode, TONEMAPPING_ACES);
    assert_eq!(settings.color_filter, [1.0, 1.0, 1.0]);
    assert_eq!(settings.contrast, 1.0);
    assert_eq!(settings.post_exposure, 1.0);
    assert_eq!(settings.white_balance_temperature, 0.0);
    assert_eq!(settings.white_balance_tint, 0.0);
    assert_eq!(settings.lift, [1.0, 1.0, 1.0]);
    assert_eq!(settings.gamma, [1.0, 1.0, 1.0]);
    assert_eq!(settings.gain, [1.0, 1.0, 1.0]);
    assert_eq!(settings.vignette_intensity, 0.0);
    assert_eq!(settings.vignette_smoothness, 0.0);
    assert!(!settings.colour_adjust_active());
    assert!(!settings.vignette_active());
    assert!(settings.tonemapping_active());
}

#[test]
fn the_default_chain_matches_the_bloom_tonemap_chain_of_today() {
    let settings = PostSettings {
        enabled: true,
        ..Default::default()
    };
    assert_eq!(
        PostChain::for_settings(&settings),
        PostChain::bloom_tonemap()
    );
}

#[test]
fn the_contrast_mirror_pivots_around_the_mid_grey() {
    assert_eq!(contrast_adjust([0.5, 0.5, 0.5], 1.0), [0.5, 0.5, 0.5]);
    assert_eq!(contrast_adjust([0.0, 0.25, 1.0], 2.0), [-0.5, 0.0, 1.5]);
}

#[test]
fn the_colour_filter_mirror_scales_each_channel() {
    assert_eq!(
        color_filter_apply([0.5, 0.25, 0.75], [1.0, 0.0, 2.0]),
        [0.5, 0.0, 1.5]
    );
}

#[test]
fn the_post_exposure_mirror_scales_the_colour() {
    assert_eq!(post_exposure_apply([0.25, 0.5, 1.0], 2.0), [0.5, 1.0, 2.0]);
    assert_eq!(post_exposure_apply([0.25, 0.5, 1.0], 1.0), [0.25, 0.5, 1.0]);
}

#[test]
fn the_white_balance_mirror_warms_with_the_temperature_and_greens_with_the_tint() {
    let warm = white_balance_scale(1.0, 0.0);
    assert!((warm[0] - 1.1).abs() < 1e-6);
    assert!((warm[1] - 1.0).abs() < 1e-6);
    assert!((warm[2] - 0.9).abs() < 1e-6);
    let green = white_balance_scale(0.0, 1.0);
    assert!((green[0] - 0.95).abs() < 1e-6);
    assert!((green[1] - 1.1).abs() < 1e-6);
    assert!((green[2] - 0.95).abs() < 1e-6);
    assert_eq!(white_balance_scale(0.0, 0.0), [1.0, 1.0, 1.0]);
    assert_eq!(
        white_balance_apply([0.5, 0.5, 0.5], 1.0, 0.0),
        [0.55, 0.5, 0.45]
    );
}

#[test]
fn the_lift_gamma_gain_mirror_is_the_identity_for_the_default_values() {
    assert_eq!(
        lift_gamma_gain_apply([0.25, 0.5, 0.75], [1.0; 3], [1.0; 3], [1.0; 3]),
        [0.25, 0.5, 0.75]
    );
    assert_eq!(
        lift_gamma_gain_apply([0.5, 0.5, 0.5], [1.0; 3], [1.0; 3], [2.0; 3]),
        [1.0, 1.0, 1.0]
    );
    assert_eq!(
        lift_gamma_gain_apply([0.5, 0.5, 0.5], [1.0; 3], [2.0; 3], [1.0; 3]),
        [std::f32::consts::FRAC_1_SQRT_2; 3]
    );
}

#[test]
fn the_vignette_mirror_darkens_the_corners_and_leaves_the_centre_alone() {
    assert!((vignette_factor([0.5, 0.5], 1.0, 0.0) - 1.0).abs() < 1e-6);
    assert!(vignette_factor([0.0, 0.0], 1.0, 0.0) < 0.001);
    assert!((vignette_factor([0.5, 0.5], 0.5, 0.0) - 1.0).abs() < 1e-6);
}

#[test]
fn the_neutral_tonemap_mirror_maps_one_to_a_half() {
    assert_eq!(neutral_tonemap([0.0, 0.5, 1.0]), [0.0, 1.0 / 3.0, 0.5]);
}

#[test]
fn a_vignette_only_settings_leaves_the_colour_and_tonemap_maths_untouched() {
    let settings = PostSettings {
        enabled: true,
        vignette_intensity: 0.8,
        ..Default::default()
    };
    let chain = PostChain::for_settings(&settings);
    assert!(chain.passes().contains(&PostPassKind::Vignette));
    assert!(!chain.passes().contains(&PostPassKind::ColourAdjust));
    assert_eq!(
        chain.passes(),
        &[
            PostPassKind::Bright,
            PostPassKind::BlurHorizontal,
            PostPassKind::BlurVertical,
            PostPassKind::Tonemap,
            PostPassKind::Vignette,
        ]
    );
}

#[test]
fn a_colour_only_settings_leaves_the_vignette_and_the_tonemap_alone() {
    let settings = PostSettings {
        enabled: true,
        contrast: 1.4,
        ..Default::default()
    };
    let chain = PostChain::for_settings(&settings);
    assert!(chain.passes().contains(&PostPassKind::ColourAdjust));
    assert!(!chain.passes().contains(&PostPassKind::Vignette));
    assert!(chain.passes().contains(&PostPassKind::Tonemap));
    assert_eq!(
        chain.passes().first(),
        Some(&PostPassKind::ColourAdjust),
        "the colour adjustments run before the bloom"
    );
}

#[test]
fn a_disabled_tonemap_replaces_the_tone_curve_with_a_plain_composite() {
    let mut settings = PostSettings {
        enabled: true,
        tonemapping_mode: TONEMAPPING_NONE,
        ..Default::default()
    };
    let chain = PostChain::for_settings(&settings);
    assert!(chain.passes().contains(&PostPassKind::Composite));
    assert!(!chain.passes().contains(&PostPassKind::Tonemap));
    settings.tonemapping_mode = TONEMAPPING_NEUTRAL;
    let chain = PostChain::for_settings(&settings);
    assert!(chain.passes().contains(&PostPassKind::Tonemap));
    assert!(!chain.passes().contains(&PostPassKind::Composite));
}

#[test]
fn the_two_cameras_keep_their_own_post_settings() {
    let Some(renderer) = renderer() else {
        return;
    };
    let mesh = cube(1.0);
    let draws = instances(&mesh);
    let left = camera([0.0, 0.0, 0.5, 1.0]);
    let right = camera([0.5, 0.0, 0.5, 1.0]);
    let light = light();
    let left_post = PostSettings {
        enabled: true,
        tonemapping_mode: TONEMAPPING_ACES,
        vignette_intensity: 1.0,
        ..Default::default()
    };
    let right_post = PostSettings {
        enabled: true,
        tonemapping_mode: TONEMAPPING_NONE,
        color_filter: [1.0, 0.0, 0.0],
        ..Default::default()
    };
    let passes = [
        OffscreenCameraPass {
            instances: &draws,
            scene: RenderScene {
                camera: &left,
                view: view(),
                light: &light,
                background: BACKGROUND,
            },
            post: left_post,
        },
        OffscreenCameraPass {
            instances: &draws,
            scene: RenderScene {
                camera: &right,
                view: view(),
                light: &light,
                background: BACKGROUND,
            },
            post: right_post,
        },
    ];
    let rgba_res = renderer.render_offscreen_cameras_frame_rgba(&passes, SIZE, &[], &[]);
    assert!(
        rgba_res.is_ok(),
        "the two camera frame renders: {rgba_res:?}"
    );
    let Ok(rgba) = rgba_res else { return };

    let corner = pixel(&rgba, 0, 0);
    let middle = pixel(&rgba, 2, SIZE.1 / 2);
    let other_corner = pixel(&rgba, SIZE.0 - 1, 0);
    let other_middle = pixel(&rgba, SIZE.0 - 2, SIZE.1 / 2);

    assert!(
        corner[0] < middle[0] / 2,
        "the vignette of the left camera did not darken its own corner: {corner:?} against {middle:?}"
    );
    assert!(
        middle[0] == middle[1] && middle[1] == middle[2],
        "the colour filter of the right camera leaked into the left camera: {middle:?}"
    );
    assert!(
        other_corner[0] > other_corner[1] + 8,
        "the colour filter of the right camera did not reach its own region: {other_corner:?}"
    );
    assert!(
        other_middle[0] > other_middle[1] + 8,
        "the colour filter of the right camera did not reach its own region: {other_middle:?}"
    );
}

#[test]
fn a_multi_camera_frame_without_post_matches_the_single_camera_frame() {
    let Some(renderer) = renderer() else {
        return;
    };
    let mesh = cube(1.0);
    let draws = instances(&mesh);
    let camera = camera([0.0, 0.0, 1.0, 1.0]);
    let light = light();
    let background = [0.1f32, 0.2, 0.3];
    let scene = RenderScene {
        camera: &camera,
        view: view(),
        light: &light,
        background,
    };
    let single_res = renderer.render_offscreen_cameras_frame_rgba(
        &[OffscreenCameraPass {
            instances: &draws,
            scene,
            post: PostSettings::default(),
        }],
        SIZE,
        &[],
        &[],
    );
    assert!(
        single_res.is_ok(),
        "the single camera frame renders: {single_res:?}"
    );
    let Ok(single) = single_res else { return };
    let passes = [
        OffscreenCameraPass {
            instances: &draws,
            scene,
            post: PostSettings::default(),
        },
        OffscreenCameraPass {
            instances: &draws,
            scene,
            post: PostSettings::default(),
        },
    ];
    let multi_res = renderer.render_offscreen_cameras_frame_rgba(&passes, SIZE, &[], &[]);
    assert!(
        multi_res.is_ok(),
        "the two camera frame renders: {multi_res:?}"
    );
    let Ok(multi) = multi_res else { return };
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            assert_eq!(
                pixel(&multi, x, y),
                pixel(&single, x, y),
                "the two camera frame changed the pixel at {x},{y}"
            );
        }
    }
}

#[test]
fn the_extended_default_renders_the_same_frame_as_the_plain_default() {
    let Some(renderer) = renderer() else {
        return;
    };
    let mesh = cube(1.0);
    let draws = instances(&mesh);
    let camera = camera([0.0, 0.0, 1.0, 1.0]);
    let light = light();
    let scene = RenderScene {
        camera: &camera,
        view: view(),
        light: &light,
        background: BACKGROUND,
    };
    let passes = [OffscreenCameraPass {
        instances: &draws,
        scene,
        post: PostSettings::default(),
    }];
    let plain_res = renderer.render_offscreen_cameras_frame_rgba(&passes, SIZE, &[], &[]);
    assert!(
        plain_res.is_ok(),
        "the default camera frame renders: {plain_res:?}"
    );
    let Ok(plain) = plain_res else { return };
    let enabled = PostSettings {
        enabled: true,
        ..Default::default()
    };
    let passes = [OffscreenCameraPass {
        instances: &draws,
        scene,
        post: enabled,
    }];
    let posted_res = renderer.render_offscreen_cameras_frame_rgba(&passes, SIZE, &[], &[]);
    assert!(
        posted_res.is_ok(),
        "the posted camera frame renders: {posted_res:?}"
    );
    let Ok(posted) = posted_res else { return };
    let mut differs = 0usize;
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            if pixel(&plain, x, y) != pixel(&posted, x, y) {
                differs += 1;
            }
        }
    }
    assert!(
        differs > 0,
        "the default post settings changed nothing at all, the chain never ran"
    );
}

/// The composite of a camera writes the whole clip square of its viewport. A
/// frame that keeps the clear colour of the shared target in one triangle of
/// the viewport never reached the composite, and the approved references of
/// such a frame hold the half-written image.
#[test]
fn the_multi_camera_composite_covers_the_whole_viewport_of_its_camera() {
    let Some(renderer) = renderer() else {
        return;
    };
    let light = light();
    let left = camera([0.0, 0.0, 0.5, 1.0]);
    let right = camera([0.5, 0.0, 0.5, 1.0]);
    let empty: &[GpuMaterialInstance<'_>] = &[];
    let passes = [
        OffscreenCameraPass {
            instances: empty,
            scene: RenderScene {
                camera: &left,
                view: view(),
                light: &light,
                background: [0.2, 0.3, 0.4],
            },
            post: PostSettings::default(),
        },
        OffscreenCameraPass {
            instances: empty,
            scene: RenderScene {
                camera: &right,
                view: view(),
                light: &light,
                background: [0.9, 0.5, 0.1],
            },
            post: PostSettings::default(),
        },
    ];
    let rendered = renderer.render_offscreen_cameras_frame_rgba(&passes, SIZE, &[], &[]);
    assert!(
        rendered.is_ok(),
        "the two camera frame renders: {rendered:?}"
    );
    let Ok(rgba) = rendered else { return };
    // The colour of the second camera, read from the corner every composite
    // writes, and the colour the shared target kept from the clear of the
    // first camera.
    let second = pixel(&rgba, SIZE.0 - 1, SIZE.1 - 1);
    let first = pixel(&rgba, 0, SIZE.1 - 1);
    assert_ne!(
        first, second,
        "the two cameras hold the same colour, the test cannot see the composite"
    );
    for y in 0..SIZE.1 {
        for x in SIZE.0 / 2..SIZE.0 {
            assert_eq!(
                pixel(&rgba, x, y),
                second,
                "the composite of the second camera left the pixel at {x},{y} unwritten"
            );
        }
    }
}

/// The post chain of a camera writes the whole clip square of its viewport, so
/// the pixels of the viewport carry the effects of that camera everywhere.
#[test]
fn the_post_chain_of_a_camera_covers_the_whole_viewport_of_its_camera() {
    let Some(renderer) = renderer() else {
        return;
    };
    let light = light();
    let left = camera([0.0, 0.0, 0.5, 1.0]);
    let right = camera([0.5, 0.0, 0.5, 1.0]);
    let empty: &[GpuMaterialInstance<'_>] = &[];
    let posted = PostSettings {
        enabled: true,
        tonemapping_mode: TONEMAPPING_NONE,
        color_filter: [1.0, 0.0, 0.0],
        ..Default::default()
    };
    let passes = [
        OffscreenCameraPass {
            instances: empty,
            scene: RenderScene {
                camera: &left,
                view: view(),
                light: &light,
                background: [0.2, 0.3, 0.4],
            },
            post: PostSettings::default(),
        },
        OffscreenCameraPass {
            instances: empty,
            scene: RenderScene {
                camera: &right,
                view: view(),
                light: &light,
                background: [0.9, 0.5, 0.1],
            },
            post: posted,
        },
    ];
    let rendered = renderer.render_offscreen_cameras_frame_rgba(&passes, SIZE, &[], &[]);
    assert!(
        rendered.is_ok(),
        "the two camera frame renders: {rendered:?}"
    );
    let Ok(rgba) = rendered else { return };
    for y in 0..SIZE.1 {
        for x in SIZE.0 / 2..SIZE.0 {
            let value = pixel(&rgba, x, y);
            assert!(
                value[0] > value[1] + 8,
                "the post chain of the second camera left the pixel at {x},{y} unwritten: {value:?}"
            );
        }
    }
}
