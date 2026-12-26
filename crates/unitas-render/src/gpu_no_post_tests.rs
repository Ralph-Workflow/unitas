//! Tests for the frame a camera without a post chain produces: the scene has
//! to reach every region of the viewport, and the frame keeps the raw
//! background colour the quality levels without a post chain show.

use crate::camera::Camera;
use crate::gpu::post::PostSettings;
use crate::gpu::{GpuMaterialInstance, OffscreenCameraPass, RenderScene, Renderer};
use crate::math::{Mat4, Vec3};
use crate::mesh::{Mesh, cube};
use crate::model::{DEFAULT_MATERIAL, DirectionalLight};

const SIZE: (u32, u32) = (64, 64);
const BACKGROUND: [f32; 3] = [0.0, 0.5, 1.0];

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

fn camera() -> Camera {
    Camera::perspective(60.0, 1.0, 0.1, 100.0)
}

/// A cube large enough to cover the whole frame of the camera.
fn instances(mesh: &Mesh) -> Vec<GpuMaterialInstance<'_>> {
    vec![GpuMaterialInstance {
        shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
        mesh,
        attributes: None,
        model: Mat4::from_cols_array([
            4.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]),
        color: [1.0, 1.0, 1.0, 1.0],
        material: &DEFAULT_MATERIAL,
        uv_rect: crate::gpu::FULL_UV_RECT,
    }]
}

fn renderer() -> Option<Renderer> {
    Renderer::new().ok()
}

fn frame(
    renderer: &Renderer,
    draws: &[GpuMaterialInstance<'_>],
    post: PostSettings,
) -> Result<crate::image::Rgba8, crate::gpu::RenderError> {
    let light = light();
    let camera = camera();
    let scene = RenderScene {
        camera: &camera,
        view: view(),
        light: &light,
        background: BACKGROUND,
    };
    let passes = [OffscreenCameraPass {
        instances: draws,
        scene,
        post,
    }];
    renderer.render_offscreen_cameras_frame_rgba(&passes, SIZE, &[], &[])
}

fn pixel(rgba: &crate::image::Rgba8, x: u32, y: u32) -> [u8; 4] {
    rgba.get_pixel(x, y)
}

/// A frame that keeps the clear colour of the target in one triangle of the
/// viewport never reached the scene, and the approved references of such a
/// frame hold the half-written image.
#[test]
fn a_camera_without_a_post_chain_draws_the_scene_over_the_whole_viewport()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(renderer) = renderer() else {
        return Ok(());
    };
    let mesh = cube(1.0);
    let draws = instances(&mesh);
    let empty: &[GpuMaterialInstance<'_>] = &[];
    let with_scene = frame(&renderer, &draws, PostSettings::default())?;
    let without_scene = frame(&renderer, empty, PostSettings::default())?;
    let mut written = 0usize;
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            if pixel(&with_scene, x, y) != pixel(&without_scene, x, y) {
                written += 1;
            }
        }
    }
    assert_eq!(
        written,
        (SIZE.0 * SIZE.1) as usize,
        "the scene did not reach every pixel of the frame"
    );
    assert_ne!(
        pixel(&with_scene, 0, 0),
        pixel(&without_scene, 0, 0),
        "the scene did not reach the upper-left corner of the frame"
    );
    Ok(())
}

/// The sky of a frame without a post chain keeps the raw background colour of
/// the camera, a frame a post chain renders tone-maps it.
#[test]
fn a_camera_without_a_post_chain_keeps_the_raw_background_colour()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(renderer) = renderer() else {
        return Ok(());
    };
    let empty: &[GpuMaterialInstance<'_>] = &[];
    let plain = frame(&renderer, empty, PostSettings::default())?;
    let posted = frame(
        &renderer,
        empty,
        PostSettings {
            enabled: true,
            ..Default::default()
        },
    )?;
    assert_eq!(
        pixel(&plain, 0, 0),
        [0, 128, 255, 255],
        "the frame without a post chain did not keep the raw background colour"
    );
    assert_ne!(
        pixel(&posted, 0, 0),
        pixel(&plain, 0, 0),
        "the post chain did not change the background of the frame"
    );
    Ok(())
}
