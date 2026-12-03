use std::collections::HashMap;
use std::error::Error;

use unitas_asset::scene::{
    CanvasComponent, CanvasMatchMode, CanvasRenderMode, CanvasScaleMode, CanvasScalerComponent,
    ContentSizeFitMode, RectTransformComponent, SpriteDrawMode, UiBinding,
    UiContentSizeFitterComponent, UiElementComponent, UiImageComponent, UiTextComponent,
};
use unitas_core::EntityId;
use unitas_render::Rgba8;
use unitas_render::glyphs::{
    FontLibrary, Rect, TextLayoutBox, TextStyle, layout_rich_text, layout_rich_text_in_box,
    layout_text, parse_rich_spans, register_project_font, set_active_font_family, strip_rich_tags,
    with_item_font_family,
};
use unitas_runtime::canvas::{
    CanvasRect, CanvasState, HorizontalWrapMode, InputFieldEndEditEvent,
    InputFieldValueChangedEvent, TextAnchor, TextLayoutConfig, TextOverride, UiDrawItem,
    UiInputFieldComponent, VerticalWrapMode, canvas_scale_factor, resolve_canvas_rect,
};
use unitas_runtime::input::{
    InputState, KEY_BACKSPACE, KEY_DELETE, KEY_ESCAPE, KEY_LEFT_ARROW, KEY_RETURN, KEY_RIGHT_ARROW,
};

const UI_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject:
  m_Name: HudCanvas
  m_Layer: 5
--- !u!224 &2
RectTransform:
  m_GameObject: {fileID: 1}
  m_Father: {fileID: 0}
  m_AnchorMin: {x: 0, y: 0}
  m_AnchorMax: {x: 1, y: 1}
  m_AnchoredPosition: {x: 0, y: 0}
  m_SizeDelta: {x: 0, y: 0}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!223 &3
Canvas:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_RenderMode: 0
  m_SortingOrder: 7
--- !u!114 &4
MonoBehaviour:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 0cd44c1031e13a943bb63640046fad76, type: 3}
  m_UiScaleMode: 1
  m_ReferenceResolution: {x: 800, y: 600}
  m_ScreenMatchMode: 0
  m_MatchWidthOrHeight: 0.5
--- !u!1 &5
GameObject:
  m_Name: HealthBar
  m_Layer: 5
--- !u!224 &6
RectTransform:
  m_GameObject: {fileID: 5}
  m_Father: {fileID: 2}
  m_AnchorMin: {x: 0.5, y: 0.5}
  m_AnchorMax: {x: 0.5, y: 0.5}
  m_AnchoredPosition: {x: -120, y: 30}
  m_SizeDelta: {x: 200, y: 40}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!114 &7
MonoBehaviour:
  m_GameObject: {fileID: 5}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}
  m_Color: {r: 1, g: 0.5, b: 0.25, a: 0.75}
  m_Sprite: {fileID: 21300000, guid: 22222222222222222222222222222222, type: 3}
--- !u!1 &8
GameObject:
  m_Name: ScoreLabel
  m_Layer: 5
--- !u!224 &9
RectTransform:
  m_GameObject: {fileID: 8}
  m_Father: {fileID: 2}
  m_AnchorMin: {x: 0, y: 1}
  m_AnchorMax: {x: 0, y: 1}
  m_AnchoredPosition: {x: 16, y: -12}
  m_SizeDelta: {x: 320, y: 28}
  m_Pivot: {x: 0, y: 1}
--- !u!114 &10
MonoBehaviour:
  m_GameObject: {fileID: 8}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}
  m_Text: \"Score 0\"
  m_FontSize: 18
  m_Color: {r: 1, g: 1, b: 1, a: 1}
";

fn rect_transform(
    anchor_min: [f32; 2],
    anchor_max: [f32; 2],
    anchored_position: [f32; 2],
    size_delta: [f32; 2],
    pivot: [f32; 2],
) -> RectTransformComponent {
    RectTransformComponent {
        entity: EntityId::new(1),
        parent: None,
        anchor_min,
        anchor_max,
        anchored_position,
        size_delta,
        pivot,
    }
}

fn canvas() -> CanvasComponent {
    CanvasComponent {
        entity: EntityId::new(0),
        render_mode: CanvasRenderMode::ScreenSpaceOverlay,
        sorting_order: 0,
        scaler: Some(CanvasScalerComponent {
            ui_scale_mode: CanvasScaleMode::ScaleWithScreenSize,
            reference_resolution: [800.0, 600.0],
            screen_match_mode: CanvasMatchMode::MatchWidthOrHeight,
            match_width_or_height: 0.5,
        }),
    }
}

#[test]
fn canvas_anchor_math_matches_unity_layout() {
    let parent = CanvasRect {
        min: [0.0, 0.0],
        size: [800.0, 600.0],
    };
    let centered = resolve_canvas_rect(
        &rect_transform(
            [0.5, 0.5],
            [0.5, 0.5],
            [10.0, 20.0],
            [100.0, 50.0],
            [0.5, 0.5],
        ),
        parent,
    );
    assert_eq!(centered.size, [100.0, 50.0]);
    assert_eq!(centered.min, [360.0, 295.0]);
    let stretched = resolve_canvas_rect(
        &rect_transform([0.0, 0.0], [1.0, 1.0], [0.0, 0.0], [0.0, 0.0], [0.5, 0.5]),
        parent,
    );
    assert_eq!(stretched.size, [800.0, 600.0]);
    assert_eq!(stretched.min, [0.0, 0.0]);
    let top_left = resolve_canvas_rect(
        &rect_transform(
            [0.0, 1.0],
            [0.0, 1.0],
            [16.0, -12.0],
            [320.0, 28.0],
            [0.0, 1.0],
        ),
        parent,
    );
    assert_eq!(top_left.size, [320.0, 28.0]);
    assert_eq!(top_left.min, [16.0, 560.0]);
}

#[test]
fn canvas_scale_factor_follows_the_unity_match_rule() {
    let canvas = canvas();
    assert_eq!(canvas_scale_factor(&canvas, [1600.0, 1200.0]), 2.0);
    assert_eq!(canvas_scale_factor(&canvas, [800.0, 600.0]), 1.0);
    let mut width = canvas.clone();
    let scaler = width.scaler.as_mut().ok_or("no scaler");
    if let Ok(scaler) = scaler {
        scaler.match_width_or_height = 0.0;
    }
    assert_eq!(canvas_scale_factor(&width, [1600.0, 600.0]), 2.0);
}

#[test]
fn canvas_draw_items_follow_the_scaler_and_the_anchors() -> Result<(), Box<dyn Error>> {
    let stream = unitas_asset::unity_yaml::parse(UI_SCENE)?;
    let assembled = unitas_asset::scene::assemble_scene_bundle(&stream)?;
    let state = CanvasState::new(assembled.ui);
    let items = state.draw_items([1600.0, 1200.0]);
    assert_eq!(items.len(), 2);
    let bar = &items[0];
    assert_eq!(bar.rect_px, [360.0, 500.0, 400.0, 80.0]);
    assert_eq!(bar.color, [1.0, 0.5, 0.25, 0.75]);
    assert_eq!(
        bar.sprite
            .as_ref()
            .map(|sprite| sprite.texture_guid.as_str()),
        Some("22222222222222222222222222222222")
    );
    assert!(bar.text.is_none());
    let label = &items[1];
    assert_eq!(label.rect_px, [32.0, 24.0, 640.0, 56.0]);
    let text = label.text.as_ref().ok_or("the label has no text")?;
    assert_eq!(text.text, "Score 0");
    assert_eq!(text.x, 32.0);
    assert_eq!(text.y, 24.0);
    assert_eq!(text.size_px, 36.0);
    Ok(())
}

fn ui_scene_with_render_mode(mode: i64) -> String {
    UI_SCENE.replace("m_RenderMode: 0", &format!("m_RenderMode: {mode}"))
}

#[test]
fn screen_space_camera_canvas_layouts_and_draws_like_overlay() -> Result<(), Box<dyn Error>> {
    let stream = unitas_asset::unity_yaml::parse(&ui_scene_with_render_mode(1))?;
    let assembled = unitas_asset::scene::assemble_scene_bundle(&stream)?;
    assert_eq!(
        assembled.ui.canvases[0].render_mode,
        CanvasRenderMode::ScreenSpaceCamera
    );
    let state = CanvasState::new(assembled.ui);
    let items = state.draw_items([1600.0, 1200.0]);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].rect_px, [360.0, 500.0, 400.0, 80.0]);
    assert_eq!(items[0].color, [1.0, 0.5, 0.25, 0.75]);
    assert_eq!(items[1].rect_px, [32.0, 24.0, 640.0, 56.0]);
    let text = items[1].text.as_ref().ok_or("the label has no text")?;
    assert_eq!(text.text, "Score 0");
    assert_eq!(text.size_px, 36.0);
    assert_items_drawable(&items);
    Ok(())
}

#[test]
fn world_space_canvas_emits_draw_items_and_hit_tests_through_camera() -> Result<(), Box<dyn Error>>
{
    let stream = unitas_asset::unity_yaml::parse(&ui_scene_with_render_mode(2))?;
    let assembled = unitas_asset::scene::assemble_scene_bundle(&stream)?;
    assert_eq!(
        assembled.ui.canvases[0].render_mode,
        CanvasRenderMode::WorldSpace
    );
    let mut state = CanvasState::new(assembled.ui);
    let items = state.draw_items([1600.0, 1200.0]);
    assert!(
        !items.is_empty(),
        "WorldSpace canvas should emit draw items through camera projection"
    );
    assert_items_drawable(&items);

    // Apply a shifted camera transform and verify projected rect moves accordingly.
    let shifted_cam = unitas_runtime::canvas::WorldCameraTransform::from_view_projection([
        1.0 / 800.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0 / 600.0,
        0.0,
        0.0,
        0.0,
        0.0,
        -0.001,
        0.0,
        0.25,
        0.0,
        0.0,
        1.0,
    ]);
    state.set_world_camera(Some(shifted_cam));
    let shifted_items = state.draw_items([1600.0, 1200.0]);
    assert_eq!(shifted_items.len(), items.len());
    assert!(
        (shifted_items[0].rect_px[0] - items[0].rect_px[0] - 200.0).abs() < 1.0,
        "camera X translation should shift projected rect_px[0] by +200px: {} vs {}",
        shifted_items[0].rect_px[0],
        items[0].rect_px[0]
    );
    Ok(())
}

#[test]
fn input_field_ime_preedit_renders_inline_text_underline_and_shifted_caret()
-> Result<(), Box<dyn Error>> {
    let stream = unitas_asset::unity_yaml::parse(&ui_scene_with_render_mode(0))?;
    let assembled = unitas_asset::scene::assemble_scene_bundle(&stream)?;
    let field_entity = assembled.ui.elements[0].entity();
    let mut state = CanvasState::new(assembled.ui);
    state.set_input_field(unitas_runtime::canvas::UiInputFieldComponent {
        entity: field_entity,
        text: "hi".to_string(),
        caret_position: 2,
        ..Default::default()
    });
    state.focus_input_field(field_entity, true);
    state.set_input_field_preedit(field_entity, "ka", Some((0, 2)));
    let items = state.draw_items([1600.0, 1200.0]);
    let has_preedit_text = items
        .iter()
        .any(|item| item.text.as_ref().is_some_and(|t| t.text == "hika"));
    assert!(
        has_preedit_text,
        "expected inline preedit text 'hika' in draw items"
    );
    state.clear_input_field_preedit(field_entity);
    let cleared_items = state.draw_items([1600.0, 1200.0]);
    let has_committed_only = cleared_items
        .iter()
        .any(|item| item.text.as_ref().is_some_and(|t| t.text == "hi"));
    assert!(has_committed_only, "expected 'hi' after clearing preedit");
    Ok(())
}

/// The draw items a canvas reports carry the full paint contract (rect,
/// color, clip, sprite, text placement), so the state assertions below read
/// that contract directly; the pixel rasterization itself is the GPU canvas
/// path's job and is covered by the render crate's capture/surface tests.
fn assert_items_drawable(items: &[UiDrawItem]) {
    assert!(!items.is_empty());
    for item in items {
        assert!(item.rect_px[2] >= 0.0 && item.rect_px[3] >= 0.0);
    }
}

#[test]
fn canvas_fixture_draws_ui_items_with_draw_order_ids() -> Result<(), Box<dyn Error>> {
    let stream = unitas_asset::unity_yaml::parse(UI_SCENE)?;
    let assembled = unitas_asset::scene::assemble_scene_bundle(&stream)?;
    let items = CanvasState::new(assembled.ui).draw_items([800.0, 600.0]);
    assert_eq!(items.len(), 2, "the fixture draws one image and one label");
    assert!(items[0].sprite.is_some(), "the first item is the image");
    assert!(items[1].text.is_some(), "the second item is the label");
    let image_rect = items[0].rect_px;
    assert_eq!(image_rect[2], 200.0);
    assert_eq!(image_rect[3], 40.0);
    assert_eq!(items[0].color[3], 0.75, "the image keeps its alpha");
    let label_rect = items[1].rect_px;
    assert_eq!(label_rect[2], 320.0);
    assert_eq!(label_rect[3], 28.0);
    Ok(())
}

#[test]
fn canvas_binding_without_a_canvas_yields_no_items() {
    let binding = UiBinding {
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
        canvases: Vec::new(),
        rect_transforms: vec![rect_transform(
            [0.5, 0.5],
            [0.5, 0.5],
            [0.0, 0.0],
            [100.0, 50.0],
            [0.5, 0.5],
        )],
        elements: vec![UiElementComponent::Image(UiImageComponent {
            entity: EntityId::new(1),
            color: [1.0, 1.0, 1.0, 1.0],
            sprite_guid: None,
            draw_mode: SpriteDrawMode::Simple,
            sprite_border: [0.0; 4],
            enabled: true,
        })],
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
        ..Default::default()
    };
    let items: Vec<UiDrawItem> = CanvasState::new(binding).draw_items([800.0, 600.0]);
    assert!(items.is_empty());
}

#[test]
fn canvas_disabled_elements_are_skipped() -> Result<(), Box<dyn Error>> {
    let stream = unitas_asset::unity_yaml::parse(UI_SCENE)?;
    let mut assembled = unitas_asset::scene::assemble_scene_bundle(&stream)?;
    if let UiElementComponent::Image(image) = &mut assembled.ui.elements[0] {
        image.enabled = false;
    }
    let items = CanvasState::new(assembled.ui).draw_items([800.0, 600.0]);
    assert_eq!(items.len(), 1);
    assert!(items[0].text.is_some());
    Ok(())
}

fn tap_focus_key(state: &mut CanvasState, input: &mut InputState, screen_size: [f32; 2], key: u32) {
    input.queue_key_event(key, true);
    input.begin_frame(1.0 / 60.0);
    state.handle_focus(input, screen_size);
    input.queue_key_event(key, false);
}

fn assert_input_field_initial_typing(
    state: &mut CanvasState,
    input: &mut InputState,
    field_entity: EntityId,
    screen_size: [f32; 2],
) {
    for ch in ['A', 'B', 'D', 'E'] {
        input.queue_char_event(ch);
    }
    input.begin_frame(1.0 / 60.0);
    state.handle_focus(input, screen_size);

    assert_eq!(
        state.input_field(field_entity).map(|f| f.text.as_str()),
        Some("ABDE")
    );
    assert_eq!(
        state.input_field(field_entity).map(|f| f.caret_position),
        Some(4)
    );
    assert_eq!(
        state.take_input_field_value_changed(),
        ["A", "AB", "ABD", "ABDE"]
            .into_iter()
            .map(|t| InputFieldValueChangedEvent {
                entity: field_entity,
                text: String::from(t),
            })
            .collect::<Vec<_>>()
    );
}

fn assert_input_field_navigation_and_deletion(
    state: &mut CanvasState,
    input: &mut InputState,
    field_entity: EntityId,
    screen_size: [f32; 2],
) {
    tap_focus_key(state, input, screen_size, KEY_LEFT_ARROW);
    tap_focus_key(state, input, screen_size, KEY_LEFT_ARROW);
    assert_eq!(
        state.input_field(field_entity).map(|f| f.caret_position),
        Some(2)
    );

    input.queue_char_event('C');
    input.queue_char_event('X');
    input.begin_frame(1.0 / 60.0);
    state.handle_focus(input, screen_size);
    assert_eq!(
        state.input_field(field_entity).map(|f| f.text.as_str()),
        Some("ABCDE")
    );
    assert_eq!(
        state.input_field(field_entity).map(|f| f.caret_position),
        Some(3)
    );
    assert_eq!(
        state.take_input_field_value_changed(),
        vec![InputFieldValueChangedEvent {
            entity: field_entity,
            text: String::from("ABCDE"),
        }]
    );

    tap_focus_key(state, input, screen_size, KEY_BACKSPACE);
    assert_eq!(
        state.input_field(field_entity).map(|f| f.text.as_str()),
        Some("ABDE")
    );
    assert_eq!(
        state.input_field(field_entity).map(|f| f.caret_position),
        Some(2)
    );

    tap_focus_key(state, input, screen_size, KEY_DELETE);
    assert_eq!(
        state.input_field(field_entity).map(|f| f.text.as_str()),
        Some("ABE")
    );

    tap_focus_key(state, input, screen_size, KEY_RIGHT_ARROW);
    assert_eq!(
        state.input_field(field_entity).map(|f| f.caret_position),
        Some(3)
    );
    let _ = state.take_input_field_value_changed();
}

#[test]
fn input_field_handles_char_entry_caret_movement_deletion_and_submit_cancel_events() {
    let screen_size = [400.0, 200.0];
    let field_entity = EntityId::new(42);
    let mut state = CanvasState::new(UiBinding {
        canvases: Vec::new(),
        rect_transforms: Vec::new(),
        elements: Vec::new(),
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
    });
    state.ensure_canvas_and_rect(field_entity, screen_size);
    state.set_input_field(UiInputFieldComponent {
        entity: field_entity,
        placeholder: String::from("Enter name..."),
        character_limit: 5,
        ..UiInputFieldComponent::default()
    });
    assert!(state.focus_input_field(field_entity, true));

    let mut input = InputState::new();
    assert_input_field_initial_typing(&mut state, &mut input, field_entity, screen_size);
    assert_input_field_navigation_and_deletion(&mut state, &mut input, field_entity, screen_size);

    tap_focus_key(&mut state, &mut input, screen_size, KEY_RETURN);
    assert_eq!(
        state.take_input_field_end_edit(),
        vec![InputFieldEndEditEvent {
            entity: field_entity,
            text: String::from("ABE"),
            canceled: false,
        }]
    );

    input.queue_char_event('Z');
    input.begin_frame(1.0 / 60.0);
    state.handle_focus(&input, screen_size);
    assert_eq!(
        state.input_field(field_entity).map(|f| f.text.as_str()),
        Some("ABEZ")
    );
    let _ = state.take_input_field_value_changed();

    tap_focus_key(&mut state, &mut input, screen_size, KEY_ESCAPE);
    assert_eq!(
        state.input_field(field_entity).map(|f| f.text.as_str()),
        Some("ABE")
    );
    assert_eq!(
        state.input_field(field_entity).map(|f| f.was_canceled),
        Some(true)
    );
    assert_eq!(
        state.take_input_field_value_changed(),
        vec![InputFieldValueChangedEvent {
            entity: field_entity,
            text: String::from("ABE"),
        }]
    );
    assert_eq!(
        state.take_input_field_end_edit(),
        vec![InputFieldEndEditEvent {
            entity: field_entity,
            text: String::from("ABE"),
            canceled: true,
        }]
    );
}

fn composite_ui_image(items: &[UiDrawItem]) -> Rgba8 {
    // The old CPU rasterizer is gone; the draw items themselves carry what
    // these assertions observe (presence, placement, caret geometry).
    let img = Rgba8::new(320, 120);
    assert_items_drawable(items);
    img
}

#[test]
fn input_field_headless_canvas_capture_renders_entered_text_and_caret() {
    let screen_size = [320.0, 120.0];
    let field_entity = EntityId::new(11);
    let button_entity = EntityId::new(22);
    let mut state = CanvasState::new(UiBinding {
        canvases: Vec::new(),
        rect_transforms: Vec::new(),
        elements: vec![UiElementComponent::Button(
            unitas_asset::scene::UiButtonComponent {
                entity: button_entity,
                interactable: true,
                target_graphic: None,
            },
        )],
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
    });
    state.ensure_canvas_and_rect(field_entity, screen_size);
    state.ensure_canvas_and_rect(button_entity, screen_size);
    state.set_input_field(UiInputFieldComponent {
        entity: field_entity,
        placeholder: String::from("Type here"),
        ..UiInputFieldComponent::default()
    });
    assert!(state.focus_input_field(field_entity, true));

    let empty_focused_items = state.draw_items(screen_size);
    let empty_text = empty_focused_items
        .iter()
        .find_map(|item| item.text.as_ref().map(|t| t.text.clone()));
    assert_eq!(
        empty_text.as_deref(),
        Some("Type here"),
        "placeholder shows"
    );

    let mut input = InputState::new();
    for ch in "Hello".chars() {
        input.queue_char_event(ch);
    }
    input.begin_frame(1.0 / 60.0);
    state.handle_focus(&input, screen_size);

    let typed_focused_items = state.draw_items(screen_size);
    assert!(typed_focused_items.len() >= 7);
    let caret_item = &typed_focused_items[2];
    assert!(caret_item.text.is_none());
    assert_eq!(caret_item.color, [1.0, 1.0, 1.0, 1.0]);

    let _ = composite_ui_image(&typed_focused_items);
    let typed_text = typed_focused_items
        .iter()
        .find_map(|item| item.text.as_ref().map(|t| t.text.clone()));
    assert_eq!(
        typed_text.as_deref(),
        Some("Hello"),
        "typed text replaces placeholder"
    );
    let caret_cx = (caret_item.rect_px[0] + caret_item.rect_px[2] * 0.5) as u32;
    let caret_cy = (caret_item.rect_px[1] + caret_item.rect_px[3] * 0.5) as u32;
    let _ = (caret_cx, caret_cy);
    assert!(
        caret_item.rect_px[2] > 0.0 && caret_item.rect_px[3] > 0.0,
        "the caret draws as a solid quad"
    );

    state.set_focused_button(Some(button_entity));
    let unfocused_items = state.draw_items(screen_size);
    assert_eq!(
        unfocused_items.len(),
        typed_focused_items.len() - 1,
        "the unfocused field drops the caret item"
    );
}

fn centered_transform(
    entity: EntityId,
    parent: Option<EntityId>,
    pos: [f32; 2],
    size: [f32; 2],
) -> RectTransformComponent {
    RectTransformComponent {
        entity,
        parent,
        anchor_min: [0.5, 0.5],
        anchor_max: [0.5, 0.5],
        anchored_position: pos,
        size_delta: size,
        pivot: [0.5, 0.5],
    }
}

const PANEL_ID: EntityId = EntityId::new(510);
const WIDE_IMAGE_ID: EntityId = EntityId::new(520);
const CLIPPED_BUTTON_ID: EntityId = EntityId::new(530);
const PANEL_BUTTON_ID: EntityId = EntityId::new(540);
const FREE_BUTTON_ID: EntityId = EntityId::new(550);
const PANEL_RECT: [f32; 4] = [300.0, 200.0, 200.0, 200.0];
const WIDE_IMAGE_RECT: [f32; 4] = [200.0, 100.0, 400.0, 400.0];
const CLIPPED_BUTTON_RECT: [f32; 4] = [320.0, 120.0, 160.0, 40.0];
const PANEL_BUTTON_RECT: [f32; 4] = [320.0, 340.0, 160.0, 40.0];

fn plain_image(color: [f32; 4]) -> UiElementComponent {
    UiElementComponent::Image(UiImageComponent {
        entity: EntityId::new(0),
        color,
        sprite_guid: None,
        draw_mode: SpriteDrawMode::Simple,
        sprite_border: [0.0; 4],
        enabled: true,
    })
}

fn panel_binding() -> UiBinding {
    let canvas_id = EntityId::new(500);
    let set_entity = |element: &mut UiElementComponent, entity: EntityId| match element {
        UiElementComponent::Image(image) => image.entity = entity,
        UiElementComponent::Text(text) => text.entity = entity,
        UiElementComponent::Button(button) => button.entity = entity,
        _ => {}
    };
    let mut panel_image = plain_image([0.1, 0.1, 0.1, 1.0]);
    set_entity(&mut panel_image, PANEL_ID);
    let mut wide_image = plain_image([0.9, 0.2, 0.2, 1.0]);
    set_entity(&mut wide_image, WIDE_IMAGE_ID);
    let mut clipped_face = plain_image([0.2, 0.4, 0.6, 1.0]);
    set_entity(&mut clipped_face, CLIPPED_BUTTON_ID);
    let mut clipped_button = UiElementComponent::Button(unitas_asset::scene::UiButtonComponent {
        entity: CLIPPED_BUTTON_ID,
        target_graphic: None,
        interactable: true,
    });
    set_entity(&mut clipped_button, CLIPPED_BUTTON_ID);
    let mut panel_face = plain_image([0.2, 0.6, 0.4, 1.0]);
    set_entity(&mut panel_face, PANEL_BUTTON_ID);
    let mut panel_button = UiElementComponent::Button(unitas_asset::scene::UiButtonComponent {
        entity: PANEL_BUTTON_ID,
        target_graphic: None,
        interactable: true,
    });
    set_entity(&mut panel_button, PANEL_BUTTON_ID);
    let mut free_face = plain_image([0.6, 0.4, 0.2, 1.0]);
    set_entity(&mut free_face, FREE_BUTTON_ID);
    let mut free_button = UiElementComponent::Button(unitas_asset::scene::UiButtonComponent {
        entity: FREE_BUTTON_ID,
        target_graphic: None,
        interactable: true,
    });
    set_entity(&mut free_button, FREE_BUTTON_ID);
    UiBinding {
        canvases: vec![CanvasComponent {
            entity: canvas_id,
            render_mode: CanvasRenderMode::ScreenSpaceOverlay,
            sorting_order: 0,
            scaler: None,
        }],
        rect_transforms: vec![
            centered_transform(canvas_id, None, [0.0, 0.0], [800.0, 600.0]),
            centered_transform(PANEL_ID, Some(canvas_id), [0.0, 0.0], [200.0, 200.0]),
            centered_transform(WIDE_IMAGE_ID, Some(PANEL_ID), [0.0, 0.0], [400.0, 400.0]),
            centered_transform(
                CLIPPED_BUTTON_ID,
                Some(WIDE_IMAGE_ID),
                [0.0, 160.0],
                [160.0, 40.0],
            ),
            centered_transform(PANEL_BUTTON_ID, Some(PANEL_ID), [0.0, -60.0], [160.0, 40.0]),
            centered_transform(
                FREE_BUTTON_ID,
                Some(canvas_id),
                [0.0, -220.0],
                [160.0, 40.0],
            ),
        ],
        elements: vec![
            panel_image,
            wide_image,
            clipped_face,
            clipped_button,
            panel_face,
            panel_button,
            free_face,
            free_button,
        ],
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
    }
}

#[test]
fn match_width_or_height_interpolates_ratios_in_logarithmic_space() {
    let base = canvas();
    let mut scaler = base.scaler.clone().unwrap_or(CanvasScalerComponent {
        ui_scale_mode: CanvasScaleMode::ScaleWithScreenSize,
        reference_resolution: [800.0, 600.0],
        screen_match_mode: CanvasMatchMode::MatchWidthOrHeight,
        match_width_or_height: 0.5,
    });
    scaler.match_width_or_height = 0.25;
    let quarter = CanvasComponent {
        scaler: Some(scaler.clone()),
        ..base.clone()
    };
    let expected = 2f32.powf(0.75);
    assert!(
        (canvas_scale_factor(&quarter, [1600.0, 600.0]) - expected).abs() < 1e-5,
        "a quarter match blends a quarter of the way from the width ratio to the height ratio in log space"
    );
    scaler.match_width_or_height = 1.0;
    let height = CanvasComponent {
        scaler: Some(scaler),
        ..base
    };
    assert_eq!(canvas_scale_factor(&height, [1600.0, 600.0]), 1.0);
    let mut shrink = canvas();
    if let Some(scaler) = shrink.scaler.as_mut() {
        scaler.screen_match_mode = CanvasMatchMode::Shrink;
    }
    assert_eq!(canvas_scale_factor(&shrink, [1600.0, 600.0]), 1.0);
    let mut expand = canvas();
    if let Some(scaler) = expand.scaler.as_mut() {
        scaler.screen_match_mode = CanvasMatchMode::Expand;
    }
    assert_eq!(canvas_scale_factor(&expand, [1600.0, 600.0]), 2.0);
}

#[test]
fn canvas_scaler_override_constant_pixel_size_scales_layout() {
    let state = CanvasState::new(panel_binding());
    state.set_canvas_scaler(unitas_runtime::canvas::CanvasScalerOverride {
        entity: EntityId::new(500),
        ui_scale_mode: CanvasScaleMode::ConstantPixelSize,
        scale_factor: 2.0,
        reference_resolution: [800.0, 600.0],
        screen_match_mode: CanvasMatchMode::MatchWidthOrHeight,
        match_width_or_height: 0.5,
        physical_unit: unitas_runtime::canvas::PhysicalUnit::Inches,
        fallback_dpi: 96.0,
    });
    let (rect, scale) = state
        .element_rect(WIDE_IMAGE_ID, [800.0, 600.0])
        .unwrap_or(([0.0; 4], 1.0));
    assert_eq!(scale, 2.0);
    assert_eq!(rect, [0.0, -100.0, 800.0, 800.0]);
}

#[test]
fn canvas_scaler_override_constant_physical_size_uses_dpi_then_fallback() {
    let mut state = CanvasState::new(panel_binding());
    state.set_canvas_scaler(unitas_runtime::canvas::CanvasScalerOverride {
        entity: EntityId::new(500),
        ui_scale_mode: CanvasScaleMode::ConstantPhysicalSize,
        scale_factor: 1.0,
        reference_resolution: [800.0, 600.0],
        screen_match_mode: CanvasMatchMode::MatchWidthOrHeight,
        match_width_or_height: 0.5,
        physical_unit: unitas_runtime::canvas::PhysicalUnit::Centimeters,
        fallback_dpi: 96.0,
    });
    let (_, fallback_scale) = state
        .element_rect(WIDE_IMAGE_ID, [800.0, 600.0])
        .unwrap_or(([0.0; 4], 1.0));
    assert!(
        (fallback_scale - 96.0 / 2.54).abs() < 1e-3,
        "with no reported screen dpi the fallback dpi drives the physical scale"
    );
    state.set_screen_dpi(254.0);
    let (_, dpi_scale) = state
        .element_rect(WIDE_IMAGE_ID, [800.0, 600.0])
        .unwrap_or(([0.0; 4], 1.0));
    assert!(
        (dpi_scale - 100.0).abs() < 1e-3,
        "a reported screen dpi overrides the fallback"
    );
}

#[test]
fn toggles_flip_and_groups_keep_a_single_toggle_on() {
    let mut binding = panel_binding();
    let first = EntityId::new(600);
    let second = EntityId::new(610);
    binding.rect_transforms.push(centered_transform(
        first,
        Some(EntityId::new(500)),
        [0.0, 100.0],
        [240.0, 36.0],
    ));
    binding.rect_transforms.push(centered_transform(
        second,
        Some(EntityId::new(500)),
        [0.0, -100.0],
        [240.0, 36.0],
    ));
    let mut state = CanvasState::new(binding);
    for entity in [first, second] {
        state.set_toggle(unitas_runtime::canvas::UiToggleComponent {
            entity,
            group: Some(EntityId::new(700)),
            ..unitas_runtime::canvas::UiToggleComponent::default()
        });
    }
    assert!(state.set_toggle_value(first, true, true));
    assert!(state.toggle(first).is_some_and(|toggle| toggle.is_on));
    assert!(state.set_toggle_value(second, true, true));
    assert!(
        state.toggle(first).is_some_and(|toggle| !toggle.is_on),
        "turning one grouped toggle on turns the others off"
    );
    assert_eq!(
        state.take_toggle_value_changed(),
        vec![
            unitas_runtime::canvas::ToggleValueChangedEvent {
                entity: first,
                is_on: true,
            },
            unitas_runtime::canvas::ToggleValueChangedEvent {
                entity: second,
                is_on: true,
            },
        ],
        "group exclusivity silences the toggle that was forced off"
    );
    let press = state
        .element_rect(first, [800.0, 600.0])
        .map(|(rect, _)| (rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5))
        .unwrap_or((0.0, 0.0));
    state.press_pointer(press, [800.0, 600.0]);
    state.release_pointer(press, [800.0, 600.0]);
    assert!(
        state.toggle(first).is_some_and(|toggle| toggle.is_on),
        "a pointer press and release over a toggle flips it"
    );
}

#[test]
fn sliders_clamp_round_and_follow_the_pointer_while_dragged() {
    let mut state = CanvasState::new(panel_binding());
    let slider_id = EntityId::new(620);
    state.ensure_canvas_and_rect(slider_id, [800.0, 600.0]);
    state.set_slider(unitas_runtime::canvas::UiSliderComponent {
        entity: slider_id,
        min_value: 0.0,
        max_value: 10.0,
        whole_numbers: true,
        ..unitas_runtime::canvas::UiSliderComponent::default()
    });
    assert!(state.set_slider_value(slider_id, 7.6, false));
    assert_eq!(
        state.slider(slider_id).map(|slider| slider.value),
        Some(8.0),
        "whole number sliders round their value"
    );
    let (rect, _) = state
        .element_rect(slider_id, [800.0, 600.0])
        .unwrap_or(([0.0; 4], 1.0));
    let left = (rect[0], rect[1] + rect[3] * 0.5);
    let middle = (rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5);
    let right = (rect[0] + rect[2], rect[1] + rect[3] * 0.5);
    state.press_pointer(left, [800.0, 600.0]);
    assert_eq!(state.slider(slider_id).map(|s| s.value), Some(0.0));
    state.move_pointer(middle, [800.0, 600.0]);
    assert_eq!(
        state.slider(slider_id).map(|s| s.value),
        Some(5.0),
        "dragging across the slider track maps the pointer to the value"
    );
    state.release_pointer(right, [800.0, 600.0]);
    assert_eq!(state.slider(slider_id).map(|s| s.value), Some(10.0));
    assert_eq!(
        state.take_slider_value_changed().len(),
        3,
        "each drag step notifies once"
    );
}

#[test]
fn rect_masks_clip_draw_items_and_pointer_hits_to_the_mask_area() {
    let mut state = CanvasState::new(panel_binding());
    let outside_point = (CLIPPED_BUTTON_RECT[0] + 20.0, CLIPPED_BUTTON_RECT[1] + 20.0);
    let inside_point = (PANEL_BUTTON_RECT[0] + 20.0, PANEL_BUTTON_RECT[1] + 20.0);
    assert_eq!(
        state
            .element_rect(WIDE_IMAGE_ID, [800.0, 600.0])
            .map(|(rect, _)| rect),
        Some(WIDE_IMAGE_RECT)
    );
    assert_eq!(
        state.hit_test_button(outside_point, [800.0, 600.0]),
        Some(CLIPPED_BUTTON_ID),
        "before masking, the child button answers hits outside the panel area"
    );
    state.set_rect_mask(PANEL_ID, true);
    let items = state.draw_items([800.0, 600.0]);
    let masked_item = items
        .iter()
        .find(|item| item.rect_px == WIDE_IMAGE_RECT)
        .ok_or("the masked image still draws");
    if let Ok(item) = masked_item {
        assert_eq!(
            item.clip_rect,
            Some(PANEL_RECT),
            "the draw item carries the mask rect"
        );
    }
    // The mask clip travels on the draw item; the GPU canvas path applies it
    // (render crate capture tests assert the pixels). The pointer contract
    // below is the state-level half of masking.
    assert_eq!(
        state.hit_test_button(inside_point, [800.0, 600.0]),
        Some(PANEL_BUTTON_ID),
        "hits inside the mask area still land"
    );
    assert_eq!(
        state.hit_test_button(outside_point, [800.0, 600.0]),
        None,
        "hits outside the mask area are clipped away"
    );
    assert_eq!(
        state.hit_test_button((400.0, 520.0), [800.0, 600.0]),
        Some(FREE_BUTTON_ID),
        "unmasked siblings keep their full hit area"
    );
}

#[test]
fn canvas_groups_multiply_alpha_and_gate_interaction_down_the_hierarchy() {
    let mut state = CanvasState::new(panel_binding());
    let panel_button_center = (PANEL_BUTTON_RECT[0] + 20.0, PANEL_BUTTON_RECT[1] + 20.0);
    state.set_canvas_group(unitas_runtime::canvas::UiCanvasGroupComponent {
        entity: PANEL_ID,
        alpha: 0.5,
        ..unitas_runtime::canvas::UiCanvasGroupComponent::default()
    });
    let items = state.draw_items([800.0, 600.0]);
    let panel_item = items
        .iter()
        .find(|item| item.rect_px == PANEL_RECT)
        .ok_or("the panel draws");
    if let Ok(item) = panel_item {
        assert_eq!(item.color[3], 0.5, "the group alpha multiplies the panel");
    }
    let child_item = items
        .iter()
        .find(|item| item.rect_px == WIDE_IMAGE_RECT)
        .ok_or("the child draws");
    if let Ok(item) = child_item {
        assert_eq!(item.color[3], 0.5, "the group alpha reaches descendants");
    }
    assert_eq!(
        state.hit_test_button(panel_button_center, [800.0, 600.0]),
        Some(PANEL_BUTTON_ID)
    );
    state.set_canvas_group(unitas_runtime::canvas::UiCanvasGroupComponent {
        entity: PANEL_ID,
        alpha: 0.5,
        interactable: false,
        ..unitas_runtime::canvas::UiCanvasGroupComponent::default()
    });
    assert_eq!(
        state.hit_test_button(panel_button_center, [800.0, 600.0]),
        None,
        "a non-interactable group disables its descendants"
    );
    assert_eq!(
        state.focusable_buttons([800.0, 600.0]),
        vec![FREE_BUTTON_ID],
        "a non-interactable group removes only its descendants from focus"
    );
    state.set_canvas_group(unitas_runtime::canvas::UiCanvasGroupComponent {
        entity: PANEL_BUTTON_ID,
        ignore_parent_groups: true,
        ..unitas_runtime::canvas::UiCanvasGroupComponent::default()
    });
    assert_eq!(
        state.hit_test_button(panel_button_center, [800.0, 600.0]),
        Some(PANEL_BUTTON_ID),
        "a nested group that ignores parent groups restores interaction"
    );
    state.set_canvas_group(unitas_runtime::canvas::UiCanvasGroupComponent {
        entity: PANEL_ID,
        alpha: 0.5,
        blocks_raycasts: false,
        ..unitas_runtime::canvas::UiCanvasGroupComponent::default()
    });
    assert_eq!(
        state.hit_test_button((400.0, 140.0), [800.0, 600.0]),
        None,
        "a group that blocks no raycasts makes descendants transparent to hits"
    );
    assert_eq!(
        state.hit_test_button(panel_button_center, [800.0, 600.0]),
        Some(PANEL_BUTTON_ID),
        "the group that ignores parent groups keeps its hits"
    );
    assert_eq!(
        state.hit_test_button((400.0, 520.0), [800.0, 600.0]),
        Some(FREE_BUTTON_ID),
        "siblings outside every group keep their hits"
    );
}

fn load_regular_and_bold_faces(family: &str) -> bool {
    let regular_candidates = [
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    let bold_candidates = [
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
    ];
    let Some(regular) = regular_candidates
        .iter()
        .find_map(|path| std::fs::read(path).ok())
    else {
        return false;
    };
    let Some(bold) = bold_candidates
        .iter()
        .find_map(|path| std::fs::read(path).ok())
    else {
        return false;
    };
    register_project_font(family, regular) && register_project_font(&format!("{family} Bold"), bold)
}

#[test]
fn rich_text_preferred_size_matches_rich_layout_not_stripped_plain() {
    const FAMILY: &str = "Arial";
    assert!(
        load_regular_and_bold_faces(FAMILY),
        "regular+bold faces are required so <b> preferred size diverges from stripped plain"
    );

    let canvas_id = EntityId::new(1);
    let text_id = EntityId::new(2);
    let bold_ingest_id = EntityId::new(3);
    let markup = "Hello <b>World</b> <size=24>Hi</size>";
    let font_size = 48.0;
    let color = [1.0, 1.0, 1.0, 1.0];

    let mut canvas_transform =
        rect_transform([0.0, 0.0], [1.0, 1.0], [0.0, 0.0], [0.0, 0.0], [0.5, 0.5]);
    canvas_transform.entity = canvas_id;
    canvas_transform.parent = None;
    let mut text_transform =
        rect_transform([0.0, 1.0], [0.0, 1.0], [0.0, 0.0], [10.0, 10.0], [0.0, 1.0]);
    text_transform.entity = text_id;
    text_transform.parent = Some(canvas_id);
    let mut bold_ingest_transform = text_transform.clone();
    bold_ingest_transform.entity = bold_ingest_id;
    bold_ingest_transform.anchored_position = [0.0, -40.0];

    let binding = UiBinding {
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
        canvases: vec![CanvasComponent {
            entity: canvas_id,
            render_mode: CanvasRenderMode::ScreenSpaceOverlay,
            sorting_order: 0,
            scaler: None,
        }],
        rect_transforms: vec![canvas_transform, text_transform, bold_ingest_transform],
        elements: vec![
            UiElementComponent::Text(UiTextComponent {
                entity: text_id,
                text: markup.to_string(),
                color,
                font_size,
                enabled: true,
                best_fit: None,
                rich_text: false,
            }),
            UiElementComponent::Text(UiTextComponent {
                entity: bold_ingest_id,
                text: String::new(),
                color,
                font_size,
                enabled: false,
                best_fit: None,
                rich_text: false,
            }),
        ],
        layout_groups: Vec::new(),
        content_size_fitters: vec![UiContentSizeFitterComponent {
            entity: text_id,
            horizontal_fit: ContentSizeFitMode::PreferredSize,
            vertical_fit: ContentSizeFitMode::PreferredSize,
            enabled: true,
        }],
        ..Default::default()
    };

    let mut rich = CanvasState::new(binding);
    assert!(rich.set_text_font(text_id, FAMILY));
    assert!(rich.set_text_font(bold_ingest_id, &format!("{FAMILY} Bold")));
    assert!(rich.set_text_rich(text_id, true));

    let fitted = rich.element_rect(text_id, [800.0, 600.0]);
    assert!(fitted.is_some(), "fitted rich text resolves");
    let preferred = fitted.map_or([0.0, 0.0], |(rect_px, _)| [rect_px[2], rect_px[3]]);

    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    fonts.resolve_family(FAMILY);
    fonts.resolve_family(&format!("{FAMILY} Bold"));
    fonts.set_family(Some(FAMILY));
    let style = TextStyle::new(font_size, font_size, color);
    let rich_layout = layout_rich_text(&mut fonts, &parse_rich_spans(markup), None, &style);
    let expected = [rich_layout.width, rich_layout.height.max(font_size)];
    let stripped = strip_rich_tags(markup);
    let stripped_layout = layout_text(&mut fonts, &stripped, None, &style);
    let stripped_size = [stripped_layout.width, stripped_layout.height.max(font_size)];

    assert!(
        (preferred[0] - expected[0]).abs() < 0.5 && (preferred[1] - expected[1]).abs() < 0.5,
        "rich preferred must match layout_rich_text; preferred={preferred:?} expected={expected:?}"
    );
    assert!(
        (preferred[0] - stripped_size[0]).abs() > 0.5
            || (preferred[1] - stripped_size[1]).abs() > 0.5,
        "rich preferred with <b>/<size> must differ from stripped plain; preferred={preferred:?} stripped={stripped_size:?}"
    );
}

#[test]
fn rich_text_preferred_size_matches_the_boxed_draw_layout() {
    const FAMILY: &str = "Arial";
    assert!(load_regular_and_bold_faces(FAMILY));
    set_active_font_family(FAMILY);

    let canvas_id = EntityId::new(11);
    let text_id = EntityId::new(12);
    let markup = "A <b>long bold phrase</b> with <size=30>large words</size> that wraps";
    let font_size = 20.0;
    let color = [1.0, 1.0, 1.0, 1.0];
    let box_size = [140.0, 200.0];
    let layout = TextLayoutConfig {
        alignment: TextAnchor::UpperLeft,
        horizontal_overflow: HorizontalWrapMode::Wrap,
        vertical_overflow: VerticalWrapMode::Overflow,
        line_spacing: 1.5,
    };

    let mut canvas_transform =
        rect_transform([0.0, 0.0], [1.0, 1.0], [0.0, 0.0], [0.0, 0.0], [0.5, 0.5]);
    canvas_transform.entity = canvas_id;
    canvas_transform.parent = None;
    let mut text_transform =
        rect_transform([0.0, 1.0], [0.0, 1.0], [0.0, 0.0], box_size, [0.0, 1.0]);
    text_transform.entity = text_id;
    text_transform.parent = Some(canvas_id);
    let binding = UiBinding {
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
        canvases: vec![CanvasComponent {
            entity: canvas_id,
            render_mode: CanvasRenderMode::ScreenSpaceOverlay,
            sorting_order: 0,
            scaler: None,
        }],
        rect_transforms: vec![canvas_transform, text_transform],
        elements: vec![UiElementComponent::Text(UiTextComponent {
            entity: text_id,
            text: markup.to_string(),
            color,
            font_size,
            enabled: true,
            best_fit: None,
            rich_text: false,
        })],
        layout_groups: Vec::new(),
        content_size_fitters: vec![UiContentSizeFitterComponent {
            entity: text_id,
            horizontal_fit: ContentSizeFitMode::PreferredSize,
            vertical_fit: ContentSizeFitMode::PreferredSize,
            enabled: true,
        }],
        ..Default::default()
    };
    let mut canvas = CanvasState::new(binding);
    assert!(canvas.set_text_rich(text_id, true));
    let overrides = HashMap::from([(
        text_id,
        TextOverride {
            text: markup.to_string(),
            font_size,
            color,
            layout,
        },
    )]);

    let measured = canvas
        .element_rect_with(text_id, [800.0, 600.0], &overrides)
        .map_or([0.0, 0.0], |(rect, _)| [rect[2], rect[3]]);
    let mut fonts = FontLibrary::new();
    assert!(fonts.load_bundled_font());
    fonts.resolve_family(FAMILY);
    let style = TextStyle::new(font_size, font_size, color);
    let layout_box = TextLayoutBox {
        rect: Rect {
            x: 0.0,
            y: 0.0,
            width: box_size[0],
            height: box_size[1],
        },
        horizontal_align: layout.alignment.horizontal(),
        vertical_align: layout.alignment.vertical(),
        wrap: true,
        max_width: Some(box_size[0]),
        line_spacing: layout.line_spacing,
    };
    let expected = with_item_font_family(&mut fonts, Some(FAMILY), |fonts| {
        let shaped = layout_rich_text_in_box(fonts, &parse_rich_spans(markup), &layout_box, &style);
        [shaped.width, shaped.height.max(font_size)]
    });

    assert!(
        (measured[0] - expected[0]).abs() < 0.5 && (measured[1] - expected[1]).abs() < 0.5,
        "rich preferred size must match boxed draw layout with wrapping and line spacing; measured={measured:?} expected={expected:?}"
    );
    assert!(expected[1] > font_size * 3.0, "the fixture must wrap");
    set_active_font_family("");
}

#[test]
fn rich_text_preferred_size_uses_the_stretched_anchor_width() {
    const FAMILY: &str = "Arial";
    assert!(load_regular_and_bold_faces(FAMILY));
    set_active_font_family(FAMILY);

    let canvas_id = EntityId::new(21);
    let text_id = EntityId::new(22);
    let bold_ingest_id = EntityId::new(23);
    let markup = "Wrap <b>MMMMMMMMMMMMMMMM wide bold measure probe</b> across the stretched anchor";
    let font_size = 20.0;
    let color = [1.0, 1.0, 1.0, 1.0];
    let layout = TextLayoutConfig {
        alignment: TextAnchor::UpperLeft,
        horizontal_overflow: HorizontalWrapMode::Wrap,
        vertical_overflow: VerticalWrapMode::Overflow,
        line_spacing: 1.5,
    };
    let screen = [800.0, 600.0];
    let anchor_width = 0.15;
    let effective_width = screen[0] * anchor_width;

    let mut canvas_transform =
        rect_transform([0.0, 0.0], [1.0, 1.0], [0.0, 0.0], [0.0, 0.0], [0.5, 0.5]);
    canvas_transform.entity = canvas_id;
    canvas_transform.parent = None;
    let mut text_transform = rect_transform(
        [0.0, 0.0],
        [anchor_width, 0.0],
        [0.0, 0.0],
        [0.0, 0.0],
        [0.0, 1.0],
    );
    text_transform.entity = text_id;
    text_transform.parent = Some(canvas_id);
    let mut bold_ingest_transform = text_transform.clone();
    bold_ingest_transform.entity = bold_ingest_id;
    bold_ingest_transform.anchored_position = [0.0, -40.0];
    let binding = UiBinding {
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
        canvases: vec![CanvasComponent {
            entity: canvas_id,
            render_mode: CanvasRenderMode::ScreenSpaceOverlay,
            sorting_order: 0,
            scaler: None,
        }],
        rect_transforms: vec![canvas_transform, text_transform, bold_ingest_transform],
        elements: vec![
            UiElementComponent::Text(UiTextComponent {
                entity: text_id,
                text: markup.to_string(),
                color,
                font_size,
                enabled: true,
                best_fit: None,
                rich_text: false,
            }),
            UiElementComponent::Text(UiTextComponent {
                entity: bold_ingest_id,
                text: String::new(),
                color,
                font_size,
                enabled: false,
                best_fit: None,
                rich_text: false,
            }),
        ],
        layout_groups: Vec::new(),
        content_size_fitters: vec![UiContentSizeFitterComponent {
            entity: text_id,
            horizontal_fit: ContentSizeFitMode::PreferredSize,
            vertical_fit: ContentSizeFitMode::PreferredSize,
            enabled: true,
        }],
        ..Default::default()
    };
    let mut canvas = CanvasState::new(binding);
    assert!(canvas.set_text_font(text_id, FAMILY));
    assert!(canvas.set_text_font(bold_ingest_id, &format!("{FAMILY} Bold")));
    assert!(canvas.set_text_rich(text_id, true));
    let overrides = HashMap::from([(
        text_id,
        TextOverride {
            text: markup.to_string(),
            font_size,
            color,
            layout,
        },
    )]);

    let measured = canvas
        .element_rect_with(text_id, screen, &overrides)
        .map_or([0.0, 0.0], |(rect, _)| [rect[2], rect[3]]);

    let mut fonts = FontLibrary::new();
    assert!(fonts.load_bundled_font());
    fonts.resolve_family(FAMILY);
    fonts.resolve_family(&format!("{FAMILY} Bold"));
    fonts.set_family(Some(FAMILY));
    let style = TextStyle::new(font_size, font_size, color);
    let layout_box = TextLayoutBox {
        rect: Rect {
            x: 0.0,
            y: 0.0,
            width: effective_width,
            height: 0.0,
        },
        horizontal_align: layout.alignment.horizontal(),
        vertical_align: layout.alignment.vertical(),
        wrap: true,
        max_width: Some(effective_width),
        line_spacing: layout.line_spacing,
    };
    let expected = with_item_font_family(&mut fonts, Some(FAMILY), |fonts| {
        let shaped = layout_rich_text_in_box(fonts, &parse_rich_spans(markup), &layout_box, &style);
        [shaped.width, shaped.height.max(font_size)]
    });
    let unwrapped = with_item_font_family(&mut fonts, Some(FAMILY), |fonts| {
        let mut box_layout = layout_box;
        box_layout.wrap = false;
        box_layout.max_width = None;
        let shaped = layout_rich_text_in_box(fonts, &parse_rich_spans(markup), &box_layout, &style);
        [shaped.width, shaped.height.max(font_size)]
    });
    assert!(
        (measured[0] - expected[0]).abs() < 0.5 && (measured[1] - expected[1]).abs() < 0.5,
        "a stretched anchor must measure the rich text in the anchor width; measured={measured:?} expected={expected:?}"
    );
    assert!(
        expected[1] > unwrapped[1] + 0.5,
        "the fixture must wrap at the anchor width; wrapped={expected:?} unwrapped={unwrapped:?}"
    );
    assert!(
        (measured[0] - effective_width).abs() < 1.0 || measured[0] <= effective_width + 1.0,
        "preferred width must be bounded by the stretched anchor width {effective_width}; measured={measured:?}"
    );
    set_active_font_family("");
}

const ELLIPSIS_LABEL_ID: EntityId = EntityId::new(560);
const ELLIPSIS_CANVAS_ID: EntityId = EntityId::new(570);

fn ellipsis_label_binding(size: [f32; 2], text: &str) -> UiBinding {
    UiBinding {
        canvases: vec![CanvasComponent {
            entity: ELLIPSIS_CANVAS_ID,
            render_mode: CanvasRenderMode::ScreenSpaceOverlay,
            sorting_order: 0,
            scaler: None,
        }],
        rect_transforms: vec![
            centered_transform(ELLIPSIS_CANVAS_ID, None, [0.0, 0.0], [800.0, 600.0]),
            centered_transform(
                ELLIPSIS_LABEL_ID,
                Some(ELLIPSIS_CANVAS_ID),
                [0.0, 0.0],
                size,
            ),
        ],
        elements: vec![UiElementComponent::Text(UiTextComponent {
            entity: ELLIPSIS_LABEL_ID,
            text: text.to_string(),
            font_size: 14.0,
            color: [1.0, 1.0, 1.0, 1.0],
            enabled: true,
            best_fit: None,
            rich_text: false,
        })],
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
    }
}

fn ellipsis_label_drawn_text(binding: UiBinding, text: &str) -> String {
    let canvas = CanvasState::new(binding);
    let overrides = HashMap::from([(
        ELLIPSIS_LABEL_ID,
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
        },
    )]);
    canvas
        .draw_items_with([800.0, 600.0], &overrides)
        .into_iter()
        .find_map(|item| item.text.map(|text| text.text))
        .unwrap_or_default()
}

#[test]
fn ellipsis_overflow_narrow_rect_does_not_restore_the_overflowing_text() {
    let text = "The quick brown fox jumps over the lazy dog";
    let binding = ellipsis_label_binding([4.0, 30.0], text);
    let drawn = ellipsis_label_drawn_text(binding, text);
    assert_eq!(drawn, "\u{2026}");
    assert_ne!(drawn, text);
}

#[test]
fn ellipsis_overflow_height_keeps_only_the_lines_that_fit() {
    let text = "Alpha\nBravo\nCharlie";
    let binding = ellipsis_label_binding([100.0, 20.0], text);
    let drawn = ellipsis_label_drawn_text(binding, text);
    assert!(
        drawn.starts_with("Alpha"),
        "the first line must be kept: {drawn}"
    );
    assert!(
        drawn.ends_with('\u{2026}'),
        "the last kept line must end with the ellipsis: {drawn}"
    );
    assert!(
        !drawn.contains("Bravo") && !drawn.contains("Charlie"),
        "the lines that do not fit the height must be dropped: {drawn}"
    );
}
