use super::*;

fn test_fonts() -> FontLibrary {
    let mut fonts = FontLibrary::new();
    assert!(fonts.load_bundled_font());
    fonts
}

#[test]
fn parse_splits_bold_italic_and_color_spans() {
    let spans = parse_rich_spans("plain <b>bold <i>both</i></b> <color=#FF8800>warm</color> end");
    assert_eq!(spans.len(), 6);
    assert_eq!(spans[0].0, "plain ");
    assert_eq!(spans[0].1, RichSpanStyle::default());
    assert_eq!(spans[1].0, "bold ");
    assert!(spans[1].1.bold && !spans[1].1.italic);
    assert_eq!(spans[2].0, "both");
    assert!(spans[2].1.bold && spans[2].1.italic);
    assert_eq!(spans[3].0, " ");
    assert_eq!(spans[3].1, RichSpanStyle::default());
    assert_eq!(spans[4].0, "warm");
    let expected = [1.0, 0x88 as f32 / 255.0, 0.0, 1.0];
    assert_eq!(spans[4].1.color, Some(expected));
    assert_eq!(spans[5].0, " end");
    assert_eq!(spans[5].1, RichSpanStyle::default());
}

#[test]
fn parse_leaves_unknown_tags_literal() {
    let spans = parse_rich_spans("a<blink=12>b</blink><color=red>c");
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].0, "a<blink=12>b</blink><color=red>c");
}

#[test]
fn parse_splits_size_spans() {
    let spans = parse_rich_spans("a<size=32>big</size>c");
    assert_eq!(spans.len(), 3);
    assert_eq!(spans[0].0, "a");
    assert_eq!(spans[0].1.size, None);
    assert_eq!(spans[1].0, "big");
    assert_eq!(spans[1].1.size, Some(32.0));
    assert_eq!(spans[2].0, "c");
    assert_eq!(spans[2].1.size, None);
}

#[test]
fn size_spans_shape_the_run_at_their_own_size() {
    let mut fonts = test_fonts();
    let spans = parse_rich_spans("a<size=32>b</size>c");
    let style = TextStyle::new(16.0, 16.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_rich_text(&mut fonts, &spans, None, &style);
    assert_eq!(layout.glyphs.len(), 3);
    let sizes: Vec<f32> = layout
        .glyphs
        .iter()
        .map(|glyph| f32::from_bits(glyph.cache_key.font_size_bits))
        .collect();
    assert_eq!(sizes[0], 16.0);
    assert_eq!(sizes[1], 32.0);
    assert_eq!(sizes[2], 16.0);
}

#[test]
fn parse_supports_eight_digit_color_alpha() {
    let spans = parse_rich_spans("<color=#00FF0080>x</color>");
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].1.color, Some([0.0, 1.0, 0.0, 0x80 as f32 / 255.0]));
}

#[test]
fn strip_rich_tags_removes_markup_only() {
    assert_eq!(
        strip_rich_tags("<b>bold</b> <color=#FF0000>x</color>"),
        "bold x"
    );
    assert_eq!(strip_rich_tags("plain"), "plain");
}

#[test]
fn color_spans_yield_distinct_glyph_colors_in_layout() {
    let mut fonts = test_fonts();
    let spans = parse_rich_spans("ab <color=#00FF00>cd</color>");
    let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_rich_text(&mut fonts, &spans, None, &style);
    assert!(!layout.glyphs.is_empty());
    let has_green = layout
        .glyphs
        .iter()
        .any(|glyph| glyph.color == [0.0, 1.0, 0.0, 1.0]);
    let has_default = layout
        .glyphs
        .iter()
        .any(|glyph| glyph.color == [1.0, 1.0, 1.0, 1.0]);
    assert!(has_green, "green span color missing");
    assert!(has_default, "default color missing");
}

#[test]
fn bold_and_italic_spans_shape_into_runs() {
    let mut fonts = test_fonts();
    let spans = parse_rich_spans("<b>bold</b><i>it</i>plain");
    assert!(spans[0].1.bold && !spans[0].1.italic);
    assert!(spans[1].1.italic && !spans[1].1.bold);
    assert!(!spans[2].1.bold && !spans[2].1.italic);
    let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_rich_text(&mut fonts, &spans, None, &style);
    assert_eq!(layout.glyphs.len(), "bolditplain".len());
    let boxed = layout_rich_text_in_box(
        &mut fonts,
        &spans,
        &TextLayoutBox {
            wrap: true,
            max_width: Some(40.0),
            ..TextLayoutBox::default()
        },
        &style,
    );
    assert!(!boxed.glyphs.is_empty());
    assert!(boxed.height > style.line_height);
}
