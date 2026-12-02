use super::*;

fn solid_mask(width: u32, height: u32, alpha: u8) -> Vec<u8> {
    vec![alpha; (width * height) as usize]
}

#[test]
fn atlas_pack_fills_rows_then_wraps() {
    let mut atlas = GlyphAtlas::new(16, 16);
    let first = atlas.pack(8, 4);
    let second = atlas.pack(7, 6);
    let third = atlas.pack(8, 4);
    assert_eq!(
        first,
        Some(AtlasRegion {
            x: 0,
            y: 0,
            width: 8,
            height: 4
        })
    );
    assert_eq!(
        second,
        Some(AtlasRegion {
            x: 9,
            y: 0,
            width: 7,
            height: 6
        })
    );
    assert_eq!(
        third,
        Some(AtlasRegion {
            x: 0,
            y: 7,
            width: 8,
            height: 4
        })
    );
    assert_eq!(atlas.pack(17, 1), None);
    assert_eq!(atlas.pack(1, 17), None);
}

#[test]
fn atlas_pack_reports_overflow() {
    let mut atlas = GlyphAtlas::new(8, 4);
    assert!(atlas.pack(8, 4).is_some());
    assert_eq!(atlas.pack(1, 1), None);
    assert_eq!(atlas.pack(0, 1), None);
}

#[test]
fn atlas_blit_writes_alpha_mask() -> Result<(), Box<dyn std::error::Error>> {
    let mut atlas = GlyphAtlas::new(4, 4);
    let region = atlas.pack(2, 2).ok_or("pack failed")?;
    atlas.blit_mask(region, &solid_mask(2, 2, 128));
    let pixel = atlas.image.get_pixel(1, 1);
    assert_eq!(pixel, [255, 255, 255, 128]);
    let outside = atlas.image.get_pixel(3, 3);
    assert_eq!(outside, [0, 0, 0, 0]);
    Ok(())
}

#[test]
fn atlas_uv_maps_region() {
    let atlas = GlyphAtlas::new(8, 4);
    let uv = atlas.uv(AtlasRegion {
        x: 2,
        y: 1,
        width: 2,
        height: 2,
    });
    assert_eq!(uv, [0.25, 0.25, 0.5, 0.75]);
}

fn synthetic_atlas() -> Result<(GlyphAtlas, AtlasRegion), Box<dyn std::error::Error>> {
    let mut atlas = GlyphAtlas::new(4, 4);
    let region = atlas.pack(2, 2).ok_or("pack failed")?;
    atlas.blit_mask(region, &solid_mask(2, 2, 255));
    Ok((atlas, region))
}

fn solid_quad(x: f32, y: f32, size: f32, uv: [f32; 4], color: [f32; 4]) -> TexturedQuad {
    TexturedQuad {
        x,
        y,
        width: size,
        height: size,
        uv,
        color,
    }
}

#[test]
fn draw_text_applies_quad_color() -> Result<(), Box<dyn std::error::Error>> {
    let (atlas, region) = synthetic_atlas()?;
    let uv = atlas.uv(region);
    let quad = solid_quad(0.0, 0.0, 2.0, uv, [1.0, 0.0, 0.0, 1.0]);
    let mut frame = Rgba8::new(2, 2);
    draw_text(
        &mut frame,
        &atlas,
        &[quad],
        Rect {
            x: 0.0,
            y: 0.0,
            width: 2.0,
            height: 2.0,
        },
    );
    assert_eq!(frame.get_pixel(0, 0), [255, 0, 0, 255]);
    assert_eq!(frame.get_pixel(1, 1), [255, 0, 0, 255]);
    Ok(())
}

#[test]
fn draw_text_honors_clip_rect() -> Result<(), Box<dyn std::error::Error>> {
    let (atlas, region) = synthetic_atlas()?;
    let uv = atlas.uv(region);
    let quad = solid_quad(0.0, 0.0, 4.0, uv, [0.0, 0.0, 1.0, 1.0]);
    let mut frame = Rgba8::new(4, 4);
    for y in 0..4 {
        for x in 0..4 {
            let offset = ((y * 4 + x) * 4) as usize;
            frame.pixels[offset] = 10;
            frame.pixels[offset + 1] = 20;
            frame.pixels[offset + 2] = 30;
            frame.pixels[offset + 3] = 255;
        }
    }
    draw_text(
        &mut frame,
        &atlas,
        &[quad],
        Rect {
            x: 1.0,
            y: 1.0,
            width: 1.0,
            height: 1.0,
        },
    );
    assert_eq!(frame.get_pixel(1, 1), [0, 0, 255, 255]);
    assert_eq!(frame.get_pixel(0, 0), [10, 20, 30, 255]);
    assert_eq!(frame.get_pixel(3, 3), [10, 20, 30, 255]);
    assert_eq!(frame.get_pixel(2, 1), [10, 20, 30, 255]);
    Ok(())
}

#[test]
fn draw_text_alpha_blends_over_background() -> Result<(), Box<dyn std::error::Error>> {
    let mut atlas = GlyphAtlas::new(4, 4);
    let region = atlas.pack(2, 2).ok_or("pack failed")?;
    atlas.blit_mask(region, &solid_mask(2, 2, 128));
    let uv = atlas.uv(region);
    let quad = solid_quad(0.0, 0.0, 2.0, uv, [1.0, 1.0, 1.0, 1.0]);
    let mut frame = Rgba8::new(2, 2);
    for y in 0..2 {
        for x in 0..2 {
            let offset = ((y * 2 + x) * 4) as usize;
            frame.pixels[offset] = 100;
            frame.pixels[offset + 1] = 100;
            frame.pixels[offset + 2] = 100;
            frame.pixels[offset + 3] = 255;
        }
    }
    draw_text(
        &mut frame,
        &atlas,
        &[quad],
        Rect {
            x: 0.0,
            y: 0.0,
            width: 2.0,
            height: 2.0,
        },
    );
    let pixel = frame.get_pixel(0, 0);
    assert_eq!(pixel[0], 178);
    Ok(())
}

#[test]
fn layout_of_empty_text_has_no_glyphs() {
    let mut fonts = FontLibrary::new();
    let style = TextStyle::new(16.0, 20.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_text(&mut fonts, "", Some(100.0), &style);
    assert!(layout.glyphs.is_empty());
    assert_eq!(layout.width, 0.0);
    assert_eq!(layout.height, 20.0);
}

#[test]
fn shaping_layout_and_atlas_are_deterministic() {
    let mut fonts = FontLibrary::new();
    if !fonts.load_system_fonts() {
        return;
    }
    let style = TextStyle::new(24.0, 30.0, [1.0, 1.0, 1.0, 1.0]);
    let first = layout_text(&mut fonts, "Hello, world!", None, &style);
    let second = layout_text(&mut fonts, "Hello, world!", None, &style);
    assert_eq!(first, second);
    assert!(!first.glyphs.is_empty());
    assert!(first.width > 0.0);
    assert!(first.height > 0.0);

    let wide = layout_text(&mut fonts, "hello world hello", Some(10000.0), &style);
    let narrow = layout_text(&mut fonts, "hello world hello", Some(60.0), &style);
    let wide_lines = wide
        .glyphs
        .iter()
        .map(|g| g.baseline_y.to_bits())
        .collect::<std::collections::BTreeSet<_>>();
    let narrow_lines = narrow
        .glyphs
        .iter()
        .map(|g| g.baseline_y.to_bits())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(wide_lines.len(), 1);
    assert!(narrow_lines.len() > 1);

    let mut cache = SwashCache::new();
    let mut atlas_a = GlyphAtlas::new(256, 256);
    let quads_a = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas_a, &first);
    let mut atlas_b = GlyphAtlas::new(256, 256);
    let quads_b = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas_b, &first);
    assert!(!quads_a.is_empty());
    assert_eq!(quads_a, quads_b);
    assert_eq!(atlas_a, atlas_b);
    assert!(atlas_a.image.pixels.chunks_exact(4).any(|px| px[3] > 0));
}

#[test]
fn smoke_packs_one_glyph_into_atlas() -> Result<(), Box<dyn std::error::Error>> {
    let mut fonts = FontLibrary::new();
    if !fonts.load_system_fonts() {
        return Ok(());
    }
    let style = TextStyle::new(32.0, 40.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_text(&mut fonts, "A", None, &style);
    assert_eq!(layout.glyphs.len(), 1);
    let mut cache = SwashCache::new();
    let mut atlas = GlyphAtlas::new(64, 64);
    let quads = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas, &layout);
    assert_eq!(quads.len(), 1);
    let region = atlas
        .region(&layout.glyphs[0].cache_key)
        .ok_or("the atlas holds no region for the shaped glyph")?;
    assert!(region.width > 0 && region.height > 0);
    assert!(atlas.image.pixels.chunks_exact(4).any(|px| px[3] > 0));
    Ok(())
}

fn measure_phrase_ink(
    quads: &[TexturedQuad],
    atlas: &GlyphAtlas,
    columns: usize,
) -> (usize, usize, usize, Vec<bool>) {
    let mut inked_columns = vec![false; columns];
    let mut inked = 0usize;
    let mut blank = 0usize;
    let mut partial = 0usize;
    for quad in quads {
        let region_x = (quad.uv[0] * atlas.image.width as f32).round() as u32;
        let region_y = (quad.uv[1] * atlas.image.height as f32).round() as u32;
        let region_width = ((quad.uv[2] - quad.uv[0]) * atlas.image.width as f32).round() as u32;
        let region_height = ((quad.uv[3] - quad.uv[1]) * atlas.image.height as f32).round() as u32;
        for row in 0..region_height {
            for col in 0..region_width {
                let alpha = atlas.image.get_pixel(region_x + col, region_y + row)[3];
                let column = (quad.x + col as f32).floor() as usize;
                if column >= inked_columns.len() {
                    continue;
                }
                if alpha == 0 {
                    blank += 1;
                } else {
                    inked_columns[column] = true;
                    if alpha == 255 {
                        inked += 1;
                    } else {
                        partial += 1;
                    }
                }
            }
        }
    }
    (inked, blank, partial, inked_columns)
}

#[test]
fn shaped_phrase_coverage_is_letterform_like() -> Result<(), Box<dyn std::error::Error>> {
    let mut fonts = FontLibrary::new();
    if !fonts.load_system_fonts() {
        return Err("no system fonts are available to shape the HUD phrase".into());
    }
    let style = TextStyle::new(28.0, 28.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_text(&mut fonts, "Score: 0/4", None, &style);
    let mut cache = SwashCache::new();
    let mut atlas = GlyphAtlas::new(1024, 1024);
    let quads = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas, &layout);
    assert!(!quads.is_empty(), "the phrase produced no glyph quads");
    let columns = layout.width.ceil() as usize;
    let (inked, blank, partial, inked_columns) = measure_phrase_ink(&quads, &atlas, columns);
    assert!(inked + partial > 0, "the shaped phrase carries no ink");
    assert!(
        blank > 0,
        "the shaped phrase fills every glyph pixel, which means solid blocks"
    );
    assert!(
        partial > 0,
        "the shaped mask is uniformly opaque, which means solid blocks"
    );
    assert!(
        inked_columns.iter().any(|column| *column),
        "no text column carries ink"
    );
    assert!(
        inked_columns.iter().any(|column| !*column),
        "every text column carries ink, which means solid blocks"
    );
    Ok(())
}

fn is_bundled_face(db: &fontdb::Database, id: fontdb::ID) -> bool {
    db.with_face_data(id, |data, _index| data == BUNDLED_FONT)
        .unwrap_or(false)
}

fn shapes_with_the_bundled_font(fonts: &FontLibrary, layout: &TextLayout) -> bool {
    layout
        .glyphs
        .iter()
        .all(|glyph| is_bundled_face(fonts.system.db(), glyph.cache_key.font_id))
}

#[test]
fn bundled_font_shapes_text_without_system_fonts() -> Result<(), Box<dyn std::error::Error>> {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    fonts.set_family(Some(BUNDLED_FONT_FAMILY));
    assert!(
        fonts
            .system
            .db()
            .faces()
            .all(|face| matches!(&face.source, fontdb::Source::Binary(_))),
        "the library must hold the bundled font alone"
    );
    let style = TextStyle::new(28.0, 28.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_text(&mut fonts, "Score: 0/4", None, &style);
    assert!(
        !layout.glyphs.is_empty(),
        "the phrase shaped into no glyphs"
    );
    assert!(
        shapes_with_the_bundled_font(&fonts, &layout),
        "the phrase was not shaped with the bundled font"
    );
    let mut cache = SwashCache::new();
    let mut atlas = GlyphAtlas::new(1024, 1024);
    let quads = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas, &layout);
    assert!(!quads.is_empty(), "the phrase produced no glyph quads");
    assert!(atlas.image.pixels.chunks_exact(4).any(|px| px[3] > 0));
    Ok(())
}

#[test]
fn bundled_font_wins_over_the_system_fonts() -> Result<(), Box<dyn std::error::Error>> {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    fonts.set_family(Some(BUNDLED_FONT_FAMILY));
    let faces_before = fonts.system.db().faces().count();
    fonts.load_system_fonts();
    if fonts.system.db().faces().count() == faces_before {
        return Ok(());
    }
    let style = TextStyle::new(28.0, 28.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_text(&mut fonts, "Score: 0/4", None, &style);
    assert!(
        !layout.glyphs.is_empty(),
        "the phrase shaped into no glyphs"
    );
    assert!(
        shapes_with_the_bundled_font(&fonts, &layout),
        "a system font won the glyphs the bundled font has"
    );
    Ok(())
}

#[test]
fn glyph_packing_reuses_atlas_regions() {
    let mut fonts = FontLibrary::new();
    if !fonts.load_system_fonts() {
        return;
    }
    let style = TextStyle::new(18.0, 24.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_text(&mut fonts, "aaaa", None, &style);
    let mut cache = SwashCache::new();
    let mut atlas = GlyphAtlas::new(256, 256);
    let quads_first = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas, &layout);
    let region_count = atlas.regions.len();
    let quads_second = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas, &layout);
    assert_eq!(quads_first, quads_second);
    assert_eq!(atlas.regions.len(), region_count);
    assert!(region_count < quads_first.len() || quads_first.len() <= 4);
}

#[test]
fn default_layout_box_matches_legacy_layout_text_glyph_for_glyph() {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
    let legacy = layout_text(&mut fonts, "Score 0", None, &style);
    let boxed = layout_text_in_box(
        &mut fonts,
        "Score 0",
        &TextLayoutBox {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 320.0,
                height: 28.0,
            },
            ..TextLayoutBox::default()
        },
        &style,
    );
    assert_eq!(legacy.glyphs, boxed.glyphs);
}

#[test]
fn layout_box_wraps_lines_when_wrap_is_enabled() {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
    let phrase = "Score 1000 Combo x4 Time 12.3";
    let unwrapped = layout_text_in_box(
        &mut fonts,
        phrase,
        &TextLayoutBox {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 80.0,
                height: 80.0,
            },
            wrap: false,
            ..TextLayoutBox::default()
        },
        &style,
    );
    let wrapped = layout_text_in_box(
        &mut fonts,
        phrase,
        &TextLayoutBox {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 80.0,
                height: 80.0,
            },
            wrap: true,
            max_width: Some(80.0),
            ..TextLayoutBox::default()
        },
        &style,
    );
    let unwrapped_baselines = unwrapped
        .glyphs
        .iter()
        .map(|g| g.baseline_y.to_bits())
        .collect::<std::collections::BTreeSet<_>>();
    let wrapped_baselines = wrapped
        .glyphs
        .iter()
        .map(|g| g.baseline_y.to_bits())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(unwrapped_baselines.len(), 1);
    assert!(wrapped_baselines.len() >= 2);
}

#[test]
fn layout_box_aligns_horizontally_and_vertically() {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
    let rect = Rect {
        x: 10.0,
        y: 20.0,
        width: 200.0,
        height: 100.0,
    };
    let top_left = layout_text_in_box(
        &mut fonts,
        "PLAY",
        &TextLayoutBox {
            rect,
            horizontal_align: HorizontalAlign::Left,
            vertical_align: VerticalAlign::Top,
            ..TextLayoutBox::default()
        },
        &style,
    );
    let center_middle = layout_text_in_box(
        &mut fonts,
        "PLAY",
        &TextLayoutBox {
            rect,
            horizontal_align: HorizontalAlign::Center,
            vertical_align: VerticalAlign::Middle,
            ..TextLayoutBox::default()
        },
        &style,
    );
    let bottom_right = layout_text_in_box(
        &mut fonts,
        "PLAY",
        &TextLayoutBox {
            rect,
            horizontal_align: HorizontalAlign::Right,
            vertical_align: VerticalAlign::Bottom,
            ..TextLayoutBox::default()
        },
        &style,
    );
    assert!(top_left.glyphs[0].x < center_middle.glyphs[0].x);
    assert!(center_middle.glyphs[0].x < bottom_right.glyphs[0].x);
    assert!(top_left.glyphs[0].y < center_middle.glyphs[0].y);
    assert!(center_middle.glyphs[0].y < bottom_right.glyphs[0].y);
}

#[test]
fn layout_box_scales_line_height_by_line_spacing() {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    let style = TextStyle::new(16.0, 16.0, [1.0, 1.0, 1.0, 1.0]);
    let single_spaced = layout_text_in_box(
        &mut fonts,
        "Line A\nLine B",
        &TextLayoutBox {
            line_spacing: 1.0,
            ..TextLayoutBox::default()
        },
        &style,
    );
    let double_spaced = layout_text_in_box(
        &mut fonts,
        "Line A\nLine B",
        &TextLayoutBox {
            line_spacing: 2.0,
            ..TextLayoutBox::default()
        },
        &style,
    );
    let max_y_single = single_spaced
        .glyphs
        .iter()
        .map(|g| g.baseline_y)
        .fold(0.0f32, f32::max);
    let max_y_double = double_spaced
        .glyphs
        .iter()
        .map(|g| g.baseline_y)
        .fold(0.0f32, f32::max);
    assert!(max_y_double > max_y_single * 1.4);
}
