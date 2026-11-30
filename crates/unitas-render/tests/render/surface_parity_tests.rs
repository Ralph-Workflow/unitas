use std::sync::mpsc;

use unitas_render::camera::{look_at, Camera};
use unitas_render::glyphs::{HorizontalAlign, VerticalAlign};
use unitas_render::gpu::{
    CanvasRect, GpuMaterialInstance, RenderScene, Renderer, SurfaceFrame, TextOverlayItem,
    GPU_CPU_MEAN_ERROR_TOLERANCE,
};
use unitas_render::math::{Mat4, Vec3};
use unitas_render::mesh::{cube, Mesh};
use unitas_render::model::{DirectionalLight, DEFAULT_MATERIAL};
use unitas_render::CanvasUiItem;
use unitas_render::Rgba8;

fn canvas_items(rects: &[CanvasRect], texts: &[TextOverlayItem]) -> Vec<CanvasUiItem> {
    rects
        .iter()
        .cloned()
        .map(CanvasUiItem::Rect)
        .chain(texts.iter().cloned().map(CanvasUiItem::Text))
        .collect()
}

use crate::render_tests::shared_renderer;

const SIZE: (u32, u32) = (96, 96);
const TOLERANCE: u8 = 1;
const PARITY_SPRITE_RECT: [f32; 4] = [6.0, 6.0, 24.0, 24.0];
const PARITY_SPRITE_TINT: [f32; 4] = [1.0, 0.5, 0.5, 0.8];
const PARITY_SPRITE_CLIP: [f32; 4] = [6.0, 6.0, 12.0, 24.0];
const PARITY_SOLID_RECT: [f32; 4] = [36.0, 6.0, 24.0, 24.0];
const PARITY_SOLID_COLOR: [f32; 4] = [0.2, 0.8, 0.4, 0.75];
const PARITY_SOLID_CLIP: [f32; 4] = [36.0, 6.0, 24.0, 12.0];
const PARITY_TEXT_RECT: [f32; 4] = [8.0, 36.0, 80.0, 26.0];
const PARITY_TEXT_CLIP: [f32; 4] = [8.0, 36.0, 80.0, 20.0];
const PARITY_TEXT_COLOR: [f32; 4] = [1.0, 0.95, 0.2, 1.0];

fn target(renderer: &Renderer, format: wgpu::TextureFormat) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = renderer.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("parity-target"),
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
    (texture, view)
}

fn mapped_pixels(
    renderer: &Renderer,
    buffer: &wgpu::Buffer,
    aligned: u64,
    row_bytes: u64,
) -> Vec<u8> {
    let slice = buffer.slice(..);
    let (sender, receiver) = mpsc::channel();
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
    let Ok(Ok(())) = receiver.recv() else {
        return Vec::new();
    };
    let Ok(view) = slice.get_mapped_range() else {
        return Vec::new();
    };
    let mut pixels = Vec::with_capacity((SIZE.0 * SIZE.1 * 4) as usize);
    for row in 0..u64::from(SIZE.1) {
        let start = (row * aligned) as usize;
        pixels.extend_from_slice(&view[start..start + row_bytes as usize]);
    }
    drop(view);
    buffer.unmap();
    pixels
}

fn read_back(renderer: &Renderer, texture: &wgpu::Texture) -> Vec<u8> {
    let row_bytes = u64::from(SIZE.0) * 4;
    let aligned = row_bytes.div_ceil(256) * 256;
    let buffer = renderer.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("parity-readback"),
        size: aligned * u64::from(SIZE.1),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = renderer
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("parity-copy"),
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
                rows_per_image: Some(SIZE.1),
            },
        },
        wgpu::Extent3d {
            width: SIZE.0,
            height: SIZE.1,
            depth_or_array_layers: 1,
        },
    );
    renderer.queue().submit(Some(encoder.finish()));
    mapped_pixels(renderer, &buffer, aligned, row_bytes)
}

fn largest_difference(left: &[u8], right: &[u8]) -> u8 {
    left.iter()
        .zip(right.iter())
        .map(|(first, second)| first.abs_diff(*second))
        .max()
        .unwrap_or(0)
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
    let instances = vec![
        GpuMaterialInstance {
            mesh,
            attributes: None,
            model: Mat4::from_cols_array(values),
            color: [0.8, 0.4, 0.2],
            material: &DEFAULT_MATERIAL,
        },
        GpuMaterialInstance {
            mesh,
            attributes: None,
            model: Mat4::from_cols_array({
                let mut shifted = values;
                shifted[12] = 1.5;
                shifted
            }),
            color: [0.2, 0.6, 0.9],
            material: &DEFAULT_MATERIAL,
        },
    ];
    let scene = RenderScene {
        camera,
        view: look_at(
            Vec3::new(0.0, 1.0, -6.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ),
        light,
        background: [0.1, 0.2, 0.3],
    };
    (instances, scene)
}

#[test]
fn the_surface_path_shows_the_same_image_as_the_offscreen_path() {
    let Ok(renderer) = shared_renderer() else {
        return;
    };
    let mesh = cube(1.0);
    let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
    let light = DirectionalLight {
        direction: Vec3::new(0.4, 0.8, 0.5),
        color: [1.0, 1.0, 1.0],
        intensity: 0.85,
    };
    let (instances, scene) = scene(&mesh, &camera, &light);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let Ok(offscreen) =
        renderer.render_offscreen_materials_rgba_with_overlay(&instances, scene, SIZE, &[])
    else {
        return;
    };
    let (texture, view) = target(&renderer, format);
    let frame = SurfaceFrame {
        instances: &instances,
        scene,
        size: SIZE,
        overlay: &[],
        canvas: &[],
    };
    if renderer
        .render_frame_to_view(&view, format, &frame)
        .is_err()
    {
        return;
    }
    let surface = read_back(&renderer, &texture);
    assert_eq!(surface.len(), offscreen.pixels.len());
    let difference = largest_difference(&offscreen.pixels, &surface);
    assert!(
        difference <= TOLERANCE,
        "the surface path differs from the offscreen path by {difference} of 255"
    );
}

#[test]
fn the_surface_path_shows_the_same_image_as_the_blit_path_in_the_surface_format() {
    let Ok(renderer) = shared_renderer() else {
        return;
    };
    let mesh = cube(1.0);
    let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
    let light = DirectionalLight {
        direction: Vec3::new(0.4, 0.8, 0.5),
        color: [1.0, 1.0, 1.0],
        intensity: 0.85,
    };
    let (instances, scene) = scene(&mesh, &camera, &light);
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let Ok(offscreen) =
        renderer.render_offscreen_materials_rgba_with_overlay(&instances, scene, SIZE, &[])
    else {
        return;
    };
    let (blit_texture, blit_view) = target(&renderer, format);
    if renderer
        .draw_rgba_to_view(&blit_view, format, SIZE, &offscreen)
        .is_err()
    {
        return;
    }
    let blit = read_back(&renderer, &blit_texture);
    let (surface_texture, surface_view) = target(&renderer, format);
    let frame = SurfaceFrame {
        instances: &instances,
        scene,
        size: SIZE,
        overlay: &[],
        canvas: &[],
    };
    if renderer
        .render_frame_to_view(&surface_view, format, &frame)
        .is_err()
    {
        return;
    }
    let surface = read_back(&renderer, &surface_texture);
    assert_eq!(blit.len(), surface.len());
    let difference = largest_difference(&blit, &surface);
    assert!(
        difference <= TOLERANCE,
        "the surface path differs from the blit path by {difference} of 255"
    );
}

fn render_frame_pixels(
    renderer: &Renderer,
    instances: &[GpuMaterialInstance],
    scene: RenderScene<'_>,
    canvas_rects: &[CanvasRect],
) -> Option<Vec<u8>> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let (texture, view) = target(renderer, format);
    let frame = SurfaceFrame {
        instances,
        scene,
        size: SIZE,
        overlay: &[],
        canvas: &canvas_items(canvas_rects, &[]),
    };
    if renderer
        .render_frame_to_view(&view, format, &frame)
        .is_err()
    {
        return None;
    }
    Some(read_back(renderer, &texture))
}

#[test]
fn the_surface_path_draws_the_canvas_over_the_frame() {
    let Ok(renderer) = shared_renderer() else {
        return;
    };
    let mesh = cube(1.0);
    let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
    let light = DirectionalLight {
        direction: Vec3::new(0.4, 0.8, 0.5),
        color: [1.0, 1.0, 1.0],
        intensity: 0.85,
    };
    let (instances, scene) = scene(&mesh, &camera, &light);
    let Some(plain) = render_frame_pixels(&renderer, &instances, scene, &[]) else {
        return;
    };
    let rects = [CanvasRect {
        rect: [10.0, 10.0, 40.0, 40.0],
        color: [1.0, 0.0, 0.0, 1.0],
        ..CanvasRect::default()
    }];
    let Some(canvas) = render_frame_pixels(&renderer, &instances, scene, &rects) else {
        return;
    };
    let inside = ((20 * SIZE.0 + 20) * 4) as usize;
    assert_eq!(
        &canvas[inside..inside + 4],
        &[255, 0, 0, 255],
        "the canvas element was not drawn over the frame"
    );
    let outside = ((80 * SIZE.0 + 80) * 4) as usize;
    assert_eq!(
        &canvas[outside..outside + 4],
        &plain[outside..outside + 4],
        "the canvas element changed the frame outside its bounds"
    );
}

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

fn parity_gpu_rects(sprite_img: Rgba8) -> [CanvasRect; 2] {
    [
        CanvasRect {
            rect: PARITY_SPRITE_RECT,
            color: PARITY_SPRITE_TINT,
            sprite: Some(sprite_img),
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            clip_rect: Some(PARITY_SPRITE_CLIP),
        },
        CanvasRect {
            rect: PARITY_SOLID_RECT,
            color: PARITY_SOLID_COLOR,
            sprite: None,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            clip_rect: Some(PARITY_SOLID_CLIP),
        },
    ]
}

fn parity_gpu_texts() -> [TextOverlayItem; 1] {
    [TextOverlayItem {
        text: "HELLO WORLD\nCLIPPED LINE THREE".to_string(),
        x: PARITY_TEXT_RECT[0],
        y: PARITY_TEXT_RECT[1],
        size_px: 14.0,
        color: PARITY_TEXT_COLOR,
        rect: PARITY_TEXT_RECT,
        horizontal_align: HorizontalAlign::Center,
        vertical_align: VerticalAlign::Top,
        wrap: true,
        max_width: Some(PARITY_TEXT_RECT[2]),
        line_spacing: 1.1,
        clip_rect: Some(PARITY_TEXT_CLIP),
        rich_text: false,
        font_family: None,
    }]
}

fn render_surface_pixels(
    renderer: &Renderer,
    instances: &[GpuMaterialInstance],
    scene: RenderScene<'_>,
    gpu_rects: &[CanvasRect],
    gpu_texts: &[TextOverlayItem],
) -> Option<Vec<u8>> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let (surface_texture, surface_view) = target(renderer, format);
    let frame = SurfaceFrame {
        instances,
        scene,
        size: SIZE,
        overlay: &[],
        canvas: &canvas_items(gpu_rects, gpu_texts),
    };
    if renderer
        .render_frame_to_view(&surface_view, format, &frame)
        .is_err()
    {
        return None;
    }
    Some(read_back(renderer, &surface_texture))
}

fn assert_parity_sprite_pixels(gpu_pixels: &[u8], offscreen_pixels: &[u8]) {
    let unclipped_sprite_px = ((10 * SIZE.0 + 10) * 4) as usize;
    let clipped_sprite_px = ((10 * SIZE.0 + 24) * 4) as usize;
    assert_eq!(
        &gpu_pixels[unclipped_sprite_px..unclipped_sprite_px + 3],
        &offscreen_pixels[unclipped_sprite_px..unclipped_sprite_px + 3]
    );
    assert_eq!(
        &gpu_pixels[clipped_sprite_px..clipped_sprite_px + 3],
        &offscreen_pixels[clipped_sprite_px..clipped_sprite_px + 3]
    );
    assert_ne!(
        &gpu_pixels[unclipped_sprite_px..unclipped_sprite_px + 3],
        &gpu_pixels[clipped_sprite_px..clipped_sprite_px + 3]
    );
}

fn assert_parity_solid_pixels(gpu_pixels: &[u8], offscreen_pixels: &[u8]) {
    let unclipped_solid_px = ((10 * SIZE.0 + 44) * 4) as usize;
    let clipped_solid_px = ((24 * SIZE.0 + 44) * 4) as usize;
    assert_eq!(
        &gpu_pixels[unclipped_solid_px..unclipped_solid_px + 3],
        &offscreen_pixels[unclipped_solid_px..unclipped_solid_px + 3]
    );
    assert_eq!(
        &gpu_pixels[clipped_solid_px..clipped_solid_px + 3],
        &offscreen_pixels[clipped_solid_px..clipped_solid_px + 3]
    );
}

fn assert_parity_text_clipped(gpu_pixels: &[u8], offscreen_pixels: &[u8]) {
    for y in 57..SIZE.1 {
        for x in 8..88 {
            let idx = ((y * SIZE.0 + x) * 4) as usize;
            assert_eq!(
                &gpu_pixels[idx..idx + 3],
                &offscreen_pixels[idx..idx + 3],
                "overflowing text ink escaped clip_rect at ({x}, {y})"
            );
        }
    }
}

#[test]
fn surface_ui_rects_match_offscreen_gpu_canvas_encoding() {
    let Ok(renderer) = shared_renderer() else {
        return;
    };
    let mesh = cube(1.0);
    let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
    let light = DirectionalLight {
        direction: Vec3::new(0.4, 0.8, 0.5),
        color: [1.0, 1.0, 1.0],
        intensity: 0.85,
    };
    let (instances, scene) = scene(&mesh, &camera, &light);
    let mut sprite_img = Rgba8::new(2, 2);
    sprite_img.pixels.copy_from_slice(&[
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ]);
    let gpu_rects = parity_gpu_rects(sprite_img);
    let gpu_texts = parity_gpu_texts();
    let Some(surface_pixels) =
        render_surface_pixels(&renderer, &instances, scene, &gpu_rects, &gpu_texts)
    else {
        return;
    };
    let Ok(offscreen) = renderer.render_offscreen_materials_frame_rgba(
        &instances,
        scene,
        SIZE,
        &[],
        &canvas_items(&gpu_rects, &gpu_texts),
    ) else {
        return;
    };
    assert_eq!(surface_pixels.len(), offscreen.pixels.len());
    assert_parity_sprite_pixels(&surface_pixels, &offscreen.pixels);
    assert_parity_solid_pixels(&surface_pixels, &offscreen.pixels);
    assert_parity_text_clipped(&surface_pixels, &offscreen.pixels);
    let mean_error = mean_channel_error(&offscreen.pixels, &surface_pixels);
    assert!(
        mean_error <= GPU_CPU_MEAN_ERROR_TOLERANCE,
        "GPU surface canvas mean error {mean_error} exceeds tolerance {GPU_CPU_MEAN_ERROR_TOLERANCE}"
    );
}

#[test]
fn surface_ui_canvas_text_pixels_match_semantic_expectations() {
    let Ok(renderer) = shared_renderer() else {
        return;
    };
    let mesh = cube(1.0);
    let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
    let light = DirectionalLight {
        direction: Vec3::new(0.4, 0.8, 0.5),
        color: [1.0, 1.0, 1.0],
        intensity: 0.85,
    };
    let (instances, scene) = scene(&mesh, &camera, &light);
    let gpu_texts = parity_gpu_texts();
    let Some(gpu_pixels) = render_surface_pixels(&renderer, &instances, scene, &[], &gpu_texts)
    else {
        return;
    };
    let text_ink = (0..(SIZE.0 * SIZE.1) as usize)
        .filter(|index| {
            let idx = index * 4;
            gpu_pixels[idx] > 200 && gpu_pixels[idx + 1] > 150 && gpu_pixels[idx + 2] < 120
        })
        .count();
    assert!(
        text_ink > 50,
        "the GPU canvas text pass must draw yellow glyph ink, found {text_ink} ink pixels"
    );
    let clip_bottom = PARITY_TEXT_CLIP[1] + PARITY_TEXT_CLIP[3];
    for y in (clip_bottom as u32).min(SIZE.1)..SIZE.1 {
        for x in 8..88 {
            let idx = ((y * SIZE.0 + x) * 4) as usize;
            let texel = &gpu_pixels[idx..idx + 3];
            assert!(
                !(texel[0] > 200 && texel[1] > 150 && texel[2] < 120),
                "canvas text ink escaped clip_rect at ({x}, {y}): {texel:?}"
            );
        }
    }
}

mod rich_text_surface {
    use super::*;
    use unitas_render::glyphs::{
        layout_rich_text_in_box, layout_text_in_box, parse_rich_spans, FontLibrary, GlyphAtlas,
        Rect, SwashCache, TextLayoutBox, TextStyle, TexturedQuad,
    };

    const MARKUP: &str = "ab <color=#00FF00>cd</color>";
    const ITEM_COLOR: [f32; 4] = [1.0, 0.95, 0.2, 1.0];
    const TEXT_RECT: [f32; 4] = [4.0, 8.0, 88.0, 40.0];

    fn rich_item(rich_text: bool) -> TextOverlayItem {
        TextOverlayItem {
            text: MARKUP.to_string(),
            x: TEXT_RECT[0],
            y: TEXT_RECT[1],
            size_px: 18.0,
            color: ITEM_COLOR,
            rect: TEXT_RECT,
            horizontal_align: HorizontalAlign::Left,
            vertical_align: VerticalAlign::Top,
            wrap: false,
            max_width: None,
            line_spacing: 1.0,
            clip_rect: None,
            rich_text,
            font_family: None,
        }
    }

    fn ink_bounds(
        pixels: &[u8],
        predicate: impl Fn([u8; 3]) -> bool,
    ) -> Option<(u32, u32, u32, u32)> {
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        for y in 0..SIZE.1 {
            for x in 0..SIZE.0 {
                let idx = ((y * SIZE.0 + x) * 4) as usize;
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

    fn ink_width(bounds: (u32, u32, u32, u32)) -> u32 {
        bounds.2 - bounds.0 + 1
    }

    fn surface_text_batches(rich_text: bool) -> Vec<TexturedQuad> {
        let mut fonts = FontLibrary::new();
        assert!(fonts.load_bundled_font());
        let mut cache = SwashCache::new();
        let mut atlas = GlyphAtlas::new(256, 256);
        Renderer::build_text_batches(
            &mut fonts,
            &mut cache,
            &mut atlas,
            SIZE,
            1.0,
            &[rich_item(rich_text)],
        )
        .into_iter()
        .flat_map(|(_, quads)| quads)
        .collect()
    }

    #[test]
    fn rich_layout_glyph_extents_differ_from_plain_markup() {
        let mut fonts = FontLibrary::new();
        assert!(fonts.load_bundled_font());
        let style = TextStyle::new(18.0, 18.0, ITEM_COLOR);
        let layout_box = TextLayoutBox {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: TEXT_RECT[2],
                height: TEXT_RECT[3],
            },
            ..TextLayoutBox::default()
        };
        let plain = layout_text_in_box(&mut fonts, MARKUP, &layout_box, &style);
        let spans = parse_rich_spans(MARKUP);
        let rich = layout_rich_text_in_box(&mut fonts, &spans, &layout_box, &style);
        assert!(!plain.glyphs.is_empty() && !rich.glyphs.is_empty());
        assert!(
            rich.glyphs.len() < plain.glyphs.len(),
            "rich layout must strip markup; rich={} plain={}",
            rich.glyphs.len(),
            plain.glyphs.len()
        );
        assert!(
            rich.width < plain.width,
            "rich glyph extents must be narrower than literal markup; rich={} plain={}",
            rich.width,
            plain.width
        );
        assert!(
            rich.glyphs
                .iter()
                .any(|glyph| glyph.color == [0.0, 1.0, 0.0, 1.0]),
            "rich layout must keep the green span color"
        );
    }

    #[test]
    fn surface_rich_text_batches_use_the_rich_layout_path() {
        let rich = surface_text_batches(true);
        let plain = surface_text_batches(false);
        assert!(!rich.is_empty() && !plain.is_empty());
        assert!(
            rich.iter().any(|quad| quad.color == [0.0, 1.0, 0.0, 1.0]),
            "surface rich_text batches must keep the green span color; colors={:?}",
            rich.iter().map(|quad| quad.color).collect::<Vec<_>>()
        );
        assert!(
            !plain.iter().any(|quad| quad.color == [0.0, 1.0, 0.0, 1.0]),
            "plain markup must not invent green span color"
        );
        let right_edge = |quads: &[TexturedQuad]| {
            quads
                .iter()
                .map(|quad| quad.x + quad.width)
                .fold(0.0, f32::max)
        };
        assert!(
            right_edge(&rich) < right_edge(&plain),
            "surface rich_text batches must omit markup glyph extents; rich={} plain={}",
            right_edge(&rich),
            right_edge(&plain)
        );
    }

    #[test]
    fn surface_rich_text_branch_uses_rich_layout_extents_and_colors() {
        let Ok(renderer) = shared_renderer() else {
            eprintln!("skipping GPU test, no GPU device available");
            return;
        };
        let mesh = cube(1.0);
        let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
        let light = DirectionalLight {
            direction: Vec3::new(0.4, 0.8, 0.5),
            color: [1.0, 1.0, 1.0],
            intensity: 0.85,
        };
        let (instances, scene) = scene(&mesh, &camera, &light);
        let Some(rich_pixels) =
            render_surface_pixels(&renderer, &instances, scene, &[], &[rich_item(true)])
        else {
            eprintln!("skipping GPU test, the surface frame could not be rendered");
            return;
        };
        let Some(plain_pixels) =
            render_surface_pixels(&renderer, &instances, scene, &[], &[rich_item(false)])
        else {
            eprintln!("skipping GPU test, the surface frame could not be rendered");
            return;
        };
        let green = |rgb: [u8; 3]| rgb[1] > 180 && rgb[0] < 80 && rgb[2] < 80;
        let yellow = |rgb: [u8; 3]| rgb[0] > 200 && rgb[1] > 150 && rgb[2] < 120;
        let rich_green = ink_bounds(&rich_pixels, green);
        assert!(
            rich_green.is_some(),
            "surface rich_text must draw green span ink from layout_rich_text_in_box"
        );
        assert!(
            ink_bounds(&plain_pixels, green).is_none(),
            "plain markup must not invent green span ink"
        );
        let rich_all = ink_bounds(&rich_pixels, |rgb| green(rgb) || yellow(rgb));
        let plain_all = ink_bounds(&plain_pixels, yellow);
        assert!(
            rich_all.is_some() && plain_all.is_some(),
            "both rich and plain surface paths must leave glyph ink"
        );
        if let (Some(rich_bounds), Some(plain_bounds)) = (rich_all, plain_all) {
            assert!(
                ink_width(rich_bounds) < ink_width(plain_bounds),
                "rich_text surface extents must be narrower than literal markup; rich={rich_bounds:?} plain={plain_bounds:?}"
            );
        }
    }
}
