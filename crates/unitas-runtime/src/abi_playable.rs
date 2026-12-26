use super::{RuntimeState, read_runtime_bytes, with_runtime_state};
use crate::timeline::{PlaybackState, TimelinePlayer, TimelineWrapMode};
use unitas_animation::wire::decode_clip_binary;
use unitas_core::EntityId;

/// Reads a UTF-8 name out of the runtime's path buffer.
fn read_name(state: &mut RuntimeState, address: usize, length: usize) -> Result<String, i32> {
    let Some(bytes) = read_runtime_bytes(state, address, length) else {
        state.set_error("buffer address mismatch");
        return Err(-2);
    };
    match String::from_utf8(bytes) {
        Ok(name) => Ok(name),
        Err(err) => {
            let message = err.to_string();
            state.set_error(&message);
            Err(-3)
        }
    }
}

ffi_export! {
pub extern "C" fn unitas_runtime_playable_graph_create(
    handle: u64,
    name_address: usize,
    name_length: u64,
) -> u64 {
    let Ok(length) = usize::try_from(name_length) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        let name = match read_name(state, name_address, length) {
            Ok(name) => name,
            Err(_) => return 0,
        };
        let graph_id = state.runtime.playable_graph_create(&name);
        state.clear_error();
        graph_id
    })
    .unwrap_or_default()
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_playable_graph_destroy(handle: u64, graph_id: u64) -> i32 {
    with_runtime_state(handle, |state| {
        if !state.runtime.playable_graph_destroy(graph_id) {
            state.set_error("playable graph not found");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_playable_graph_play(handle: u64, graph_id: u64) -> i32 {
    with_runtime_state(handle, |state| {
        if !state.runtime.playable_graph_play(graph_id) {
            state.set_error("playable graph not found");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_playable_graph_stop(handle: u64, graph_id: u64) -> i32 {
    with_runtime_state(handle, |state| {
        if !state.runtime.playable_graph_stop(graph_id) {
            state.set_error("playable graph not found");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_playable_graph_is_playing(handle: u64, graph_id: u64) -> i32 {
    with_runtime_state(handle, |state| match state.runtime.playable_graph_is_playing(graph_id) {
        Some(true) => 1,
        Some(false) => 0,
        None => -2,
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_playable_graph_evaluate(
    handle: u64,
    graph_id: u64,
    delta_seconds: f64,
) -> i32 {
    if !delta_seconds.is_finite() {
        return -2;
    }
    with_runtime_state(handle, |state| {
        if !state.runtime.playable_graph_evaluate(graph_id, delta_seconds) {
            state.set_error("playable graph not found");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_playable_graph_set_time_update_mode(
    handle: u64,
    graph_id: u64,
    mode: u32,
) -> i32 {
    let Ok(code) = u8::try_from(mode) else {
        return -2;
    };
    with_runtime_state(handle, |state| {
        if !state.runtime.playable_graph_set_time_update_mode(graph_id, code) {
            state.set_error("playable graph or time update mode not found");
            return -2;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_playable_create_clip(
    handle: u64,
    graph_id: u64,
    clip_address: usize,
    clip_length: u64,
) -> u64 {
    let Ok(length) = usize::try_from(clip_length) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        let Some(bytes) = read_runtime_bytes(state, clip_address, length) else {
            state.set_error("buffer address mismatch");
            return 0;
        };
        let clip = match decode_clip_binary(&bytes) {
            Ok(clip) => clip,
            Err(err) => {
                state.set_error(&err.to_string());
                return 0;
            }
        };
        let playable = state.runtime.playable_create_clip(graph_id, clip);
        if playable == 0 {
            state.set_error("playable graph not found");
            return 0;
        }
        state.clear_error();
        playable
    })
    .unwrap_or_default()
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_playable_create_mixer(
    handle: u64,
    graph_id: u64,
    input_count: u32,
) -> u64 {
    with_runtime_state(handle, |state| {
        let playable = state.runtime.playable_create_mixer(graph_id, input_count);
        if playable == 0 {
            state.set_error("playable graph not found");
            return 0;
        }
        state.clear_error();
        playable
    })
    .unwrap_or_default()
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_playable_connect(
    handle: u64,
    graph_id: u64,
    source: u64,
    source_port: u32,
    destination: u64,
    destination_port: u32,
    weight: f64,
) -> i32 {
    with_runtime_state(handle, |state| {
        if !state.runtime.playable_connect(
            graph_id,
            source,
            source_port,
            destination,
            destination_port,
            weight,
        ) {
            state.set_error("the playable connection is invalid");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_playable_set_input_weight(
    handle: u64,
    graph_id: u64,
    destination: u64,
    destination_port: u32,
    weight: f64,
) -> i32 {
    with_runtime_state(handle, |state| {
        if !state.runtime.playable_set_input_weight(
            graph_id,
            destination,
            destination_port,
            weight,
        ) {
            state.set_error("the playable input weight is invalid");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_playable_create_animation_output(
    handle: u64,
    graph_id: u64,
    name_address: usize,
    name_length: u64,
    source: u64,
    target_entity: u64,
) -> u64 {
    let Ok(length) = usize::try_from(name_length) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        let name = match read_name(state, name_address, length) {
            Ok(name) => name,
            Err(_) => return 0,
        };
        let output = state.runtime.playable_create_animation_output(
            graph_id,
            &name,
            source,
            EntityId::new(target_entity),
        );
        if output == 0 {
            state.set_error("playable graph or source not found");
            return 0;
        }
        state.clear_error();
        output
    })
    .unwrap_or_default()
}
}

fn with_director_mut<F>(handle: u64, director_id: u64, f: F) -> i32
where
    F: FnOnce(&mut TimelinePlayer) -> i32,
{
    with_runtime_state(handle, |state| {
        let Some(player) = state.runtime.timeline_mut().player_mut(director_id) else {
            state.set_error("director not found");
            return -4;
        };
        let result = f(player);
        state.clear_error();
        result
    })
    .unwrap_or(-1)
}

fn wrap_mode_to_i32(mode: TimelineWrapMode) -> i32 {
    match mode {
        TimelineWrapMode::Once => 0,
        TimelineWrapMode::Loop => 1,
        TimelineWrapMode::PingPong => 2,
        TimelineWrapMode::Hold => 3,
        TimelineWrapMode::None => 4,
    }
}

fn i32_to_wrap_mode(value: i32) -> Option<TimelineWrapMode> {
    match value {
        0 => Some(TimelineWrapMode::Once),
        1 => Some(TimelineWrapMode::Loop),
        2 => Some(TimelineWrapMode::PingPong),
        3 => Some(TimelineWrapMode::Hold),
        4 => Some(TimelineWrapMode::None),
        _ => None,
    }
}

ffi_export! {
pub extern "C" fn unitas_runtime_director_create(handle: u64) -> u64 {
    with_runtime_state(handle, |state| {
        let director_id = state.runtime.create_director();
        state.clear_error();
        director_id
    })
    .unwrap_or_default()
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_director_destroy(handle: u64, director_id: u64) -> i32 {
    with_runtime_state(handle, |state| {
        if !state.runtime.destroy_director(director_id) {
            state.set_error("director not found");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_director_play(handle: u64, director_id: u64) -> i32 {
    with_director_mut(handle, director_id, |player| {
        player.play();
        0
    })
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_director_pause(handle: u64, director_id: u64) -> i32 {
    with_director_mut(handle, director_id, |player| {
        player.pause();
        0
    })
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_director_stop(handle: u64, director_id: u64) -> i32 {
    with_director_mut(handle, director_id, |player| {
        player.stop();
        0
    })
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_director_evaluate(handle: u64, director_id: u64) -> i32 {
    with_runtime_state(handle, |state| {
        if !state.runtime.evaluate_director(director_id) {
            state.set_error("director not found");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_director_get_time(handle: u64, director_id: u64) -> f64 {
    with_runtime_state(handle, |state| {
        let Some(player) = state.runtime.timeline().player(director_id) else {
            state.set_error("director not found");
            return -1.0;
        };
        let time = player.time();
        state.clear_error();
        time
    })
    .unwrap_or(-1.0)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_director_set_time(
    handle: u64,
    director_id: u64,
    time: f64,
) -> i32 {
    with_runtime_state(handle, |state| {
        if !time.is_finite() {
            state.set_error("director time must be finite");
            return -2;
        }
        let Some(player) = state.runtime.timeline_mut().player_mut(director_id) else {
            state.set_error("director not found");
            return -4;
        };
        player.seek(time);
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_director_get_duration(handle: u64, director_id: u64) -> f64 {
    with_runtime_state(handle, |state| {
        let Some(player) = state.runtime.timeline().player(director_id) else {
            state.set_error("director not found");
            return -1.0;
        };
        let duration = player.duration();
        state.clear_error();
        duration
    })
    .unwrap_or(-1.0)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_director_get_state(handle: u64, director_id: u64) -> i32 {
    with_director_mut(handle, director_id, |player| match player.state() {
        PlaybackState::Stopped => 0,
        PlaybackState::Playing => 1,
        PlaybackState::Paused => 2,
        PlaybackState::Complete => 3,
    })
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_director_get_wrap_mode(handle: u64, director_id: u64) -> i32 {
    with_director_mut(handle, director_id, |player| {
        wrap_mode_to_i32(player.wrap_mode())
    })
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_director_set_wrap_mode(
    handle: u64,
    director_id: u64,
    wrap_mode: i32,
) -> i32 {
    with_runtime_state(handle, |state| {
        let Some(mode) = i32_to_wrap_mode(wrap_mode) else {
            state.set_error("invalid director wrap mode");
            return -2;
        };
        let Some(player) = state.runtime.timeline_mut().player_mut(director_id) else {
            state.set_error("director not found");
            return -4;
        };
        player.set_wrap_mode(mode);
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
