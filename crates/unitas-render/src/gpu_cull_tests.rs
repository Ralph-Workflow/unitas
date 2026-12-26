use super::*;
use crate::camera::look_at;
use crate::mesh::cube;

#[test]
fn prepare_draw_items_culls_offscreen_instances() -> Result<(), RenderError> {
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
        direction: Vec3::new(0.0, 0.0, -1.0),
        color: [1.0, 1.0, 1.0],
        intensity: 1.0,
    };
    let mesh = cube(0.5);
    let instances = [
        GpuInstance {
            shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
            mesh: &mesh,
            model: Mat4::identity(),
            color: [1.0, 1.0, 1.0],
            lit: false,
        },
        GpuInstance {
            shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
            mesh: &mesh,
            model: Mat4::from_cols_array([
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0e6, 1.0,
            ]),
            color: [1.0, 1.0, 1.0],
            lit: false,
        },
    ];
    let items = plain_draw_items(&instances);
    let (prepared, _) = renderer.prepare_draw_items(&items, &[], &camera, view, &light)?;
    assert!(prepared[0].visible);
    assert!(!prepared[1].visible);
    Ok(())
}
