use std::time::Duration;

use crate::input::InputState;
use crate::presenter::with_display_settings;
use crate::time::Instant;

/// Ends a frame: request the next redraw, then wait out the frame budget.
///
/// The redraw goes out before the wait because a display that paces the
/// redraw delivers the next frame only on its next tick; a request issued
/// after the wait misses that tick, so every frame spans two display
/// intervals and the sustained frame rate halves.
pub fn end_frame_with_pacing(
    wait: Option<Duration>,
    request_redraw: &mut dyn FnMut(),
    pump_audio: &mut dyn FnMut(),
) {
    request_redraw();
    let Some(wait) = wait else {
        return;
    };
    let deadline = Instant::now() + wait;
    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        pump_audio();
        let remaining = deadline.duration_since(now);
        let slice = remaining.min(Duration::from_millis(5));
        if slice.is_zero() {
            break;
        }
        std::thread::sleep(slice);
    }
}

/// Takes the pending window reconfigure when a window can apply it.
///
/// A reconfigure that arrives before the window exists stays queued, so the
/// window opens with the requested resolution instead of the default one.
pub fn take_pending_window_reconfigure(window_ready: bool) -> Option<(u32, u32, bool)> {
    if !window_ready {
        return None;
    }
    with_display_settings(|display| display.take_pending_window_reconfigure())
}

pub fn apply_text_input(input: &mut InputState, text: &str) {
    for ch in text.chars() {
        if !ch.is_control() {
            input.queue_char_event(ch);
        }
    }
}

/// Routes an IME commit into the char queue the text field reads.
pub fn apply_ime_commit(input: &mut InputState, text: &str) {
    apply_text_input(input, text);
    apply_ime_preedit(input, "", None);
}

/// Stores the IME composition the window shows over the focused text field.
pub fn apply_ime_preedit(input: &mut InputState, text: &str, caret: Option<(usize, usize)>) {
    input.set_ime_preedit(text, caret);
}
