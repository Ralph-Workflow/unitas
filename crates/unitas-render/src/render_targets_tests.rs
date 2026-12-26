use crate::camera::{Camera, CameraClearFlags};
use crate::gpu::{GpuMaterialInstance, OffscreenCameraPass, RenderScene, Renderer};
use crate::image::Rgba8;
use crate::math::Mat4;
use crate::mesh::{Mesh, cube};
use crate::model::{DEFAULT_MATERIAL, DirectionalLight};
use crate::render_targets::RenderCameraParams;
use crate::ui_pass::{register_render_texture_guid, ui_sprite_size, ui_sprite_texture};

const SIZE: (u32, u32) = (64, 64);
const TARGET_SIZE: (u32, u32) = (32, 32);
const TARGET_CLEAR: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const LEFT_BACKGROUND: [f32; 3] = [0.1, 0.2, 0.3];
const RIGHT_BACKGROUND: [f32; 3] = [0.9, 0.1, 0.2];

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
    camera.clear_flags = CameraClearFlags::SolidColor;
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

fn pass<'a>(
    draws: &'a [GpuMaterialInstance<'a>],
    camera: &'a Camera,
    light: &'a DirectionalLight,
    background: [f32; 3],
) -> OffscreenCameraPass<'a> {
    OffscreenCameraPass {
        instances: draws,
        scene: RenderScene {
            camera,
            view: view(),
            light,
            background,
        },
        post: Default::default(),
    }
}

#[test]
fn a_created_render_target_answers_the_camera_pass_until_it_is_destroyed() {
    let Some(renderer) = renderer() else {
        return;
    };
    let handle = renderer.create_render_target(TARGET_SIZE.0, TARGET_SIZE.1, TARGET_CLEAR);
    let params = RenderCameraParams {
        target: Some(handle),
    };
    assert_eq!(renderer.camera_pass_target(&params), Some(handle));
    assert!(renderer.render_texture_rgba(handle).is_none());
    renderer.destroy_render_target(handle);
    assert_eq!(renderer.camera_pass_target(&params), None);
    assert!(renderer.render_texture_rgba(handle).is_none());
}

#[test]
fn a_camera_without_a_target_keeps_no_target() {
    let Some(renderer) = renderer() else {
        return;
    };
    let params = RenderCameraParams::default();
    assert_eq!(renderer.camera_pass_target(&params), None);
}

#[test]
fn the_experiment_compares_the_driver_with_the_single_scene_path() {
    let Some(renderer) = renderer() else {
        return;
    };
    let mesh = cube(1.0);
    let draws = instances(&mesh);
    let light = light();
    let camera = camera([0.0, 0.0, 1.0, 1.0]);
    let passes = [pass(&draws, &camera, &light, LEFT_BACKGROUND)];
    let driver = renderer.render_offscreen_cameras_frame_rgba(&passes, SIZE, &[], &[]);
    let Ok(driver) = driver else {
        println!("EXPERIMENT the driver frame did not render");
        return;
    };
    let scene = RenderScene {
        camera: &camera,
        view: view(),
        light: &light,
        background: LEFT_BACKGROUND,
    };
    let single = renderer.render_offscreen_materials_frame_rgba(&draws, scene, SIZE, &[], &[]);
    let Ok(single) = single else {
        println!("EXPERIMENT the single scene frame did not render");
        return;
    };
    let mut differences = 0;
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            if driver.get_pixel(x, y) != single.get_pixel(x, y) {
                differences += 1;
                if differences < 5 {
                    println!(
                        "EXPERIMENT difference at {x},{y}: driver {:?} single {:?}",
                        driver.get_pixel(x, y),
                        single.get_pixel(x, y)
                    );
                }
            }
        }
    }
    println!("EXPERIMENT differences={differences}");
    let mut hex = String::new();
    for byte in &driver.pixels {
        hex.push_str(&format!("{byte:02x}"));
    }
    println!("EXPERIMENT driver_hex={hex}");
    println!(
        "EXPERIMENT driver_corner={:?} centre={:?}",
        driver.get_pixel(0, 0),
        driver.get_pixel(32, 32)
    );
    let empty = renderer.render_offscreen_cameras_frame_rgba(
        &[OffscreenCameraPass {
            instances: &[],
            scene,
            post: Default::default(),
        }],
        SIZE,
        &[],
        &[],
    );
    if let Ok(empty) = empty {
        println!(
            "EXPERIMENT empty_corner={:?} empty_centre={:?}",
            empty.get_pixel(0, 0),
            empty.get_pixel(32, 32)
        );
    }
}

#[test]
fn the_experiment_pins_the_clear_colour() {
    let Some(renderer) = renderer() else {
        return;
    };
    let light = light();
    let camera = camera([0.0, 0.0, 1.0, 1.0]);
    let background = [0.25f32, 0.5, 0.75];
    let scene = RenderScene {
        camera: &camera,
        view: view(),
        light: &light,
        background,
    };
    let empty = renderer.render_offscreen_cameras_frame_rgba(
        &[OffscreenCameraPass {
            instances: &[],
            scene,
            post: Default::default(),
        }],
        SIZE,
        &[],
        &[],
    );
    let Ok(empty) = empty else {
        println!("EXPERIMENT the empty frame did not render");
        return;
    };
    let mut distinct = std::collections::BTreeSet::new();
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            distinct.insert(empty.get_pixel(x, y));
        }
    }
    println!("EXPERIMENT empty_distinct={distinct:?}");
}

#[test]
fn the_experiment_uses_the_registry() {
    let Some(renderer) = renderer() else {
        return;
    };
    let handle = renderer.create_render_target(TARGET_SIZE.0, TARGET_SIZE.1, TARGET_CLEAR);
    register_render_texture_guid("experiment-guid", handle);
    println!(
        "EXPERIMENT size={:?} texture_is_none={} image_is_none={}",
        ui_sprite_size("experiment-guid"),
        ui_sprite_texture("experiment-guid").is_none(),
        ui_sprite_texture("missing-guid").is_none()
    );
    renderer.destroy_render_target(handle);
    println!(
        "EXPERIMENT after_destroy size={:?}",
        ui_sprite_size("experiment-guid")
    );
}
