use super::tests::{
    BACKGROUND, HEIGHT, WIDTH, camera, light, model, render_with_shadows, renderer_or_skip,
    shadow_camera_view, shadow_sun, view,
};
use super::*;
use crate::mesh::cube;
use crate::particles::particle_quad;
use crate::skybox::FogKind;

#[test]
fn trilight_ambient_lights_a_shadowed_surface() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let mesh = cube(1.0);
    let instances = [
        MeshInstance {
            shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
            mesh: &mesh,
            model: model(Vec3::new(0.0, 0.0, 0.0), 4.0),
            color: [1.0, 1.0, 1.0],
        },
        MeshInstance {
            shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
            mesh: &mesh,
            model: model(Vec3::new(0.0, 3.0, 0.0), 1.5),
            color: [1.0, 1.0, 1.0],
        },
    ];
    renderer.set_ambient_settings(AmbientSettings {
        enabled: true,
        sky_color: [1.0, 0.0, 0.0, 1.0],
        equator_color: [0.0, 1.0, 0.0, 1.0],
        ground_color: [0.0, 0.0, 1.0, 1.0],
    });
    let with_shadows =
        render_with_shadows(&renderer, &instances, shadow_camera_view(), &shadow_sun())?;
    renderer.set_shadow_settings(ShadowSettings::disabled());
    let shadowed = with_shadows.get_pixel(32, 32);
    assert!(
        shadowed[0] > 0,
        "the shadowed surface must not be black, got {shadowed:?}"
    );
    assert!(
        shadowed[0] > shadowed[1] && shadowed[0] > shadowed[2],
        "the up-facing shadowed surface must take the sky ambient colour, got {shadowed:?}"
    );
    renderer.set_ambient_settings(AmbientSettings::default());
    Ok(())
}

#[test]
fn fog_tints_far_surfaces_more_and_exp2_is_denser_than_exp()
-> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let mesh = cube(2.0);
    let near = MeshInstance {
        shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
        mesh: &mesh,
        model: model(Vec3::new(0.0, 0.0, -3.0), 1.0),
        color: [1.0, 1.0, 1.0],
    };
    let far = MeshInstance {
        shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
        mesh: &mesh,
        model: model(Vec3::new(0.0, 0.0, 3.0), 1.0),
        color: [1.0, 1.0, 1.0],
    };
    renderer.set_scene_lighting(&[], [0.2, 0.2, 0.2]);
    renderer.set_fog_settings(FogSettings {
        enabled: true,
        kind: FogKind::Linear,
        color: [1.0, 0.0, 0.0, 1.0],
        density: 0.0,
        start: 0.0,
        end: 10.0,
    });
    let near_frame = renderer.render_offscreen(
        &[near],
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    let far_frame = renderer.render_offscreen(
        &[far],
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    let near_pixel = near_frame.get_pixel(64, 64);
    let far_pixel = far_frame.get_pixel(64, 64);
    assert!(
        near_pixel[1] as i32 - far_pixel[1] as i32 >= 40,
        "linear fog must tint the far surface more, near {near_pixel:?} far {far_pixel:?}"
    );
    renderer.set_fog_settings(FogSettings {
        enabled: true,
        kind: FogKind::Exp,
        color: [1.0, 0.0, 0.0, 1.0],
        density: 0.2,
        start: 0.0,
        end: 10.0,
    });
    let exp_frame = renderer.render_offscreen(
        &[far],
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    renderer.set_fog_settings(FogSettings {
        enabled: true,
        kind: FogKind::Exp2,
        color: [1.0, 0.0, 0.0, 1.0],
        density: 0.2,
        start: 0.0,
        end: 10.0,
    });
    let exp2_frame = renderer.render_offscreen(
        &[far],
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    let exp_pixel = exp_frame.get_pixel(64, 64);
    let exp2_pixel = exp2_frame.get_pixel(64, 64);
    assert!(
        exp2_pixel[1] < exp_pixel[1],
        "exp2 fog must be denser than exp, exp {exp_pixel:?} exp2 {exp2_pixel:?}"
    );
    renderer.set_fog_settings(FogSettings::default());
    renderer.set_scene_lighting(&[], [0.0, 0.0, 0.0]);
    Ok(())
}

#[test]
fn particle_billboard_honours_its_uv_rect_and_its_alpha() -> Result<(), Box<dyn std::error::Error>>
{
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let (mesh, attributes) = particle_quad();
    let mut texture = Image::new(2, 2);
    texture.pixels[0] = [255, 0, 0];
    texture.pixels[1] = [0, 255, 0];
    texture.pixels[2] = [0, 0, 255];
    texture.pixels[3] = [255, 255, 255];
    let material = Material {
        albedo: Some(texture),
        ..Material::plain()
    };
    let unlit = DirectionalLight {
        direction: Vec3::new(0.4, 0.7, 0.6),
        color: [1.0, 1.0, 1.0],
        intensity: 0.0,
    };
    let model = Mat4::from_cols_array([
        2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    let render = |alpha: f32, uv_rect: [f32; 4]| {
        let instances = [GpuMaterialInstance {
            shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
            mesh,
            attributes: Some(attributes),
            model,
            color: [1.0, 1.0, 1.0, alpha],
            material: &material,
            uv_rect,
        }];
        renderer.render_offscreen_materials(
            &instances,
            &camera(),
            view(),
            &unlit,
            [0.0, 0.0, 0.0],
            (32, 32),
        )
    };

    // The opaque quad draws a run of its own and shows the whole texture.
    let opaque = render(1.0, FULL_UV_RECT)?;
    assert_eq!(renderer.opaque_instance_count(), 1);
    let opaque_pixel = opaque.get_pixel(16, 16);
    assert!(
        opaque_pixel[0] > 0 || opaque_pixel[1] > 0 || opaque_pixel[2] > 0,
        "the opaque particle quad must cover the frame, pixel {opaque_pixel:?}"
    );

    // The alpha of the particle modulates the pixels it draws.
    let transparent = render(0.0, FULL_UV_RECT)?;
    assert_eq!(
        transparent.get_pixel(16, 16),
        [0, 0, 0],
        "a particle with no alpha must leave the frame untouched"
    );
    let blended = render(0.5, FULL_UV_RECT)?;
    let blended_pixel = blended.get_pixel(16, 16);
    assert!(
        blended_pixel[0] < opaque_pixel[0] && blended_pixel[1] < opaque_pixel[1],
        "the alpha of the particle must scale the pixels it draws, opaque {opaque_pixel:?} blended {blended_pixel:?}"
    );

    // The uv rectangle of the particle selects the part of the texture it draws.
    let top_left = render(1.0, [0.0, 0.0, 0.5, 0.5])?;
    let top_left_pixel = top_left.get_pixel(16, 16);
    assert!(
        top_left_pixel[0] > 200 && top_left_pixel[1] < 40 && top_left_pixel[2] < 40,
        "the uv rectangle must select the red quarter of the texture, pixel {top_left_pixel:?}"
    );
    let bottom_right = render(1.0, [0.5, 0.5, 0.5, 0.5])?;
    let bottom_right_pixel = bottom_right.get_pixel(16, 16);
    assert!(
        bottom_right_pixel[0] > 200 && bottom_right_pixel[1] > 200 && bottom_right_pixel[2] > 200,
        "the uv rectangle must select the white quarter of the texture, pixel {bottom_right_pixel:?}"
    );
    Ok(())
}
