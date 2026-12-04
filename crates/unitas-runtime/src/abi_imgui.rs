//! The immediate-mode GUI bridge: the managed side draws through these
//! exports and the runtime keeps the windows, the control rectangles and
//! the draw list the renderer shows after the cameras.
//!
//! The rectangle kinds address a control of the frame with 0 and a window
//! with 1. The input kinds report a mouse button with 1 and a key with 2.

use super::with_runtime_state;
use crate::input::{
    InputState, KEY_LEFT_ALT, KEY_LEFT_CONTROL, KEY_LEFT_SHIFT, KEY_RIGHT_ALT, KEY_RIGHT_CONTROL,
    KEY_RIGHT_SHIFT,
};

/// The rectangle of a window, which stays between the frames.
const IMGUI_RECT_WINDOW: u32 = 1;

/// The input of a mouse button.
const IMGUI_INPUT_MOUSE: u32 = 1;
/// The input of a key.
const IMGUI_INPUT_KEY: u32 = 2;

/// The event kinds the immediate-mode GUI dispatches. The numbers are the
/// wire format of the event stream and match the managed EventType.
const IMGUI_EVENT_MOUSE_DOWN: u64 = 0;
const IMGUI_EVENT_MOUSE_UP: u64 = 1;
const IMGUI_EVENT_MOUSE_MOVE: u64 = 2;
const IMGUI_EVENT_MOUSE_DRAG: u64 = 3;
const IMGUI_EVENT_KEY_DOWN: u64 = 4;
const IMGUI_EVENT_KEY_UP: u64 = 5;
const IMGUI_EVENT_SCROLL_WHEEL: u64 = 6;

/// The words one GUI event takes on the wire.
const IMGUI_EVENT_WORDS: usize = 8;

/// The modifier keys that were down when the event happened.
const IMGUI_MODIFIER_SHIFT: u64 = 1;
const IMGUI_MODIFIER_CONTROL: u64 = 2;
const IMGUI_MODIFIER_ALT: u64 = 4;
const IMGUI_MODIFIER_COMMAND: u64 = 8;

/// The modifier keys the event carries.
fn event_modifiers(input: &InputState) -> u64 {
    let mut modifiers = 0;
    if input.is_key_down(KEY_LEFT_SHIFT) || input.is_key_down(KEY_RIGHT_SHIFT) {
        modifiers |= IMGUI_MODIFIER_SHIFT;
    }
    if input.is_key_down(KEY_LEFT_CONTROL) || input.is_key_down(KEY_RIGHT_CONTROL) {
        modifiers |= IMGUI_MODIFIER_CONTROL | IMGUI_MODIFIER_COMMAND;
    }
    if input.is_key_down(KEY_LEFT_ALT) || input.is_key_down(KEY_RIGHT_ALT) {
        modifiers |= IMGUI_MODIFIER_ALT;
    }
    modifiers
}

/// The character a key typed. The key codes of the printable ASCII range
/// are the characters themselves.
fn key_character(key: u32, modifiers: u64) -> u64 {
    if !(32..=126).contains(&key) {
        return 0;
    }
    let shifted = modifiers & IMGUI_MODIFIER_SHIFT != 0;
    let character = if shifted && (97..=122).contains(&key) {
        (key - 32) as u8 as char
    } else {
        key as u8 as char
    };
    character as u32 as u64
}

/// One event of the frame, in the wire form.
fn event(
    kind: u64,
    position: (f64, f64),
    button: u32,
    key: u32,
    character: u64,
    modifiers: u64,
    scroll: f64,
) -> [u64; IMGUI_EVENT_WORDS] {
    [
        kind,
        (position.0 as f32).to_bits() as u64,
        (position.1 as f32).to_bits() as u64,
        button as u64,
        key as u64,
        character,
        modifiers,
        (scroll as f32).to_bits() as u64,
    ]
}

/// The GUI events of the frame, in the order the managed side dispatches
/// them.
fn frame_events(input: &InputState) -> Vec<[u64; IMGUI_EVENT_WORDS]> {
    let (x, y, dx, dy) = input.pointer();
    let position = (x, y);
    let edges = input.frame_edges();
    let modifiers = event_modifiers(input);
    let mut events = Vec::new();
    for button in &edges.mouse_pressed {
        events.push(event(
            IMGUI_EVENT_MOUSE_DOWN,
            position,
            *button,
            0,
            0,
            modifiers,
            0.0,
        ));
    }
    for button in &edges.mouse_released {
        events.push(event(
            IMGUI_EVENT_MOUSE_UP,
            position,
            *button,
            0,
            0,
            modifiers,
            0.0,
        ));
    }
    if dx != 0.0 || dy != 0.0 {
        let kind = if input.is_mouse_button_down(0) {
            IMGUI_EVENT_MOUSE_DRAG
        } else {
            IMGUI_EVENT_MOUSE_MOVE
        };
        events.push(event(kind, position, 0, 0, 0, modifiers, 0.0));
    }
    for key in &edges.keys_pressed {
        events.push(event(
            IMGUI_EVENT_KEY_DOWN,
            position,
            0,
            *key,
            key_character(*key, modifiers),
            modifiers,
            0.0,
        ));
    }
    for key in &edges.keys_released {
        events.push(event(
            IMGUI_EVENT_KEY_UP,
            position,
            0,
            *key,
            0,
            modifiers,
            0.0,
        ));
    }
    let (scroll_x, scroll_y) = input.scroll();
    if scroll_x != 0.0 || scroll_y != 0.0 {
        events.push(event(
            IMGUI_EVENT_SCROLL_WHEEL,
            position,
            0,
            0,
            0,
            modifiers,
            scroll_y,
        ));
    }
    events
}

ffi_export! {
pub extern "C" fn unitas_runtime_imgui_begin_frame(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        state.runtime.imgui.begin_frame();
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_imgui_set_rect(
    handle: u64,
    id: u64,
    kind: u32,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let rect = [x, y, width, height];
        match kind {
            IMGUI_RECT_WINDOW => state.runtime.imgui.set_window_rect(id, rect),
            _ => state.runtime.imgui.set_frame_rect(id, rect),
        }
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_imgui_get_rect(
    handle: u64,
    id: u64,
    kind: u32,
    out_buffer: usize,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if out_buffer == 0
            || out_buffer != state.path_buffer.as_ptr() as usize
            || state.path_buffer.len() < 16
        {
            state.set_error("buffer address mismatch");
            return -2;
        }
        let rect = match kind {
            IMGUI_RECT_WINDOW => state.runtime.imgui.window_rect(id),
            _ => state.runtime.imgui.frame_rect(id),
        };
        let Some(rect) = rect else {
            state.clear_error();
            return 1;
        };
        for (index, value) in rect.iter().enumerate() {
            let offset = index * 4;
            state.path_buffer[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_imgui_draw_rect(
    handle: u64,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    depth: i32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .imgui
            .push_rect([x, y, width, height], [r, g, b, a], depth);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_imgui_draw_text(
    handle: u64,
    text_length: u64,
    x: f32,
    y: f32,
    size: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    depth: i32,
) -> i32 {
    let length = match usize::try_from(text_length) {
        Ok(length) => length,
        Err(_) => return -2,
    };
    match with_runtime_state(handle, |state| {
        if state.path_buffer.len() < length {
            state.set_error("text buffer is shorter than the text");
            return -2;
        }
        let text = String::from_utf8_lossy(&state.path_buffer[..length]).to_string();
        state
            .runtime
            .imgui
            .push_text([x, y, size * 8.0, size * 1.4], text, size, [r, g, b, a], depth);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_imgui_drag_window(
    handle: u64,
    id: u64,
    x: f32,
    y: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let pressed = state.runtime.input.is_mouse_button_pressed(0);
        let held = state.runtime.input.is_mouse_button_down(0);
        let moved = state.runtime.imgui.drag_window(id, (x, y), pressed, held);
        state.clear_error();
        i32::from(moved)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_imgui_consume_input(
    handle: u64,
    kind: u32,
    code: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        match kind {
            IMGUI_INPUT_MOUSE => state.runtime.input.consume_mouse_button(code),
            IMGUI_INPUT_KEY => state.runtime.input.consume_key(code),
            _ => {}
        }
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_imgui_events(
    handle: u64,
    out_buffer: usize,
    capacity: u64,
) -> i32 {
    let limit = match usize::try_from(capacity) {
        Ok(limit) => limit,
        Err(_) => return -2,
    };
    match with_runtime_state(handle, |state| {
        let events = frame_events(&state.runtime.input);
        let count = events.len().min(limit);
        let byte_len = count.saturating_mul(IMGUI_EVENT_WORDS * 8);
        if out_buffer != 0 {
            if out_buffer != state.path_buffer.as_ptr() as usize
                || state.path_buffer.len() < byte_len
            {
                state.set_error("buffer address mismatch");
                return -2;
            }
        } else if state.path_buffer.len() < byte_len {
            state.path_buffer.resize(byte_len, 0);
        }
        for (index, event) in events.iter().take(count).enumerate() {
            let start = index * IMGUI_EVENT_WORDS * 8;
            for (word, value) in event.iter().enumerate() {
                let offset = start + word * 8;
                state.path_buffer[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            }
        }
        state.clear_error();
        i32::try_from(count).unwrap_or(-4)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
