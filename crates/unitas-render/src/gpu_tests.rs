use super::gpu_lights::PackGlobalsUniformParams;
use super::*;
use crate::camera::look_at;
use crate::capture::CaptureInstance;
use crate::mesh::cube;
use crate::model::{BlendMode, Material};
use crate::particles::particle_quad;
use crate::render_graph::RenderTargetKind;
use crate::skybox::FogKind;

const WIDTH: u32 = 128;
const HEIGHT: u32 = 128;
const BACKGROUND: [f32; 3] = [0.05, 0.05, 0.08];

fn camera() -> Camera {
    Camera::perspective(60.0, 1.0, 0.1, 100.0)
}

fn light() -> DirectionalLight {
    DirectionalLight {
        direction: Vec3::new(0.4, 0.7, 0.6),
        color: [1.0, 1.0, 1.0],
        intensity: 0.8,
    }
}

fn view() -> Mat4 {
    look_at(
        Vec3::new(0.0, 0.0, -5.0),
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
    )
}

fn model(translation: Vec3, scale: f32) -> Mat4 {
    Mat4::from_cols_array([
        scale,
        0.0,
        0.0,
        0.0,
        0.0,
        scale,
        0.0,
        0.0,
        0.0,
        0.0,
        scale,
        0.0,
        translation.x,
        translation.y,
        translation.z,
        1.0,
    ])
}

fn renderer_or_skip() -> Option<Renderer> {
    match Renderer::new() {
        Ok(renderer) => Some(renderer),
        Err(error) => {
            eprintln!("skipping GPU test, no GPU device available: {error}");
            None
        }
    }
}

fn grid_mesh(cells: u32) -> Mesh {
    let stride = cells + 1;
    let mut positions = Vec::with_capacity((stride * stride) as usize);
    let mut normals = Vec::with_capacity((stride * stride) as usize);
    let mut indices = Vec::with_capacity((cells * cells * 6) as usize);
    for row in 0..=cells {
        for column in 0..=cells {
            let u = column as f32 / cells as f32;
            let v = row as f32 / cells as f32;
            positions.push(Vec3::new(u * 2.0 - 1.0, 0.0, v * 2.0 - 1.0));
            normals.push(Vec3::new(0.0, 1.0, 0.0));
        }
    }
    for row in 0..cells {
        for column in 0..cells {
            let i0 = row * stride + column;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }
    Mesh {
        positions,
        normals,
        indices,
    }
}

fn uv_quad(extent: f32) -> (Mesh, MeshAttributes) {
    let positions = [
        [-extent, -extent, 0.0],
        [-extent, extent, 0.0],
        [extent, extent, 0.0],
        [extent, -extent, 0.0],
    ];
    let normals = [[0.0, 0.0, -1.0]; 4];
    let indices = [0u32, 1, 2, 0, 2, 3];
    let mesh = Mesh::from_buffers(&positions, &normals, &indices);
    let uvs = vec![[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
    let attributes = mesh.attributes_with_uvs(uvs);
    (mesh, attributes)
}

#[test]
fn renderer_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Renderer>();
}

struct OverlayInk {
    changed: usize,
    min_x: u32,
    max_x: u32,
    min_y: u32,
    max_y: u32,
    columns: Vec<bool>,
}

fn overlay_ink(without: &Image, with: &Image, size: (u32, u32)) -> OverlayInk {
    let (width, height) = size;
    let mut ink = OverlayInk {
        changed: 0,
        min_x: width,
        max_x: 0,
        min_y: height,
        max_y: 0,
        columns: vec![false; width as usize],
    };
    for y in 0..height {
        for x in 0..width {
            if without.get_pixel(x, y) != with.get_pixel(x, y) {
                ink.changed += 1;
                ink.min_x = ink.min_x.min(x);
                ink.max_x = ink.max_x.max(x);
                ink.min_y = ink.min_y.min(y);
                ink.max_y = ink.max_y.max(y);
                ink.columns[x as usize] = true;
            }
        }
    }
    ink
}

fn ink_coverage(ink: &OverlayInk) -> f32 {
    let area = ((ink.max_x - ink.min_x + 1) * (ink.max_y - ink.min_y + 1)) as f32;
    ink.changed as f32 / area
}

fn read_mip_pixels(
    renderer: &Renderer,
    target: &wgpu::Texture,
    mip_level: u32,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, RenderError> {
    let bytes_per_row = align_up(u64::from(width) * 4, COPY_ROW_ALIGNMENT);
    let readback = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("mip-readback"),
        size: bytes_per_row * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = renderer
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("mip-readback"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: target,
            mip_level,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row as u32),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    renderer.queue.submit(Some(encoder.finish()));
    renderer.read_buffer(&readback)
}

fn read_texture_pixels(
    renderer: &Renderer,
    target: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, RenderError> {
    let bytes_per_row = align_up(u64::from(width) * 4, COPY_ROW_ALIGNMENT);
    let readback = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("image-readback"),
        size: bytes_per_row * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = renderer
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("image-readback"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row as u32),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    renderer.queue.submit(Some(encoder.finish()));
    renderer.read_buffer(&readback)
}

#[test]
fn image_blit_draws_the_image_over_the_target() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let width = 4u32;
    let height = 4u32;
    let mut image = Image::new(width, height);
    for y in 0..height {
        for x in 0..width {
            image.set_pixel(x, y, [x as u8 * 60, y as u8 * 60, 11]);
        }
    }
    let target = renderer.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("image-target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let rgba = image.to_rgba8();
    renderer.draw_rgba_to_view(
        &view,
        wgpu::TextureFormat::Rgba8Unorm,
        (width, height),
        &rgba,
    )?;
    let bytes_per_row = align_up(u64::from(width) * 4, COPY_ROW_ALIGNMENT);
    let data = read_texture_pixels(&renderer, &target, width, height)?;
    for y in 0..height {
        for x in 0..width {
            let offset = y as usize * bytes_per_row as usize + x as usize * 4;
            let pixel = [data[offset], data[offset + 1], data[offset + 2]];
            assert_eq!(
                pixel,
                image.get_pixel(x, y),
                "the blit changed the pixel at {x},{y}"
            );
        }
    }
    Ok(())
}

fn count_changed_pixels_inside(
    without: &Image,
    with: &Image,
    bound_x: f32,
    bound_y: f32,
    bound_w: f32,
    bound_h: f32,
) -> usize {
    let mut changed = 0usize;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            if without.get_pixel(x, y) != with.get_pixel(x, y) {
                changed += 1;
                assert!(
                    (x as f32) >= bound_x
                        && (x as f32) < bound_x + bound_w
                        && (y as f32) >= bound_y
                        && (y as f32) < bound_y + bound_h,
                    "changed pixel ({x}, {y}) outside text bounds"
                );
            }
        }
    }
    changed
}

#[test]
fn text_overlay_changes_pixels_inside_text_bounds_only() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    if !renderer.has_overlay_fonts() {
        return Err("the renderer loaded no fonts, so the overlay cannot be verified".into());
    }
    let overlay = vec![TextOverlayItem {
        text: "Ag".to_string(),
        x: 10.0,
        y: 10.0,
        size_px: 24.0,
        color: [1.0, 1.0, 1.0, 1.0],
        ..TextOverlayItem::default()
    }];
    let without = renderer.render_offscreen(
        &[],
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    let scene = RenderScene {
        camera: &camera(),
        view: view(),
        light: &light(),
        background: BACKGROUND,
    };
    let with = renderer.render_offscreen_with_overlay(&[], scene, (WIDTH, HEIGHT), &overlay)?;
    let margin = 24.0f32;
    let bound_x = 10.0f32 - margin;
    let bound_y = 10.0f32 - margin;
    let bound_w = 24.0 * 3.0 + margin;
    let bound_h = 24.0 * 2.0 + margin;
    let changed = count_changed_pixels_inside(&without, &with, bound_x, bound_y, bound_w, bound_h);
    assert!(changed > 0, "overlay produced no changed pixels");
    let ink = overlay_ink(&without, &with, (WIDTH, HEIGHT));
    let coverage = ink_coverage(&ink);
    assert!(
        coverage < 0.7,
        "overlay fills {coverage} of its bounds, which means solid blocks instead of letterforms"
    );
    assert_eq!(
        without.get_pixel(WIDTH - 1, HEIGHT - 1),
        with.get_pixel(WIDTH - 1, HEIGHT - 1)
    );
    Ok(())
}

#[test]
fn text_overlay_renders_letterforms_not_solid_blocks() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    if !renderer.has_overlay_fonts() {
        return Err("the renderer loaded no fonts, so the HUD phrase cannot be verified".into());
    }
    let size = (256u32, 96u32);
    let overlay = vec![TextOverlayItem {
        text: "Score: 0/4".to_string(),
        x: 16.0,
        y: 16.0,
        size_px: 28.0,
        color: [1.0, 1.0, 1.0, 1.0],
        ..TextOverlayItem::default()
    }];
    let without = renderer.render_offscreen(&[], &camera(), view(), &light(), BACKGROUND, size)?;
    let scene = RenderScene {
        camera: &camera(),
        view: view(),
        light: &light(),
        background: BACKGROUND,
    };
    let with = renderer.render_offscreen_with_overlay(&[], scene, size, &overlay)?;
    let ink = overlay_ink(&without, &with, size);
    assert!(ink.changed > 0, "the HUD phrase produced no changed pixels");
    let coverage = ink_coverage(&ink);
    assert!(
        coverage < 0.7,
        "the HUD phrase fills {coverage} of its bounds, which means solid blocks instead of letterforms"
    );
    let columns = &ink.columns[ink.min_x as usize..=ink.max_x as usize];
    assert!(
        columns.iter().any(|column| *column),
        "no text column carries ink"
    );
    assert!(
        columns.iter().any(|column| !*column),
        "every text column carries ink, which means solid blocks instead of letterforms"
    );
    Ok(())
}

#[test]
fn unlit_instance_renders_flat_colour() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let cube_mesh = cube(1.0);
    let instances = vec![GpuInstance {
        mesh: &cube_mesh,
        model: model(Vec3::ZERO, 1.0),
        color: [0.2, 0.4, 0.8],
        lit: false,
    }];
    let image = renderer.render_offscreen_with(
        &instances,
        &camera(),
        view(),
        &light(),
        [0.0, 0.0, 0.0],
        (32, 32),
    )?;
    assert_eq!(image.get_pixel(16, 16), [51, 102, 204]);
    Ok(())
}

#[test]
fn lit_instance_is_shaded_by_the_directional_light() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let cube_mesh = cube(1.0);
    let lit = vec![GpuInstance {
        mesh: &cube_mesh,
        model: model(Vec3::ZERO, 1.0),
        color: [1.0, 1.0, 1.0],
        lit: true,
    }];
    let unlit = vec![GpuInstance {
        mesh: &cube_mesh,
        model: model(Vec3::ZERO, 1.0),
        color: [1.0, 1.0, 1.0],
        lit: false,
    }];
    let lit_image = renderer.render_offscreen_with(
        &lit,
        &camera(),
        view(),
        &light(),
        [0.0, 0.0, 0.0],
        (32, 32),
    )?;
    let unlit_image = renderer.render_offscreen_with(
        &unlit,
        &camera(),
        view(),
        &light(),
        [0.0, 0.0, 0.0],
        (32, 32),
    )?;
    let lit_pixel = lit_image.get_pixel(16, 16);
    let unlit_pixel = unlit_image.get_pixel(16, 16);
    assert_eq!(unlit_pixel, [255, 255, 255]);
    assert!(
        lit_pixel[0] < unlit_pixel[0],
        "lit pixel {lit_pixel:?} is not darker than unlit pixel {unlit_pixel:?}"
    );
    Ok(())
}

#[test]
fn mesh_above_the_16_bit_vertex_limit_renders() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let mesh = grid_mesh(300);
    assert!(mesh.positions.len() > 65535);
    let instances = vec![GpuInstance {
        mesh: &mesh,
        model: Mat4::identity(),
        color: [0.8, 0.8, 0.8],
        lit: true,
    }];
    let grid_view = look_at(
        Vec3::new(0.0, 2.0, -3.0),
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
    );
    let image = renderer.render_offscreen_with(
        &instances,
        &camera(),
        grid_view,
        &light(),
        [0.0, 0.0, 0.0],
        (64, 64),
    )?;
    let covered = image
        .pixels
        .iter()
        .filter(|pixel| **pixel != [0, 0, 0])
        .count();
    assert!(
        covered > 0,
        "mesh with {} vertices produced no covered pixels",
        mesh.positions.len()
    );
    Ok(())
}

#[test]
fn imported_mesh_buffers_round_trip_and_render_offscreen() -> Result<(), Box<dyn std::error::Error>>
{
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let positions: [[f32; 3]; 4] = [
        [-0.8, -0.8, 0.0],
        [-0.8, 0.8, 0.0],
        [0.8, 0.8, 0.0],
        [0.8, -0.8, 0.0],
    ];
    let normals: [[f32; 3]; 4] = [
        [0.0, 0.0, -1.0],
        [0.0, 0.0, -1.0],
        [0.0, 0.0, -1.0],
        [0.0, 0.0, -1.0],
    ];
    let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];
    let imported = Mesh::from_buffers(&positions, &normals, &indices);
    assert_eq!(imported.positions.len(), 4);
    assert_eq!(imported.normals.len(), 4);
    assert_eq!(imported.indices, indices);
    let instances = vec![MeshInstance {
        mesh: &imported,
        model: Mat4::identity(),
        color: [0.3, 0.9, 0.4],
    }];
    let scene = RenderScene {
        camera: &camera(),
        view: view(),
        light: &light(),
        background: [0.0, 0.0, 0.0],
    };
    let gpu = renderer.render_offscreen_scene(&instances, scene, 64, 64)?;
    assert_ne!(gpu.get_pixel(32, 32), [0, 0, 0]);
    Ok(())
}

#[test]
fn textured_quad_samples_expected_texels() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let (mesh, attributes) = uv_quad(2.0);
    let mut texture = Image::new(2, 2);
    texture.pixels[0] = [255, 0, 0];
    texture.pixels[1] = [0, 255, 0];
    texture.pixels[2] = [0, 0, 255];
    texture.pixels[3] = [255, 255, 255];
    let material = Material {
        albedo: Some(texture),
        ..Material::plain()
    };
    let instances = [GpuMaterialInstance {
        mesh: &mesh,
        attributes: Some(&attributes),
        model: Mat4::identity(),
        color: [1.0, 1.0, 1.0, 1.0],
        material: &material,
        uv_rect: [0.0, 0.0, 1.0, 1.0],
    }];
    let unlit_ambient = DirectionalLight {
        direction: Vec3::new(0.4, 0.7, 0.6),
        color: [1.0, 1.0, 1.0],
        intensity: 0.0,
    };
    let image = renderer.render_offscreen_materials(
        &instances,
        &camera(),
        view(),
        &unlit_ambient,
        [0.0, 0.0, 0.0],
        (32, 32),
    )?;
    let top_left = image.get_pixel(6, 6);
    assert!(top_left[0] > 200 && top_left[1] < 40 && top_left[2] < 40);
    let top_right = image.get_pixel(25, 6);
    assert!(top_right[1] > 200 && top_right[0] < 40 && top_right[2] < 40);
    let bottom_left = image.get_pixel(6, 25);
    assert!(bottom_left[2] > 200 && bottom_left[0] < 40 && bottom_left[1] < 40);
    let bottom_right = image.get_pixel(25, 25);
    assert!(bottom_right[0] > 200 && bottom_right[1] > 200 && bottom_right[2] > 200);
    Ok(())
}

#[test]
fn emissive_is_visible_with_a_black_albedo_and_no_light() -> Result<(), Box<dyn std::error::Error>>
{
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let (mesh, attributes) = uv_quad(1.0);
    let mut emissive = Image::new(1, 1);
    emissive.pixels[0] = [255, 32, 0];
    let material = Material {
        albedo: None,
        emissive: Some(emissive),
        ..Material::plain()
    };
    let instances = [GpuMaterialInstance {
        mesh: &mesh,
        attributes: Some(&attributes),
        model: Mat4::identity(),
        color: [0.0, 0.0, 0.0, 1.0],
        material: &material,
        uv_rect: [0.0, 0.0, 1.0, 1.0],
    }];
    let unlit_ambient = DirectionalLight {
        direction: Vec3::new(0.4, 0.7, 0.6),
        color: [1.0, 1.0, 1.0],
        intensity: 0.0,
    };
    let image = renderer.render_offscreen_materials(
        &instances,
        &camera(),
        view(),
        &unlit_ambient,
        [0.0, 0.0, 0.0],
        (32, 32),
    )?;
    let pixel = image.get_pixel(16, 16);
    assert!(
        (i32::from(pixel[0]) - 255).abs() <= 1 && (i32::from(pixel[1]) - 32).abs() <= 1,
        "emissive pixel {pixel:?} does not match the emissive texture"
    );
    Ok(())
}

fn assert_offscreen_graph_order() {
    let offscreen_graph = RenderGraph::offscreen(true, false);
    assert_eq!(
        offscreen_graph.pass_order(),
        vec![
            RenderPassKind::Opaque,
            RenderPassKind::Transparent,
            RenderPassKind::UiOverlay,
        ]
    );
    assert!(
        offscreen_graph
            .passes()
            .iter()
            .all(|pass| pass.target == RenderTargetKind::OffscreenColorDepth)
    );
}

fn assert_surface_graph_order() {
    let surface_graph = RenderGraph::surface(false, false);
    assert_eq!(
        surface_graph.pass_order(),
        vec![RenderPassKind::Opaque, RenderPassKind::Transparent]
    );
    assert!(
        surface_graph
            .passes()
            .iter()
            .all(|pass| pass.target == RenderTargetKind::SurfaceColorDepth)
    );
}

fn assert_capture_graph_order() {
    let capture_graph = RenderGraph::capture(false);
    assert_eq!(
        capture_graph.pass_order(),
        vec![
            RenderPassKind::Opaque,
            RenderPassKind::Transparent,
            RenderPassKind::CaptureIds,
        ]
    );
    assert!(
        capture_graph
            .passes()
            .iter()
            .all(|pass| pass.target == RenderTargetKind::CaptureColorIdDepth)
    );
}

fn blended_center_pixel(renderer: &Renderer) -> Result<[u8; 3], Box<dyn std::error::Error>> {
    let positions: [[f32; 3]; 4] = [
        [-1.5, -1.5, 0.0],
        [-1.5, 1.5, 0.0],
        [1.5, 1.5, 0.0],
        [1.5, -1.5, 0.0],
    ];
    let normals: [[f32; 3]; 4] = [[0.0, 0.0, -1.0]; 4];
    let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];
    let quad = Mesh::from_buffers(&positions, &normals, &indices);
    let opaque_mat = Material::plain();
    let transparent_mat = Material {
        alpha: 0.5,
        blend: BlendMode::Blend,
        ..Material::plain()
    };
    let instances = [
        GpuMaterialInstance {
            mesh: &quad,
            attributes: None,
            model: model(Vec3::new(0.0, 0.0, -1.0), 1.0),
            color: [1.0, 0.0, 0.0, 1.0],
            material: &transparent_mat,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
        },
        GpuMaterialInstance {
            mesh: &quad,
            attributes: None,
            model: model(Vec3::ZERO, 1.0),
            color: [0.0, 0.0, 1.0, 1.0],
            material: &opaque_mat,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
        },
    ];
    let unlit_ambient = DirectionalLight {
        direction: Vec3::new(0.0, 0.0, -1.0),
        color: [1.0, 1.0, 1.0],
        intensity: 0.0,
    };
    let frame = renderer.render_offscreen_materials(
        &instances,
        &camera(),
        view(),
        &unlit_ambient,
        [0.0, 0.0, 0.0],
        (32, 32),
    )?;
    Ok(frame.get_pixel(16, 16))
}

#[test]
fn render_graph_executes_passes_in_order_and_produces_expected_frame()
-> Result<(), Box<dyn std::error::Error>> {
    assert_offscreen_graph_order();
    assert_surface_graph_order();
    assert_capture_graph_order();
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let center = blended_center_pixel(&renderer)?;
    assert!(
        (i32::from(center[0]) - 128).abs() <= 2
            && center[1] == 0
            && (i32::from(center[2]) - 128).abs() <= 2,
        "expected blended center near [128, 0, 128], got {center:?}"
    );
    Ok(())
}

fn shadow_camera_view() -> Mat4 {
    look_at(
        Vec3::new(0.0, 3.0, -6.0),
        Vec3::new(0.0, 2.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
    )
}

fn shadow_sun() -> DirectionalLight {
    DirectionalLight {
        direction: Vec3::new(0.0, 1.0, 0.0),
        color: [1.0, 1.0, 1.0],
        intensity: 0.8,
    }
}

fn render_with_shadows(
    renderer: &Renderer,
    instances: &[MeshInstance],
    shadow_view: Mat4,
    sun: &DirectionalLight,
) -> Result<Image, RenderError> {
    renderer.set_shadow_settings(ShadowSettings {
        enabled: true,
        soft: true,
        resolution_index: 2,
        distance: 20.0,
    });
    renderer.render_offscreen(
        instances,
        &camera(),
        shadow_view,
        sun,
        [0.0, 0.0, 0.0],
        (64, 64),
    )
}

#[test]
fn directional_shadow_darkens_occluded_surface_and_tracks_map_size()
-> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    assert_eq!(renderer.shadow_map_size(), 0);
    let mesh = cube(1.0);
    let instances = [
        MeshInstance {
            mesh: &mesh,
            model: model(Vec3::new(0.0, 0.0, 0.0), 4.0),
            color: [1.0, 1.0, 1.0],
        },
        MeshInstance {
            mesh: &mesh,
            model: model(Vec3::new(0.0, 3.0, 0.0), 1.5),
            color: [1.0, 1.0, 1.0],
        },
    ];
    let shadow_view = shadow_camera_view();
    let sun = shadow_sun();
    let without_shadows = renderer.render_offscreen(
        &instances,
        &camera(),
        shadow_view,
        &sun,
        [0.0, 0.0, 0.0],
        (64, 64),
    )?;
    assert_eq!(renderer.shadow_map_size(), 0);
    let with_shadows = render_with_shadows(&renderer, &instances, shadow_view, &sun)?;
    assert_eq!(renderer.shadow_map_size(), shadow_map_size(64, 2, 2048));

    renderer.set_shadow_settings(ShadowSettings::disabled());
    assert_eq!(renderer.shadow_map_size(), 0);

    let unshadowed_ground = without_shadows.get_pixel(32, 32);
    let shadowed_ground = with_shadows.get_pixel(32, 32);
    assert!(
        shadowed_ground[0] < unshadowed_ground[0],
        "expected shadowed pixel {shadowed_ground:?} darker than unshadowed {unshadowed_ground:?}"
    );
    assert!(
        shadowed_ground[0] > 0,
        "expected ambient illumination on shadowed pixel, got {shadowed_ground:?}"
    );
    Ok(())
}

#[test]
fn present_mode_for_v_sync_count_selects_vsync_or_no_vsync_fallback() {
    let all_modes = [
        wgpu::PresentMode::Fifo,
        wgpu::PresentMode::Mailbox,
        wgpu::PresentMode::Immediate,
        wgpu::PresentMode::AutoNoVsync,
        wgpu::PresentMode::AutoVsync,
    ];
    assert_eq!(
        present_mode_for_v_sync_count(0, &all_modes),
        wgpu::PresentMode::AutoNoVsync
    );
    assert_eq!(
        present_mode_for_v_sync_count(
            0,
            &[
                wgpu::PresentMode::Fifo,
                wgpu::PresentMode::Immediate,
                wgpu::PresentMode::Mailbox
            ]
        ),
        wgpu::PresentMode::Immediate
    );
    assert_eq!(
        present_mode_for_v_sync_count(0, &[wgpu::PresentMode::Fifo, wgpu::PresentMode::Mailbox]),
        wgpu::PresentMode::Mailbox
    );
    assert_eq!(
        present_mode_for_v_sync_count(0, &[wgpu::PresentMode::Fifo]),
        wgpu::PresentMode::Fifo
    );
    assert_eq!(
        present_mode_for_v_sync_count(1, &all_modes),
        wgpu::PresentMode::Fifo
    );
    assert_eq!(
        present_mode_for_v_sync_count(
            2,
            &[wgpu::PresentMode::AutoVsync, wgpu::PresentMode::Immediate]
        ),
        wgpu::PresentMode::AutoVsync
    );
}

#[test]
fn renderer_tracks_shadow_settings_and_v_sync_count() {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return,
    };
    assert_eq!(renderer.shadow_settings(), ShadowSettings::disabled());
    assert_eq!(renderer.v_sync_count(), 1);
    let updated = ShadowSettings {
        enabled: true,
        soft: false,
        resolution_index: 1,
        distance: 70.0,
    };
    renderer.set_shadow_settings(updated);
    assert_eq!(renderer.shadow_settings(), updated);
    renderer.set_v_sync_count(0);
    assert_eq!(renderer.v_sync_count(), 0);
    renderer.set_v_sync_count(2);
    assert_eq!(renderer.v_sync_count(), 2);
}

#[test]
fn pack_globals_uniform_fits_slot_budget_and_caps_lights_at_max() {
    assert!((GLOBAL_FLOATS * 4) as u64 <= GLOBAL_SLOT);
    assert_eq!(GLOBAL_SLOT % UNIFORM_SLOT, 0);
    let dir_light = light();
    let many_lights = [GpuLight::point(Vec3::new(1.0, 2.0, 3.0), [0.5, 0.6, 0.7], 2.0, 10.0); 10];
    let packed = pack_globals_uniform(&PackGlobalsUniformParams {
        view_proj: Mat4::identity(),
        camera_pos: Vec3::new(0.0, 1.0, -5.0),
        light: &dir_light,
        lights: &many_lights,
        ambient: [0.1, 0.2, 0.3],
        shadow_settings: ShadowSettings::disabled(),
        shadow_size: 0,
        environment: &EnvironmentSettings::default(),
    });
    assert!((packed[48] - 0.1).abs() < 1e-6);
    assert!((packed[49] - 0.2).abs() < 1e-6);
    assert!((packed[50] - 0.3).abs() < 1e-6);
    assert!((packed[51] - MAX_GPU_LIGHTS as f32).abs() < 1e-6);
    assert!((packed[52] - 1.0).abs() < 1e-6);
    assert!((packed[53] - 2.0).abs() < 1e-6);
    assert!((packed[54] - 3.0).abs() < 1e-6);
    assert!((packed[55] - 10.0).abs() < 1e-6);
    assert!((packed[59] - 1.0).abs() < 1e-6);
    assert!((packed[60] - 0.5).abs() < 1e-6);
    assert!((packed[61] - 0.6).abs() < 1e-6);
    assert!((packed[62] - 0.7).abs() < 1e-6);
    assert!((packed[63] - 2.0).abs() < 1e-6);
}

fn make_spot_light() -> GpuLight {
    GpuLight::spot(
        Vec3::new(0.0, 0.0, -3.0),
        Vec3::new(0.0, 0.0, -1.0),
        [0.0, 0.0, 1.0],
        0.8,
        10.0,
        20.0,
        45.0,
    )
}

fn assert_legacy_and_scene_renders_match(
    renderer: &Renderer,
    instances: &[MeshInstance],
    cam: &Camera,
    cam_view: Mat4,
    light: &DirectionalLight,
) -> Result<(), Box<dyn std::error::Error>> {
    let single_legacy =
        renderer.render_offscreen(instances, cam, cam_view, light, [0.0, 0.0, 0.0], (64, 64))?;
    let single_scene = renderer.render_offscreen_scene(
        instances,
        RenderScene {
            camera: cam,
            view: cam_view,
            light,
            background: [0.0, 0.0, 0.0],
        },
        64,
        64,
    )?;
    assert_eq!(single_legacy.pixels, single_scene.pixels);
    Ok(())
}

fn render_with_scene_lights(
    renderer: &Renderer,
    instances: &[MeshInstance],
    scene: RenderScene<'_>,
    lights: &[GpuLight],
    ambient: [f32; 3],
) -> Result<Image, RenderError> {
    renderer.render_offscreen_scene_lights(instances, scene, lights, ambient, 64, 64)
}

fn assert_scene_light_accumulation(
    renderer: &Renderer,
    instances: &[MeshInstance],
    scene: RenderScene<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    let dark = render_with_scene_lights(renderer, instances, scene, &[], [0.0, 0.0, 0.0])?;
    assert_eq!(dark.get_pixel(32, 32), [0, 0, 0]);
    let with_ambient = render_with_scene_lights(renderer, instances, scene, &[], [0.2, 0.0, 0.0])?;
    let ambient_px = with_ambient.get_pixel(32, 32);
    assert!(ambient_px[0] >= 48 && ambient_px[1] == 0 && ambient_px[2] == 0);
    let point_light = GpuLight::point(Vec3::new(0.0, 0.0, -3.0), [0.0, 1.0, 0.0], 0.8, 10.0);
    let with_point =
        render_with_scene_lights(renderer, instances, scene, &[point_light], [0.2, 0.0, 0.0])?;
    let point_px = with_point.get_pixel(32, 32);
    assert!(point_px[0] >= 48 && point_px[1] > 100 && point_px[2] == 0);
    let spot_light = make_spot_light();
    let all_lights = [point_light, spot_light];
    let with_all =
        render_with_scene_lights(renderer, instances, scene, &all_lights, [0.2, 0.0, 0.0])?;
    let all_px = with_all.get_pixel(32, 32);
    assert!(all_px[0] >= 48 && all_px[1] > 100 && all_px[2] > 100);
    Ok(())
}

#[test]
fn point_spot_and_ambient_lights_accumulate_and_empty_matches_single_directional()
-> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let cube_mesh = cube(2.0);
    let instances = [MeshInstance {
        mesh: &cube_mesh,
        model: Mat4::identity(),
        color: [1.0, 1.0, 1.0],
    }];
    let cam = camera();
    let cam_view = view();
    let dir_light = DirectionalLight {
        direction: Vec3::new(0.0, 1.0, 0.0),
        color: [1.0, 1.0, 1.0],
        intensity: 0.4,
    };
    assert_legacy_and_scene_renders_match(&renderer, &instances, &cam, cam_view, &dir_light)?;
    let zero_dir = DirectionalLight {
        direction: Vec3::new(0.0, 1.0, 0.0),
        color: [0.0, 0.0, 0.0],
        intensity: 1.0,
    };
    let zero_scene = RenderScene {
        camera: &cam,
        view: cam_view,
        light: &zero_dir,
        background: [0.0, 0.0, 0.0],
    };
    assert_scene_light_accumulation(&renderer, &instances, zero_scene)?;
    renderer.set_scene_lighting(&[], [0.0, 0.0, 0.0]);
    Ok(())
}

#[test]
fn point_and_spot_lights_attenuate_by_range_and_cone() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let cube_mesh = cube(2.0);
    let instances = [MeshInstance {
        mesh: &cube_mesh,
        model: Mat4::identity(),
        color: [1.0, 1.0, 1.0],
    }];
    let cam = camera();
    let cam_view = view();
    let zero_dir = DirectionalLight {
        direction: Vec3::new(0.0, 1.0, 0.0),
        color: [0.0, 0.0, 0.0],
        intensity: 1.0,
    };
    let scene = RenderScene {
        camera: &cam,
        view: cam_view,
        light: &zero_dir,
        background: [0.0, 0.0, 0.0],
    };
    let center = (32u32, 32u32);
    let in_range_min = 80u8;
    let out_max = 8u8;
    let channel_delta_min = 60u8;

    let point_near = GpuLight::point(Vec3::new(0.0, 0.0, -3.0), [0.0, 1.0, 0.0], 0.8, 4.0);
    let near_img =
        render_with_scene_lights(&renderer, &instances, scene, &[point_near], [0.0, 0.0, 0.0])?;
    let near_px = near_img.get_pixel(center.0, center.1);
    assert!(
        near_px[1] >= in_range_min,
        "point light inside range must light the center pixel, got {near_px:?}"
    );

    let point_far = GpuLight::point(Vec3::new(0.0, 0.0, -3.0), [0.0, 1.0, 0.0], 0.8, 1.0);
    let far_img =
        render_with_scene_lights(&renderer, &instances, scene, &[point_far], [0.0, 0.0, 0.0])?;
    let far_px = far_img.get_pixel(center.0, center.1);
    assert!(
        far_px[1] <= out_max,
        "point light out of range must leave the center pixel dark, got {far_px:?}"
    );
    assert!(
        near_px[1].saturating_sub(far_px[1]) >= channel_delta_min,
        "in-range point light must be clearly brighter than out-of-range, near={near_px:?} far={far_px:?}"
    );

    let spot_in = GpuLight::spot(
        Vec3::new(0.0, 0.0, -3.0),
        Vec3::new(0.0, 0.0, -1.0),
        [0.0, 0.0, 1.0],
        0.8,
        10.0,
        5.0,
        12.0,
    );
    let in_cone_img =
        render_with_scene_lights(&renderer, &instances, scene, &[spot_in], [0.0, 0.0, 0.0])?;
    let in_cone_px = in_cone_img.get_pixel(center.0, center.1);
    assert!(
        in_cone_px[2] >= in_range_min,
        "spot light in cone must light the center pixel, got {in_cone_px:?}"
    );

    let spot_out = GpuLight::spot(
        Vec3::new(0.0, 0.0, -3.0),
        Vec3::new(1.0, 0.0, 0.0),
        [0.0, 0.0, 1.0],
        0.8,
        10.0,
        5.0,
        12.0,
    );
    let out_cone_img =
        render_with_scene_lights(&renderer, &instances, scene, &[spot_out], [0.0, 0.0, 0.0])?;
    let out_cone_px = out_cone_img.get_pixel(center.0, center.1);
    assert!(
        out_cone_px[2] <= out_max,
        "spot light out of cone must leave the center pixel dark, got {out_cone_px:?}"
    );
    assert!(
        in_cone_px[2].saturating_sub(out_cone_px[2]) >= channel_delta_min,
        "in-cone spot light must be clearly brighter than out-of-cone, in={in_cone_px:?} out={out_cone_px:?}"
    );

    renderer.set_scene_lighting(&[], [0.0, 0.0, 0.0]);
    Ok(())
}

#[test]
fn same_texture_sprites_batch_into_one_draw_and_texture_change_breaks_the_run()
-> Result<(), Box<dyn std::error::Error>> {
    use std::sync::Arc;
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let texture = Arc::new(Image::new(2, 2));
    let other = Arc::new(Image::new(2, 2));
    let make = |texture: &Arc<Image>, order: i32| Sprite {
        texture: Arc::clone(texture),
        model: model(Vec3::new(f32::from(order as i16), 0.0, 0.0), 1.0),
        color: [1.0, 1.0, 1.0, 1.0],
        sorting_layer: 0,
        sorting_order: order,
    };
    let batched = vec![make(&texture, 0), make(&texture, 1), make(&texture, 2)];
    let runs = renderer.prepare_sprite_runs(&batched)?;
    assert_eq!(
        runs.len(),
        1,
        "expected one batched draw for the texture run"
    );
    assert_eq!(
        runs[0].mesh.index_count, 18,
        "expected three expanded quads"
    );

    let split = vec![make(&texture, 0), make(&other, 1), make(&texture, 2)];
    let runs = renderer.prepare_sprite_runs(&split)?;
    assert_eq!(runs.len(), 3, "expected a texture change to break the run");
    assert!(runs.iter().all(|run| run.mesh.index_count == 6));
    Ok(())
}

#[test]
fn batched_sprites_render_expected_pixels() -> Result<(), Box<dyn std::error::Error>> {
    use std::sync::Arc;
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let mut texture = Image::new(2, 2);
    for pixel in &mut texture.pixels {
        *pixel = [255, 255, 255];
    }
    let texture = Arc::new(texture);
    let make = |x: f32, z: f32, color: [f32; 4]| Sprite {
        texture: Arc::clone(&texture),
        model: model(Vec3::new(x, 0.0, z), 1.0),
        color,
        sorting_layer: 0,
        sorting_order: 0,
    };
    let sprites = vec![
        make(-0.75, -0.3, [1.0, 1.0, 1.0, 1.0]),
        make(0.0, 0.0, [1.0, 0.0, 0.0, 1.0]),
        make(0.75, -0.3, [1.0, 1.0, 1.0, 1.0]),
    ];
    renderer.set_sprites(sprites);
    let image = renderer.render_offscreen(
        &[],
        &Camera::orthographic(2.0, 1.0, 0.1, 100.0),
        view(),
        &DirectionalLight {
            direction: Vec3::new(0.0, 0.0, -1.0),
            color: [1.0, 1.0, 1.0],
            intensity: 0.0,
        },
        [0.0, 0.0, 0.0],
        (64, 64),
    )?;
    renderer.set_sprites(Vec::new());
    assert_eq!(image.get_pixel(16, 32), [255, 255, 255]);
    assert_eq!(image.get_pixel(26, 32), [255, 0, 0]);
    assert_eq!(image.get_pixel(32, 32), [255, 0, 0]);
    assert_eq!(image.get_pixel(38, 32), [255, 255, 255]);
    assert_eq!(image.get_pixel(48, 32), [255, 255, 255]);
    assert_eq!(image.get_pixel(0, 0), [0, 0, 0]);
    Ok(())
}

#[test]
fn identical_sprite_frames_reuse_retained_run_buffers() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let texture = Arc::new(Image::new(2, 2));
    let make = |x: f32| Sprite {
        texture: Arc::clone(&texture),
        model: model(Vec3::new(x, 0.0, 0.0), 1.0),
        color: [1.0, 1.0, 1.0, 1.0],
        sorting_layer: 0,
        sorting_order: 0,
    };
    let sprites = vec![make(0.0), make(1.0), make(2.0)];
    renderer.set_sprites(sprites.clone());
    let first = renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    let after_first = renderer.sprite_run_upload_count();
    assert_eq!(after_first, 1, "one run uploaded on the first frame");
    for _ in 0..2 {
        renderer.set_sprites(sprites.clone());
        let again = renderer.render_offscreen(
            &[],
            &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
            view(),
            &light(),
            BACKGROUND,
            (64, 64),
        )?;
        assert_eq!(first, again, "identical frames must render identically");
    }
    assert_eq!(
        renderer.sprite_run_upload_count(),
        after_first,
        "unchanged frames must upload no new run geometry"
    );
    Ok(())
}

#[test]
fn changed_sprite_reuploads_only_its_own_run() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let texture = Arc::new(Image::new(2, 2));
    let make = |x: f32, color: [f32; 4]| Sprite {
        texture: Arc::clone(&texture),
        model: model(Vec3::new(x, 0.0, 0.0), 1.0),
        color,
        sorting_layer: 0,
        sorting_order: 0,
    };
    let red = [1.0, 0.0, 0.0, 1.0];
    let base = vec![make(0.0, red), make(1.0, red), make(2.0, red)];
    renderer.set_sprites(base.clone());
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(renderer.sprite_run_upload_count(), 1);

    // One color change inside the single run: the run key changes, so that
    // run alone re-uploads (delta 1).
    let mut changed = base.clone();
    changed[1].color = [0.0, 1.0, 0.0, 1.0];
    renderer.set_sprites(changed);
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(
        renderer.sprite_run_upload_count(),
        2,
        "the changed run re-uploads exactly once"
    );

    // Two separate runs (textures split), one sprite moves: only that run
    // re-uploads; the sibling run keeps its buffers.
    let a = Arc::new(Image::new(2, 2));
    let b = Arc::new(Image::new(2, 2));
    let split = vec![
        Sprite {
            texture: Arc::clone(&a),
            ..make(0.0, red)
        },
        Sprite {
            texture: Arc::clone(&a),
            ..make(1.0, red)
        },
        Sprite {
            texture: Arc::clone(&b),
            ..make(2.0, red)
        },
    ];
    renderer.set_sprites(split.clone());
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(
        renderer.sprite_run_upload_count(),
        4,
        "both split runs upload once"
    );
    let untouched = {
        let cache = lock(&renderer.cache);
        cache.sprite_runs.get(&sprite_run_key(&split[2..])).cloned()
    };
    let mut moved = split.clone();
    moved[1].model = model(Vec3::new(1.5, 0.0, 0.0), 1.0);
    renderer.set_sprites(moved);
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(
        renderer.sprite_run_upload_count(),
        5,
        "only the run containing the moved sprite re-uploads"
    );
    let retained = {
        let cache = lock(&renderer.cache);
        cache.sprite_runs.get(&sprite_run_key(&split[2..])).cloned()
    };
    assert_eq!(
        untouched.as_ref().map(|b| b.index_count),
        retained.as_ref().map(|b| b.index_count),
        "untouched run keeps its geometry"
    );
    assert!(
        untouched
            .zip(retained)
            .is_some_and(|(a, b)| a.vertices == b.vertices),
        "untouched run keeps the same GPU buffer"
    );
    Ok(())
}

#[test]
fn invalidating_the_resource_cache_uploads_retained_runs_again()
-> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let texture = Arc::new(Image::new(2, 2));
    let make = |x: f32| Sprite {
        texture: Arc::clone(&texture),
        model: model(Vec3::new(x, 0.0, 0.0), 1.0),
        color: [1.0, 1.0, 1.0, 1.0],
        sorting_layer: 0,
        sorting_order: 0,
    };
    let sprites = vec![make(0.0), make(1.0)];
    renderer.set_sprites(sprites.clone());
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(renderer.sprite_run_upload_count(), 1);
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(
        renderer.sprite_run_upload_count(),
        1,
        "second frame reuses the retained run"
    );
    renderer.invalidate_resource_cache();
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(
        renderer.sprite_run_upload_count(),
        2,
        "invalidate clears retained runs so the next frame re-uploads"
    );
    assert!(
        !lock(&renderer.cache).sprite_runs.is_empty(),
        "the rendering frame re-inserts its runs after invalidation"
    );
    // A destroyed sprite frees its retained buffers on the next prepare.
    renderer.set_sprites(vec![make(0.0)]);
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    let retained = lock(&renderer.cache).sprite_runs.len();
    assert_eq!(retained, 1, "runs of destroyed sprites are dropped");
    Ok(())
}

fn retained_model(translation: f32) -> Mat4 {
    Mat4::from_cols_array([
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        translation,
        0.0,
        0.0,
        1.0,
    ])
}

fn retained_constants(slot: u32, translation: f32) -> [f32; retained::CONSTANT_FLOATS] {
    retained::object_constants(
        retained_model(translation),
        [1.0, 1.0, 1.0],
        1.0,
        slot + 1,
        FULL_UV_RECT,
    )
}

fn flush_pending(slots: &mut retained::RetainedSlots) {
    for range in slots.pending_ranges() {
        slots.clear_pending(range);
    }
}

#[test]
fn retained_slots_upload_every_object_range_for_the_initial_scene() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        assert!(slots.set_constants(slot as usize, &retained_constants(slot, slot as f32)));
    }
    let ranges = slots.pending_ranges();
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].first, 0);
    assert_eq!(ranges[0].count, 3);
}

#[test]
fn retained_slots_upload_no_ranges_for_an_unchanged_scene() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    for slot in 0..3u32 {
        assert!(!slots.set_constants(slot as usize, &retained_constants(slot, slot as f32)));
    }
    assert!(slots.pending_ranges().is_empty());
}

#[test]
fn retained_slots_upload_one_aligned_range_for_a_single_change() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    assert!(slots.set_constants(1, &retained_constants(1, 9.0)));
    let ranges = slots.pending_ranges();
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].first, 1);
    assert_eq!(ranges[0].count, 1);
    let byte_offset = GLOBAL_SLOT + UNIFORM_SLOT * u64::from(ranges[0].first);
    assert_eq!(byte_offset % UNIFORM_SLOT, 0);
    assert_eq!(UNIFORM_SLOT * u64::from(ranges[0].count) % UNIFORM_SLOT, 0);
}

#[test]
fn retained_slots_clear_removed_slots_and_rewrite_reused_slots() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    assert!(slots.remove_slot(1));
    let start = retained::SLOT_FLOATS;
    let staged = slots.staging();
    assert!(
        staged[start..start + retained::CONSTANT_FLOATS]
            .iter()
            .all(|value| *value == 0.0)
    );
    let ranges = slots.pending_ranges();
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].first, 1);
    assert_eq!(ranges[0].count, 1);
    flush_pending(&mut slots);
    assert!(slots.set_constants(1, &retained_constants(1, 42.0)));
    let staged = slots.staging();
    assert_eq!(staged[start + 12], 42.0);
    assert_eq!(staged[start + 20], 2.0);
}

#[test]
fn retained_slots_repopulate_once_after_a_gpu_reset() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    assert!(slots.pending_ranges().is_empty());
    slots.invalidate_gpu();
    let ranges = slots.pending_ranges();
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].first, 0);
    assert_eq!(ranges[0].count, 3);
    flush_pending(&mut slots);
    assert!(slots.pending_ranges().is_empty());
}

fn retained_slot_constants(slots: &retained::RetainedSlots, slot: usize) -> &[f32] {
    let start = slot * retained::SLOT_FLOATS;
    &slots.staging()[start..start + retained::CONSTANT_FLOATS]
}

#[test]
fn retained_initial_population_plans_one_aligned_write_per_live_slot() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        assert!(slots.set_constants(slot as usize, &retained_constants(slot, slot as f32)));
    }
    let writes = planned_object_writes(&slots);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].range.first, 0);
    assert_eq!(writes[0].range.count, 3);
    assert_eq!(writes[0].byte_offset, object_slot_byte_offset(0));
    assert_eq!(writes[0].byte_offset % UNIFORM_SLOT, 0);
    let bytes = UNIFORM_SLOT * u64::from(writes[0].range.count);
    assert_eq!(
        bytes,
        (writes[0].range.count as usize * retained::SLOT_FLOATS * 4) as u64
    );
    assert_eq!(bytes % UNIFORM_SLOT, 0);
    for slot in 0..3usize {
        assert_eq!(
            retained_slot_constants(&slots, slot),
            &retained_constants(slot as u32, slot as f32)[..]
        );
    }
}

#[test]
fn retained_settled_frame_plans_no_object_writes() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    for slot in 0..3u32 {
        assert!(!slots.set_constants(slot as usize, &retained_constants(slot, slot as f32)));
    }
    assert!(planned_object_writes(&slots).is_empty());
}

#[test]
fn retained_single_mutation_plans_exactly_one_aligned_write() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    assert!(slots.set_constants(1, &retained_constants(1, 9.0)));
    let writes = planned_object_writes(&slots);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].range.first, 1);
    assert_eq!(writes[0].range.count, 1);
    assert_eq!(writes[0].byte_offset, object_slot_byte_offset(1));
    assert_eq!(writes[0].byte_offset % UNIFORM_SLOT, 0);
    assert_eq!(
        retained_slot_constants(&slots, 1),
        &retained_constants(1, 9.0)[..]
    );
}

#[test]
fn retained_removal_and_slot_reuse_plan_only_the_new_constants() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    assert!(slots.remove_slot(1));
    let writes = planned_object_writes(&slots);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].range.first, 1);
    assert_eq!(writes[0].range.count, 1);
    assert!(
        retained_slot_constants(&slots, 1)
            .iter()
            .all(|value| *value == 0.0)
    );
    flush_pending(&mut slots);
    let reused =
        retained::object_constants(retained_model(42.0), [1.0, 1.0, 1.0], 1.0, 99, FULL_UV_RECT);
    assert!(slots.set_constants(1, &reused));
    let writes = planned_object_writes(&slots);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].range.first, 1);
    assert_eq!(writes[0].range.count, 1);
    assert_eq!(retained_slot_constants(&slots, 1), &reused[..]);
    assert_eq!(retained_slot_constants(&slots, 1)[20], 99.0);
}

#[test]
fn retained_capacity_growth_preserves_slot_offsets_and_repopulates_once() {
    let mut slots = retained::RetainedSlots::new(2);
    for slot in 0..2u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    let staged: Vec<f32> = slots.staging()[..2 * retained::SLOT_FLOATS].to_vec();
    slots.grow(64);
    assert_eq!(slots.staging()[..staged.len()], staged[..]);
    let writes = planned_object_writes(&slots);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].range.first, 0);
    assert_eq!(writes[0].range.count, 2);
    for slot in 0..2usize {
        assert_eq!(
            object_slot_byte_offset(slot),
            GLOBAL_SLOT + UNIFORM_SLOT * slot as u64
        );
        assert_eq!(object_slot_byte_offset(slot) % UNIFORM_SLOT, 0);
        assert_eq!(
            object_slot_byte_offset(slot) - GLOBAL_SLOT,
            (slot * retained::SLOT_FLOATS * 4) as u64
        );
    }
}

#[test]
fn retained_draw_items_keep_their_slot_and_object_id() {
    let mesh = cube(1.0);
    let material = &crate::model::DEFAULT_MATERIAL;
    let draws = [RetainedDraw {
        slot: 3,
        object_id: 42,
        instance: GpuMaterialInstance {
            mesh: &mesh,
            attributes: None,
            model: retained_model(1.0),
            color: [0.5, 0.25, 0.75, 1.0],
            material,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
        },
    }];
    let items = retained_draw_items(&draws);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].slot, 3);
    assert_eq!(items[0].object_id, 42);
    assert_eq!(items[0].alpha, effective_alpha(material));
    assert_eq!(items[0].instance.model, retained_model(1.0));
    assert_eq!(items[0].instance.color, [0.5, 0.25, 0.75]);
}

#[test]
fn renderer_retained_updates_report_queue_facing_upload_counts()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(renderer) = renderer_or_skip() else {
        return Ok(());
    };
    let updates = vec![
        RetainedObjectUpdate {
            slot: 0,
            object_id: 1,
            model: retained_model(0.0),
            color: [1.0, 1.0, 1.0],
            alpha: 1.0,
        },
        RetainedObjectUpdate {
            slot: 1,
            object_id: 2,
            model: retained_model(1.0),
            color: [1.0, 1.0, 1.0],
            alpha: 1.0,
        },
        RetainedObjectUpdate {
            slot: 2,
            object_id: 3,
            model: retained_model(2.0),
            color: [1.0, 1.0, 1.0],
            alpha: 1.0,
        },
    ];
    let first = renderer.update_retained_objects(&updates, &[])?;
    assert_eq!(first.ranges, 1);
    assert_eq!(first.slots, 3);
    let second = renderer.update_retained_objects(&updates, &[])?;
    assert_eq!(second.ranges, 0);
    assert_eq!(second.slots, 0);
    let mut changed = updates.clone();
    changed[1].model = retained_model(5.0);
    let third = renderer.update_retained_objects(&changed, &[])?;
    assert_eq!(third.ranges, 1);
    assert_eq!(third.slots, 1);
    let removed = renderer.update_retained_objects(&[], &[1])?;
    assert_eq!(removed.ranges, 1);
    assert_eq!(removed.slots, 1);
    Ok(())
}

#[test]
fn renderer_legacy_frames_upload_only_dirty_object_ranges() -> Result<(), Box<dyn std::error::Error>>
{
    let Some(renderer) = renderer_or_skip() else {
        return Ok(());
    };
    let mesh = cube(0.5);
    let instances = [
        GpuInstance {
            mesh: &mesh,
            model: retained_model(0.0),
            color: [1.0, 1.0, 1.0],
            lit: false,
        },
        GpuInstance {
            mesh: &mesh,
            model: retained_model(2.0),
            color: [1.0, 1.0, 1.0],
            lit: false,
        },
    ];
    let baseline = renderer.object_upload_count();
    let baseline_slots = renderer.object_upload_slot_count();
    renderer.render_offscreen_with(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(renderer.object_upload_count() - baseline, 1);
    assert_eq!(renderer.object_upload_slot_count() - baseline_slots, 2);
    let baseline = renderer.object_upload_count();
    renderer.render_offscreen_with(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(renderer.object_upload_count() - baseline, 0);
    let mut moved = instances.to_vec();
    moved[1].model = retained_model(3.0);
    let baseline = renderer.object_upload_count();
    let baseline_slots = renderer.object_upload_slot_count();
    renderer.render_offscreen_with(&moved, &camera(), view(), &light(), BACKGROUND, (64, 64))?;
    assert_eq!(renderer.object_upload_count() - baseline, 1);
    assert_eq!(renderer.object_upload_slot_count() - baseline_slots, 1);
    Ok(())
}

/// Screen position of a world point for the offscreen camera these tests use:
/// it sits at z = -5, looks towards +z and has a 60 degree vertical field of
/// view, so the visible half width at depth `d` is `d * tan(30 degrees)`.
fn project_to_screen(world: Vec3, size: u32) -> (u32, u32) {
    let depth = 5.0 + world.z;
    let half_extent = depth * (30.0f32).to_radians().tan();
    let x = (world.x / half_extent * 0.5 + 0.5) * size as f32;
    let y = (0.5 - world.y / half_extent * 0.5) * size as f32;
    (x.round() as u32, y.round() as u32)
}

/// Two cubes that share a mesh and a lit state, so the transform and the
/// colour are the only per-instance differences between them.
fn same_key_cubes(mesh: &Mesh) -> [GpuInstance<'_>; 2] {
    [
        GpuInstance {
            mesh,
            model: model(Vec3::new(-1.2, 0.0, 0.0), 1.0),
            color: [1.0, 0.0, 0.0],
            lit: true,
        },
        GpuInstance {
            mesh,
            model: model(Vec3::new(1.2, 0.0, 0.0), 1.0),
            color: [0.0, 1.0, 0.0],
            lit: true,
        },
    ]
}

/// Pixels whose colour differs between two frames.
fn changed_pixels(without: &Image, with: &Image) -> Vec<(u32, u32)> {
    let mut changed = Vec::new();
    for y in 0..without.height {
        for x in 0..without.width {
            if without.get_pixel(x, y) != with.get_pixel(x, y) {
                changed.push((x, y));
            }
        }
    }
    changed
}

#[test]
fn opaque_objects_sharing_a_key_render_as_one_instanced_batch()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(renderer) = renderer_or_skip() else {
        return Ok(());
    };
    let mesh = cube(1.0);
    let instances = same_key_cubes(&mesh);
    let frame = renderer.render_offscreen_with(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    assert_eq!(
        renderer.opaque_batch_count(),
        1,
        "two cubes that share a mesh and a lit state must submit one opaque batch"
    );
    assert_eq!(
        renderer.opaque_instance_count(),
        2,
        "the single opaque batch must carry both cubes"
    );
    let (left_x, left_y) = project_to_screen(Vec3::new(-1.2, 0.0, 0.0), WIDTH);
    let (right_x, right_y) = project_to_screen(Vec3::new(1.2, 0.0, 0.0), WIDTH);
    let left = frame.get_pixel(left_x, left_y);
    let right = frame.get_pixel(right_x, right_y);
    assert!(
        left[0] > left[1] && left[0] > left[2],
        "the left cube must render red, got {left:?}"
    );
    assert!(
        right[1] > right[0] && right[1] > right[2],
        "the right cube must render green, got {right:?}"
    );
    assert_ne!(
        left, right,
        "the two cubes of one batch must keep their own colour"
    );
    Ok(())
}

#[test]
fn instanced_objects_capture_distinct_object_ids() -> Result<(), Box<dyn std::error::Error>> {
    let Some(renderer) = renderer_or_skip() else {
        return Ok(());
    };
    let mesh = cube(1.0);
    let instances = [
        CaptureInstance {
            name: "left",
            mesh: &mesh,
            model: model(Vec3::new(-1.2, 0.0, 0.0), 1.0),
            color: [1.0, 0.0, 0.0],
            lit: true,
        },
        CaptureInstance {
            name: "right",
            mesh: &mesh,
            model: model(Vec3::new(1.2, 0.0, 0.0), 1.0),
            color: [0.0, 1.0, 0.0],
            lit: true,
        },
    ];
    let frame = renderer.render_offscreen_with_ids(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    let (left_x, left_y) = project_to_screen(Vec3::new(-1.2, 0.0, 0.0), WIDTH);
    let (right_x, right_y) = project_to_screen(Vec3::new(1.2, 0.0, 0.0), WIDTH);
    let left_id = frame.id_map[(left_y as usize) * (WIDTH as usize) + left_x as usize];
    let right_id = frame.id_map[(right_y as usize) * (WIDTH as usize) + right_x as usize];
    assert_ne!(
        left_id, right_id,
        "the two cubes of one batch must capture distinct object ids"
    );
    assert!(
        left_id != 0 && right_id != 0,
        "both cubes must capture an object id, got {left_id} and {right_id}"
    );
    let mut ids: Vec<u32> = frame.id_map.iter().copied().filter(|id| *id != 0).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(
        ids.len(),
        2,
        "the capture target must hold one id per instance, got {ids:?}"
    );
    assert_eq!(left_id, 1, "the left cube must capture the first object id");
    assert_eq!(
        right_id, 2,
        "the right cube must capture the second object id"
    );
    Ok(())
}

#[test]
fn opaque_batches_split_on_lit_state_and_material_binding() -> Result<(), Box<dyn std::error::Error>>
{
    let mesh = cube(1.0);
    {
        let Some(renderer) = renderer_or_skip() else {
            return Ok(());
        };
        let instances = same_key_cubes(&mesh);
        renderer.render_offscreen_with(
            &instances,
            &camera(),
            view(),
            &light(),
            BACKGROUND,
            (WIDTH, HEIGHT),
        )?;
        assert_eq!(
            renderer.opaque_batch_count(),
            1,
            "two cubes with the same mesh and lit state must share one batch"
        );
        assert_eq!(
            renderer.opaque_instance_count(),
            2,
            "the shared batch must carry both cubes"
        );
    }
    {
        let Some(renderer) = renderer_or_skip() else {
            return Ok(());
        };
        let instances = [
            GpuInstance {
                mesh: &mesh,
                model: model(Vec3::new(-1.2, 0.0, 0.0), 1.0),
                color: [1.0, 0.0, 0.0],
                lit: true,
            },
            GpuInstance {
                mesh: &mesh,
                model: model(Vec3::new(1.2, 0.0, 0.0), 1.0),
                color: [0.0, 1.0, 0.0],
                lit: false,
            },
        ];
        renderer.render_offscreen_with(
            &instances,
            &camera(),
            view(),
            &light(),
            BACKGROUND,
            (WIDTH, HEIGHT),
        )?;
        assert_eq!(
            renderer.opaque_batch_count(),
            2,
            "a lit cube and an unlit cube must not share a batch"
        );
        assert_eq!(
            renderer.opaque_instance_count(),
            2,
            "the two cubes must still reach the opaque pass"
        );
    }
    {
        let Some(renderer) = renderer_or_skip() else {
            return Ok(());
        };
        let matte = Material::plain();
        let smooth = Material {
            smoothness: 0.75,
            ..Material::plain()
        };
        let instances = [
            GpuMaterialInstance {
                mesh: &mesh,
                attributes: None,
                model: model(Vec3::new(-1.2, 0.0, 0.0), 1.0),
                color: [1.0, 0.0, 0.0, 1.0],
                material: &matte,
                uv_rect: [0.0, 0.0, 1.0, 1.0],
            },
            GpuMaterialInstance {
                mesh: &mesh,
                attributes: None,
                model: model(Vec3::new(1.2, 0.0, 0.0), 1.0),
                color: [0.0, 1.0, 0.0, 1.0],
                material: &smooth,
                uv_rect: [0.0, 0.0, 1.0, 1.0],
            },
        ];
        renderer.render_offscreen_materials(
            &instances,
            &camera(),
            view(),
            &light(),
            BACKGROUND,
            (WIDTH, HEIGHT),
        )?;
        assert_eq!(
            renderer.opaque_batch_count(),
            2,
            "cubes with different material bindings must not share a batch"
        );
        assert_eq!(
            renderer.opaque_instance_count(),
            2,
            "the two cubes must still reach the opaque pass"
        );
    }
    {
        let Some(renderer) = renderer_or_skip() else {
            return Ok(());
        };
        let matte = Material::plain();
        let instances = [
            GpuMaterialInstance {
                mesh: &mesh,
                attributes: None,
                model: model(Vec3::new(-1.2, 0.0, 0.0), 1.0),
                color: [1.0, 0.0, 0.0, 1.0],
                material: &matte,
                uv_rect: [0.0, 0.0, 1.0, 1.0],
            },
            GpuMaterialInstance {
                mesh: &mesh,
                attributes: None,
                model: model(Vec3::new(1.2, 0.0, 0.0), 1.0),
                color: [0.0, 1.0, 0.0, 1.0],
                material: &matte,
                uv_rect: [0.0, 0.0, 1.0, 1.0],
            },
        ];
        renderer.render_offscreen_materials(
            &instances,
            &camera(),
            view(),
            &light(),
            BACKGROUND,
            (WIDTH, HEIGHT),
        )?;
        assert_eq!(
            renderer.opaque_batch_count(),
            1,
            "cubes with the same mesh and material binding must share one batch"
        );
        assert_eq!(
            renderer.opaque_instance_count(),
            2,
            "the shared batch must carry both cubes"
        );
    }
    Ok(())
}

#[test]
fn blended_and_shadow_casting_objects_keep_their_render_paths()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(renderer) = renderer_or_skip() else {
        return Ok(());
    };
    let mesh = cube(1.0);
    let matte = Material::plain();
    let blended = Material {
        alpha: 0.5,
        blend: BlendMode::Blend,
        ..Material::plain()
    };
    let instances = [
        GpuMaterialInstance {
            mesh: &mesh,
            attributes: None,
            model: model(Vec3::new(-1.2, 0.0, 0.0), 1.0),
            color: [0.0, 0.0, 1.0, 1.0],
            material: &matte,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
        },
        GpuMaterialInstance {
            mesh: &mesh,
            attributes: None,
            model: model(Vec3::new(1.2, 0.0, 0.0), 1.0),
            color: [0.0, 0.0, 1.0, 1.0],
            material: &matte,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
        },
        GpuMaterialInstance {
            mesh: &mesh,
            attributes: None,
            model: model(Vec3::new(-1.2, 0.0, -1.0), 1.0),
            color: [1.0, 0.0, 0.0, 1.0],
            material: &blended,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
        },
    ];
    let ambient_only = DirectionalLight {
        direction: Vec3::new(0.4, 0.7, 0.6),
        color: [1.0, 1.0, 1.0],
        intensity: 0.0,
    };
    let frame = renderer.render_offscreen_materials(
        &instances,
        &camera(),
        view(),
        &ambient_only,
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    assert_eq!(
        renderer.opaque_batch_count(),
        1,
        "the blended cube must not join an opaque batch"
    );
    assert_eq!(
        renderer.opaque_instance_count(),
        2,
        "only the two opaque cubes belong to the opaque pass"
    );
    let (blend_x, blend_y) = project_to_screen(Vec3::new(-1.2, 0.0, -1.0), WIDTH);
    let blended_pixel = frame.get_pixel(blend_x, blend_y);
    assert!(
        (i32::from(blended_pixel[0]) - 128).abs() <= 2
            && blended_pixel[1] == 0
            && (i32::from(blended_pixel[2]) - 128).abs() <= 2,
        "expected the blended cube over the opaque one near [128, 0, 128], got {blended_pixel:?}"
    );

    let shadow_instances = [
        GpuInstance {
            mesh: &mesh,
            model: model(Vec3::new(0.0, 0.0, 0.0), 4.0),
            color: [1.0, 1.0, 1.0],
            lit: true,
        },
        GpuInstance {
            mesh: &mesh,
            model: model(Vec3::new(0.0, 3.0, 0.0), 1.5),
            color: [1.0, 1.0, 1.0],
            lit: true,
        },
    ];
    renderer.set_shadow_settings(ShadowSettings::disabled());
    let without_shadows = renderer.render_offscreen_with(
        &shadow_instances,
        &camera(),
        shadow_camera_view(),
        &shadow_sun(),
        [0.0, 0.0, 0.0],
        (64, 64),
    )?;
    renderer.set_shadow_settings(ShadowSettings {
        enabled: true,
        soft: true,
        resolution_index: 2,
        distance: 20.0,
    });
    let with_shadows = renderer.render_offscreen_with(
        &shadow_instances,
        &camera(),
        shadow_camera_view(),
        &shadow_sun(),
        [0.0, 0.0, 0.0],
        (64, 64),
    )?;
    assert!(
        renderer.shadow_map_size() > 0,
        "the shadow map must exist while shadows are enabled"
    );
    let unshadowed_ground = without_shadows.get_pixel(32, 32);
    let shadowed_ground = with_shadows.get_pixel(32, 32);
    assert!(
        shadowed_ground[0] < unshadowed_ground[0],
        "expected the shadowed pixel {shadowed_ground:?} darker than the unshadowed {unshadowed_ground:?}"
    );
    Ok(())
}

#[test]
fn repeated_frames_upload_no_instance_data_and_one_change_uploads_one_object()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(renderer) = renderer_or_skip() else {
        return Ok(());
    };
    let mesh = cube(1.0);
    let instances = same_key_cubes(&mesh);
    let first = renderer.render_offscreen_with(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    let batches = renderer.opaque_batch_count();
    let batched_instances = renderer.opaque_instance_count();
    let uploads = renderer.object_upload_count();
    let uploaded_slots = renderer.object_upload_slot_count();
    let mesh_uploads = renderer.mesh_upload_count();
    let second = renderer.render_offscreen_with(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    assert_eq!(
        renderer.object_upload_count(),
        uploads,
        "an unchanged frame must not upload object data again"
    );
    assert_eq!(
        renderer.object_upload_slot_count(),
        uploaded_slots,
        "an unchanged frame must not upload object slots again"
    );
    assert_eq!(
        renderer.mesh_upload_count(),
        mesh_uploads,
        "an unchanged frame must not upload the mesh again"
    );
    assert_eq!(
        renderer.opaque_batch_count(),
        batches,
        "an unchanged frame must keep the same opaque batching"
    );
    assert_eq!(
        renderer.opaque_instance_count(),
        batched_instances,
        "an unchanged frame must keep the same instance count"
    );
    assert!(
        changed_pixels(&first, &second).is_empty(),
        "an unchanged frame must render the same image"
    );

    let mut moved = instances.to_vec();
    moved[0].model = model(Vec3::new(-0.6, 0.0, 0.0), 1.0);
    let uploads = renderer.object_upload_count();
    let uploaded_slots = renderer.object_upload_slot_count();
    let third = renderer.render_offscreen_with(
        &moved,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    assert_eq!(
        renderer.object_upload_count() - uploads,
        1,
        "one changed object must upload one object range"
    );
    assert_eq!(
        renderer.object_upload_slot_count() - uploaded_slots,
        1,
        "one changed object must upload only that object's slot, not the whole batch"
    );
    assert_eq!(
        renderer.opaque_batch_count(),
        batches,
        "one changed object must keep the same opaque batching"
    );
    assert_eq!(
        renderer.opaque_instance_count(),
        batched_instances,
        "one changed object must keep the same instance count"
    );
    let changed = changed_pixels(&second, &third);
    assert!(!changed.is_empty(), "moving one cube must change the frame");
    for (x, y) in changed {
        assert!(
            x < WIDTH / 2,
            "the untouched cube must keep its pixels, but ({x}, {y}) changed"
        );
    }
    Ok(())
}

#[test]
fn instance_arena_survives_a_frame_without_opaque_meshes() {
    let Some(renderer) = renderer_or_skip() else {
        return;
    };
    let device = renderer.device();
    let queue = renderer.queue();
    let record = mesh_instancing::record_bytes(
        &Mat4::identity(),
        [1.0, 1.0, 1.0, 1.0],
        1,
        [0.0, 0.0, 1.0, 1.0],
    );
    let mut arena = mesh_instancing::InstanceArena::new(device);
    arena.update(device, queue, &[record]);
    arena.update(device, queue, &[]);
    arena.update(device, queue, &[record]);
}

fn sprite_image(rgb: [u8; 3]) -> Rgba8 {
    let mut pixels = Vec::with_capacity(16);
    for _ in 0..4 {
        pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    Rgba8 {
        width: 2,
        height: 2,
        pixels,
    }
}

fn canvas_target(
    renderer: &Renderer,
    width: u32,
    height: u32,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = renderer.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("canvas-target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn draw_canvas(
    renderer: &Renderer,
    target_view: &wgpu::TextureView,
    size: (u32, u32),
    canvas: &[CanvasUiItem],
) -> Result<(), RenderError> {
    let scene = RenderScene {
        camera: &camera(),
        view: view(),
        light: &light(),
        background: BACKGROUND,
    };
    renderer.render_frame_to_view(
        target_view,
        wgpu::TextureFormat::Rgba8Unorm,
        &SurfaceFrame {
            instances: &[],
            scene,
            size,
            overlay: &[],
            canvas,
        },
    )
}

fn sprite_rect(x: f32, sprite: &std::sync::Arc<Rgba8>) -> CanvasUiItem {
    CanvasUiItem::Rect(CanvasRect {
        rect: [x, 0.0, 12.0, 12.0],
        color: [1.0, 1.0, 1.0, 1.0],
        sprite: Some(std::sync::Arc::clone(sprite)),
        ..CanvasRect::default()
    })
}

#[test]
fn canvas_items_with_one_texture_group_into_one_run() {
    let red = std::sync::Arc::new(sprite_image([255, 0, 0]));
    let blue = std::sync::Arc::new(sprite_image([0, 0, 255]));
    let items = vec![
        sprite_rect(0.0, &red),
        sprite_rect(16.0, &red),
        sprite_rect(32.0, &red),
    ];
    let runs = ui_draw_runs(&items);
    assert_eq!(
        runs.len(),
        1,
        "the items of one texture must group into one run"
    );
    assert_eq!(runs[0].start, 0);
    assert_eq!(runs[0].end, 3);
    assert_eq!(runs[0].source, UiTextureSource::Sprite(red.as_ref()));
    let mixed = vec![
        sprite_rect(0.0, &red),
        sprite_rect(16.0, &red),
        sprite_rect(32.0, &blue),
        sprite_rect(48.0, &red),
    ];
    let runs = ui_draw_runs(&mixed);
    assert_eq!(runs.len(), 3, "a texture change must break the run");
    assert_eq!(runs[0].start, 0);
    assert_eq!(runs[0].end, 2);
    assert_eq!(runs[1].start, 2);
    assert_eq!(runs[1].end, 3);
    assert_eq!(runs[2].start, 3);
    assert_eq!(runs[2].end, 4);
}

#[test]
fn canvas_items_with_one_texture_draw_in_one_call() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let (target, view) = canvas_target(&renderer, WIDTH, HEIGHT);
    let red = std::sync::Arc::new(sprite_image([255, 0, 0]));
    let items: Vec<CanvasUiItem> = (0..6)
        .map(|index| sprite_rect(index as f32 * 16.0, &red))
        .collect();
    let baseline = renderer.ui_draw_call_count();
    for item in &items {
        draw_canvas(
            &renderer,
            &view,
            (WIDTH, HEIGHT),
            std::slice::from_ref(item),
        )?;
    }
    let unbatched = renderer.ui_draw_call_count() - baseline;
    let baseline = renderer.ui_draw_call_count();
    draw_canvas(&renderer, &view, (WIDTH, HEIGHT), &items)?;
    let batched = renderer.ui_draw_call_count() - baseline;
    eprintln!(
        "canvas draw calls for {} items of one texture: {unbatched} one item per frame, {batched} batched",
        items.len()
    );
    assert_eq!(
        unbatched, 6,
        "one item per frame must draw one call per item"
    );
    assert_eq!(batched, 1, "the items of one texture must draw as one call");
    let data = read_texture_pixels(&renderer, &target, WIDTH, HEIGHT)?;
    let bytes_per_row = align_up(u64::from(WIDTH) * 4, COPY_ROW_ALIGNMENT);
    for index in 0..items.len() {
        let x = index * 16 + 6;
        let offset = 6 * bytes_per_row as usize + x * 4;
        assert_eq!(
            &data[offset..offset + 4],
            &[255, 0, 0, 255],
            "the batched run must draw the item at {index}"
        );
    }
    Ok(())
}

#[test]
fn canvas_texture_change_breaks_the_draw_run() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let (_target, view) = canvas_target(&renderer, WIDTH, HEIGHT);
    let red = std::sync::Arc::new(sprite_image([255, 0, 0]));
    let blue = std::sync::Arc::new(sprite_image([0, 0, 255]));
    let items = vec![
        sprite_rect(0.0, &red),
        sprite_rect(16.0, &red),
        sprite_rect(32.0, &blue),
        sprite_rect(48.0, &blue),
        sprite_rect(64.0, &red),
    ];
    let baseline = renderer.ui_draw_call_count();
    draw_canvas(&renderer, &view, (WIDTH, HEIGHT), &items)?;
    let calls = renderer.ui_draw_call_count() - baseline;
    eprintln!("canvas draw calls for a mixed texture sequence: {calls}");
    assert_eq!(
        calls, 3,
        "the draw calls must follow the texture changes of the sequence"
    );
    Ok(())
}

#[test]
fn canvas_sprite_upload_is_retained_across_frames() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let (_target, view) = canvas_target(&renderer, WIDTH, HEIGHT);
    let red = std::sync::Arc::new(sprite_image([255, 0, 0]));
    let items = vec![sprite_rect(0.0, &red), sprite_rect(16.0, &red)];
    let before = renderer.ui_texture_upload_count();
    draw_canvas(&renderer, &view, (WIDTH, HEIGHT), &items)?;
    let after_first = renderer.ui_texture_upload_count();
    assert_eq!(
        after_first.saturating_sub(before),
        1,
        "the first canvas frame must upload the sprite once"
    );
    draw_canvas(&renderer, &view, (WIDTH, HEIGHT), &items)?;
    draw_canvas(&renderer, &view, (WIDTH, HEIGHT), &items)?;
    assert_eq!(
        renderer.ui_texture_upload_count(),
        after_first,
        "a settled canvas sprite must not re-upload on later frames"
    );
    Ok(())
}

#[test]
fn mip_chain_length_covers_the_largest_dimension() {
    assert_eq!(crate::image::mip_level_count(1, 1), 1);
    assert_eq!(crate::image::mip_level_count(16, 4), 5);
    assert_eq!(crate::image::mip_level_count(4, 16), 5);
    assert_eq!(crate::image::mip_level_count(3, 5), 3);
    assert_eq!(crate::image::mip_level_count(0, 0), 1);
}

#[test]
fn material_sampler_filters_trilinearly_with_capped_anisotropy() {
    let descriptor = super::gpu_pipelines::material_sampler_descriptor();
    assert_eq!(
        descriptor.mag_filter,
        wgpu::FilterMode::Linear,
        "magnified samples must filter linearly"
    );
    assert_eq!(
        descriptor.min_filter,
        wgpu::FilterMode::Linear,
        "minified samples must filter linearly"
    );
    assert_eq!(
        descriptor.mipmap_filter,
        wgpu::MipmapFilterMode::Linear,
        "minified samples must blend between mip levels"
    );
    assert!(
        descriptor.anisotropy_clamp > 1,
        "oblique surfaces need anisotropic filtering"
    );
    assert!(
        descriptor.anisotropy_clamp <= 4,
        "the anisotropy must stay capped at 4"
    );
}

#[test]
fn sampled_textures_get_a_full_mip_chain() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let image = Image::new(256, 64);
    let texture = renderer.sampled_texture(
        &image,
        [255, 255, 255, 255],
        wgpu::TextureFormat::Rgba8Unorm,
    );
    assert_eq!(
        texture.mip_level_count(),
        9,
        "a 256x64 texture must carry a nine level mip chain"
    );
    Ok(())
}

#[test]
fn mip_levels_hold_the_downsampled_texels() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let mut image = Image::new(4, 4);
    for y in 0..4 {
        for x in 0..4 {
            image.set_pixel(x, y, [(x / 2) as u8 * 40, (y / 2) as u8 * 60, 20]);
        }
    }
    let texture = renderer.sampled_texture(
        &image,
        [255, 255, 255, 255],
        wgpu::TextureFormat::Rgba8Unorm,
    );
    let data = read_mip_pixels(&renderer, &texture, 1, 2, 2)?;
    let bytes_per_row = align_up(u64::from(2u32) * 4, COPY_ROW_ALIGNMENT);
    for y in 0..2u32 {
        for x in 0..2u32 {
            let offset = y as usize * bytes_per_row as usize + x as usize * 4;
            assert_eq!(
                &data[offset..offset + 4],
                &[x as u8 * 40, y as u8 * 60, 20, 255],
                "mip level 1 must hold the averaged block at {x},{y}"
            );
        }
    }
    Ok(())
}

#[test]
fn ui_color_sampler_filters_with_mips() {
    let descriptor = crate::glyphs::ui_color_sampler_descriptor();
    assert_eq!(descriptor.mag_filter, wgpu::FilterMode::Linear);
    assert_eq!(descriptor.min_filter, wgpu::FilterMode::Linear);
    assert_eq!(
        descriptor.mipmap_filter,
        wgpu::MipmapFilterMode::Linear,
        "UI color samples must blend between mip levels"
    );
}

#[test]
fn atlas_sampler_filters_with_mips() {
    let descriptor = crate::glyphs::atlas_sampler_descriptor();
    assert_eq!(descriptor.mag_filter, wgpu::FilterMode::Linear);
    assert_eq!(descriptor.min_filter, wgpu::FilterMode::Linear);
    assert_eq!(
        descriptor.mipmap_filter,
        wgpu::MipmapFilterMode::Linear,
        "atlas samples must blend between mip levels"
    );
}

#[test]
fn ui_sprite_textures_get_a_full_mip_chain() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let pipeline =
        crate::glyphs::TextPipeline::new(&renderer.device, wgpu::TextureFormat::Rgba8Unorm);
    let mut pixels = vec![0u8; 256 * 64 * 4];
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.copy_from_slice(&[200, 40, 40, 255]);
    }
    let image = Rgba8 {
        width: 256,
        height: 64,
        pixels,
    };
    let resources = pipeline.upload_image(&renderer.device, &renderer.queue, &image);
    let expected = crate::image::mip_level_count(256, 64);
    assert_eq!(
        resources.texture.mip_level_count(),
        expected,
        "a 256x64 UI sprite must carry a {expected}-level mip chain"
    );
    assert_eq!(expected, 9);
    Ok(())
}

#[test]
fn ui_atlas_textures_get_a_full_mip_chain() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let pipeline =
        crate::glyphs::TextPipeline::new(&renderer.device, wgpu::TextureFormat::Rgba8Unorm);
    let atlas = crate::glyphs::GlyphAtlas::new(128, 64);
    let resources = pipeline.upload_atlas(&renderer.device, &renderer.queue, &atlas);
    let expected = crate::image::mip_level_count(128, 64);
    assert_eq!(
        resources.texture.mip_level_count(),
        expected,
        "a 128x64 atlas must carry a {expected}-level mip chain"
    );
    assert_eq!(expected, 8);
    Ok(())
}

#[test]
fn same_identity_ui_sprites_do_not_reupload_each_run() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let (_target, view) = canvas_target(&renderer, WIDTH, HEIGHT);
    let red = std::sync::Arc::new(sprite_image([255, 0, 0]));
    let items: Vec<CanvasUiItem> = (0..48)
        .map(|index| sprite_rect((index % 8) as f32 * 16.0, &red))
        .collect();
    let baseline = renderer.ui_texture_upload_count();
    draw_canvas(&renderer, &view, (WIDTH, HEIGHT), &items)?;
    let after_first = renderer.ui_texture_upload_count() - baseline;
    assert_eq!(
        after_first, 1,
        "one shared sprite identity must upload once on the first run"
    );
    for _ in 0..7 {
        draw_canvas(&renderer, &view, (WIDTH, HEIGHT), &items)?;
    }
    let total = renderer.ui_texture_upload_count() - baseline;
    eprintln!(
        "UI texture uploads across 8 runs of {} same-identity sprites: {total}",
        items.len()
    );
    assert_eq!(
        total, 1,
        "later runs must reuse the uploaded texture identity"
    );
    let draws = renderer.ui_draw_call_count();
    eprintln!("UI draw calls after those runs: {draws}");
    assert!(draws >= 8, "each run must still submit the batched draw");
    Ok(())
}

#[test]
fn disabled_environment_settings_leave_the_frame_unchanged()
-> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let cube_mesh = cube(2.0);
    let instances = [MeshInstance {
        mesh: &cube_mesh,
        model: Mat4::identity(),
        color: [1.0, 1.0, 1.0],
    }];
    let default_frame = renderer.render_offscreen(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    renderer.set_skybox_settings(SkyboxSettings::default());
    renderer.set_fog_settings(FogSettings::default());
    renderer.set_ambient_settings(AmbientSettings::default());
    let disabled_frame = renderer.render_offscreen(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    assert_eq!(
        default_frame.pixels, disabled_frame.pixels,
        "the disabled skybox, fog, and ambient settings changed the frame"
    );
    Ok(())
}

#[test]
fn skybox_draws_a_zenith_gradient_and_a_sun_disc() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let instances: [MeshInstance; 0] = [];
    let settings = SkyboxSettings {
        enabled: true,
        zenith_color: [0.0, 0.0, 0.8, 1.0],
        horizon_color: [0.3, 0.35, 0.4, 1.0],
        sun_direction: [0.0, 0.0, 1.0],
        sun_color: [1.0, 0.95, 0.8, 1.0],
        sun_disc_intensity: 1.0,
    };
    renderer.set_skybox_settings(settings);
    let frame = renderer.render_offscreen(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    let top = frame.get_pixel(64, 0);
    let bottom = frame.get_pixel(64, HEIGHT - 1);
    assert!(
        top[2] as i32 - top[0] as i32 >= 60,
        "the top of the sky must carry the zenith colour, got {top:?}"
    );
    assert!(
        bottom[2] as i32 - bottom[0] as i32 <= 30,
        "below the horizon the sky must stay horizon coloured, got {bottom:?}"
    );
    let sun_pixel = frame.get_pixel(64, 64);
    assert!(
        sun_pixel[0] >= 250,
        "the sun disc must light the centre pixel, got {sun_pixel:?}"
    );
    renderer.set_skybox_settings(SkyboxSettings {
        sun_disc_intensity: 0.0,
        ..settings
    });
    let control = renderer.render_offscreen(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (WIDTH, HEIGHT),
    )?;
    let control_pixel = control.get_pixel(64, 64);
    assert!(
        control_pixel[0] <= 120,
        "without the sun the centre must stay sky coloured, got {control_pixel:?}"
    );
    renderer.set_skybox_settings(SkyboxSettings::default());
    Ok(())
}

#[test]
fn trilight_ambient_lights_a_shadowed_surface() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let mesh = cube(1.0);
    let instances = [
        MeshInstance {
            mesh: &mesh,
            model: model(Vec3::new(0.0, 0.0, 0.0), 4.0),
            color: [1.0, 1.0, 1.0],
        },
        MeshInstance {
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
        mesh: &mesh,
        model: model(Vec3::new(0.0, 0.0, -3.0), 1.0),
        color: [1.0, 1.0, 1.0],
    };
    let far = MeshInstance {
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
