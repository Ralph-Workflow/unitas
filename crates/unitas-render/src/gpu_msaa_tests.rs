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

/// Reads a rendered texture back into pixels the assertions can compare.
fn read_pixels(renderer: &Renderer, texture: &wgpu::Texture, size: (u32, u32)) -> Vec<u8> {
    let row_bytes = u64::from(size.0) * 4;
    let aligned = row_bytes.div_ceil(256) * 256;
    let buffer = renderer.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("msaa-readback"),
        size: aligned * u64::from(size.1),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = renderer
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("msaa-copy"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(aligned as u32),
                rows_per_image: Some(size.1),
            },
        },
        wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
    );
    renderer.queue().submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    if renderer
        .device()
        .poll(wgpu::PollType::wait_indefinitely())
        .is_err()
    {
        return Vec::new();
    }
    if !matches!(receiver.recv(), Ok(Ok(()))) {
        return Vec::new();
    }
    let Ok(view) = slice.get_mapped_range() else {
        return Vec::new();
    };
    let mut pixels = Vec::with_capacity((size.0 * size.1 * 4) as usize);
    for row in 0..u64::from(size.1) {
        let start = (row * aligned) as usize;
        pixels.extend_from_slice(&view[start..start + row_bytes as usize]);
    }
    drop(view);
    buffer.unmap();
    pixels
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
        shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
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

#[test]
fn a_multisampled_live_surface_resolves_the_scene_it_draws() -> Result<(), RenderError> {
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
    let material = Material::plain();
    let instances = [GpuMaterialInstance {
        shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
        mesh: &mesh,
        attributes: None,
        model: Mat4::identity(),
        color: [1.0, 1.0, 1.0, 1.0],
        material: &material,
        uv_rect: [0.0, 0.0, 1.0, 1.0],
    }];
    let scene = RenderScene {
        camera: &camera,
        view,
        light: &light,
        background: [0.05, 0.05, 0.08],
    };
    let size = (64, 64);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let target = |renderer: &Renderer| {
        renderer.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("surface-target"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    };
    let frame = SurfaceFrame {
        instances: &instances,
        scene,
        size,
        overlay: &[],
        canvas: &[],

        post: crate::gpu::post::PostSettings::default(),
    };

    renderer.set_sample_count(1);
    let single_texture = target(&renderer);
    let single_view = single_texture.create_view(&wgpu::TextureViewDescriptor::default());
    renderer.render_surface_to_view(&single_view, format, size, &frame)?;

    renderer.set_sample_count(4);
    let multisampled_texture = target(&renderer);
    let multisampled_view =
        multisampled_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let scope = renderer
        .device()
        .push_error_scope(wgpu::ErrorFilter::Validation);
    renderer.render_surface_to_view(&multisampled_view, format, size, &frame)?;
    let validation = pollster::block_on(scope.pop());
    assert!(
        validation.is_none(),
        "the multisampled live surface must not raise a validation error: {validation:?}"
    );

    let single = read_pixels(&renderer, &single_texture, size);
    let multisampled = read_pixels(&renderer, &multisampled_texture, size);
    assert!(
        !single.is_empty() && single.len() == multisampled.len(),
        "the live surface readback must return the rendered pixels"
    );
    let mean_error = mean_channel_error(&single, &multisampled);
    assert!(
        mean_error <= GPU_CPU_MEAN_ERROR_TOLERANCE,
        "the live surface resolve mean error {mean_error} exceeds tolerance {GPU_CPU_MEAN_ERROR_TOLERANCE}"
    );
    assert_ne!(
        single, multisampled,
        "the live surface resolve must antialias the silhouette the single-sample render leaves hard"
    );
    Ok(())
}

#[test]
fn msaa_textures_are_reused_at_same_size_and_recreated_on_resize_or_sample_change()
-> Result<(), RenderError> {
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
    let material = Material::plain();
    let instances = [GpuMaterialInstance {
        shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
        mesh: &mesh,
        attributes: None,
        model: Mat4::identity(),
        color: [1.0, 1.0, 1.0, 1.0],
        material: &material,
        uv_rect: [0.0, 0.0, 1.0, 1.0],
    }];
    let scene = RenderScene {
        camera: &camera,
        view,
        light: &light,
        background: [0.05, 0.05, 0.08],
    };
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let make_target = |size: (u32, u32)| {
        let texture = renderer.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("msaa-cache-target"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        (texture, view)
    };

    renderer.set_sample_count(4);
    let size_a = (64, 64);
    let (_tex_a, view_a) = make_target(size_a);
    let frame_a = SurfaceFrame {
        instances: &instances,
        scene,
        size: size_a,
        overlay: &[],
        canvas: &[],
        post: crate::gpu::post::PostSettings::default(),
    };

    renderer.render_frame_to_view(&view_a, format, &frame_a)?;
    let (color_1, depth_1) = renderer.msaa_cache_ids();
    assert!(color_1.is_some() && depth_1.is_some());

    renderer.render_frame_to_view(&view_a, format, &frame_a)?;
    let (color_2, depth_2) = renderer.msaa_cache_ids();
    assert_eq!(color_1, color_2);
    assert_eq!(depth_1, depth_2);

    let size_b = (96, 64);
    let (_tex_b, view_b) = make_target(size_b);
    let frame_b = SurfaceFrame {
        instances: &instances,
        scene,
        size: size_b,
        overlay: &[],
        canvas: &[],
        post: crate::gpu::post::PostSettings::default(),
    };
    renderer.render_frame_to_view(&view_b, format, &frame_b)?;
    let (color_3, depth_3) = renderer.msaa_cache_ids();
    assert!(color_3.is_some() && depth_3.is_some());
    assert_ne!(color_3, color_2);
    assert_ne!(depth_3, depth_2);

    renderer.set_sample_count(2);
    renderer.render_frame_to_view(&view_b, format, &frame_b)?;
    let (color_4, depth_4) = renderer.msaa_cache_ids();
    assert!(color_4.is_some() && depth_4.is_some());
    if renderer.effective_sample_count(format) == 2 {
        assert_ne!(color_4, color_3);
        assert_ne!(depth_4, depth_3);
    }

    Ok(())
}
