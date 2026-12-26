use std::sync::mpsc;

use crate::render_tests::shared_renderer;
use unitas_render::CanvasUiItem;
use unitas_render::Rgba8;
use unitas_render::camera::{Camera, look_at};
use unitas_render::capture::CaptureFrame;
use unitas_render::glyphs::HorizontalAlign;
use unitas_render::gpu::{
    CanvasRect, CaptureUiOverlay, GpuMaterialInstance, RenderScene, Renderer, SurfaceFrame,
    TextOverlayItem,
};
use unitas_render::math::{Mat4, Vec3};
use unitas_render::mesh::{Mesh, cube};
use unitas_render::model::DirectionalLight;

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
        shadow_casting_mode: unitas_render::ShadowCastingMode::On,
        mesh,
        attributes: None,
        model: Mat4::from_cols_array(values),
        color: [0.8, 0.4, 0.2, 1.0],
        material: &unitas_render::model::DEFAULT_MATERIAL,
        uv_rect: [0.0, 0.0, 1.0, 1.0],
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
        font_family: None,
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

        post: unitas_render::PostSettings::default(),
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
                color: [instance.color[0], instance.color[1], instance.color[2]],
                lit: true,
                shadow_casting_mode: instance.shadow_casting_mode,
            },
        )
        .collect()
}

#[test]
fn capture_draws_ui_rect_pixels_at_bounds_and_clips_on_gpu()
-> Result<(), Box<dyn std::error::Error>> {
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
fn capture_draws_text_pixels_and_reports_object_to_id_map_agreement()
-> Result<(), Box<dyn std::error::Error>> {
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
fn capture_ids_and_scene_objects_agree_across_id_map_and_object_table()
-> Result<(), Box<dyn std::error::Error>> {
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
    fn capture_keeps_the_canvas_draw_order_of_interleaved_items()
    -> Result<(), Box<dyn std::error::Error>> {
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

mod per_item_font_family {
    use super::*;
    use std::ops::Range;
    use unitas_render::glyphs::{
        FontLibrary, TextLayoutBox, TextStyle, layout_text_in_box, with_item_font_family,
    };

    const SANS_FAMILY: &str = "Noto Sans";
    const SERIF_FAMILY: &str = "Noto Serif";

    /// Registers the serif fixture, so the item families resolve against it.
    fn register_serif_fixture() {
        assert!(
            unitas_render::glyphs::register_project_font(
                SERIF_FAMILY,
                include_bytes!("assets/NotoSerif-Regular.ttf").to_vec(),
            ),
            "the serif fixture must register as a project font"
        );
    }

    fn family_text(family: Option<&str>, y: f32) -> TextOverlayItem {
        TextOverlayItem {
            text: "SCORE".to_string(),
            x: 8.0,
            y,
            size_px: 14.0,
            color: [1.0, 0.95, 0.2, 1.0],
            rect: [8.0, y, 80.0, 18.0],
            horizontal_align: HorizontalAlign::Left,
            vertical_align: unitas_render::glyphs::VerticalAlign::Top,
            wrap: false,
            max_width: None,
            line_spacing: 1.0,
            clip_rect: None,
            rich_text: false,
            font_family: family.map(str::to_string),
        }
    }

    /// The yellow label ink inside a vertical band: its bounds and its size.
    fn yellow_ink(
        width: u32,
        height: u32,
        pixels: &[u8],
        band: Range<u32>,
    ) -> (Option<(u32, u32, u32, u32)>, usize) {
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        let mut count = 0;
        for y in band.start..band.end.min(height) {
            for x in 0..width {
                let offset = ((y * width + x) * 4) as usize;
                let texel = &pixels[offset..offset + 4];
                if texel[0] > 200 && texel[1] > 150 && texel[2] < 120 {
                    count += 1;
                    bounds = Some(match bounds {
                        Some((min_x, min_y, max_x, max_y)) => {
                            (min_x.min(x), min_y.min(y), max_x.max(x), max_y.max(y))
                        }
                        None => (x, y, x, y),
                    });
                }
            }
        }
        (bounds, count)
    }

    fn shaped_with(family: &str) -> unitas_render::glyphs::TextLayout {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        fonts.set_family(Some(SANS_FAMILY));
        let style = TextStyle::new(24.0, 24.0, [1.0, 1.0, 1.0, 1.0]);
        let layout_box = TextLayoutBox {
            rect: unitas_render::glyphs::Rect {
                x: 0.0,
                y: 0.0,
                width: 200.0,
                height: 40.0,
            },
            ..TextLayoutBox::default()
        };
        with_item_font_family(&mut fonts, Some(family), |fonts| {
            layout_text_in_box(fonts, "SCORE", &layout_box, &style)
        })
    }

    #[test]
    fn mixed_font_family_items_shape_with_their_own_face() {
        register_serif_fixture();
        let sans = shaped_with(SANS_FAMILY);
        let serif = shaped_with(SERIF_FAMILY);
        assert!(!sans.glyphs.is_empty() && !serif.glyphs.is_empty());
        assert_ne!(
            sans.glyphs[0].cache_key.font_id, serif.glyphs[0].cache_key.font_id,
            "the two families must shape with different faces"
        );
        assert_ne!(
            sans.width, serif.width,
            "the two families must carry different metrics"
        );
    }

    #[test]
    fn an_unknown_font_family_falls_back_to_the_bundled_face() {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        fonts.set_family(Some(SANS_FAMILY));
        let style = TextStyle::new(24.0, 24.0, [1.0, 1.0, 1.0, 1.0]);
        let layout_box = TextLayoutBox {
            rect: unitas_render::glyphs::Rect {
                x: 0.0,
                y: 0.0,
                width: 200.0,
                height: 40.0,
            },
            ..TextLayoutBox::default()
        };
        let unknown = with_item_font_family(&mut fonts, Some("No Such Family"), |fonts| {
            layout_text_in_box(fonts, "SCORE", &layout_box, &style)
        });
        let diagnostic = fonts.diagnostic().unwrap_or_default();
        assert!(
            diagnostic.contains("No Such Family"),
            "the diagnostic must name the missing family: {diagnostic}"
        );
        assert_eq!(
            unknown,
            shaped_with(SANS_FAMILY),
            "the unknown family must fall back to the bundled face"
        );
    }

    #[test]
    fn surface_and_capture_agree_on_mixed_font_family_bounds_and_order()
    -> Result<(), Box<dyn std::error::Error>> {
        let Ok(renderer) = shared_renderer() else {
            return Ok(());
        };
        register_serif_fixture();
        let mesh = cube(1.0);
        let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
        let light = light();
        let (instances, scene) = scene(&mesh, &camera, &light);
        let texts = [
            family_text(Some(SANS_FAMILY), 6.0),
            family_text(Some(SERIF_FAMILY), 70.0),
        ];
        let (frame, surface_pixels) = capture_ui_pixels(&renderer, &instances, scene, &[], &texts)?;
        let capture_pixels = &frame.image.pixels;
        let sans_surface = yellow_ink(SIZE.0, SIZE.1, &surface_pixels, 0..40);
        let serif_surface = yellow_ink(SIZE.0, SIZE.1, &surface_pixels, 40..96);
        let sans_capture = yellow_ink(frame.image.width, frame.image.height, capture_pixels, 0..40);
        let serif_capture = yellow_ink(
            frame.image.width,
            frame.image.height,
            capture_pixels,
            40..96,
        );
        assert_eq!(
            sans_surface.0, sans_capture.0,
            "the surface and the capture must agree on the sans bounds"
        );
        assert_eq!(
            serif_surface.0, serif_capture.0,
            "the surface and the capture must agree on the serif bounds"
        );
        assert_ne!(
            sans_capture.1, serif_capture.1,
            "the two families must not render the same glyphs"
        );
        assert!(
            sans_capture.0.is_some() && serif_capture.0.is_some(),
            "both labels must leave glyph ink"
        );
        let ui_objects: Vec<_> = frame
            .objects
            .iter()
            .filter(|object| object.id >= 100)
            .collect();
        assert_eq!(ui_objects.len(), 2, "both labels must be captured");
        assert_eq!(ui_objects[0].id, 100, "the first item keeps the first id");
        assert_eq!(ui_objects[1].id, 101, "the second item keeps the second id");
        assert!(
            ui_objects[0].bounds.y < ui_objects[1].bounds.y,
            "the capture must keep the item order"
        );
        Ok(())
    }

    #[test]
    fn changing_one_items_font_family_leaves_the_other_item_unchanged()
    -> Result<(), Box<dyn std::error::Error>> {
        let Ok(renderer) = shared_renderer() else {
            return Ok(());
        };
        register_serif_fixture();
        let mesh = cube(1.0);
        let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
        let light = light();
        let (instances, scene) = scene(&mesh, &camera, &light);
        let serif_first = [
            family_text(Some(SERIF_FAMILY), 6.0),
            family_text(None, 70.0),
        ];
        let sans_first = [family_text(Some(SANS_FAMILY), 6.0), family_text(None, 70.0)];
        let (serif_frame, _) = capture_ui_pixels(&renderer, &instances, scene, &[], &serif_first)?;
        let (sans_frame, _) = capture_ui_pixels(&renderer, &instances, scene, &[], &sans_first)?;
        let serif_pixels = &serif_frame.image.pixels;
        let sans_pixels = &sans_frame.image.pixels;
        let second_serif = yellow_ink(
            serif_frame.image.width,
            serif_frame.image.height,
            serif_pixels,
            40..96,
        );
        let second_sans = yellow_ink(
            sans_frame.image.width,
            sans_frame.image.height,
            sans_pixels,
            40..96,
        );
        assert_eq!(
            second_serif, second_sans,
            "the first item's family must not leak into the second item"
        );
        assert!(
            second_serif.0.is_some(),
            "the second label must leave glyph ink"
        );
        let first_serif = yellow_ink(
            serif_frame.image.width,
            serif_frame.image.height,
            serif_pixels,
            0..40,
        );
        let first_sans = yellow_ink(
            sans_frame.image.width,
            sans_frame.image.height,
            sans_pixels,
            0..40,
        );
        assert_ne!(
            first_serif.1, first_sans.1,
            "the first item must follow its own family"
        );
        Ok(())
    }
}

mod rich_text_capture_surface_parity {
    use super::*;

    const MARKUP: &str = "ab <b>cd</b> <color=#00FF00>ef</color>";
    const ITEM_COLOR: [f32; 4] = [1.0, 0.95, 0.2, 1.0];
    const TEXT_RECT: [f32; 4] = [4.0, 8.0, 88.0, 40.0];

    fn rich_item() -> TextOverlayItem {
        TextOverlayItem {
            text: MARKUP.to_string(),
            x: TEXT_RECT[0],
            y: TEXT_RECT[1],
            size_px: 18.0,
            color: ITEM_COLOR,
            rect: TEXT_RECT,
            horizontal_align: HorizontalAlign::Left,
            vertical_align: unitas_render::glyphs::VerticalAlign::Top,
            wrap: false,
            max_width: None,
            line_spacing: 1.0,
            clip_rect: None,
            rich_text: true,
            font_family: None,
        }
    }

    fn ink_bounds(
        width: u32,
        height: u32,
        pixels: &[u8],
        predicate: impl Fn([u8; 3]) -> bool,
    ) -> Option<(u32, u32, u32, u32)> {
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        for y in 0..height {
            for x in 0..width {
                let idx = ((y * width + x) * 4) as usize;
                let rgb = [pixels[idx], pixels[idx + 1], pixels[idx + 2]];
                if !predicate(rgb) {
                    continue;
                }
                bounds = Some(match bounds {
                    Some((min_x, min_y, max_x, max_y)) => {
                        (min_x.min(x), min_y.min(y), max_x.max(x), max_y.max(y))
                    }
                    None => (x, y, x, y),
                });
            }
        }
        bounds
    }

    #[test]
    fn capture_and_surface_agree_on_bold_color_rich_text_ink_extents()
    -> Result<(), Box<dyn std::error::Error>> {
        let renderer = shared_renderer().map_err(|error| {
            format!("GPU/capture required for capture parity; shared_renderer failed: {error}")
        })?;
        let mesh = cube(1.0);
        let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
        let light = light();
        let (instances, scene) = scene(&mesh, &camera, &light);
        let texts = [rich_item()];
        let (frame, surface_pixels) = capture_ui_pixels(&renderer, &instances, scene, &[], &texts)?;
        let capture_pixels = &frame.image.pixels;
        let green = |rgb: [u8; 3]| rgb[1] > 180 && rgb[0] < 80 && rgb[2] < 80;
        let yellow = |rgb: [u8; 3]| rgb[0] > 200 && rgb[1] > 150 && rgb[2] < 120;
        let any_ink = |rgb: [u8; 3]| green(rgb) || yellow(rgb);
        let surface_all = ink_bounds(SIZE.0, SIZE.1, &surface_pixels, any_ink);
        let capture_all = ink_bounds(
            frame.image.width,
            frame.image.height,
            capture_pixels,
            any_ink,
        );
        let surface_green = ink_bounds(SIZE.0, SIZE.1, &surface_pixels, green);
        let capture_green =
            ink_bounds(frame.image.width, frame.image.height, capture_pixels, green);
        assert!(
            surface_all.is_some() && capture_all.is_some(),
            "bold+color rich text must leave ink on both paths; surface={surface_all:?} capture={capture_all:?}"
        );
        assert_eq!(
            surface_all, capture_all,
            "capture and surface must agree on bold+color glyph extents"
        );
        assert!(
            surface_green.is_some() && capture_green.is_some(),
            "both paths must keep the green span ink; surface={surface_green:?} capture={capture_green:?}"
        );
        assert_eq!(
            surface_green, capture_green,
            "capture and surface must agree on the colored span extents"
        );
        Ok(())
    }
}
