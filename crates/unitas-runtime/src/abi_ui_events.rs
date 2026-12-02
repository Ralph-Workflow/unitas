use super::with_runtime_state;
use crate::canvas::UiPointerEvent;

/// The words one pointer event takes on the wire: the kind, the object id
/// and the packed pointer position.
pub const UI_POINTER_EVENT_WORDS: usize = 3;

// Hands the pointer events of the last frame to the managed side. The
// buffer holds three words per event and the call returns the number of
// events it wrote.
ffi_export! {
pub extern "C" fn unitas_runtime_ui_events_poll(
    handle: u64,
    events_ptr: u64,
    capacity: u64,
) -> i32 {
    let limit = match usize::try_from(capacity) {
        Ok(limit) => limit,
        Err(_) => return -2,
    };
    match with_runtime_state(handle, |state| {
        let mut events: Vec<UiPointerEvent> = Vec::new();
        for scene in &mut state.runtime.scenes {
            events.extend(scene.ui.canvas_mut().take_pointer_events());
        }
        let count = events.len().min(limit);
        let byte_len = count.saturating_mul(UI_POINTER_EVENT_WORDS * 8);
        if events_ptr != 0 {
            if events_ptr != state.path_buffer.as_ptr() as usize as u64
                || state.path_buffer.len() < byte_len
            {
                state.set_error("buffer address mismatch");
                return -2;
            }
        } else if state.path_buffer.len() < byte_len {
            state.path_buffer.resize(byte_len, 0);
        }
        for (index, event) in events.iter().take(count).enumerate() {
            let start = index * UI_POINTER_EVENT_WORDS * 8;
            for (word, value) in event.packed().iter().enumerate() {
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
