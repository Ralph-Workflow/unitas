use super::*;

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
            }),
        ],
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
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
