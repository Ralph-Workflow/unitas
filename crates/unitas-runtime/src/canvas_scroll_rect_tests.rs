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

#[test]
fn normalized_position_clamps_to_unit_range() {
    let mut canvas = scroll_canvas();
    canvas.set_scroll_rect(scroll_at([5.0, -2.0]));
    let rect = canvas.scroll_rect(VIEWPORT_ID);
    assert!(rect.is_some(), "scroll rect must exist");
    if let Some(rect) = rect {
        assert_eq!(rect.normalized_position, [1.0, 0.0]);
    }
    assert!(canvas.set_scroll_rect_normalized_position(VIEWPORT_ID, [0.25, 0.75]));
    let rect = canvas.scroll_rect(VIEWPORT_ID);
    assert!(rect.is_some(), "scroll rect must exist");
    if let Some(rect) = rect {
        assert_eq!(rect.normalized_position, [0.25, 0.75]);
    }
    assert!(!canvas.set_scroll_rect_normalized_position(EntityId::new(999), [0.5, 0.5]));
}

#[test]
fn content_rect_offsets_by_normalized_position() {
    let mut canvas = scroll_canvas();
    canvas.set_scroll_rect(scroll_at([0.0, 1.0]));
    let at_origin = canvas.element_rect(CONTENT_ID, SCREEN);
    assert!(at_origin.is_some(), "content rect must exist");
    let at_origin = at_origin.map(|(rect, _)| rect);
    assert!(canvas.set_scroll_rect_normalized_position(VIEWPORT_ID, [1.0, 0.0]));
    let at_far = canvas.element_rect(CONTENT_ID, SCREEN);
    assert!(at_far.is_some(), "content rect must exist");
    let at_far = at_far.map(|(rect, _)| rect);
    // content is 400x400 in a 200x100 viewport: ranges are 200 and 300.
    if let (Some(at_origin), Some(at_far)) = (at_origin, at_far) {
        assert!((at_origin[0] - at_far[0] - 200.0).abs() < 1e-3);
        assert!((at_origin[1] - at_far[1] - 300.0).abs() < 1e-3);
    }
}

#[test]
fn wheel_updates_only_when_pointer_is_over_viewport() {
    let mut canvas = scroll_canvas();
    canvas.set_scroll_rect(scroll_at([0.0, 0.5]));
    let mut input = InputState::new();
    scroll_frame(&mut input, (10.0, 10.0), (0.0, 3.0));
    let _ = canvas.handle_focus(&input, SCREEN);
    let rect = canvas.scroll_rect(VIEWPORT_ID);
    assert!(rect.is_some(), "scroll rect must exist");
    if let Some(rect) = rect {
        assert_eq!(rect.normalized_position, [0.0, 0.5]);
    }
    scroll_frame(&mut input, (400.0, 300.0), (0.0, 1.0));
    let _ = canvas.handle_focus(&input, SCREEN);
    let pos = canvas.scroll_rect(VIEWPORT_ID);
    assert!(pos.is_some(), "scroll rect must exist");
    if let Some(pos) = pos {
        let pos = pos.normalized_position;
        assert!(
            (pos[1] - (0.5 + 1.0 / 300.0)).abs() < 1e-4,
            "unexpected wheel scroll {pos:?}"
        );
    }
}

#[test]
fn drag_updates_position_and_clamps() {
    let mut canvas = scroll_canvas();
    canvas.set_scroll_rect(scroll_at([0.0, 0.5]));
    canvas.press_pointer((400.0, 300.0), SCREEN);
    canvas.move_pointer((400.0, 350.0), SCREEN);
    let pos = canvas.scroll_rect(VIEWPORT_ID);
    assert!(pos.is_some(), "scroll rect must exist");
    if let Some(pos) = pos {
        let pos = pos.normalized_position;
        assert!(
            (pos[1] - (0.5 + 50.0 / 300.0)).abs() < 1e-4,
            "unexpected drag scroll {pos:?}"
        );
    }
    canvas.move_pointer((400.0, 2000.0), SCREEN);
    canvas.release_pointer((400.0, 2000.0), SCREEN);
    let rect = canvas.scroll_rect(VIEWPORT_ID);
    assert!(rect.is_some(), "scroll rect must exist");
    if let Some(rect) = rect {
        assert_eq!(rect.normalized_position[1], 1.0);
    }
}

#[test]
fn viewport_mask_clips_content_draw_items() {
    let mut canvas = scroll_canvas();
    canvas.set_scroll_rect(scroll_at([0.0, 1.0]));
    let items = canvas.draw_items(SCREEN);
    let row = items.iter().find(|item| item.color == ROW_COLOR);
    assert!(row.is_some(), "row image item");
    if let Some(row) = row {
        assert_eq!(row.clip_rect, Some([300.0, 250.0, 200.0, 100.0]));
    }
}

#[test]
fn rich_text_flag_reaches_draw_items() {
    let mut canvas = scroll_canvas();
    assert!(canvas.set_text_rich(LABEL_ID, true));
    assert!(!canvas.set_text_rich(EntityId::new(999), true));
    let items = canvas.draw_items(SCREEN);
    let label = items.iter().find(|item| item.text.is_some());
    assert!(label.is_some(), "text item");
    if let Some(label) = label {
        assert!(label.rich_text);
    }
}
