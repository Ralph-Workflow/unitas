use std::io::{Read, Seek, SeekFrom};

use unitas_asset::scene::{AudioFilterComponent, AudioFilterKind};
use unitas_audio::{AudioError, AudioWorld, ChorusParams, MusicStreamId, RolloffMode};

use super::{
    AudioClip, AudioMixerGroup, EntityId, Path, RuntimeState, read_path_buffer, with_runtime_state,
    write_float_output,
};

ffi_export! {
pub extern "C" fn unitas_runtime_audio_create(handle: u64, entity: u64) -> u64 {
    with_runtime_state(handle, |state| {
        let id = state.runtime.ensure_audio_source(entity);
        state.clear_error();
        id.as_u64()
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_destroy(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let id = EntityId::new(entity);
        state.runtime.audio_mut().stop(id);
        state.runtime.audio_mut().remove_source(id);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_group(handle: u64, entity: u64, group: u32) -> i32 {
    if entity == 0 || group > 2 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let group = match group {
            1 => AudioMixerGroup::Music,
            2 => AudioMixerGroup::Menu,
            _ => AudioMixerGroup::Sfx,
        };
        state.runtime.audio_mut().set_source_group(EntityId::new(entity), group);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_group(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    with_runtime_state(handle, |state| {
        state.clear_error();
        match state.runtime.audio().source_group(EntityId::new(entity)) {
            AudioMixerGroup::Sfx => 0,
            AudioMixerGroup::Music => 1,
            AudioMixerGroup::Menu => 2,
        }
    })
    .unwrap_or(-1)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_load_music(handle: u64, address: u64, length: u64) -> u64 {
    let Ok(len) = usize::try_from(length) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        let Ok(path_str) = read_path_buffer(state, address as usize, len) else {
            return 0;
        };
        match load_music_artifact(state.runtime.audio_mut(), Path::new(&path_str)) {
            Ok(stream_id) => {
                state.clear_error();
                stream_id
            }
            Err(err) => {
                state.set_error(&err.to_string());
                0
            }
        }
    })
    .unwrap_or_default()
}
}

/// Loads a music stream from a path. A cooked audio artifact is streamed
/// straight from storage, so the track's samples stay on disk; every other
/// file keeps the whole-file route.
fn load_music_artifact(audio: &mut AudioWorld, path: &Path) -> Result<MusicStreamId, AudioError> {
    let mut file = std::fs::File::open(path).map_err(|error| AudioError::Io(error.to_string()))?;
    let mut magic = [0u8; 4];
    let cooked = file.read_exact(&mut magic).is_ok()
        && magic == unitas_asset::audio_import::COOKED_AUDIO_MAGIC;
    if !cooked {
        return audio.load_music_file(path);
    }
    file.seek(SeekFrom::Start(0))
        .map_err(|error| AudioError::Io(error.to_string()))?;
    let reader: Box<dyn unitas_audio::ReadSeek> = Box::new(file);
    audio.load_music_storage(reader)
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_load_music_bytes(
    handle: u64,
    address: u64,
    length: u64,
) -> u64 {
    let Ok(len) = usize::try_from(length) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        let Some(bytes) = read_bytes_argument(state, address, len) else {
            return 0;
        };
        match state.runtime.audio_mut().load_music_bytes(&bytes) {
            Ok(stream_id) => {
                state.clear_error();
                stream_id
            }
            Err(error) => {
                state.set_error(&error.to_string());
                0
            }
        }
    })
    .unwrap_or_default()
}
}

/// Reads the bytes a caller wrote into the runtime's path buffer. The
/// buffer's own address and capacity bound the read, the same way every
/// other buffer consumer bounds its own.
fn read_bytes_argument(state: &mut RuntimeState, address: u64, length: usize) -> Option<Vec<u8>> {
    if address == 0 || address != state.path_buffer.as_ptr() as usize as u64 {
        state.set_error("buffer address mismatch");
        return None;
    }
    if length > state.path_buffer.len() {
        state.set_error("buffer length exceeds capacity");
        return None;
    }
    Some(state.path_buffer[..length].to_vec())
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_pending_stream_count(handle: u64) -> u64 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state.runtime.pending_audio_streams.len() as u64
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_pending_stream_entity(handle: u64, index: u64) -> u64 {
    with_runtime_state(handle, |state| {
        let Ok(position) = usize::try_from(index) else {
            state.set_error("pending audio stream index is out of range");
            return 0;
        };
        let Some((entity, _)) = state.runtime.pending_audio_streams.get(position) else {
            state.set_error("pending audio stream not found");
            return 0;
        };
        // Read the id before clearing the error: the borrow of the pending
        // stream list must end before the state is written again.
        let entity = entity.as_u64();
        state.clear_error();
        entity
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_pending_stream_name(
    handle: u64,
    index: u64,
    out_buffer: u64,
) -> i32 {
    with_runtime_state(handle, |state| {
        let Ok(position) = usize::try_from(index) else {
            state.set_error("pending audio stream index is out of range");
            return -2;
        };
        let Some((_, name)) = state.runtime.pending_audio_streams.get(position) else {
            state.set_error("pending audio stream not found");
            return -4;
        };
        let bytes = name.as_bytes();
        if out_buffer == 0 || out_buffer != state.path_buffer.as_ptr() as usize as u64 {
            state.set_error("buffer address mismatch");
            return -2;
        }
        if state.path_buffer.len() < bytes.len() + 1 {
            state.set_error("buffer length exceeds capacity");
            return -2;
        }
        state.path_buffer[..bytes.len()].copy_from_slice(bytes);
        state.path_buffer[bytes.len()] = 0;
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_music(handle: u64, entity: u64, stream: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let stream = if stream == 0 {
            None
        } else {
            Some(stream)
        };
        state
            .runtime
            .audio_mut()
            .set_source_music(EntityId::new(entity), stream);
        state.runtime.remove_pending_audio_stream(EntityId::new(entity));
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_get_music_info(
    handle: u64,
    stream: u64,
    out_buffer: u64,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if out_buffer == 0
            || out_buffer != state.path_buffer.as_ptr() as usize as u64
            || state.path_buffer.len() < 16
        {
            state.set_error("buffer address mismatch");
            return -2;
        }
        let Some(music) = state.runtime.audio().music_stream(stream) else {
            state.set_error("music stream not found");
            return -4;
        };
        let channels = u32::from(music.channels());
        let sample_rate = music.source_rate();
        let duration = if sample_rate == 0 {
            0.0
        } else {
            music.source_frames() as f64 / f64::from(sample_rate)
        };
        state.path_buffer[0..8].copy_from_slice(&duration.to_le_bytes());
        state.path_buffer[8..12].copy_from_slice(&sample_rate.to_le_bytes());
        state.path_buffer[12..16].copy_from_slice(&channels.to_le_bytes());
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_play(handle: u64, entity: u64, one_shot: u32) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .play(EntityId::new(entity), one_shot != 0);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_play_clip_at_point(
    handle: u64,
    clip_id: u64,
    x: f32,
    y: f32,
    z: f32,
    volume: f32,
) -> u64 {
    if clip_id == 0 || !x.is_finite() || !y.is_finite() || !z.is_finite() || !volume.is_finite() {
        return 0;
    }
    with_runtime_state(handle, |state| {
        let entity = state
            .runtime
            .play_clip_at_point(clip_id, [x, y, z], volume);
        if entity.as_u64() == 0 {
            state.set_error("play_clip_at_point rejected clip or volume");
            return 0;
        }
        state.clear_error();
        entity.as_u64()
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_play_scheduled(
    handle: u64,
    entity: u64,
    one_shot: u32,
    start_sample: u64,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .play_scheduled(EntityId::new(entity), one_shot != 0, start_sample);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_audio_play_delayed(
    handle: u64,
    entity: u64,
    one_shot: u32,
    delay_seconds: f64,
) -> i32 {
    if entity == 0 || !delay_seconds.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .play_delayed(EntityId::new(entity), one_shot != 0, delay_seconds);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_audio_dsp_time(handle: u64) -> f64 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state.runtime.audio().dsp_time()
    })
    .unwrap_or(0.0)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_device_sample_rate(
    handle: u64,
    sample_rate: u32,
) -> i32 {
    if sample_rate == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state.runtime.audio_mut().set_device_sample_rate(sample_rate);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_audio_get_device_sample_rate(handle: u64) -> u32 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state.runtime.audio().transport_sample_rate()
    })
    .unwrap_or(0)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_audio_pause(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state.runtime.audio_mut().pause(EntityId::new(entity));
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_unpause(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state.runtime.audio_mut().unpause(EntityId::new(entity));
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_stop(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state.runtime.audio_mut().stop(EntityId::new(entity));
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_volume(handle: u64, entity: u64, volume: f32) -> i32 {
    if entity == 0 || !volume.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_volume(EntityId::new(entity), volume);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_master_volume(handle: u64, volume: f32) -> i32 {
    if !volume.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state.runtime.audio_mut().set_master_volume(volume);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_pitch(handle: u64, entity: u64, pitch: f32) -> i32 {
    if entity == 0 || !pitch.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_pitch(EntityId::new(entity), pitch);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_mute(handle: u64, entity: u64, mute: u32) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_mute(EntityId::new(entity), mute != 0);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_loop(handle: u64, entity: u64, looping: u32) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_looping(EntityId::new(entity), looping != 0);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_low_pass_filter(
    handle: u64,
    entity: u64,
    enabled: u32,
    cutoff_hz: f32,
    resonance_q: f32,
) -> i32 {
    if entity == 0 || !cutoff_hz.is_finite() || !resonance_q.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let id = EntityId::new(entity);
        if enabled != 0 {
            state
                .runtime
                .audio_mut()
                .set_low_pass_filter(id, cutoff_hz, resonance_q);
        } else {
            state.runtime.audio_mut().clear_low_pass_filter(id);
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
pub extern "C" fn unitas_runtime_audio_set_high_pass_filter(
    handle: u64,
    entity: u64,
    enabled: u32,
    cutoff_hz: f32,
    resonance_q: f32,
) -> i32 {
    if entity == 0 || !cutoff_hz.is_finite() || !resonance_q.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let id = EntityId::new(entity);
        if enabled != 0 {
            state
                .runtime
                .audio_mut()
                .set_high_pass_filter(id, cutoff_hz, resonance_q);
        } else {
            state.runtime.audio_mut().clear_high_pass_filter(id);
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
pub extern "C" fn unitas_runtime_audio_set_echo_filter(
    handle: u64,
    entity: u64,
    enabled: u32,
    delay_seconds: f32,
    dry_db: f32,
    feedback_db: f32,
    wet_db: f32,
) -> i32 {
    if entity == 0
        || !delay_seconds.is_finite()
        || !dry_db.is_finite()
        || !feedback_db.is_finite()
        || !wet_db.is_finite()
    {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let id = EntityId::new(entity);
        if enabled != 0 {
            state.runtime.audio_mut().set_echo_filter(
                id,
                delay_seconds,
                dry_db,
                feedback_db,
                wet_db,
            );
        } else {
            state.runtime.audio_mut().clear_echo_filter(id);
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
pub extern "C" fn unitas_runtime_audio_clear_filters(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state.runtime.audio_mut().clear_filters(EntityId::new(entity));
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_reverb(
    handle: u64,
    room_size: f32,
    damping: f32,
    wet_level: f32,
) -> i32 {
    if !room_size.is_finite() || !damping.is_finite() || !wet_level.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .audio_mut()
            .set_reverb(room_size, damping, wet_level)
        {
            state.clear_error();
            0
        } else {
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_clear_reverb(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        state.runtime.audio_mut().clear_reverb();
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_reverb_room_size(handle: u64) -> f32 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state
            .runtime
            .audio()
            .reverb()
            .map_or(-1.0, |(room_size, _, _)| room_size)
    })
    .unwrap_or(-1.0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_reverb_damping(handle: u64) -> f32 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state
            .runtime
            .audio()
            .reverb()
            .map_or(-1.0, |(_, damping, _)| damping)
    })
    .unwrap_or(-1.0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_reverb_wet_level(handle: u64) -> f32 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state
            .runtime
            .audio()
            .reverb()
            .map_or(-1.0, |(_, _, wet_level)| wet_level)
    })
    .unwrap_or(-1.0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_reverb_mix(
    handle: u64,
    entity: u64,
    mix: f32,
) -> i32 {
    if entity == 0 || !mix.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_reverb_mix(EntityId::new(entity), mix);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_reverb_mix(handle: u64, entity: u64) -> f32 {
    if entity == 0 {
        return -1.0;
    }
    with_runtime_state(handle, |state| {
        state.clear_error();
        state.runtime.audio().reverb_mix(EntityId::new(entity))
    })
    .unwrap_or(-1.0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_priority(
    handle: u64,
    entity: u64,
    priority: u32,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    let clamped = priority.min(255) as u8;
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_priority(EntityId::new(entity), clamped);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_spatial_blend(
    handle: u64,
    entity: u64,
    blend: f32,
) -> i32 {
    if entity == 0 || !blend.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_spatial_blend(EntityId::new(entity), blend);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_min_max_distance(
    handle: u64,
    entity: u64,
    min_distance: f32,
    max_distance: f32,
) -> i32 {
    if entity == 0 || !min_distance.is_finite() || !max_distance.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let id = EntityId::new(entity);
        state.runtime.audio_mut().set_min_distance(id, min_distance);
        state.runtime.audio_mut().set_max_distance(id, max_distance);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

fn apply_rolloff_mode(handle: u64, entity: u64, mode: u32) -> i32 {
    if entity == 0 {
        return -2;
    }
    let Some(parsed) = RolloffMode::from_u32(mode) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_rolloff_mode(EntityId::new(entity), parsed);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}

fn read_custom_rolloff_points(
    state: &mut RuntimeState,
    point_count: u32,
    in_buffer: u64,
) -> Option<Vec<(f32, f32)>> {
    let Ok(count) = usize::try_from(point_count) else {
        return None;
    };
    if count == 0 {
        return Some(Vec::new());
    }
    let byte_len = count.checked_mul(8)?;
    if in_buffer == 0
        || in_buffer != state.path_buffer.as_ptr() as usize as u64
        || state.path_buffer.len() < byte_len
    {
        state.set_error("buffer address mismatch");
        return None;
    }
    let mut points = Vec::with_capacity(count);
    for idx in 0..count {
        let start = idx * 8;
        let dist_bytes: [u8; 4] = state.path_buffer[start..start + 4].try_into().ok()?;
        let gain_bytes: [u8; 4] = state.path_buffer[start + 4..start + 8].try_into().ok()?;
        let dist = f32::from_le_bytes(dist_bytes);
        let gain = f32::from_le_bytes(gain_bytes);
        if !dist.is_finite() || !gain.is_finite() {
            return None;
        }
        points.push((dist, gain));
    }
    Some(points)
}

fn apply_custom_rolloff(handle: u64, entity: u64, point_count: u32, in_buffer: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let Some(points) = read_custom_rolloff_points(state, point_count, in_buffer) else {
            return -2;
        };
        state
            .runtime
            .audio_mut()
            .set_custom_rolloff(EntityId::new(entity), points);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_source_set_rolloff_mode(
    handle: u64,
    entity: u64,
    mode: u32,
) -> i32 {
    apply_rolloff_mode(handle, entity, mode)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_rolloff_mode(
    handle: u64,
    entity: u64,
    mode: u32,
) -> i32 {
    apply_rolloff_mode(handle, entity, mode)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_rolloff_mode(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    with_runtime_state(handle, |state| {
        state.clear_error();
        state
            .runtime
            .audio()
            .rolloff_mode(EntityId::new(entity))
            .as_i32()
    })
    .unwrap_or(-1)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_source_set_custom_rolloff(
    handle: u64,
    entity: u64,
    point_count: u32,
    in_buffer: u64,
) -> i32 {
    apply_custom_rolloff(handle, entity, point_count, in_buffer)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_custom_rolloff(
    handle: u64,
    entity: u64,
    point_count: u32,
    in_buffer: u64,
) -> i32 {
    apply_custom_rolloff(handle, entity, point_count, in_buffer)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_time(handle: u64, entity: u64, time: f64) -> i32 {
    if entity == 0 || !time.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_source_time(EntityId::new(entity), time);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_clip(handle: u64, entity: u64, clip_id: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let clip_opt = if clip_id == 0 { None } else { Some(clip_id) };
        state
            .runtime
            .audio_mut()
            .set_source_clip(EntityId::new(entity), clip_opt);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_custom_duration(
    handle: u64,
    entity: u64,
    duration: f64,
) -> i32 {
    if entity == 0 || !duration.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let dur_opt = if duration <= 0.0 {
            None
        } else {
            Some(duration)
        };
        state
            .runtime
            .audio_mut()
            .set_custom_duration(EntityId::new(entity), dur_opt);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_position(
    handle: u64,
    entity: u64,
    x: f32,
    y: f32,
    z: f32,
) -> i32 {
    if entity == 0 || !x.is_finite() || !y.is_finite() || !z.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_source_position(EntityId::new(entity), [x, y, z]);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_state(handle: u64, entity: u64) -> i32 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state
            .runtime
            .audio()
            .source_state(EntityId::new(entity))
            .as_i32()
    })
    .unwrap_or(-1)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_time(handle: u64, entity: u64) -> f64 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state.runtime.audio().source_time(EntityId::new(entity))
    })
    .unwrap_or(0.0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_silence_reason(handle: u64, entity: u64) -> i32 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state
            .runtime
            .audio()
            .inaudible_reason(EntityId::new(entity))
            .map_or(-1, |r| r.as_i32())
    })
    .unwrap_or(-2)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_listener(
    handle: u64,
    x: f32,
    y: f32,
    z: f32,
    fx: f32,
    fy: f32,
    fz: f32,
) -> i32 {
    if !x.is_finite()
        || !y.is_finite()
        || !z.is_finite()
        || !fx.is_finite()
        || !fy.is_finite()
        || !fz.is_finite()
    {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_listener([x, y, z], [fx, fy, fz]);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_clear_listener(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        state.runtime.audio_mut().clear_listener();
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_paused(handle: u64, paused: u32) -> i32 {
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_application_paused(paused != 0);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_gameplay_paused(handle: u64, paused: u32) -> i32 {
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_gameplay_paused(paused != 0);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_deferred(handle: u64, deferred: u32) -> i32 {
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .set_audio_deferred(deferred != 0);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_mix(handle: u64, frames: u64, out_buffer: u64) -> u64 {
    let Ok(n_frames) = usize::try_from(frames) else {
        return 0;
    };
    let Some(byte_len) = n_frames.checked_mul(8) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        if out_buffer != 0 {
            if out_buffer != state.path_buffer.as_ptr() as usize as u64
                || state.path_buffer.len() < byte_len
            {
                state.set_error("buffer address mismatch");
                return 0;
            }
        } else if state.path_buffer.len() < byte_len {
            state.path_buffer.resize(byte_len, 0);
        }
        let samples = state.runtime.audio_mut().mix(n_frames);
        for (idx, sample) in samples.iter().enumerate() {
            let start = idx * 4;
            if start + 4 <= state.path_buffer.len() {
                state.path_buffer[start..start + 4].copy_from_slice(&sample.to_le_bytes());
            }
        }
        state.clear_error();
        frames
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_load_clip(handle: u64, address: u64, length: u64) -> u64 {
    let Ok(len) = usize::try_from(length) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        let Ok(path_str) = read_path_buffer(state, address as usize, len) else {
            return 0;
        };
        match state
            .runtime
            .audio_mut()
            .load_audio_file(Path::new(&path_str))
        {
            Ok(clip_id) => {
                state.clear_error();
                clip_id
            }
            Err(err) => {
                state.set_error(&err.to_string());
                0
            }
        }
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_register_clip_samples(
    handle: u64,
    channels: u32,
    sample_rate: u32,
    frame_count: u64,
    in_buffer: u64,
) -> u64 {
    if (channels != 1 && channels != 2) || sample_rate == 0 {
        return 0;
    }
    let Ok(frames) = usize::try_from(frame_count) else {
        return 0;
    };
    let ch = channels as usize;
    let Some(sample_count) = frames.checked_mul(ch) else {
        return 0;
    };
    let Some(byte_len) = sample_count.checked_mul(4) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        let samples = if in_buffer != 0 {
            if in_buffer != state.path_buffer.as_ptr() as usize as u64
                || state.path_buffer.len() < byte_len
            {
                state.set_error("buffer address mismatch");
                return 0;
            }
            let mut decoded = Vec::with_capacity(sample_count);
            for idx in 0..sample_count {
                let start = idx * 4;
                let Ok(bytes) = state.path_buffer[start..start + 4].try_into() else {
                    return 0;
                };
                decoded.push(f32::from_le_bytes(bytes));
            }
            decoded
        } else {
            vec![0.5f32; sample_count]
        };
        let clip = AudioClip::new(channels as u16, sample_rate, samples);
        let clip_id = state.runtime.audio_mut().register_clip(clip);
        state.clear_error();
        clip_id
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_clip_info(
    handle: u64,
    clip_id: u64,
    out_buffer: u64,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if out_buffer == 0
            || out_buffer != state.path_buffer.as_ptr() as usize as u64
            || state.path_buffer.len() < 16
        {
            state.set_error("buffer address mismatch");
            return -2;
        }
        let Some(clip) = state.runtime.audio().clip(clip_id) else {
            state.set_error("audio clip not found");
            return -4;
        };
        let duration = clip.duration;
        // The clip keeps the rate of its asset: the stored samples follow
        // the output rate, but a clip reports the rate it was imported at.
        let sample_rate = state
            .runtime
            .audio()
            .clip_asset_rate(clip_id)
            .unwrap_or(clip.sample_rate);
        let channels = u32::from(clip.channels);
        state.path_buffer[0..8].copy_from_slice(&duration.to_le_bytes());
        state.path_buffer[8..12].copy_from_slice(&sample_rate.to_le_bytes());
        state.path_buffer[12..16].copy_from_slice(&channels.to_le_bytes());
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_source_config(
    handle: u64,
    entity: u64,
    out_buffer: u64,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if out_buffer == 0
            || out_buffer != state.path_buffer.as_ptr() as usize as u64
            || state.path_buffer.len() < 44
        {
            state.set_error("buffer address mismatch");
            return -2;
        }
        let id = EntityId::new(entity);
        let Some(config) = state.runtime.audio_source_config(id).cloned() else {
            state.set_error("audio source not found");
            return -4;
        };
        let clip_id = state
            .runtime
            .audio()
            .source(id)
            .and_then(|s| s.clip)
            .unwrap_or(0);
        let clip_duration = if clip_id != 0 {
            state
                .runtime
                .audio()
                .clip(clip_id)
                .map_or(0.0, |c| c.duration)
        } else {
            0.0
        };
        state.path_buffer[0..4].copy_from_slice(&config.volume.to_le_bytes());
        state.path_buffer[4..8].copy_from_slice(&config.pitch.to_le_bytes());
        state.path_buffer[8..12].copy_from_slice(&config.spatial_blend.to_le_bytes());
        state.path_buffer[12..16].copy_from_slice(&config.min_distance.to_le_bytes());
        state.path_buffer[16..20].copy_from_slice(&config.max_distance.to_le_bytes());
        state.path_buffer[20..28].copy_from_slice(&clip_id.to_le_bytes());
        state.path_buffer[28..36].copy_from_slice(&clip_duration.to_le_bytes());
        state.path_buffer[36] = config.priority;
        state.path_buffer[37] = u8::from(config.looping);
        state.path_buffer[38] = u8::from(config.play_on_awake);
        state.path_buffer[39] = u8::from(config.mute);
        state.path_buffer[40] = u8::from(config.enabled);
        state.path_buffer[41..44].fill(0);
        apply_scene_filters(state, EntityId::new(entity));
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

fn read_utf8_argument(state: &RuntimeState, ptr: *const u8, len: usize) -> Option<String> {
    if len == 0 {
        return Some(String::new());
    }
    if ptr.is_null() {
        return None;
    }
    let address = ptr as usize;
    let buffer_start = state.path_buffer.as_ptr() as usize;
    let buffer_end = buffer_start + state.path_buffer.len();
    if address >= buffer_start
        && address
            .checked_add(len)
            .is_some_and(|limit| limit <= buffer_end)
    {
        let offset = address - buffer_start;
        let text = std::str::from_utf8(&state.path_buffer[offset..offset + len]).ok()?;
        return Some(text.trim_end_matches('\0').to_string());
    }
    // SAFETY: the export contract makes the caller pass a pointer to `len` readable bytes
    // it owns for the duration of the call; the bytes are copied into an owned string and
    // the pointer is not retained.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let text = std::str::from_utf8(bytes).ok()?;
    Some(text.trim_end_matches('\0').to_string())
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_mixer_load(
    handle: u64,
    path_ptr: *const u8,
    path_len: usize,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let Some(path_text) = read_utf8_argument(state, path_ptr, path_len) else {
            state.set_error("invalid mixer asset path");
            return -2;
        };
        if path_text.is_empty() {
            state.set_error("mixer asset path is empty");
            return -2;
        }
        match state.runtime.load_mixer_asset(Path::new(&path_text)) {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(message) => {
                state.set_error(&message);
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_audio_mixer_transition_to_snapshot(
    handle: u64,
    name_ptr: *const u8,
    name_len: usize,
    seconds: f32,
) -> i32 {
    if !seconds.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let Some(name) = read_utf8_argument(state, name_ptr, name_len) else {
            state.set_error("invalid mixer snapshot name");
            return -2;
        };
        if name.is_empty() {
            state.set_error("mixer snapshot name is empty");
            return -2;
        }
        match state.runtime.transition_mixer_snapshot(&name, seconds) {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(message) => {
                state.set_error(&message);
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_audio_mixer_set_float(
    handle: u64,
    name_ptr: *const u8,
    name_len: usize,
    value: f32,
) -> i32 {
    if !value.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let Some(name) = read_utf8_argument(state, name_ptr, name_len) else {
            state.set_error("invalid mixer parameter name");
            return -2;
        };
        if name.is_empty() {
            state.set_error("mixer parameter name is empty");
            return -2;
        }
        match state.runtime.audio_mut().mixer_mut().set_float(&name, value) {
            Ok(()) => {
                state.runtime.record_mixer_event(format!(
                    "[audio-mixer] parameter={name} value={value}"
                ));
                state.clear_error();
                0
            }
            Err(error) => {
                state.set_error(&error.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_audio_mixer_get_float(
    handle: u64,
    name_ptr: *const u8,
    name_len: usize,
    out_value: *mut f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let Some(name) = read_utf8_argument(state, name_ptr, name_len) else {
            state.set_error("invalid mixer parameter name");
            return -2;
        };
        if name.is_empty() {
            state.set_error("mixer parameter name is empty");
            return -2;
        }
        let Some(value) = state.runtime.audio().mixer().get_float(&name) else {
            state.set_error("mixer parameter not found");
            return -4;
        };
        if !write_float_output(out_value, value) {
            state.set_error("mixer parameter output pointer is null");
            return -2;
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
pub extern "C" fn unitas_runtime_audio_set_output_group(
    handle: u64,
    entity: u64,
    group_path_ptr: *const u8,
    group_path_len: usize,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let Some(group_path) = read_utf8_argument(state, group_path_ptr, group_path_len) else {
            state.set_error("invalid mixer group path");
            return -2;
        };
        if group_path.is_empty() {
            state.set_error("mixer group path is empty");
            return -2;
        }
        let group = mixer_group_name(&group_path);
        match state
            .runtime
            .audio_mut()
            .mixer_mut()
            .route(entity, &group)
        {
            Ok(()) => {
                state.runtime.record_mixer_event(format!(
                    "[audio-mixer] entity={entity} group={group}"
                ));
                state.clear_error();
                0
            }
            Err(error) => {
                state.set_error(&error.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
fn mixer_group_name(group_path: &str) -> String {
    group_path
        .rsplit('/')
        .find(|segment| !segment.is_empty())
        .unwrap_or(group_path)
        .to_string()
}

fn apply_scene_filters(state: &mut RuntimeState, entity: EntityId) {
    let filters: Vec<AudioFilterComponent> = state
        .runtime
        .audio_source_config(entity)
        .map(|config| config.filters.clone())
        .unwrap_or_default();
    for filter in filters {
        match filter.kind {
            AudioFilterKind::LowPass => {
                if filter.enabled {
                    state.runtime.audio_mut().set_low_pass_filter(
                        entity,
                        filter.cutoff_hz,
                        filter.resonance_q,
                    );
                } else {
                    state.runtime.audio_mut().clear_low_pass_filter(entity);
                }
            }
            AudioFilterKind::HighPass => {
                if filter.enabled {
                    state.runtime.audio_mut().set_high_pass_filter(
                        entity,
                        filter.cutoff_hz,
                        filter.resonance_q,
                    );
                } else {
                    state.runtime.audio_mut().clear_high_pass_filter(entity);
                }
            }
            AudioFilterKind::Echo => {
                if filter.enabled {
                    state.runtime.audio_mut().set_echo_filter(
                        entity,
                        filter.delay_seconds,
                        filter.dry_db,
                        filter.feedback_db,
                        filter.wet_db,
                    );
                } else {
                    state.runtime.audio_mut().clear_echo_filter(entity);
                }
            }
            AudioFilterKind::Distortion => {
                if filter.enabled {
                    state
                        .runtime
                        .audio_mut()
                        .set_distortion_filter(entity, filter.distortion_level);
                } else {
                    state.runtime.audio_mut().clear_distortion_filter(entity);
                }
            }
            AudioFilterKind::Reverb => {
                if filter.enabled {
                    state.runtime.audio_mut().set_reverb_filter(
                        entity,
                        filter.reverb_room_size,
                        filter.reverb_damping,
                        filter.reverb_wet_level,
                        filter.reverb_dry_level,
                    );
                } else {
                    state.runtime.audio_mut().clear_reverb_filter(entity);
                }
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn unitas_runtime_audio_set_distortion_filter(
    handle: u64,
    entity: u64,
    enabled: u8,
    distortion_level: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let entity_id = EntityId::new(entity);
        if enabled == 0 {
            state.runtime.audio_mut().clear_distortion_filter(entity_id);
            0
        } else if state
            .runtime
            .audio_mut()
            .set_distortion_filter(entity_id, distortion_level)
        {
            0
        } else {
            -1
        }
    }) {
        Ok(rc) | Err(rc) => rc,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn unitas_runtime_audio_set_reverb_filter(
    handle: u64,
    entity: u64,
    enabled: u8,
    room_size: f32,
    damping: f32,
    wet_level: f32,
    dry_level: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let entity_id = EntityId::new(entity);
        if enabled == 0 {
            state.runtime.audio_mut().clear_reverb_filter(entity_id);
            0
        } else if state
            .runtime
            .audio_mut()
            .set_reverb_filter(entity_id, room_size, damping, wet_level, dry_level)
        {
            0
        } else {
            -1
        }
    }) {
        Ok(rc) | Err(rc) => rc,
    }
}

ffi_export! {
pub extern "C" fn unitas_runtime_audio_set_chorus_filter(
    handle: u64,
    entity: u64,
    enabled: u8,
    delay_ms: f32,
    depth: f32,
    rate_hz: f32,
    feedback: f32,
    dry_level: f32,
    wet_level: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let entity_id = EntityId::new(entity);
        if enabled == 0 {
            state.runtime.audio_mut().clear_chorus_filter(entity_id);
            0
        } else if state.runtime.audio_mut().set_chorus_filter(
            entity_id,
            ChorusParams {
                delay_ms,
                depth,
                rate_hz,
                feedback,
                dry_level,
                wet_level,
            },
        ) {
            0
        } else {
            -1
        }
    }) {
        Ok(rc) | Err(rc) => rc,
    }
}
}

#[unsafe(no_mangle)]
pub extern "C" fn unitas_runtime_audio_set_reverb_zone(
    handle: u64,
    entity: u64,
    x: f32,
    y: f32,
    z: f32,
    size_x: f32,
    size_y: f32,
    size_z: f32,
    min_distance: f32,
    max_distance: f32,
    enabled: u8,
    room_size: f32,
    damping: f32,
    wet_level: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if state.runtime.audio_mut().set_reverb_zone(
            EntityId::new(entity),
            unitas_audio::ReverbZone {
                position: [x, y, z],
                size: [size_x, size_y, size_z],
                min_distance,
                max_distance,
                enabled: enabled != 0,
                room_size,
                damping,
                wet_level,
            },
        ) {
            0
        } else {
            -1
        }
    }) {
        Ok(rc) | Err(rc) => rc,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn unitas_runtime_audio_clear_reverb_zone(handle: u64, entity: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        state
            .runtime
            .audio_mut()
            .clear_reverb_zone(EntityId::new(entity));
        0
    }) {
        Ok(rc) | Err(rc) => rc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{unitas_runtime_destroy, unitas_runtime_new, unitas_runtime_path_buffer};
    use unitas_audio::AudioSourceState;

    #[test]
    fn reverb_abi_round_trips_global_parameters_and_per_source_mix() {
        let handle = unitas_runtime_new();
        assert_ne!(handle, 0);
        assert_eq!(unitas_runtime_audio_reverb_room_size(handle), -1.0);
        assert_eq!(unitas_runtime_audio_reverb_damping(handle), -1.0);
        assert_eq!(unitas_runtime_audio_reverb_wet_level(handle), -1.0);

        assert_eq!(
            unitas_runtime_audio_set_reverb(handle, f32::NAN, 0.5, 1.0),
            -2
        );
        assert_eq!(unitas_runtime_audio_set_reverb(handle, 0.8, 0.3, 0.6), 0);
        assert_eq!(unitas_runtime_audio_reverb_room_size(handle), 0.8);
        assert_eq!(unitas_runtime_audio_reverb_damping(handle), 0.3);
        assert_eq!(unitas_runtime_audio_reverb_wet_level(handle), 0.6);

        let entity = unitas_runtime_audio_create(handle, 0);
        assert!(entity > 0);
        assert_eq!(unitas_runtime_audio_reverb_mix(handle, 0), -1.0);
        assert_eq!(unitas_runtime_audio_reverb_mix(handle, entity), 1.0);
        assert_eq!(unitas_runtime_audio_set_reverb_mix(handle, 0, 0.5), -2);
        assert_eq!(
            unitas_runtime_audio_set_reverb_mix(handle, entity, f32::NAN),
            -2
        );
        assert_eq!(unitas_runtime_audio_set_reverb_mix(handle, entity, 0.25), 0);
        assert_eq!(unitas_runtime_audio_reverb_mix(handle, entity), 0.25);

        assert_eq!(unitas_runtime_audio_clear_reverb(handle), 0);
        assert_eq!(unitas_runtime_audio_reverb_room_size(handle), -1.0);
        assert_eq!(unitas_runtime_audio_destroy(handle, entity), 0);
        assert_eq!(unitas_runtime_destroy(handle), 0);
    }
    #[test]
    fn mixer_asset_loads_and_a_snapshot_transition_lowers_the_mix_level()
    -> Result<(), Box<dyn std::error::Error>> {
        let handle = unitas_runtime_new();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../unitas-asset/tests/fixtures/Main.mixer");
        let path_text = fixture.to_string_lossy().into_owned();
        assert_eq!(
            unitas_runtime_audio_mixer_load(handle, path_text.as_ptr(), path_text.len()),
            0
        );
        let snapshot = b"Paused";
        assert_eq!(
            unitas_runtime_audio_mixer_transition_to_snapshot(
                handle,
                snapshot.as_ptr(),
                snapshot.len(),
                0.3
            ),
            0
        );
        let entity = unitas_runtime_audio_create(handle, 1);
        let clip = unitas_runtime_audio_register_clip_samples(handle, 1, 44100, 1024, 0);
        assert_eq!(unitas_runtime_audio_set_clip(handle, entity, clip), 0);
        assert_eq!(unitas_runtime_audio_set_loop(handle, entity, 1), 0);
        let group = b"Music";
        assert_eq!(
            unitas_runtime_audio_set_output_group(handle, entity, group.as_ptr(), group.len()),
            0
        );
        assert_eq!(unitas_runtime_audio_play(handle, entity, 0), 0);
        let before = mix_peak(handle)?;
        let during = mix_peak(handle)?;
        let after = with_runtime_state(handle, |state| {
            state.runtime.audio_mut().mix(44100);
            state.runtime.audio_mut().mix(256)
        })
        .map_err(runtime_error)?
        .iter()
        .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        let routed = with_runtime_state(handle, |state| {
            state
                .runtime
                .audio()
                .mixer()
                .route_of(entity)
                .map(str::to_owned)
        })
        .map_err(runtime_error)?;
        assert_eq!(routed.as_deref(), Some("Music"));
        assert!(
            after < before * 0.9,
            "snapshot transition must lower the captured mix level: before {before} after {after}"
        );
        assert!(during <= before + f32::EPSILON);
        let diagnostics =
            with_runtime_state(handle, |state| state.runtime.mixer_diagnostics().to_vec())
                .map_err(runtime_error)?;
        assert!(
            diagnostics.iter().any(|line| {
                line.contains("snapshot=Paused")
                    && line.contains("transition=0.3s")
                    && line.contains("group=Music")
                    && line.contains("lowpass=800")
            }),
            "mixer diagnostics must record the transition: {diagnostics:?}"
        );
        assert_eq!(unitas_runtime_destroy(handle), 0);
        Ok(())
    }
    #[test]
    fn music_info_abi_reports_the_streamed_track_metadata() -> Result<(), Box<dyn std::error::Error>>
    {
        let handle = unitas_runtime_new();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../unitas-asset/tests/fixtures/sine_mono.ogg");
        let path_text = fixture.to_string_lossy().into_owned();
        let path_bytes = path_text.as_bytes();
        let path_address =
            crate::unitas_runtime_path_buffer(handle, path_bytes.len() as u64) as u64;
        with_runtime_state(handle, |state| {
            state.path_buffer[..path_bytes.len()].copy_from_slice(path_bytes);
        })
        .map_err(runtime_error)?;
        let stream = unitas_runtime_audio_load_music(handle, path_address, path_bytes.len() as u64);
        assert_ne!(stream, 0);

        let out = crate::unitas_runtime_path_buffer(handle, 16) as u64;
        assert_eq!(unitas_runtime_audio_get_music_info(handle, stream, out), 0);

        let (channels, sample_rate, duration) = with_runtime_state(handle, |state| {
            let mut duration_bytes = [0u8; 8];
            duration_bytes.copy_from_slice(&state.path_buffer[0..8]);
            let mut rate_bytes = [0u8; 4];
            rate_bytes.copy_from_slice(&state.path_buffer[8..12]);
            let mut channel_bytes = [0u8; 4];
            channel_bytes.copy_from_slice(&state.path_buffer[12..16]);
            (
                u32::from_le_bytes(channel_bytes),
                u32::from_le_bytes(rate_bytes),
                f64::from_le_bytes(duration_bytes),
            )
        })
        .map_err(runtime_error)?;
        assert_eq!(channels, 1);
        assert_eq!(sample_rate, 44100);
        assert!(duration > 0.0);

        assert_eq!(unitas_runtime_audio_get_music_info(handle, 9_999, out), -4);
        assert_eq!(unitas_runtime_audio_get_music_info(handle, stream, 0), -2);
        assert_eq!(unitas_runtime_destroy(handle), 0);
        Ok(())
    }

    #[test]
    fn mixer_abi_reports_invalid_arguments_and_unknown_names()
    -> Result<(), Box<dyn std::error::Error>> {
        let handle = unitas_runtime_new();
        assert_eq!(
            unitas_runtime_audio_mixer_load(handle, std::ptr::null(), 0),
            -2
        );
        let empty = b"";
        assert_eq!(
            unitas_runtime_audio_mixer_transition_to_snapshot(
                handle,
                empty.as_ptr(),
                empty.len(),
                f32::NAN
            ),
            -2
        );
        let unknown = b"Missing";
        assert_eq!(
            unitas_runtime_audio_mixer_transition_to_snapshot(
                handle,
                unknown.as_ptr(),
                unknown.len(),
                0.1
            ),
            -4
        );
        assert_eq!(
            unitas_runtime_audio_mixer_set_float(handle, unknown.as_ptr(), unknown.len(), 0.5),
            -4
        );
        let mut value = 0.0f32;
        assert_eq!(
            unitas_runtime_audio_mixer_get_float(
                handle,
                unknown.as_ptr(),
                unknown.len(),
                &raw mut value
            ),
            -4
        );
        assert_eq!(unitas_runtime_destroy(handle), 0);
        Ok(())
    }
    #[test]
    fn the_device_sample_rate_getter_reports_the_live_transport_rate() {
        let handle = unitas_runtime_new();
        assert_ne!(handle, 0);
        assert_ne!(unitas_runtime_audio_get_device_sample_rate(handle), 0);
        assert_eq!(
            unitas_runtime_audio_set_device_sample_rate(handle, 48000),
            0
        );
        assert_eq!(unitas_runtime_audio_get_device_sample_rate(handle), 48000);
        assert_eq!(
            unitas_runtime_audio_set_device_sample_rate(handle, 44100),
            0
        );
        assert_eq!(unitas_runtime_audio_get_device_sample_rate(handle), 44100);
        assert_eq!(unitas_runtime_destroy(handle), 0);
    }

    #[test]
    fn clip_info_abi_reports_the_rate_of_the_clips_asset_after_the_device_arrives()
    -> Result<(), Box<dyn std::error::Error>> {
        let handle = unitas_runtime_new();
        assert_ne!(handle, 0);
        let clip = unitas_runtime_audio_register_clip_samples(handle, 1, 8, 8, 0);
        assert_ne!(clip, 0);
        assert_eq!(unitas_runtime_audio_set_device_sample_rate(handle, 48), 0);

        let out = crate::unitas_runtime_path_buffer(handle, 16) as u64;
        assert_eq!(unitas_runtime_audio_clip_info(handle, clip, out), 0);
        let (sample_rate, duration) = with_runtime_state(handle, |state| {
            let mut rate_bytes = [0u8; 4];
            rate_bytes.copy_from_slice(&state.path_buffer[8..12]);
            let mut duration_bytes = [0u8; 8];
            duration_bytes.copy_from_slice(&state.path_buffer[0..8]);
            (
                u32::from_le_bytes(rate_bytes),
                f64::from_le_bytes(duration_bytes),
            )
        })
        .map_err(runtime_error)?;
        assert_eq!(
            sample_rate, 8,
            "the clip reports the rate of its asset, not the output rate"
        );
        assert!((duration - 1.0).abs() < 1e-9, "duration {duration}");
        assert_eq!(unitas_runtime_destroy(handle), 0);
        Ok(())
    }

    #[test]
    fn audio_set_deferred_freezes_transport_until_the_producer_mixes() {
        let handle = unitas_runtime_new();
        assert_ne!(handle, 0);
        assert_eq!(unitas_runtime_audio_set_device_sample_rate(handle, 8), 0);
        let frames = 8u64;
        let clip = unitas_runtime_audio_register_clip_samples(handle, 1, 8, frames, 0);
        assert_ne!(clip, 0);
        let entity = unitas_runtime_audio_create(handle, 3);
        assert_ne!(entity, 0);
        assert_eq!(unitas_runtime_audio_set_clip(handle, entity, clip), 0);
        assert_eq!(unitas_runtime_audio_play(handle, entity, 0), 0);
        assert_eq!(unitas_runtime_audio_set_deferred(handle, 1), 0);
        assert_eq!(crate::unitas_runtime_tick(handle, 1.0), 0);
        let deferred_peak = with_runtime_state(handle, |state| {
            state
                .runtime
                .audio_mut()
                .mix(8)
                .iter()
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
        })
        .unwrap_or(-1.0);
        assert!(
            deferred_peak < 1e-6,
            "a deferred world must emit silence until the producer claims the mix, peak={deferred_peak}"
        );
        assert_eq!(unitas_runtime_audio_set_deferred(handle, 0), 0);
        let live_peak = with_runtime_state(handle, |state| {
            state
                .runtime
                .audio_mut()
                .mix(8)
                .iter()
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
        })
        .unwrap_or(-1.0);
        assert!(
            live_peak > 0.05,
            "releasing deferral must let the producer mix hear the playing clip, peak={live_peak}"
        );
        assert_eq!(unitas_runtime_destroy(handle), 0);
    }

    #[test]
    fn play_clip_at_point_abi_mixes_spatially_and_removes_temp_voice() {
        let handle = unitas_runtime_new();
        assert_ne!(handle, 0);
        assert_eq!(
            unitas_runtime_audio_set_listener(handle, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0),
            0
        );
        let frames = 32u64;
        let clip = unitas_runtime_audio_register_clip_samples(handle, 1, 44100, frames, 0);
        assert_ne!(clip, 0);
        assert_eq!(
            unitas_runtime_audio_play_clip_at_point(handle, 0, 0.0, 0.0, 1.0, 1.0),
            0
        );

        let near = unitas_runtime_audio_play_clip_at_point(handle, clip, 0.0, 0.0, 1.0, 1.0);
        assert_ne!(near, 0);
        assert_eq!(
            unitas_runtime_audio_state(handle, near),
            AudioSourceState::Playing.as_i32()
        );
        let near_peak = mix_peak(handle).unwrap_or(-1.0);
        assert!(
            near_peak > 0.05,
            "near PlayClipAtPoint must put energy in the mix, peak={near_peak}"
        );

        let far_handle = unitas_runtime_new();
        assert_eq!(
            unitas_runtime_audio_set_listener(far_handle, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0),
            0
        );
        let far_clip = unitas_runtime_audio_register_clip_samples(far_handle, 1, 44100, frames, 0);
        let far =
            unitas_runtime_audio_play_clip_at_point(far_handle, far_clip, 0.0, 0.0, 40.0, 1.0);
        assert_ne!(far, 0);
        assert_eq!(
            unitas_runtime_audio_set_min_max_distance(far_handle, far, 1.0, 50.0),
            0
        );
        let far_peak = with_runtime_state(far_handle, |state| {
            state
                .runtime
                .audio_mut()
                .mix(8)
                .iter()
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
        })
        .unwrap_or(-1.0);
        assert!(
            far_peak < near_peak * 0.5,
            "farther PlayClipAtPoint must attenuate vs near: near={near_peak} far={far_peak}"
        );
        assert_eq!(unitas_runtime_destroy(far_handle), 0);

        let done = unitas_runtime_audio_play_clip_at_point(handle, clip, 0.0, 0.0, 1.0, 1.0);
        assert_ne!(done, 0);
        assert_eq!(unitas_runtime_audio_mix(handle, frames + 1, 0), frames + 1);
        assert_eq!(
            unitas_runtime_audio_state(handle, done),
            AudioSourceState::Stopped.as_i32()
        );
        let temp_gone = with_runtime_state(handle, |state| {
            state.runtime.audio().source(EntityId::new(done)).is_none()
        })
        .unwrap_or(false);
        assert!(
            temp_gone,
            "temporary PlayClipAtPoint voice must be absent after the clip ends"
        );
        assert_eq!(unitas_runtime_destroy(handle), 0);
    }
    #[test]
    fn the_pending_stream_name_abi_returns_the_artifact_name()
    -> Result<(), Box<dyn std::error::Error>> {
        let handle = unitas_runtime_new();
        assert_ne!(handle, 0);
        assert_eq!(unitas_runtime_audio_pending_stream_count(handle), 0);
        with_runtime_state(handle, |state| {
            state
                .runtime
                .register_pending_audio_stream(EntityId::new(5), "Cooked/music_ab12cd34.uaud");
        })
        .map_err(runtime_error)?;
        assert_eq!(unitas_runtime_audio_pending_stream_count(handle), 1);
        assert_eq!(unitas_runtime_audio_pending_stream_entity(handle, 0), 5);
        let address = unitas_runtime_path_buffer(handle, 64) as u64;
        assert_ne!(address, 0);
        assert_eq!(
            unitas_runtime_audio_pending_stream_name(handle, 0, address),
            0
        );
        let name = with_runtime_state(handle, |state| {
            let end = state
                .path_buffer
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(state.path_buffer.len());
            String::from_utf8(state.path_buffer[..end].to_vec()).unwrap_or_default()
        })
        .map_err(runtime_error)?;
        assert_eq!(name, "Cooked/music_ab12cd34.uaud");
        assert_eq!(unitas_runtime_audio_pending_stream_entity(handle, 1), 0);
        assert_eq!(unitas_runtime_destroy(handle), 0);
        Ok(())
    }

    #[test]
    fn the_bytes_abi_loads_a_cooked_audio_payload_as_a_music_stream()
    -> Result<(), Box<dyn std::error::Error>> {
        let handle = unitas_runtime_new();
        assert_ne!(handle, 0);
        let cooked = unitas_asset::audio_import::CookedAudio {
            format_version: unitas_asset::audio_import::COOKED_AUDIO_FORMAT_VERSION,
            channels: 1,
            sample_rate: 44100,
            samples: vec![0, 8000, -8000, 12000, -12000, 0],
        };
        let bytes = cooked.encode();
        let address = unitas_runtime_path_buffer(handle, bytes.len() as u64) as u64;
        assert_ne!(address, 0);
        with_runtime_state(handle, |state| {
            state.path_buffer[..bytes.len()].copy_from_slice(&bytes);
        })
        .map_err(runtime_error)?;
        let stream = unitas_runtime_audio_load_music_bytes(handle, address, bytes.len() as u64);
        assert_ne!(stream, 0, "the cooked payload must load as a music stream");
        let entity = unitas_runtime_audio_create(handle, 0);
        assert_eq!(unitas_runtime_audio_set_music(handle, entity, stream), 0);
        assert_eq!(unitas_runtime_audio_mix(handle, 8, 0), 8);
        assert_eq!(
            unitas_runtime_audio_load_music_bytes(handle, address + 8, 4),
            0,
            "a buffer the runtime does not own must be refused"
        );
        assert_eq!(unitas_runtime_destroy(handle), 0);
        Ok(())
    }

    #[test]
    fn the_gameplay_pause_abi_reports_reason_nine_and_spares_pause_exempt_groups() {
        let handle = unitas_runtime_new();
        assert_ne!(handle, 0);
        let clip = unitas_runtime_audio_register_clip_samples(handle, 1, 44100, 1024, 0);
        assert_ne!(clip, 0);
        let sfx = unitas_runtime_audio_create(handle, 1);
        assert_ne!(sfx, 0);
        assert_eq!(unitas_runtime_audio_set_clip(handle, sfx, clip), 0);
        assert_eq!(unitas_runtime_audio_play(handle, sfx, 0), 0);
        assert_eq!(
            unitas_runtime_audio_silence_reason(handle, sfx),
            -1,
            "an audible source reports no silence reason"
        );

        let menu = unitas_runtime_audio_create(handle, 2);
        assert_ne!(menu, 0);
        assert_eq!(unitas_runtime_audio_set_clip(handle, menu, clip), 0);
        assert_eq!(unitas_runtime_audio_set_group(handle, menu, 2), 0);
        assert_eq!(unitas_runtime_audio_play(handle, menu, 0), 0);

        assert_eq!(unitas_runtime_audio_set_gameplay_paused(handle, 1), 0);
        assert_eq!(
            unitas_runtime_audio_silence_reason(handle, sfx),
            9,
            "a gameplay-paused source reports silence reason 9"
        );
        assert_eq!(
            unitas_runtime_audio_silence_reason(handle, menu),
            -1,
            "a pause-exempt group member stays audible while gameplay is paused"
        );

        assert_eq!(unitas_runtime_audio_set_gameplay_paused(handle, 0), 0);
        assert_eq!(
            unitas_runtime_audio_silence_reason(handle, sfx),
            -1,
            "clearing the gameplay pause restores the source to audible"
        );
        assert_eq!(unitas_runtime_destroy(handle), 0);
    }

    #[test]
    fn distortion_reverb_filter_and_reverb_zone_abi_round_trip() {
        let handle = unitas_runtime_new();
        let entity = 77_u64;
        assert_eq!(
            unitas_runtime_audio_set_distortion_filter(handle, entity, 1, 0.65),
            0
        );
        assert_eq!(
            unitas_runtime_audio_set_distortion_filter(handle, entity, 1, f32::NAN),
            -1
        );
        assert_eq!(
            unitas_runtime_audio_set_reverb_filter(handle, entity, 1, 0.7, 0.4, 0.5, 1.0),
            0
        );
        assert_eq!(
            unitas_runtime_audio_set_reverb_zone(
                handle, entity, 1.0, 2.0, 3.0, 10.0, 10.0, 10.0, 5.0, 15.0, 1, 0.8, 0.3, 0.6,
            ),
            0
        );
        assert_eq!(unitas_runtime_audio_clear_reverb_zone(handle, entity), 0);
        assert_eq!(
            unitas_runtime_audio_set_distortion_filter(handle, entity, 0, 0.0),
            0
        );
        assert_eq!(
            unitas_runtime_audio_set_reverb_filter(handle, entity, 0, 0.0, 0.0, 0.0, 1.0),
            0
        );
        assert_eq!(unitas_runtime_destroy(handle), 0);
    }

    #[test]
    fn the_chorus_filter_abi_round_trips() {
        let handle = unitas_runtime_new();
        let entity = 78_u64;
        assert_eq!(
            unitas_runtime_audio_set_chorus_filter(
                handle, entity, 1, 20.0, 0.5, 5.0, 0.2, 0.8, 0.8
            ),
            0
        );
        assert_eq!(
            unitas_runtime_audio_set_chorus_filter(
                handle,
                entity,
                1,
                f32::NAN,
                0.5,
                5.0,
                0.2,
                0.8,
                0.8
            ),
            -1
        );
        assert_eq!(
            unitas_runtime_audio_set_chorus_filter(
                handle,
                entity,
                1,
                20.0,
                0.5,
                5.0,
                0.2,
                0.8,
                f32::NAN
            ),
            -1
        );
        assert_eq!(
            unitas_runtime_audio_set_chorus_filter(handle, entity, 0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0),
            0
        );
        assert_eq!(unitas_runtime_destroy(handle), 0);
    }

    #[test]
    fn the_master_volume_scales_the_mixed_output() -> Result<(), Box<dyn std::error::Error>> {
        let handle = unitas_runtime_new();
        assert_ne!(handle, 0);
        let entity = unitas_runtime_audio_create(handle, 1);
        assert_ne!(entity, 0);
        let clip = unitas_runtime_audio_register_clip_samples(handle, 1, 44100, 1024, 0);
        assert_ne!(clip, 0);
        assert_eq!(unitas_runtime_audio_set_clip(handle, entity, clip), 0);
        assert_eq!(unitas_runtime_audio_play(handle, entity, 0), 0);
        assert_eq!(unitas_runtime_audio_set_master_volume(handle, f32::NAN), -2);
        assert_eq!(unitas_runtime_audio_set_master_volume(handle, 0.0), 0);
        assert_eq!(mix_peak(handle)?, 0.0);
        assert_eq!(unitas_runtime_audio_set_master_volume(handle, 1.0), 0);
        let audible = mix_peak(handle)?;
        assert!(
            audible > 0.0,
            "the mix must carry the source with the master volume open"
        );
        assert_eq!(unitas_runtime_destroy(handle), 0);
        Ok(())
    }

    fn runtime_error(code: i32) -> Box<dyn std::error::Error> {
        Box::new(std::io::Error::other(format!("runtime state error {code}")))
    }
    fn mix_peak(handle: u64) -> Result<f32, Box<dyn std::error::Error>> {
        let samples = with_runtime_state(handle, |state| state.runtime.audio_mut().mix(256))
            .map_err(runtime_error)?;
        Ok(samples
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs())))
    }
}
