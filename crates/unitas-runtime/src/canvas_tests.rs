use super::canvas_ellipsis::truncate_with_ellipsis;
use super::*;
use unitas_render::glyphs::{BUNDLED_FONT_FAMILY, strip_rich_tags};

const SCREEN: [f32; 2] = [800.0, 600.0];
const CANVAS_ID: EntityId = EntityId::new(100);
const VIEWPORT_ID: EntityId = EntityId::new(200);
const CONTENT_ID: EntityId = EntityId::new(300);
const ROW_ID: EntityId = EntityId::new(310);
const LABEL_ID: EntityId = EntityId::new(320);
const ROW_COLOR: [f32; 4] = [0.9, 0.1, 0.1, 1.0];

fn centered(entity: EntityId, parent: Option<EntityId>, size: [f32; 2]) -> RectTransformComponent {
    RectTransformComponent {
        entity,
        parent,
        anchor_min: [0.5, 0.5],
        anchor_max: [0.5, 0.5],
        anchored_position: [0.0, 0.0],
        size_delta: size,
        pivot: [0.5, 0.5],
    }
}

fn image(entity: EntityId, color: [f32; 4]) -> UiElementComponent {
    UiElementComponent::Image(UiImageComponent {
        entity,
        enabled: true,
        color,
        sprite_guid: None,
        draw_mode: SpriteDrawMode::Simple,
        sprite_border: [0.0; 4],
    })
}

fn scroll_canvas() -> CanvasState {
    CanvasState::new(UiBinding {
        canvases: vec![CanvasComponent {
            entity: CANVAS_ID,
            render_mode: CanvasRenderMode::ScreenSpaceOverlay,
            sorting_order: 0,
            scaler: None,
        }],
        rect_transforms: vec![
            centered(CANVAS_ID, None, SCREEN),
            centered(VIEWPORT_ID, Some(CANVAS_ID), [200.0, 100.0]),
            centered(CONTENT_ID, Some(VIEWPORT_ID), [400.0, 400.0]),
            centered(ROW_ID, Some(CONTENT_ID), [200.0, 20.0]),
            centered(LABEL_ID, Some(CANVAS_ID), [100.0, 30.0]),
        ],
        elements: vec![
            image(CONTENT_ID, [0.2, 0.2, 0.2, 1.0]),
            image(ROW_ID, ROW_COLOR),
            UiElementComponent::Text(UiTextComponent {
                entity: LABEL_ID,
                enabled: true,
                text: "label".to_string(),
                font_size: 14.0,
                color: [1.0, 1.0, 1.0, 1.0],
                best_fit: None,
                rich_text: false,
            }),
        ],
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
                dropdowns: Vec::new(),
            grid_layout_groups: Vec::new(),
            aspect_ratio_fitters: Vec::new(),
})
}

fn scroll_at(normalized: [f32; 2]) -> UiScrollRectComponent {
    UiScrollRectComponent {
        entity: VIEWPORT_ID,
        content: Some(CONTENT_ID),
        viewport: Some(VIEWPORT_ID),
        horizontal: true,
        vertical: true,
        scroll_sensitivity: 1.0,
        normalized_position: normalized,
        enabled: true,
    }
}

fn scroll_frame(input: &mut InputState, pointer: (f64, f64), scroll: (f64, f64)) {
    input.inject_pointer_move(pointer.0, pointer.1);
    input.begin_frame(1.0 / 60.0);
    input.inject_scroll(scroll.0, scroll.1);
    input.begin_frame(1.0 / 60.0);
}

fn scroll_position(canvas: &CanvasState) -> Option<[f32; 2]> {
    canvas
        .scroll_rect(VIEWPORT_ID)
        .map(|rect| rect.normalized_position)
}

#[test]
fn normalized_position_clamps_to_unit_range() {
    let mut canvas = scroll_canvas();
    canvas.set_scroll_rect(scroll_at([5.0, -2.0]));
    assert_eq!(scroll_position(&canvas), Some([1.0, 0.0]));
    assert!(canvas.set_scroll_rect_normalized_position(VIEWPORT_ID, [0.25, 0.75]));
    assert_eq!(scroll_position(&canvas), Some([0.25, 0.75]));
    assert!(!canvas.set_scroll_rect_normalized_position(EntityId::new(999), [0.5, 0.5]));
}

#[test]
fn content_rect_offsets_by_normalized_position() {
    let mut canvas = scroll_canvas();
    canvas.set_scroll_rect(scroll_at([0.0, 1.0]));
    let at_origin = canvas.element_rect(CONTENT_ID, SCREEN).map(|rect| rect.0);
    assert!(canvas.set_scroll_rect_normalized_position(VIEWPORT_ID, [1.0, 0.0]));
    let at_far = canvas.element_rect(CONTENT_ID, SCREEN).map(|rect| rect.0);
    // content is 400x400 in a 200x100 viewport: ranges are 200 and 300.
    let delta = at_origin
        .zip(at_far)
        .map(|(o, f)| [o[0] - f[0], o[1] - f[1]]);
    assert!(
        delta.is_some_and(|d| (d[0] - 200.0).abs() < 1e-3 && (d[1] - 300.0).abs() < 1e-3),
        "unexpected content offsets {delta:?}"
    );
}

#[test]
fn wheel_updates_only_when_pointer_is_over_viewport() {
    let mut canvas = scroll_canvas();
    canvas.set_scroll_rect(scroll_at([0.0, 0.5]));
    let mut input = InputState::new();
    scroll_frame(&mut input, (10.0, 10.0), (0.0, 3.0));
    let _ = canvas.handle_focus(&input, SCREEN);
    assert_eq!(scroll_position(&canvas), Some([0.0, 0.5]));
    scroll_frame(&mut input, (400.0, 300.0), (0.0, 1.0));
    let _ = canvas.handle_focus(&input, SCREEN);
    let pos = scroll_position(&canvas);
    assert!(
        pos.is_some_and(|p| (p[1] - (0.5 + 1.0 / 300.0)).abs() < 1e-4),
        "unexpected wheel scroll {pos:?}"
    );
}

#[test]
fn drag_updates_position_and_clamps() {
    let mut canvas = scroll_canvas();
    canvas.set_scroll_rect(scroll_at([0.0, 0.5]));
    canvas.press_pointer((400.0, 300.0), SCREEN);
    canvas.move_pointer((400.0, 350.0), SCREEN);
    let pos = scroll_position(&canvas);
    assert!(
        pos.is_some_and(|p| (p[1] - (0.5 + 50.0 / 300.0)).abs() < 1e-4),
        "unexpected drag scroll {pos:?}"
    );
    canvas.move_pointer((400.0, 2000.0), SCREEN);
    canvas.release_pointer((400.0, 2000.0), SCREEN);
    assert_eq!(scroll_position(&canvas).map(|p| p[1]), Some(1.0));
}

#[test]
fn viewport_mask_clips_content_draw_items() {
    let mut canvas = scroll_canvas();
    canvas.set_scroll_rect(scroll_at([0.0, 1.0]));
    let items = canvas.draw_items(SCREEN);
    let row = items.iter().find(|item| item.color == ROW_COLOR);
    assert_eq!(
        row.map(|item| item.clip_rect),
        Some(Some([300.0, 250.0, 200.0, 100.0]))
    );
}

#[test]
fn rich_text_flag_reaches_draw_items() {
    let mut canvas = scroll_canvas();
    assert!(canvas.set_text_rich(LABEL_ID, true));
    assert!(!canvas.set_text_rich(EntityId::new(999), true));
    let items = canvas.draw_items(SCREEN);
    let label = items.iter().find(|item| item.text.is_some());
    assert_eq!(label.map(|item| item.rich_text), Some(true));
}

#[test]
fn ellipsis_overflow_leaves_fitting_text_unchanged() {
    assert!(truncate_with_ellipsis("label", 14.0, None, false, 500.0).is_none());
    let canvas = label_canvas([100.0, 30.0]);
    let overrides = HashMap::from([(LABEL_ID, ellipsis_override("Short"))]);
    assert_eq!(drawn_label_text(&canvas, &overrides), "Short");
}

#[test]
fn ellipsis_overflow_truncates_at_the_largest_fitting_prefix() {
    let font_size = 14.0;
    let width = 60.0;
    let text = "The quick brown fox jumps over the lazy dog";
    let truncated = truncate_with_ellipsis(text, font_size, None, false, width);
    assert!(truncated.is_some());
    let truncated = truncated.unwrap_or_default();
    assert!(truncated.ends_with(ELLIPSIS));
    assert!(truncated.len() < text.len());
    assert!(measure_text_line_width(&truncated, font_size, None) <= width);
}

#[test]
fn ellipsis_overflow_reserves_the_ellipsis_advance() {
    let font_size = 14.0;
    let width = 60.0;
    let truncated = truncate_with_ellipsis(
        "The quick brown fox jumps over the lazy dog",
        font_size,
        None,
        false,
        width,
    );
    assert!(truncated.is_some());
    let truncated = truncated.unwrap_or_default();
    assert!(truncated.ends_with(ELLIPSIS));
    let prefix = truncated.strip_suffix(ELLIPSIS).unwrap_or_default();
    let ellipsis_width = measure_text_line_width(ELLIPSIS, font_size, None);
    assert!(measure_text_line_width(prefix, font_size, None) + ellipsis_width <= width);
    let longer = format!("{prefix}x");
    assert!(measure_text_line_width(&longer, font_size, None) + ellipsis_width > width);
}

#[test]
fn ellipsis_overflow_truncates_multibyte_text_on_a_character_boundary() {
    let font_size = 14.0;
    let width = 60.0;
    let text = "Grüße aus München — 日本語のテキストもここにあります";
    let truncated = truncate_with_ellipsis(text, font_size, None, false, width);
    assert!(truncated.is_some());
    let truncated = truncated.unwrap_or_default();
    assert!(truncated.ends_with(ELLIPSIS));
    assert!(truncated.len() < text.len());
    assert!(measure_text_line_width(&truncated, font_size, None) <= width);
}

#[test]
fn ellipsis_overflow_truncates_draw_item_text_inside_the_rect() {
    let canvas = scroll_canvas();
    let overrides = HashMap::from([(
        LABEL_ID,
        TextOverride {
            text: "The quick brown fox jumps over the lazy dog".to_string(),
            font_size: 14.0,
            color: [1.0, 1.0, 1.0, 1.0],
            layout: TextLayoutConfig {
                alignment: TextAnchor::UpperLeft,
                horizontal_overflow: HorizontalWrapMode::Overflow,
                vertical_overflow: VerticalWrapMode::Ellipsis,
                line_spacing: 1.0,
            },
        },
    )]);
    let items = canvas.draw_items_with(SCREEN, &overrides);
    let label = items
        .iter()
        .find(|item| item.text.is_some())
        .map(|item| {
            let text = item.text.as_ref();
            (
                item.rect_px[2],
                text.map(|value| value.size_px).unwrap_or(0.0),
                text.map(|value| value.text.clone()).unwrap_or_default(),
            )
        })
        .unwrap_or((0.0, 0.0, String::new()));
    assert!(label.2.ends_with(ELLIPSIS));
    assert!(measure_text_line_width(&label.2, label.1, None) <= label.0);
}

fn label_canvas(label_size: [f32; 2]) -> CanvasState {
    text_canvas("label", label_size)
}
fn text_canvas(text: &str, label_size: [f32; 2]) -> CanvasState {
    CanvasState::new(UiBinding {
        canvases: vec![CanvasComponent {
            entity: CANVAS_ID,
            render_mode: CanvasRenderMode::ScreenSpaceOverlay,
            sorting_order: 0,
            scaler: None,
        }],
        rect_transforms: vec![
            centered(CANVAS_ID, None, SCREEN),
            centered(LABEL_ID, Some(CANVAS_ID), label_size),
        ],
        elements: vec![UiElementComponent::Text(UiTextComponent {
            entity: LABEL_ID,
            enabled: true,
            text: text.to_string(),
            font_size: 14.0,
            color: [1.0, 1.0, 1.0, 1.0],
            best_fit: None,
            rich_text: false,
        })],
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
                dropdowns: Vec::new(),
            grid_layout_groups: Vec::new(),
            aspect_ratio_fitters: Vec::new(),
})
}

fn ellipsis_override(text: &str) -> TextOverride {
    TextOverride {
        text: text.to_string(),
        font_size: 14.0,
        color: [1.0, 1.0, 1.0, 1.0],
        layout: TextLayoutConfig {
            alignment: TextAnchor::UpperLeft,
            horizontal_overflow: HorizontalWrapMode::Overflow,
            vertical_overflow: VerticalWrapMode::Ellipsis,
            line_spacing: 1.0,
        },
    }
}

fn drawn_label_text(canvas: &CanvasState, overrides: &HashMap<EntityId, TextOverride>) -> String {
    canvas
        .draw_items_with(SCREEN, overrides)
        .into_iter()
        .find_map(|item| item.text.map(|text| text.text))
        .unwrap_or_default()
}

fn drawn_label_size(canvas: &CanvasState, overrides: &HashMap<EntityId, TextOverride>) -> f32 {
    canvas
        .draw_items_with(SCREEN, overrides)
        .into_iter()
        .find_map(|item| item.text.map(|text| text.size_px))
        .unwrap_or_default()
}

fn text_override(text: &str) -> TextOverride {
    TextOverride {
        text: text.to_string(),
        font_size: 14.0,
        color: [1.0, 1.0, 1.0, 1.0],
        layout: TextLayoutConfig::default(),
    }
}

fn best_fit_override(text: &str) -> TextOverride {
    TextOverride {
        text: text.to_string(),
        font_size: 14.0,
        color: [1.0, 1.0, 1.0, 1.0],
        layout: TextLayoutConfig {
            alignment: TextAnchor::UpperLeft,
            horizontal_overflow: HorizontalWrapMode::Wrap,
            vertical_overflow: VerticalWrapMode::Overflow,
            line_spacing: 1.0,
        },
    }
}

fn wrapped_text_fits(text: &str, size: f32, rect: [f32; 2]) -> bool {
    let measured = measure_text_preferred(
        text,
        size,
        [1.0, 1.0, 1.0, 1.0],
        None,
        false,
        TextLayoutConfig {
            alignment: TextAnchor::UpperLeft,
            horizontal_overflow: HorizontalWrapMode::Wrap,
            vertical_overflow: VerticalWrapMode::Overflow,
            line_spacing: 1.0,
        },
        rect,
    );
    measured[0] <= rect[0] && measured[1] <= rect[1]
}

#[test]
fn ellipsis_overflow_truncates_the_width_to_the_rect_edge() {
    let canvas = label_canvas([100.0, 30.0]);
    let text = "The quick brown fox jumps over the lazy dog";
    let overrides = HashMap::from([(LABEL_ID, ellipsis_override(text))]);
    let drawn = drawn_label_text(&canvas, &overrides);
    assert!(
        drawn.ends_with(ELLIPSIS),
        "the overflowing text must end with the ellipsis: {drawn}"
    );
    assert!(drawn.len() < text.len());
    assert!(measure_text_line_width(&drawn, 14.0, None) <= 100.0);
}

#[test]
fn ellipsis_overflow_rect_wide_as_the_ellipsis_keeps_the_ellipsis_only() {
    let ellipsis_width = measure_text_line_width(ELLIPSIS, 14.0, None);
    let canvas = label_canvas([ellipsis_width, 30.0]);
    let text = "The quick brown fox jumps over the lazy dog";
    let overrides = HashMap::from([(LABEL_ID, ellipsis_override(text))]);
    let drawn = drawn_label_text(&canvas, &overrides);
    assert_eq!(drawn, ELLIPSIS);
    assert_ne!(drawn, text);
}

#[test]
fn ellipsis_overflow_rect_narrower_than_the_ellipsis_keeps_the_ellipsis() {
    let ellipsis_width = measure_text_line_width(ELLIPSIS, 14.0, None);
    let canvas = label_canvas([ellipsis_width * 0.5, 30.0]);
    let text = "The quick brown fox jumps over the lazy dog";
    let overrides = HashMap::from([(LABEL_ID, ellipsis_override(text))]);
    let drawn = drawn_label_text(&canvas, &overrides);
    assert_eq!(drawn, ELLIPSIS);
    assert_ne!(drawn, text);
}

#[test]
fn ellipsis_overflow_keeps_the_lines_that_fit_the_rect_height() {
    let canvas = label_canvas([100.0, 20.0]);
    let overrides = HashMap::from([(LABEL_ID, ellipsis_override("Alpha\nBravo\nCharlie"))]);
    let drawn = drawn_label_text(&canvas, &overrides);
    assert!(
        drawn.starts_with("Alpha"),
        "the first line must be kept: {drawn}"
    );
    assert!(
        drawn.ends_with(ELLIPSIS),
        "the last kept line must end with the ellipsis: {drawn}"
    );
    assert!(
        !drawn.contains("Bravo") && !drawn.contains("Charlie"),
        "the lines that do not fit the height must be dropped: {drawn}"
    );
}

#[test]
fn ellipsis_overflow_keeps_rich_text_tags_outside_the_ellipsis() {
    let mut canvas = label_canvas([100.0, 30.0]);
    assert!(canvas.set_text_rich(LABEL_ID, true));
    let text = "<b>Bold</b> tail that overflows the rect";
    let overrides = HashMap::from([(LABEL_ID, ellipsis_override(text))]);
    let drawn = drawn_label_text(&canvas, &overrides);
    assert!(
        drawn.ends_with(ELLIPSIS),
        "the overflowing text must end with the ellipsis: {drawn}"
    );
    assert!(
        drawn.contains("<b>") && drawn.contains("</b>"),
        "the rich text tags must survive the truncation: {drawn}"
    );
    let last_tag_end = drawn.rfind('>').unwrap_or(0);
    let ellipsis_at = drawn.rfind(ELLIPSIS).unwrap_or(0);
    assert!(
        last_tag_end < ellipsis_at,
        "the ellipsis must not sit inside a tag: {drawn}"
    );
    assert!(measure_text_line_width(&strip_rich_tags(&drawn), 14.0, None) <= 100.0);
}

#[test]
fn ellipsis_overflow_keeps_the_wrapped_lines_that_fit_the_rect_height() {
    let canvas = label_canvas([100.0, 30.0]);
    let text = "The quick brown fox jumps over the lazy dog";
    let layout = TextLayoutConfig {
        alignment: TextAnchor::UpperLeft,
        horizontal_overflow: HorizontalWrapMode::Wrap,
        vertical_overflow: VerticalWrapMode::Ellipsis,
        line_spacing: 1.0,
    };
    let overrides = HashMap::from([(
        LABEL_ID,
        TextOverride {
            text: text.to_string(),
            font_size: 14.0,
            color: [1.0, 1.0, 1.0, 1.0],
            layout,
        },
    )]);
    let drawn = drawn_label_text(&canvas, &overrides);
    assert!(
        drawn.ends_with(ELLIPSIS),
        "the wrapped text must end with the ellipsis: {drawn}"
    );
    assert!(drawn.len() < text.len());
    let measured = super::helpers::measure_text_preferred(
        &drawn,
        14.0,
        [1.0, 1.0, 1.0, 1.0],
        None,
        false,
        layout,
        [100.0, 30.0],
    );
    assert!(
        measured[1] <= 30.0,
        "the kept lines must fit the rect height: {measured:?} drawn={drawn:?}"
    );
    assert!(
        measured[0] <= 100.0,
        "the kept lines must fit the rect width: {measured:?} drawn={drawn:?}"
    );
}

#[test]
fn ellipsis_overflow_drops_the_wrapped_lines_that_do_not_fit_the_rect_height() {
    let canvas = label_canvas([100.0, 30.0]);
    let text = "The quick brown fox jumps over the lazy dog";
    let layout = TextLayoutConfig {
        alignment: TextAnchor::UpperLeft,
        horizontal_overflow: HorizontalWrapMode::Wrap,
        vertical_overflow: VerticalWrapMode::Ellipsis,
        line_spacing: 1.0,
    };
    let overrides = HashMap::from([(
        LABEL_ID,
        TextOverride {
            text: text.to_string(),
            font_size: 14.0,
            color: [1.0, 1.0, 1.0, 1.0],
            layout,
        },
    )]);
    let drawn = drawn_label_text(&canvas, &overrides);
    assert!(
        drawn.starts_with("The quick"),
        "the lines that fit must be kept: {drawn}"
    );
    assert!(
        !drawn.contains("jumps"),
        "the lines that do not fit must be dropped: {drawn}"
    );
    assert!(
        drawn.ends_with(ELLIPSIS),
        "the last kept line must end with the ellipsis: {drawn}"
    );
}

#[test]
fn best_fit_picks_the_largest_size_whose_wrapped_text_fits_the_rect() {
    let text = "Best fit text probe";
    let rect = [120.0, 40.0];
    let mut canvas = label_canvas(rect);
    assert!(canvas.set_text_best_fit(
        LABEL_ID,
        BestFitConfig {
            enabled: true,
            min_size: 10.0,
            max_size: 40.0,
        },
    ));
    let overrides = HashMap::from([(LABEL_ID, best_fit_override(text))]);
    let size = drawn_label_size(&canvas, &overrides);
    assert!(
        (10.0..=40.0).contains(&size),
        "the size must stay inside the best-fit bounds: {size}"
    );
    assert!(
        wrapped_text_fits(text, size, rect),
        "the picked size must fit the rect: {size}"
    );
    assert!(
        !wrapped_text_fits(text, size + 1.0, rect),
        "a larger size must not fit the rect: {size}"
    );
    assert_eq!(
        size,
        drawn_label_size(&canvas, &overrides),
        "the best-fit size must be stable across two evaluations"
    );
}

#[test]
fn best_fit_keeps_the_smallest_size_when_the_rect_is_too_small() {
    let text = "Best fit text probe";
    let rect = [20.0, 8.0];
    let mut canvas = label_canvas(rect);
    assert!(canvas.set_text_best_fit(
        LABEL_ID,
        BestFitConfig {
            enabled: true,
            min_size: 12.0,
            max_size: 30.0,
        },
    ));
    let overrides = HashMap::from([(LABEL_ID, best_fit_override(text))]);
    let size = drawn_label_size(&canvas, &overrides);
    assert_eq!(
        size, 12.0,
        "a rect too small for the text must pick the minimum size: {size}"
    );
}

#[test]
fn best_fit_stops_at_the_maximum_size() {
    let text = "Best fit text probe";
    let rect = [800.0, 600.0];
    let mut canvas = label_canvas(rect);
    assert!(canvas.set_text_best_fit(
        LABEL_ID,
        BestFitConfig {
            enabled: true,
            min_size: 10.0,
            max_size: 24.0,
        },
    ));
    let overrides = HashMap::from([(LABEL_ID, best_fit_override(text))]);
    let size = drawn_label_size(&canvas, &overrides);
    assert_eq!(
        size, 24.0,
        "a rect large enough for every size must pick the maximum size: {size}"
    );
}

#[test]
fn best_fit_disabled_keeps_the_element_font_size() {
    let text = "Best fit text probe";
    let mut canvas = label_canvas([120.0, 40.0]);
    assert!(canvas.set_text_best_fit(
        LABEL_ID,
        BestFitConfig {
            enabled: false,
            min_size: 10.0,
            max_size: 40.0,
        },
    ));
    let overrides = HashMap::from([(LABEL_ID, best_fit_override(text))]);
    assert_eq!(
        drawn_label_size(&canvas, &overrides),
        14.0,
        "a text without best fit must keep its own font size"
    );
}
#[test]
fn text_metrics_resolve_the_size_the_draw_path_draws() {
    let text = "Best fit text probe";
    let mut canvas = text_canvas(text, [70.0, 20.0]);
    assert!(canvas.set_text_best_fit(
        LABEL_ID,
        BestFitConfig {
            enabled: true,
            min_size: 10.0,
            max_size: 40.0,
        },
    ));
    let metrics = canvas.text_metrics(LABEL_ID, SCREEN, &HashMap::new());
    assert!(
        metrics.is_some_and(|metrics| metrics.resolved_size < 14.0),
        "the best fit must shrink the authored size: {metrics:?}"
    );
    assert!(
        metrics.is_some_and(|metrics| metrics.resolved_size >= 10.0),
        "the resolved size must stay inside the best-fit bounds: {metrics:?}"
    );
    assert_eq!(
        metrics.map(|metrics| metrics.resolved_size),
        Some(drawn_label_size(&canvas, &HashMap::new())),
        "the metrics must resolve the size the draw path draws"
    );
}
#[test]
fn text_metrics_follow_the_runtime_override_the_draw_path_applies() {
    let mut canvas = text_canvas("Best fit text probe", [70.0, 20.0]);
    assert!(canvas.set_text_best_fit(
        LABEL_ID,
        BestFitConfig {
            enabled: true,
            min_size: 10.0,
            max_size: 40.0,
        },
    ));
    let mut overrides = HashMap::new();
    overrides.insert(
        LABEL_ID,
        best_fit_override("A much longer runtime override text"),
    );
    assert_eq!(
        canvas
            .text_metrics(LABEL_ID, SCREEN, &overrides)
            .map(|metrics| metrics.resolved_size),
        Some(drawn_label_size(&canvas, &overrides)),
        "the metrics must resolve the size the draw path draws with the same override"
    );
}
#[test]
fn text_metrics_keep_the_authored_size_without_a_best_fit() {
    let canvas = text_canvas("Best fit text probe", [70.0, 20.0]);
    let metrics = canvas.text_metrics(LABEL_ID, SCREEN, &HashMap::new());
    assert_eq!(
        metrics.map(|metrics| metrics.resolved_size),
        Some(14.0),
        "without a best fit the authored size stands"
    );
}
#[test]
fn text_metrics_measure_a_width_that_grows_with_the_content() {
    let short = text_canvas("Hi", [800.0, 40.0]);
    let long = text_canvas(
        "Hi there, this text is much longer than the short one",
        [800.0, 40.0],
    );
    let short_width = short
        .text_metrics(LABEL_ID, SCREEN, &HashMap::new())
        .map(|metrics| metrics.width);
    let long_width = long
        .text_metrics(LABEL_ID, SCREEN, &HashMap::new())
        .map(|metrics| metrics.width);
    assert!(
        short_width.is_some_and(|width| width > 0.0),
        "the measured width must be positive: {short_width:?}"
    );
    assert!(
        long_width
            .zip(short_width)
            .is_some_and(|(long, short)| long > short),
        "the longer text must measure wider: {long_width:?} against {short_width:?}"
    );
}
#[test]
fn text_metrics_name_the_character_no_font_renders() {
    let mut canvas = text_canvas("\u{E000}", [200.0, 40.0]);
    assert!(canvas.set_text_font(LABEL_ID, BUNDLED_FONT_FAMILY));
    let diagnostic = canvas.text_missing_glyph(LABEL_ID, &HashMap::new());
    assert!(
        diagnostic
            .as_deref()
            .is_some_and(|diagnostic| diagnostic.contains('\u{E000}')),
        "the diagnostic must name the character: {diagnostic:?}"
    );
    assert!(
        diagnostic
            .as_deref()
            .is_some_and(|diagnostic| diagnostic.contains(BUNDLED_FONT_FAMILY)),
        "the diagnostic must name the font: {diagnostic:?}"
    );
}
#[test]
fn text_missing_glyph_names_the_character_the_override_replaces() {
    let mut canvas = text_canvas("Ready", [200.0, 40.0]);
    assert!(canvas.set_text_font(LABEL_ID, BUNDLED_FONT_FAMILY));
    let overrides = HashMap::from([(LABEL_ID, text_override("\u{E000}"))]);
    let diagnostic = canvas.text_missing_glyph(LABEL_ID, &overrides);
    assert!(
        diagnostic
            .as_deref()
            .is_some_and(|diagnostic| diagnostic.contains('\u{E000}')),
        "the diagnostic must name the character the override renders: {diagnostic:?}"
    );
    assert!(
        diagnostic
            .as_deref()
            .is_some_and(|diagnostic| diagnostic.contains(BUNDLED_FONT_FAMILY)),
        "the diagnostic must name the font: {diagnostic:?}"
    );
}
#[test]
fn text_missing_glyph_clears_when_the_override_returns_to_renderable_text() {
    let mut canvas = text_canvas("Ready", [200.0, 40.0]);
    assert!(canvas.set_text_font(LABEL_ID, BUNDLED_FONT_FAMILY));
    let missing = HashMap::from([(LABEL_ID, text_override("\u{E000}"))]);
    assert!(
        canvas.text_missing_glyph(LABEL_ID, &missing).is_some(),
        "the overridden content must be reported as missing a glyph"
    );
    let rendered = HashMap::from([(LABEL_ID, text_override("Ready"))]);
    assert!(
        canvas.text_missing_glyph(LABEL_ID, &rendered).is_none(),
        "the content every font renders must report no missing glyph"
    );
}
#[test]
fn text_missing_glyph_without_an_override_reads_the_binding_text() {
    let mut canvas = text_canvas("Ready", [200.0, 40.0]);
    assert!(canvas.set_text_font(LABEL_ID, BUNDLED_FONT_FAMILY));
    assert!(
        canvas
            .text_missing_glyph(LABEL_ID, &HashMap::new())
            .is_none(),
        "the binding text every font renders must report no missing glyph"
    );
    let mut missing_canvas = text_canvas("\u{E000}", [200.0, 40.0]);
    assert!(missing_canvas.set_text_font(LABEL_ID, BUNDLED_FONT_FAMILY));
    assert!(
        missing_canvas
            .text_missing_glyph(LABEL_ID, &HashMap::new())
            .is_some(),
        "the binding text no font renders must be reported"
    );
}
