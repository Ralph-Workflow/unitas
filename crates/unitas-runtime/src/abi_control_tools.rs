use serde_json::{Value, json};

use crate::control_tools::{SessionInfo, ToolContext, invoke_tool};

use super::{
    RuntimeState, restore_to_registry, take_from_registry, with_active_state, with_runtime_state,
};

ffi_export! {
pub extern "C" fn unitas_runtime_tool_arguments_buffer(handle: u64, capacity: u64) -> u64 {
    if capacity == 0 {
        return 0;
    }
    let Ok(cap) = usize::try_from(capacity) else {
        return 0;
    };
    let address = with_runtime_state(handle, |state| {
        if state.tool_arguments_buffer.len() < cap {
            state.tool_arguments_buffer.resize(cap, 0);
        }
        state.tool_arguments_buffer.as_ptr() as usize as u64
    });
    address.unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_tool_invoke(
    handle: u64,
    name_length: u64,
    arguments_length: u64,
    frames: u64,
    delta_seconds_bits: u64,
    state_code: i32,
) -> i32 {
    if with_active_state(handle, |_| ()).is_some() {
        let _ = with_active_state(handle, |state| {
            state.set_error("tool invocation cannot run inside a runtime callback");
        });
        return -5;
    }
    let Ok(name_len) = usize::try_from(name_length) else {
        return -2;
    };
    let Ok(args_len) = usize::try_from(arguments_length) else {
        return -2;
    };
    let mut state = match take_from_registry(handle) {
        Some(state) => state,
        None => return -1,
    };
    let (name, arguments) = match read_tool_arguments(&mut state, name_len, args_len) {
        Ok(pair) => pair,
        Err(code) => {
            let _ = restore_to_registry(handle, state);
            return code;
        }
    };
    let session = SessionInfo {
        frames,
        state: String::from(session_state_str(state_code)),
        delta_seconds: f64::from_bits(delta_seconds_bits),
    };
    let payload = {
        let mut context = ToolContext {
            runtime: &mut state.runtime,
            session: Some(&session),
        };
        match invoke_tool(&name, &mut context, &arguments) {
            Ok(result) => json!({ "ok": true, "result": result }),
            Err(error) => json!({ "ok": false, "code": error.code(), "error": error.message() }),
        }
    };
    let bytes = payload.to_string();
    state.render_buffer.clear();
    state.render_buffer.extend_from_slice(bytes.as_bytes());
    let code = match i32::try_from(bytes.len()) {
        Ok(len) => len,
        Err(_) => {
            state.set_error("tool result exceeds supported range");
            -1
        }
    };
    if !restore_to_registry(handle, state) {
        return -1;
    }
    code
}
}

fn session_state_str(code: i32) -> &'static str {
    match code {
        0 => "playing",
        1 => "paused",
        _ => "stopped",
    }
}

fn read_tool_arguments(
    state: &mut RuntimeState,
    name_len: usize,
    args_len: usize,
) -> Result<(String, Value), i32> {
    if name_len > state.path_buffer.len() {
        state.set_error("tool name length exceeds capacity");
        return Err(-2);
    }
    if args_len > state.tool_arguments_buffer.len() {
        state.set_error("tool arguments length exceeds capacity");
        return Err(-2);
    }
    let name = match std::str::from_utf8(&state.path_buffer[..name_len]) {
        Ok(text) => text.trim_end_matches('\0').to_string(),
        Err(err) => {
            let message = err.to_string();
            state.set_error(&message);
            return Err(-3);
        }
    };
    let arguments_text = match std::str::from_utf8(&state.tool_arguments_buffer[..args_len]) {
        Ok(text) => text.trim_end_matches('\0').to_string(),
        Err(err) => {
            let message = err.to_string();
            state.set_error(&message);
            return Err(-3);
        }
    };
    match serde_json::from_str(&arguments_text) {
        Ok(value) => Ok((name, value)),
        Err(_) => {
            state.set_error("tool arguments are not valid JSON");
            Err(-2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        unitas_runtime_destroy, unitas_runtime_new, unitas_runtime_path_buffer,
        unitas_runtime_render_buffer_word,
    };

    fn write_bytes(address: usize, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        // SAFETY: the address comes from the runtime library's own buffer export
        // for the test handle, sized to fit the bytes written.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), address as *mut u8, bytes.len());
        }
    }

    fn read_render_buffer(handle: u64, len: i32) -> Result<String, String> {
        let byte_len =
            usize::try_from(len).map_err(|_| "render buffer length is negative".to_string())?;
        let mut bytes = Vec::with_capacity(byte_len.div_ceil(8) * 8);
        let mut offset = 0usize;
        while offset < byte_len {
            let word = unitas_runtime_render_buffer_word(handle, offset as u64);
            bytes.extend_from_slice(&word.to_le_bytes());
            offset += 8;
        }
        bytes.truncate(byte_len);
        String::from_utf8(bytes).map_err(|error| error.to_string())
    }

    fn parse_payload(text: &str) -> Result<Value, String> {
        serde_json::from_str(text).map_err(|error| error.to_string())
    }

    #[test]
    fn tool_invoke_serves_session_info_and_unknown_tools() -> Result<(), String> {
        let handle = unitas_runtime_new();
        assert_ne!(handle, 0);
        let args = b"{}";
        let args_address = unitas_runtime_tool_arguments_buffer(handle, args.len() as u64);
        write_bytes(args_address as usize, args);

        let name = b"session.info";
        let name_address = unitas_runtime_path_buffer(handle, name.len() as u64);
        write_bytes(name_address, name);
        let len = unitas_runtime_tool_invoke(
            handle,
            name.len() as u64,
            args.len() as u64,
            7,
            (1.0f64 / 60.0).to_bits(),
            0,
        );
        assert!(len > 0);
        let payload: Value = parse_payload(&read_render_buffer(handle, len)?)?;
        assert_eq!(payload["ok"].as_bool(), Some(true));
        assert_eq!(payload["result"]["frames"].as_u64(), Some(7));
        assert_eq!(payload["result"]["state"].as_str(), Some("playing"));

        let unknown = b"no.such.tool";
        let name_address = unitas_runtime_path_buffer(handle, unknown.len() as u64);
        write_bytes(name_address, unknown);
        let len =
            unitas_runtime_tool_invoke(handle, unknown.len() as u64, args.len() as u64, 0, 0, 2);
        assert!(len > 0);
        let payload: Value = parse_payload(&read_render_buffer(handle, len)?)?;
        assert_eq!(payload["ok"].as_bool(), Some(false));
        assert_eq!(payload["code"].as_str(), Some("unknown_tool"));

        assert_eq!(unitas_runtime_destroy(handle), 0);
        Ok(())
    }
}
