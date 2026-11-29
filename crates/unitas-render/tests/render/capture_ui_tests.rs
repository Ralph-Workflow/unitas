use std::sync::mpsc;

use crate::render_tests::shared_renderer;
use unitas_render::camera::{look_at, Camera};
use unitas_render::capture::CaptureFrame;
use unitas_render::glyphs::HorizontalAlign;
use unitas_render::gpu::{
    CanvasRect, CaptureUiOverlay, GpuMaterialInstance, RenderScene, Renderer, SurfaceFrame,
    TextOverlayItem,
};
use unitas_render::math::{Mat4, Vec3};
use unitas_render::mesh::{cube, Mesh};
use unitas_render::model::DirectionalLight;
use unitas_render::CanvasUiItem;
use unitas_render::Rgba8;

const SIZE: (u32, u32) = (96, 96);
const BACKGROUND: [f32; 3] = [0.02, 0.02, 0.03];

fn light() -> DirectionalLight {
    DirectionalLight {
        direction: Vec3::new(0.4, 0.8, 0.5),
        color: [1.0, 1.0, 1.0],
        intensity: 0.85,
    }
}

fn scene<'a>(
    mesh: &'a Mesh,
    camera: &'a Camera,
    light: &'a DirectionalLight,
) -> (Vec<GpuMaterialInstance<'a>>, RenderScene<'a>) {
    let mut values = [0.0f32; 16];
    values[0] = 1.0;
    values[5] = 1.0;
    values[10] = 1.0;
    values[14] = -3.0;
    values[15] = 1.0;
    let instances = vec![GpuMaterialInstance {
        mesh,
        attributes: None,
        model: Mat4::from_cols_array(values),
        color: [0.8, 0.4, 0.2],
        material: &unitas_render::model::DEFAULT_MATERIAL,
    }];
    let scene = RenderScene {
        camera,
        view: look_at(
            Vec3::new(0.0, 1.0, -6.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ),
        light,
        background: BACKGROUND,
    };
    (instances, scene)
}

fn solid_rect(rect: [f32; 4], color: [f32; 4], clip: Option<[f32; 4]>) -> CanvasRect {
    CanvasRect {
        rect,
        color,
        clip_rect: clip,
        ..CanvasRect::default()
    }
}

fn text_item(rect: [f32; 4], clip: Option<[f32; 4]>) -> TextOverlayItem {
    TextOverlayItem {
        text: "SCORE".to_string(),
        x: rect[0],
        y: rect[1],
        size_px: 14.0,
        color: [1.0, 0.95, 0.2, 1.0],
        rect,
        horizontal_align: HorizontalAlign::Left,
        vertical_align: unitas_render::glyphs::VerticalAlign::Top,
        wrap: true,
        max_width: Some(rect[2]),
        line_spacing: 1.0,
        clip_rect: clip,
        rich_text: false,
    }
}

fn pixel(image: &Rgba8, x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * image.width + x) * 4) as usize;
    [
        image.pixels[offset],
        image.pixels[offset + 1],
        image.pixels[offset + 2],
        image.pixels[offset + 3],
    ]
}

fn id_at(frame: &CaptureFrame, x: u32, y: u32) -> u32 {
    frame.id_map[(y as usize) * (frame.image.width as usize) + (x as usize)]
}

fn read_view(renderer: &Renderer, texture: &wgpu::Texture, width: u32, height: u32) -> Vec<u8> {
    let row_bytes = u64::from(width) * 4;
    let aligned = row_bytes.div_ceil(256) * 256;
    let buffer = renderer.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("capture-ui-readback"),
        size: aligned * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = renderer
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("capture-ui-copy"),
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
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    renderer.queue().submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    let (sender, receiver) = mpsc::channel();
    drop(receiver);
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
    let Ok(mapped) = slice.get_mapped_range() else {
        return Vec::new();
    };
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..u64::from(height) {
        let start = (row * aligned) as usize;
        pixels.extend_from_slice(&mapped[start..start + row_bytes as usize]);
    }
    drop(mapped);
    buffer.unmap();
    pixels
}

fn capture_ui_pixels(
    renderer: &Renderer,
    instances: &[GpuMaterialInstance<'_>],
    scene: RenderScene<'_>,
    rects: &[CanvasRect],
    texts: &[TextOverlayItem],
) -> Result<(CaptureFrame, Vec<u8>), Box<dyn std::error::Error>> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let texture = renderer.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("capture-ui-target"),
        size: wgpu::Extent3d {
            width: SIZE.0,
            height: SIZE.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let frame = SurfaceFrame {
        instances,
        scene,
        size: SIZE,
        overlay: &[],
        canvas: &canvas_items(rects, texts),
    };
    renderer.render_frame_to_view(&view, format, &frame)?;
    let pixels = read_view(renderer, &texture, SIZE.0, SIZE.1);
    let items = canvas_items(rects, texts);
    let frame = renderer.render_offscreen_with_ids_and_ui(
        &capture_instances(instances)[..],
        scene,
        SIZE,
        CaptureUiOverlay::new(&items, 100),
    )?;
    Ok((frame, pixels))
}

fn canvas_items(rects: &[CanvasRect], texts: &[TextOverlayItem]) -> Vec<CanvasUiItem> {
    rects
        .iter()
        .cloned()
        .map(CanvasUiItem::Rect)
        .chain(texts.iter().cloned().map(CanvasUiItem::Text))
        .collect()
}

fn capture_instances<'a>(
    instances: &'a [GpuMaterialInstance<'a>],
) -> Vec<unitas_render::capture::CaptureInstance<'a>> {
    instances
        .iter()
        .map(
            |instance: &GpuMaterialInstance<'a>| unitas_render::capture::CaptureInstance {
                name: "scene",
                mesh: instance.mesh,
                model: instance.model,
                color: instance.color,
                lit: true,
            },
        )
        .collect()
}

#[test]
fn capture_draws_ui_rect_pixels_at_bounds_and_clips_on_gpu(
) -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match shared_renderer() {
        Ok(renderer) => renderer,
        Err(message) => {
            eprintln!("skipping GPU capture UI test, no GPU device: {message}");
            return Ok(());
        }
    };
    let mesh = cube(1.0);
    let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
    let light = light();
    let (instances, scene) = scene(&mesh, &camera, &light);
    let red = [1.0, 0.0, 0.0, 1.0];
    let rects = [
        solid_rect([10.0, 10.0, 40.0, 40.0], red, None),
        solid_rect([0.0, 60.0, 40.0, 40.0], red, Some([0.0, 60.0, 40.0, 20.0])),
    ];
    let (frame, view_pixels) = capture_ui_pixels(&renderer, &instances, scene, &rects, &[])?;
    let inside = pixel(&frame.image, 20, 20);
    assert_eq!(
        inside,
        [255, 0, 0, 255],
        "canvas rect interior must be pure red at its bounds"
    );
    let view_texel =
        &view_pixels[((20 * SIZE.0 + 20) * 4) as usize..((20 * SIZE.0 + 20) * 4 + 4) as usize];
    assert_eq!(view_texel, &[255, 0, 0, 255]);
    let below_clip = pixel(&frame.image, 20, 85);
    assert_ne!(
        below_clip,
        [255, 0, 0, 255],
        "canvas ink below the clip rect must stay background"
    );
    let above_clip = pixel(&frame.image, 20, 65);
    assert_eq!(above_clip, [255, 0, 0, 255]);
    let ui_id_inside = id_at(&frame, 20, 20);
    assert_eq!(ui_id_inside, 100, "rect 0 id must be first_ui_id");
    let ui_id_clipped = id_at(&frame, 20, 65);
    assert_eq!(ui_id_clipped, 101, "rect 1 id must be first_ui_id + 1");
    assert_eq!(
        id_at(&frame, 20, 85),
        0,
        "clipped-away pixels must stay id 0"
    );
    let rect_objects: Vec<_> = frame
        .objects
        .iter()
        .filter(|object| object.id >= 100)
        .collect();
    assert_eq!(rect_objects.len(), 2);
    assert_eq!(rect_objects[0].bounds.x, 10);
    assert_eq!(rect_objects[0].bounds.y, 10);
    assert_eq!(rect_objects[0].bounds.width, 40);
    assert_eq!(rect_objects[0].bounds.height, 40);
    assert_eq!(
        rect_objects[1].bounds.height, 20,
        "clip bounds shrink the element"
    );
    assert!(rect_objects[1].bounds.y >= 60);
    Ok(())
}

#[test]
fn capture_draws_text_pixels_and_reports_object_to_id_map_agreement(
) -> Result<(), Box<dyn std::error::Error>> {
    let Ok(renderer) = shared_renderer() else {
        return Ok(());
    };
    let mesh = cube(1.0);
    let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
    let light = light();
    let (instances, scene) = scene(&mesh, &camera, &light);
    let rects = [solid_rect(
        [8.0, 8.0, 30.0, 16.0],
        [0.2, 0.8, 0.4, 1.0],
        None,
    )];
    let texts = [text_item(
        [8.0, 36.0, 80.0, 24.0],
        Some([8.0, 36.0, 80.0, 16.0]),
    )];
    let (frame, _) = capture_ui_pixels(&renderer, &instances, scene, &rects, &texts)?;
    let text_ink: Vec<usize> = frame
        .image
        .pixels
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, texel)| texel[0] > 200 && texel[1] > 150 && texel[2] < 120)
        .map(|(index, _)| index)
        .collect();
    assert!(
        !text_ink.is_empty(),
        "the GPU text pass must leave yellow glyph ink in the capture color target"
    );
    for index in text_ink {
        let x = (index / 4) as u32 % SIZE.0;
        let y = (index / 4) as u32 / SIZE.0;
        assert!(
            y < 52,
            "text ink at ({x}, {y}) escaped the clip rect bottom 8+16=24? clip height 16 + y0 36 = 52"
        );
    }
    let text_id = id_at(&frame, 12, 40);
    assert_eq!(text_id, 101, "text element id = first_ui_id + rects.len()");
    let mut present: Vec<u32> = frame
        .id_map
        .iter()
        .copied()
        .filter(|id| *id >= 100)
        .collect();
    present.sort_unstable();
    present.dedup();
    let mut listed: Vec<u32> = frame
        .objects
        .iter()
        .filter(|object| object.id >= 100)
        .map(|object| object.id)
        .collect();
    listed.sort_unstable();
    assert_eq!(present, listed, "ui id map and object table must agree");
    for object in frame.objects.iter().filter(|object| object.id >= 100) {
        assert!(object.bounds.width > 0 && object.bounds.height > 0);
        let covered = frame.id_map.iter().filter(|id| **id == object.id).count();
        assert!(covered > 0, "object {} has no covered pixels", object.id);
    }
    Ok(())
}

#[test]
fn capture_ids_and_scene_objects_agree_across_id_map_and_object_table(
) -> Result<(), Box<dyn std::error::Error>> {
    let Ok(renderer) = shared_renderer() else {
        return Ok(());
    };
    let mesh = cube(1.0);
    let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
    let light = light();
    let (instances, scene) = scene(&mesh, &camera, &light);
    let rects = [solid_rect(
        [50.0, 50.0, 30.0, 30.0],
        [1.0, 0.0, 0.0, 1.0],
        None,
    )];
    let frame = renderer.render_offscreen_with_ids_and_ui(
        &capture_instances(&instances)[..],
        scene,
        SIZE,
        CaptureUiOverlay::new(&[CanvasUiItem::Rect(rects[0].clone())], 2),
    )?;
    assert_eq!(id_at(&frame, 60, 60), 2, "ui element owns its pixels");
    let mut present: Vec<u32> = frame.id_map.iter().copied().filter(|id| *id != 0).collect();
    present.sort_unstable();
    present.dedup();
    let mut listed: Vec<u32> = frame.objects.iter().map(|object| object.id).collect();
    listed.sort_unstable();
    assert_eq!(present, listed, "full id map vs object table agreement");
    assert!(frame.objects.iter().any(|object| object.id == 1));
    assert!(frame.objects.iter().any(|object| object.id == 2));
    Ok(())
}

#[test]
fn capture_frame_to_view_matches_offscreen_capture_colors() -> Result<(), Box<dyn std::error::Error>>
{
    let Ok(renderer) = shared_renderer() else {
        return Ok(());
    };
    let mesh = cube(1.0);
    let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
    let light = light();
    let (instances, scene) = scene(&mesh, &camera, &light);
    let rects = [solid_rect(
        [10.0, 10.0, 40.0, 40.0],
        [1.0, 0.0, 0.0, 1.0],
        None,
    )];
    let texts = [text_item([8.0, 60.0, 80.0, 24.0], None)];
    let (frame, view_pixels) = capture_ui_pixels(&renderer, &instances, scene, &rects, &texts)?;
    assert_eq!(view_pixels.len(), frame.image.pixels.len());
    let mut max_diff = 0u8;
    for (index, view_texel) in view_pixels.chunks_exact(4).enumerate() {
        let captured = &frame.image.pixels[index * 4..index * 4 + 4];
        for channel in 0..4 {
            max_diff = max_diff.max(view_texel[channel].abs_diff(captured[channel]));
        }
    }
    assert!(
        max_diff <= 1,
        "window-path frame and GPU capture must agree within 1/255, got {max_diff}"
    );
    Ok(())
}

mod interleaved_canvas_order {
    use super::*;

    fn yellow_ink(image: &Rgba8) -> usize {
        image
            .pixels
            .chunks_exact(4)
            .filter(|texel| texel[0] > 200 && texel[1] > 150 && texel[2] < 120)
            .count()
    }

    #[test]
    fn capture_keeps_the_canvas_draw_order_of_interleaved_items(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let Ok(renderer) = shared_renderer() else {
            return Ok(());
        };
        let mesh = cube(1.0);
        let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
        let light = light();
        let (instances, scene) = scene(&mesh, &camera, &light);
        let rect = solid_rect([10.0, 10.0, 60.0, 24.0], [1.0, 0.0, 0.0, 1.0], None);
        let text = text_item([12.0, 12.0, 60.0, 20.0], None);

        let text_first = vec![
            CanvasUiItem::Text(text.clone()),
            CanvasUiItem::Rect(rect.clone()),
        ];
        let frame = renderer.render_offscreen_with_ids_and_ui(
            &capture_instances(&instances)[..],
            scene,
            SIZE,
            CaptureUiOverlay::new(&text_first, 100),
        )?;
        assert_eq!(
            yellow_ink(&frame.image),
            0,
            "a rectangle drawn after the text must cover the glyph ink"
        );

        let rect_first = vec![
            CanvasUiItem::Rect(rect.clone()),
            CanvasUiItem::Text(text.clone()),
        ];
        let frame = renderer.render_offscreen_with_ids_and_ui(
            &capture_instances(&instances)[..],
            scene,
            SIZE,
            CaptureUiOverlay::new(&rect_first, 100),
        )?;
        assert!(
            yellow_ink(&frame.image) > 0,
            "text drawn after the rectangle must stay visible"
        );
        Ok(())
    }
}
