//! The native UI components of a loaded scene: the canvas content they draw,
//! the text they take and the clicks they dispatch.

use std::error::Error;
use std::path::{Path, PathBuf};

use unitas_render::glyphs::BUNDLED_FONT_FAMILY;
use unitas_runtime::abi_ui_events::unitas_runtime_ui_events_poll;
use unitas_runtime::input::{KEY_RETURN, KEY_TAB};
use unitas_runtime::{
    PRIMARY_MOUSE_BUTTON, Runtime, test_read_path_buffer, test_read_render_buffer,
    test_write_path_buffer, unitas_runtime_input_mouse_button_event,
    unitas_runtime_input_pointer_move, unitas_runtime_load_cooked_scene_file, unitas_runtime_new,
    unitas_runtime_path_buffer, unitas_runtime_render_buffer, unitas_runtime_render_camera_create,
    unitas_runtime_render_frame, unitas_runtime_tick, unitas_runtime_ui_canvas_group_set,
    unitas_runtime_ui_canvas_scaler_set, unitas_runtime_ui_element_enabled_set,
    unitas_runtime_ui_pointer_over, unitas_runtime_ui_rect_mask_set,
    unitas_runtime_ui_screen_dpi_set, unitas_runtime_ui_set_text_font,
    unitas_runtime_ui_slider_create, unitas_runtime_ui_slider_get_value,
    unitas_runtime_ui_slider_set_value, unitas_runtime_ui_slider_take_value_changed,
    unitas_runtime_ui_text_metrics_get, unitas_runtime_ui_text_missing_glyph_get,
    unitas_runtime_ui_text_set, unitas_runtime_ui_toggle_create, unitas_runtime_ui_toggle_get,
    unitas_runtime_ui_toggle_set_value, unitas_runtime_ui_toggle_take_value_changed,
};

/// The kind codes of the packed pointer event stream.
const POINTER_EVENT_CLICK: u64 = 5;

/// Reads the pointer events the runtime queued and returns the kind and the
/// object id of each of them.
fn poll_pointer_events(handle: u64) -> Result<Vec<(u64, u64)>, Box<dyn Error>> {
    let count = unitas_runtime_ui_events_poll(handle, 0, 64);
    if count <= 0 {
        return Ok(Vec::new());
    }
    let mut words = vec![0u8; usize::try_from(count)? * 24];
    test_read_path_buffer(handle, &mut words)?;
    let mut events = Vec::new();
    for chunk in words.chunks_exact(24) {
        let kind = u64::from_le_bytes(chunk[0..8].try_into()?);
        let object = u64::from_le_bytes(chunk[8..16].try_into()?);
        events.push((kind, object));
    }
    Ok(events)
}

/// A scene with a canvas, a text element and a button. The canvas root is
/// 800 by 600 reference pixels, the label sits in the top left corner and the
/// button in the middle of the canvas.
const UI_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject:
  m_Name: HudCanvas
  m_Layer: 5
--- !u!4 &2
Transform:
  m_GameObject: {fileID: 1}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!224 &3
RectTransform:
  m_GameObject: {fileID: 1}
  m_Father: {fileID: 0}
  m_AnchorMin: {x: 0, y: 0}
  m_AnchorMax: {x: 1, y: 1}
  m_AnchoredPosition: {x: 0, y: 0}
  m_SizeDelta: {x: 0, y: 0}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!223 &4
Canvas:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_RenderMode: 0
  m_SortingOrder: 0
--- !u!114 &5
MonoBehaviour:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 0cd44c1031e13a943bb63640046fad76, type: 3}
  m_UiScaleMode: 1
  m_ReferenceResolution: {x: 800, y: 600}
  m_ScreenMatchMode: 0
  m_MatchWidthOrHeight: 0.5
--- !u!1 &10
GameObject:
  m_Name: ScoreLabel
  m_Layer: 5
--- !u!4 &11
Transform:
  m_GameObject: {fileID: 10}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 2}
--- !u!224 &12
RectTransform:
  m_GameObject: {fileID: 10}
  m_Father: {fileID: 3}
  m_AnchorMin: {x: 0, y: 1}
  m_AnchorMax: {x: 0, y: 1}
  m_AnchoredPosition: {x: 16, y: -12}
  m_SizeDelta: {x: 320, y: 28}
  m_Pivot: {x: 0, y: 1}
--- !u!114 &13
MonoBehaviour:
  m_GameObject: {fileID: 10}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}
  m_Text: \"Score 0\"
  m_FontSize: 18
  m_Color: {r: 1, g: 1, b: 1, a: 1}
--- !u!1 &20
GameObject:
  m_Name: PlayButton
  m_Layer: 5
--- !u!4 &21
Transform:
  m_GameObject: {fileID: 20}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 2}
--- !u!224 &22
RectTransform:
  m_GameObject: {fileID: 20}
  m_Father: {fileID: 3}
  m_AnchorMin: {x: 0.5, y: 0.5}
  m_AnchorMax: {x: 0.5, y: 0.5}
  m_AnchoredPosition: {x: 0, y: 0}
  m_SizeDelta: {x: 200, y: 60}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!1 &30
GameObject:
  m_Name: ButtonFace
  m_Layer: 5
--- !u!4 &31
Transform:
  m_GameObject: {fileID: 30}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 21}
--- !u!224 &32
RectTransform:
  m_GameObject: {fileID: 30}
  m_Father: {fileID: 22}
  m_AnchorMin: {x: 0, y: 0}
  m_AnchorMax: {x: 1, y: 1}
  m_AnchoredPosition: {x: 0, y: 0}
  m_SizeDelta: {x: 0, y: 0}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!114 &33
MonoBehaviour:
  m_GameObject: {fileID: 30}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}
  m_Color: {r: 0.9, g: 0.9, b: 0.9, a: 1}
--- !u!114 &34
MonoBehaviour:
  m_GameObject: {fileID: 20}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 4e29b1a8efbd4b44bb3f3716e73f07ff, type: 3}
  m_TargetGraphic: {fileID: 33}
  m_Interactable: 1
";

/// The middle of the button, in screen pixels.
const BUTTON_CENTER: (f64, f64) = (400.0, 300.0);
const FRAME_SIZE: u32 = 256;

const TICK_DELTA: f64 = 0.016;

fn write_scene(label: &str) -> Result<(PathBuf, PathBuf), Box<dyn Error>> {
    let temp_dir = std::env::temp_dir().join(format!(
        "unitas_runtime_ui_components_{label}_{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&temp_dir)?;
    let scene_path = temp_dir.join("ui_components.unity");
    std::fs::write(&scene_path, UI_SCENE)?;
    Ok((temp_dir, scene_path))
}

fn entity_id(runtime: &Runtime, name: &str) -> Result<u64, Box<dyn Error>> {
    let graph = runtime
        .scene_graph()
        .ok_or(String::from("the scene holds no graph"))?;
    for id in graph.breadth_first_order() {
        if let Some(entity) = graph.entity(id)
            && entity.name == name
        {
            return Ok(entity.id.as_u64());
        }
    }
    Err(String::from("the scene holds no object with that name").into())
}

fn entity_id_for(scene_path: &Path, name: &str) -> Result<u64, Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(scene_path)?;
    entity_id(&runtime, name)
}

#[test]
fn the_rendered_frame_carries_the_canvas_content() -> Result<(), Box<dyn Error>> {
    let (_temp_dir, scene_path) = write_scene("frame")?;
    let scene = scene_path
        .to_str()
        .ok_or(String::from("non-utf8 temp path"))?
        .to_string();
    let canvas_entity = entity_id_for(&scene_path, "HudCanvas")?;
    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("runtime handle creation failed").into());
    }
    let address = unitas_runtime_path_buffer(handle, 512);
    if address == 0 {
        return Err(String::from("path buffer allocation failed").into());
    }
    test_write_path_buffer(handle, scene.as_bytes())?;
    if unitas_runtime_load_cooked_scene_file(handle, address, scene.len() as u64) != 0 {
        return Err(String::from("the scene did not load").into());
    }
    let camera = unitas_runtime_render_camera_create(handle, canvas_entity);
    if camera == 0 {
        return Err(String::from("camera creation failed").into());
    }
    let count = unitas_runtime_render_frame(handle, camera, FRAME_SIZE, FRAME_SIZE);
    if count < 0 {
        return Err(format!("the render frame failed with code {count}").into());
    }
    let render_address = unitas_runtime_render_buffer(handle, count as u64);
    if render_address == 0 {
        return Err(String::from("render buffer allocation failed").into());
    }
    let mut bytes = vec![0u8; count as usize];
    test_read_render_buffer(handle, &mut bytes)?;

    let painted = painted_pixels(&bytes);
    assert!(
        painted > 0,
        "the canvas content must reach the rendered frame, not only the runtime state"
    );
    Ok(())
}

/// The number of pixels of a 24 bit BMP that carry something other than the
/// black background.
fn painted_pixels(bytes: &[u8]) -> usize {
    let read = |offset: usize| -> usize {
        usize::from(bytes[offset])
            | (usize::from(bytes[offset + 1]) << 8)
            | (usize::from(bytes[offset + 2]) << 16)
    };
    let data_offset = read(10);
    let width = read(18);
    let height = read(22);
    let stride = (width * 3).div_ceil(4) * 4;
    let mut painted = 0;
    for row in 0..height {
        let start = data_offset + row * stride;
        for column in 0..width {
            let pixel = start + column * 3;
            if bytes[pixel] != 0 || bytes[pixel + 1] != 0 || bytes[pixel + 2] != 0 {
                painted += 1;
            }
        }
    }
    painted
}

#[test]
fn the_canvas_draws_its_text_and_takes_a_new_content() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("draw")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let label = entity_id(&runtime, "ScoreLabel")?;

    let items = runtime.ui_draw_items();
    let text = items
        .iter()
        .find_map(|item| item.text.as_ref())
        .ok_or(String::from("the canvas draws no text"))?;
    assert_eq!(text.text, "Score 0");
    assert_eq!(text.size_px, 18.0);

    assert!(runtime.set_ui_text(label, "Score 42"));
    let items = runtime.ui_draw_items();
    let text = items
        .iter()
        .find_map(|item| item.text.as_ref())
        .ok_or(String::from("the canvas draws no text"))?;
    assert_eq!(text.text, "Score 42");

    assert!(runtime.set_ui_text_style(label, 24.0, [1.0, 0.5, 0.25, 1.0]));
    let items = runtime.ui_draw_items();
    let text = items
        .iter()
        .find_map(|item| item.text.as_ref())
        .ok_or(String::from("the canvas draws no text"))?;
    assert_eq!(text.size_px, 24.0);
    assert_eq!(text.color, [1.0, 0.5, 0.25, 1.0]);

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

#[test]
fn the_missing_glyph_diagnostic_follows_the_text_the_runtime_takes() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("glyph")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let label = entity_id(&runtime, "ScoreLabel")?;

    assert!(
        runtime.ui_text_missing_glyph(label).is_none(),
        "the authored text every font renders must report no missing glyph"
    );

    assert!(runtime.set_ui_text(label, "\u{E000}"));
    let diagnostic = runtime
        .ui_text_missing_glyph(label)
        .ok_or(String::from("the runtime reports no missing glyph"))?;
    assert!(
        diagnostic.contains('\u{E000}'),
        "the diagnostic must name the character: {diagnostic}"
    );

    assert!(runtime.set_ui_text(label, "Score 0"));
    assert!(
        runtime.ui_text_missing_glyph(label).is_none(),
        "the text every font renders again must report no missing glyph"
    );

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

/// The native reproduction of the stale diagnostic: a text object that takes
/// U+E000 through the runtime text-set path reports the character and the
/// font no font of the chain renders.
#[test]
fn the_missing_glyph_abi_reports_the_character_the_runtime_set() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("glyph_abi")?;
    let scene = scene_path
        .to_str()
        .ok_or(String::from("non-utf8 temp path"))?
        .to_string();
    let label = entity_id_for(&scene_path, "ScoreLabel")?;

    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("runtime handle creation failed").into());
    }
    let address = unitas_runtime_path_buffer(handle, 512);
    if address == 0 {
        return Err(String::from("path buffer allocation failed").into());
    }
    test_write_path_buffer(handle, scene.as_bytes())?;
    assert_eq!(
        unitas_runtime_load_cooked_scene_file(handle, address, scene.len() as u64),
        0
    );

    // The family the text shapes with, so the diagnostic names the font.
    let buffer = u64::try_from(address)?;
    test_write_path_buffer(handle, BUNDLED_FONT_FAMILY.as_bytes())?;
    assert_eq!(
        unitas_runtime_ui_set_text_font(handle, label, buffer, BUNDLED_FONT_FAMILY.len() as u64),
        0
    );

    test_write_path_buffer(handle, "\u{E000}".as_bytes())?;
    assert_eq!(
        unitas_runtime_ui_text_set(handle, label, buffer, "\u{E000}".len() as u64),
        0
    );

    let length = unitas_runtime_ui_text_missing_glyph_get(handle, label);
    assert!(
        length > 0,
        "the diagnostic of the character no font renders must not be empty"
    );
    let mut bytes = vec![0u8; length as usize];
    test_read_path_buffer(handle, &mut bytes)?;
    let diagnostic = String::from_utf8(bytes)?;
    assert!(
        diagnostic.contains('\u{E000}'),
        "the diagnostic must name the character: {diagnostic}"
    );
    assert!(
        diagnostic.contains(BUNDLED_FONT_FAMILY),
        "the diagnostic must name the font: {diagnostic}"
    );

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

#[test]
fn a_pointer_click_on_a_button_is_dispatched() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("click")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let button = entity_id(&runtime, "PlayButton")?;

    runtime.tick(TICK_DELTA)?;
    runtime.input_pointer_move(BUTTON_CENTER.0, BUTTON_CENTER.1);
    runtime.input_mouse_button_event(PRIMARY_MOUSE_BUTTON, true);
    runtime.tick(TICK_DELTA)?;
    assert!(
        runtime.take_ui_clicks().is_empty(),
        "a press alone must not click the button"
    );

    runtime.input_mouse_button_event(PRIMARY_MOUSE_BUTTON, false);
    runtime.tick(TICK_DELTA)?;
    assert_eq!(runtime.take_ui_clicks(), vec![button]);

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

#[test]
fn a_click_away_from_the_button_is_not_dispatched() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("miss")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;

    runtime.tick(TICK_DELTA)?;
    runtime.input_pointer_move(10.0, 500.0);
    runtime.input_mouse_button_event(PRIMARY_MOUSE_BUTTON, true);
    runtime.tick(TICK_DELTA)?;
    runtime.input_mouse_button_event(PRIMARY_MOUSE_BUTTON, false);
    runtime.tick(TICK_DELTA)?;
    assert!(runtime.take_ui_clicks().is_empty());

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

#[test]
fn keyboard_focus_and_enter_submit_the_focused_button() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("focus")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let button = entity_id(&runtime, "PlayButton")?;

    runtime.tick(TICK_DELTA)?;
    runtime.input_key_event(KEY_TAB, true);
    runtime.tick(TICK_DELTA)?;
    runtime.input_key_event(KEY_TAB, false);
    runtime.tick(TICK_DELTA)?;
    assert!(
        runtime.take_ui_clicks().is_empty(),
        "moving the focus onto a button must not click it"
    );

    runtime.input_key_event(KEY_RETURN, true);
    runtime.tick(TICK_DELTA)?;
    runtime.input_key_event(KEY_RETURN, false);
    runtime.tick(TICK_DELTA)?;
    assert_eq!(runtime.take_ui_clicks(), vec![button]);

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

#[test]
fn the_ui_abi_sets_the_text_and_reports_the_click() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("abi")?;
    let scene = scene_path
        .to_str()
        .ok_or(String::from("non-utf8 temp path"))?
        .to_string();
    let label = entity_id_for(&scene_path, "ScoreLabel")?;
    let button = entity_id_for(&scene_path, "PlayButton")?;

    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("runtime handle creation failed").into());
    }
    let address = unitas_runtime_path_buffer(handle, 512);
    if address == 0 {
        return Err(String::from("path buffer allocation failed").into());
    }
    test_write_path_buffer(handle, scene.as_bytes())?;
    assert_eq!(
        unitas_runtime_load_cooked_scene_file(handle, address, scene.len() as u64),
        0
    );

    test_write_path_buffer(handle, b"Ready")?;
    let text_address = u64::try_from(address)?;
    assert_eq!(
        unitas_runtime_ui_text_set(handle, label, text_address, 5),
        0
    );
    assert_eq!(
        unitas_runtime_ui_text_set(handle, button, text_address, 5),
        -4,
        "a button holds no text"
    );

    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    unitas_runtime_input_pointer_move(handle, BUTTON_CENTER.0, BUTTON_CENTER.1);
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    assert_eq!(unitas_runtime_ui_pointer_over(handle), 1);

    unitas_runtime_input_mouse_button_event(handle, PRIMARY_MOUSE_BUTTON, 1);
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    unitas_runtime_input_mouse_button_event(handle, PRIMARY_MOUSE_BUTTON, 0);
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);

    // The click reaches the managed side through the pointer event stream:
    // the click-only poll is gone.
    let events = poll_pointer_events(handle)?;
    assert!(
        events
            .iter()
            .any(|(kind, object)| *kind == POINTER_EVENT_CLICK && *object == button),
        "the pointer event stream carries the click for the button"
    );
    assert_eq!(
        poll_pointer_events(handle)?.len(),
        0,
        "the events are consumed by the poll"
    );

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

#[test]
fn element_enabled_set_hides_and_restores_a_hit_tested_element() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("enabled")?;
    let scene = scene_path
        .to_str()
        .ok_or(String::from("non-utf8 temp path"))?
        .to_string();
    let face = entity_id_for(&scene_path, "ButtonFace")?;

    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("runtime handle creation failed").into());
    }
    let address = unitas_runtime_path_buffer(handle, 512);
    if address == 0 {
        return Err(String::from("path buffer allocation failed").into());
    }
    test_write_path_buffer(handle, scene.as_bytes())?;
    assert_eq!(
        unitas_runtime_load_cooked_scene_file(handle, address, scene.len() as u64),
        0
    );

    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    unitas_runtime_input_pointer_move(handle, BUTTON_CENTER.0, BUTTON_CENTER.1);
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    assert_eq!(unitas_runtime_ui_pointer_over(handle), 1);

    // A pushed SetActive(false) stops the button answering hit tests: the
    // focus and click paths consult the same override map the ancestor walk
    // uses, so the disabled PausePanel backdrop hides its whole subtree.
    assert_eq!(unitas_runtime_ui_element_enabled_set(handle, face, 0), 0);
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    unitas_runtime_input_mouse_button_event(handle, PRIMARY_MOUSE_BUTTON, 1);
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    unitas_runtime_input_mouse_button_event(handle, PRIMARY_MOUSE_BUTTON, 0);
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    let events = poll_pointer_events(handle)?;
    assert!(
        !events.iter().any(|(kind, _)| *kind == POINTER_EVENT_CLICK),
        "the disabled button dispatches no click"
    );

    // The SetActive(true) push restores it.
    assert_eq!(unitas_runtime_ui_element_enabled_set(handle, face, 1), 0);
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    unitas_runtime_input_mouse_button_event(handle, PRIMARY_MOUSE_BUTTON, 1);
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    unitas_runtime_input_mouse_button_event(handle, PRIMARY_MOUSE_BUTTON, 0);
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    let events = poll_pointer_events(handle)?;
    assert!(
        events.iter().any(|(kind, _)| *kind == POINTER_EVENT_CLICK),
        "the enabled-set push restores the click"
    );
    assert_eq!(
        unitas_runtime_ui_element_enabled_set(handle, 0, 1),
        -2,
        "object id zero is rejected"
    );

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

#[test]
fn runtime_toggles_flip_through_pointer_clicks_and_report_events() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("toggle")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let button = entity_id(&runtime, "PlayButton")?;

    assert!(
        runtime.set_ui_toggle(unitas_runtime::canvas::UiToggleComponent {
            entity: unitas_core::EntityId::new(button),
            ..unitas_runtime::canvas::UiToggleComponent::default()
        })
    );
    runtime.tick(TICK_DELTA)?;
    runtime.input_pointer_move(BUTTON_CENTER.0, BUTTON_CENTER.1);
    runtime.input_mouse_button_event(PRIMARY_MOUSE_BUTTON, true);
    runtime.tick(TICK_DELTA)?;
    runtime.input_mouse_button_event(PRIMARY_MOUSE_BUTTON, false);
    runtime.tick(TICK_DELTA)?;
    assert!(
        runtime.ui_toggle(button).is_some_and(|toggle| toggle.is_on),
        "the pointer click flips the toggle"
    );
    assert_eq!(
        runtime.take_ui_toggle_value_changed().len(),
        1,
        "the flip reports one value changed event"
    );
    assert!(runtime.set_ui_toggle_value(button, false, true));
    assert!(
        runtime
            .ui_toggle(button)
            .is_some_and(|toggle| !toggle.is_on)
    );
    assert_eq!(runtime.take_ui_toggle_value_changed().len(), 1);
    assert!(!runtime.set_ui_toggle_value(0, true, false));

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

#[test]
fn runtime_sliders_follow_the_pointer_and_clamp_to_whole_numbers() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("slider")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let button = entity_id(&runtime, "PlayButton")?;

    assert!(
        runtime.set_ui_slider(unitas_runtime::canvas::UiSliderComponent {
            entity: unitas_core::EntityId::new(button),
            value: 10.0,
            min_value: 0.0,
            max_value: 10.0,
            whole_numbers: true,
            ..unitas_runtime::canvas::UiSliderComponent::default()
        })
    );
    runtime.tick(TICK_DELTA)?;
    runtime.input_pointer_move(300.0, BUTTON_CENTER.1);
    runtime.input_mouse_button_event(PRIMARY_MOUSE_BUTTON, true);
    runtime.tick(TICK_DELTA)?;
    runtime.input_pointer_move(BUTTON_CENTER.0, BUTTON_CENTER.1);
    runtime.tick(TICK_DELTA)?;
    assert_eq!(
        runtime.ui_slider(button).map(|slider| slider.value),
        Some(5.0),
        "dragging to the track middle sets half the range"
    );
    runtime.input_pointer_move(500.0, BUTTON_CENTER.1);
    runtime.input_mouse_button_event(PRIMARY_MOUSE_BUTTON, false);
    runtime.tick(TICK_DELTA)?;
    assert_eq!(
        runtime.ui_slider(button).map(|slider| slider.value),
        Some(10.0),
        "releasing at the track end sets the maximum"
    );
    assert_eq!(
        runtime.take_ui_slider_value_changed().len(),
        3,
        "press, drag and release each notify once"
    );
    assert!(runtime.set_ui_slider_value(button, 4.6, false));
    assert_eq!(
        runtime.ui_slider(button).map(|slider| slider.value),
        Some(5.0),
        "whole number sliders round assigned values"
    );

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

#[test]
fn the_ui_abi_drives_toggles_sliders_scalers_groups_and_masks() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("controls-abi")?;
    let scene = scene_path
        .to_str()
        .ok_or(String::from("non-utf8 temp path"))?
        .to_string();
    let label = entity_id_for(&scene_path, "ScoreLabel")?;
    let button = entity_id_for(&scene_path, "PlayButton")?;
    let canvas = entity_id_for(&scene_path, "HudCanvas")?;

    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("runtime handle creation failed").into());
    }
    let address = unitas_runtime_path_buffer(handle, 512);
    if address == 0 {
        return Err(String::from("path buffer allocation failed").into());
    }
    test_write_path_buffer(handle, scene.as_bytes())?;
    assert_eq!(
        unitas_runtime_load_cooked_scene_file(handle, address, scene.len() as u64),
        0
    );

    assert_eq!(
        unitas_runtime_ui_toggle_create(handle, button, 0, 1, 0, 0),
        0
    );
    assert_eq!(unitas_runtime_ui_toggle_set_value(handle, button, 1, 1), 0);
    assert_eq!(unitas_runtime_ui_toggle_get(handle, button), 1);
    assert_eq!(unitas_runtime_ui_toggle_take_value_changed(handle), 1);
    let mut toggle_event = [0u8; 9];
    test_read_path_buffer(handle, &mut toggle_event)?;
    assert_eq!(u64::from_le_bytes(toggle_event[..8].try_into()?), button);
    assert_eq!(toggle_event[8], 1);
    assert_eq!(
        unitas_runtime_ui_toggle_create(handle, 0, 0, 1, 0, 0),
        -2,
        "a zero object id is rejected"
    );

    assert_eq!(
        unitas_runtime_ui_slider_create(handle, label, 0.0, 10.0, 0.0, 1, 0, 1, 0, 0),
        0
    );
    assert_eq!(unitas_runtime_ui_slider_set_value(handle, label, 4.4, 1), 0);
    assert_eq!(unitas_runtime_ui_slider_get_value(handle, label), 4.0);
    assert_eq!(unitas_runtime_ui_slider_take_value_changed(handle), 1);
    let mut slider_event = [0u8; 12];
    test_read_path_buffer(handle, &mut slider_event)?;
    assert_eq!(u64::from_le_bytes(slider_event[..8].try_into()?), label);
    assert_eq!(f32::from_le_bytes(slider_event[8..12].try_into()?), 4.0);
    assert_eq!(
        unitas_runtime_ui_slider_create(handle, label, 0.0, 10.0, 0.0, 1, 9, 1, 0, 0),
        -2,
        "an unknown direction is rejected"
    );

    assert_eq!(
        unitas_runtime_ui_canvas_scaler_set(handle, canvas, 0, 2.0, 800.0, 600.0, 0, 0.5, 2, 96.0),
        0
    );
    assert_eq!(
        unitas_runtime_ui_canvas_scaler_set(handle, canvas, 9, 2.0, 800.0, 600.0, 0, 0.5, 2, 96.0),
        -2,
        "an unknown scale mode is rejected"
    );
    assert_eq!(
        unitas_runtime_ui_canvas_group_set(handle, button, 0.5, 1, 1, 0, 1),
        0
    );
    assert_eq!(unitas_runtime_ui_rect_mask_set(handle, button, 1), 0);
    assert_eq!(unitas_runtime_ui_screen_dpi_set(handle, 254.0), 0);
    assert_eq!(
        unitas_runtime_ui_screen_dpi_set(handle, -1.0),
        -2,
        "a negative dpi is rejected"
    );

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

/// The metrics the ABI reports carry the counts of the text the runtime laid
/// out: the characters it shaped, the words among them and the lines.
#[test]
fn the_text_metrics_abi_reports_the_counts_of_the_text_it_laid_out() -> Result<(), Box<dyn Error>> {
    let (temp_dir, scene_path) = write_scene("metrics")?;
    let scene = scene_path
        .to_str()
        .ok_or(String::from("non-utf8 temp path"))?
        .to_string();
    let label = entity_id_for(&scene_path, "ScoreLabel")?;

    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("runtime handle creation failed").into());
    }
    let address = unitas_runtime_path_buffer(handle, 512);
    if address == 0 {
        return Err(String::from("path buffer allocation failed").into());
    }
    test_write_path_buffer(handle, scene.as_bytes())?;
    assert_eq!(
        unitas_runtime_load_cooked_scene_file(handle, address, scene.len() as u64),
        0
    );

    let mut resolved_font_size = 0.0f32;
    let mut layout_width = 0.0f32;
    let mut character_count = 0u32;
    let mut word_count = 0u32;
    let mut line_count = 0u32;
    assert_eq!(
        unitas_runtime_ui_text_metrics_get(
            handle,
            label,
            &raw mut resolved_font_size,
            &raw mut layout_width,
            &raw mut character_count,
            &raw mut word_count,
            &raw mut line_count,
        ),
        0
    );
    assert_eq!(character_count, 7, "the label carries the text 'Score 0'");
    assert_eq!(word_count, 2, "the text 'Score 0' holds two words");
    assert_eq!(line_count, 1, "the text 'Score 0' holds one line");

    // The text the runtime takes is the text the metrics count.
    let buffer = u64::try_from(address)?;
    let text = "Score 0\nLevel 1";
    test_write_path_buffer(handle, text.as_bytes())?;
    assert_eq!(
        unitas_runtime_ui_text_set(handle, label, buffer, text.len() as u64),
        0
    );
    assert_eq!(
        unitas_runtime_ui_text_metrics_get(
            handle,
            label,
            &raw mut resolved_font_size,
            &raw mut layout_width,
            &raw mut character_count,
            &raw mut word_count,
            &raw mut line_count,
        ),
        0
    );
    assert_eq!(character_count, 15);
    assert_eq!(word_count, 4);
    assert_eq!(line_count, 2);

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}
