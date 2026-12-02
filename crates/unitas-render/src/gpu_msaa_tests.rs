use super::*;
use crate::camera::look_at;
use crate::mesh::cube;

fn mean_channel_error(left: &[u8], right: &[u8]) -> f32 {
    if left.is_empty() || left.len() != right.len() {
        return f32::MAX;
    }
    let total: u64 = left
        .iter()
        .zip(right.iter())
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    total as f32 / left.len() as f32
}

#[test]
fn a_multisampled_offscreen_target_resolves_the_scene_it_draws() -> Result<(), RenderError> {
    let Ok(renderer) = Renderer::new() else {
        eprintln!("skipping GPU test, no GPU device available");
        return Ok(());
    };
    let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
    let view = look_at(
        Vec3::new(0.0, 0.0, 5.0),
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
    );
    let light = DirectionalLight {
        direction: Vec3::new(0.4, 0.7, 0.6),
        color: [1.0, 1.0, 1.0],
        intensity: 0.8,
    };
    let mesh = cube(1.5);
    let instances = [GpuInstance {
        mesh: &mesh,
        model: Mat4::identity(),
        color: [1.0, 1.0, 1.0],
        lit: true,
    }];
    renderer.set_skybox_settings(SkyboxSettings {
        enabled: true,
        ..SkyboxSettings::default()
    });
    let scene = RenderScene {
        camera: &camera,
        view,
        light: &light,
        background: [0.05, 0.05, 0.08],
    };
    renderer.set_sample_count(1);
    let single = renderer.render_offscreen_rgba_with_overlay(&instances, scene, (64, 64), &[])?;
    renderer.set_sample_count(4);
    let scope = renderer
        .device()
        .push_error_scope(wgpu::ErrorFilter::Validation);
    let multisampled =
        renderer.render_offscreen_rgba_with_overlay(&instances, scene, (64, 64), &[])?;
    let validation = pollster::block_on(scope.pop());
    assert!(
        validation.is_none(),
        "the multisampled frame must not raise a validation error: {validation:?}"
    );
    let mean_error = mean_channel_error(&single.pixels, &multisampled.pixels);
    assert!(
        mean_error <= GPU_CPU_MEAN_ERROR_TOLERANCE,
        "the multisampled resolve mean error {mean_error} exceeds tolerance {GPU_CPU_MEAN_ERROR_TOLERANCE}"
    );
    assert_ne!(
        single.pixels, multisampled.pixels,
        "the multisampled resolve must antialias the silhouette the single-sample render leaves hard"
    );
    Ok(())
}
