use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use unitas_asset::video_import::{
    COOKED_VIDEO_FORMAT_VERSION, CookedVideo, VideoContainerFormat, load_or_cook_video_with_cache,
};
use unitas_audio::AudioSourceState;
use unitas_core::EntityId;
use unitas_runtime::video::{DecodedVideoClip, VideoDecodeError, VideoDecodeHook};
use unitas_runtime::{
    Runtime, VIDEO_STATE_BLOB_BYTES, decode_cooked_video, ffmpeg_libraries_available,
    test_read_path_buffer, test_write_path_buffer, unitas_runtime_audio_mix,
    unitas_runtime_audio_set_listener, unitas_runtime_destroy, unitas_runtime_new,
    unitas_runtime_path_buffer, unitas_runtime_video_advance, unitas_runtime_video_create,
    unitas_runtime_video_destroy, unitas_runtime_video_get_frame_rgba,
    unitas_runtime_video_get_state, unitas_runtime_video_load_clip, unitas_runtime_video_pause,
    unitas_runtime_video_play, unitas_runtime_video_prepare,
    unitas_runtime_video_set_audio_output_mode, unitas_runtime_video_set_frame,
    unitas_runtime_video_set_looping, unitas_runtime_video_set_mute,
    unitas_runtime_video_set_playback_speed, unitas_runtime_video_set_send_frame_ready_events,
    unitas_runtime_video_set_target_entity, unitas_runtime_video_set_time,
    unitas_runtime_video_set_volume, unitas_runtime_video_step_forward, unitas_runtime_video_stop,
    unitas_runtime_video_wait_prepared,
};

type TestResult = Result<(), Box<dyn Error>>;

fn generate_two_color_mp4(path: &Path) -> bool {
    Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x48:r=15:d=1",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=64x48:r=15:d=1",
            "-filter_complex",
            "[0:v][1:v]concat=n=2:v=1:a=0",
            "-c:v",
            "mpeg4",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(path)
        .output()
        .is_ok_and(|out| out.status.success())
}

fn generate_tone_mp4(path: &Path) -> bool {
    Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x48:r=15:d=1",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-c:v",
            "mpeg4",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ])
        .arg(path)
        .output()
        .is_ok_and(|out| out.status.success())
}

#[test]
fn video_player_corrupt_clip_and_abi_error_paths_report_cleanly() -> TestResult {
    let mut runtime = Runtime::new()?;
    let player = runtime.create_video_player(EntityId::new(1));
    assert!(!runtime.load_video_clip(player, Path::new("/nonexistent/clip.mp4")));
    let snap = runtime
        .take_video_player_snapshot(player)
        .ok_or("expected snapshot for player")?;
    assert!(!snap.is_prepared);
    assert!(snap.events.error_received);
    assert!(snap.last_error.is_some());
    assert!(!runtime.diagnostics().is_empty());

    let corrupt = CookedVideo {
        format_version: COOKED_VIDEO_FORMAT_VERSION,
        container: VideoContainerFormat::Mp4,
        codec_tag: *b"mp4v",
        width: 64,
        height: 48,
        fps_num: 15,
        fps_den: 1,
        frame_count: 10,
        duration_micros: 1_000_000,
        payload: b"not a valid mp4 stream".to_vec(),
    };
    if ffmpeg_libraries_available() {
        assert!(decode_cooked_video(&corrupt).is_err());
    }

    assert!(runtime.destroy_video_player(player));
    assert!(!runtime.destroy_video_player(player));
    Ok(())
}

const VIDEO_SURFACE_SCENE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &10
GameObject:
  m_Name: Main Camera
  m_TagString: MainCamera
--- !u!4 &11
Transform:
  m_GameObject: {fileID: 10}
  m_LocalPosition: {x: 0, y: 0, z: -5}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!20 &12
Camera:
  m_GameObject: {fileID: 10}
  orthographic: 1
  orthographic size: 0.2
  near clip plane: 0.1
  far clip plane: 100
  m_BackGroundColor: {r: 0, g: 0, b: 0, a: 1}
--- !u!1 &20
GameObject:
  m_Name: VideoSurface
--- !u!4 &21
Transform:
  m_GameObject: {fileID: 20}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
";

fn assert_cooked_two_color_video(video_path: &Path, cache_dir: &Path) -> TestResult {
    let cooked = load_or_cook_video_with_cache(video_path, Some(cache_dir))
        .ok_or("failed to cook two_color.mp4")?;
    assert_eq!(cooked.width, 64);
    assert_eq!(cooked.height, 48);
    assert_eq!(cooked.frame_count, 30);

    let decoded = decode_cooked_video(&cooked)?;
    assert_eq!(decoded.width, 64);
    assert_eq!(decoded.height, 48);
    assert_eq!(decoded.frames_rgba.len(), 30);
    let first_frame = &decoded.frames_rgba[0];
    let last_frame = &decoded.frames_rgba[29];
    assert_ne!(first_frame, last_frame);
    assert!(
        first_frame[0] > 180 && first_frame[2] < 80,
        "expected red first frame, got {:?}",
        &first_frame[0..4]
    );
    assert!(
        last_frame[2] > 180 && last_frame[0] < 80,
        "expected blue last frame, got {:?}",
        &last_frame[0..4]
    );
    Ok(())
}

#[test]
fn ffmpeg_worker_decodes_cooked_video_and_renders_first_and_later_frames_to_scene_capture()
-> TestResult {
    if !ffmpeg_libraries_available() {
        eprintln!("skipping FFmpeg decode test: FFmpeg shared libraries not available on host");
        return Ok(());
    }
    let temp =
        std::env::temp_dir().join(format!("unitas_runtime_video_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    let assets_dir = temp.join("Assets");
    fs::create_dir_all(&assets_dir)?;
    fs::create_dir_all(temp.join("ProjectSettings"))?;

    let video_path = assets_dir.join("two_color.mp4");
    if !generate_two_color_mp4(&video_path) {
        let _ = fs::remove_dir_all(&temp);
        eprintln!("skipping FFmpeg decode test: ffmpeg CLI not available to generate test clip");
        return Ok(());
    }

    assert_cooked_two_color_video(&video_path, &temp.join("cache"))?;

    let scene_path = assets_dir.join("VideoScene.unity");
    fs::write(&scene_path, VIDEO_SURFACE_SCENE_YAML)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let surface_entity = runtime
        .find_entity_by_name("VideoSurface")
        .ok_or("missing VideoSurface entity in loaded scene")?;
    let player = runtime.create_video_player(surface_entity);
    assert!(runtime.set_video_player_send_frame_ready_events(player, true));
    assert!(runtime.load_video_clip(player, &video_path));
    assert!(runtime.prepare_video_player(player));
    assert!(runtime.wait_video_player_prepared(player, Duration::from_secs(5)));

    let prepared_snap = runtime
        .take_video_player_snapshot(player)
        .ok_or("missing prepared snapshot")?;
    assert!(prepared_snap.is_prepared);
    assert!(prepared_snap.events.prepare_completed);
    assert!(prepared_snap.events.frame_ready);
    assert_eq!(prepared_snap.current_frame, 0);

    assert!(runtime.play_video_player(player));
    let capture_first = runtime.capture_scene_frame(64, 64)?;
    let center_first = capture_first.image.get_pixel(32, 32);
    assert!(
        center_first[0] > 150 && center_first[2] < 90,
        "expected captured GPU surface to show red first frame, got {center_first:?}"
    );

    assert!(runtime.advance_video_player(player, 1.5));
    let mid_snap = runtime
        .take_video_player_snapshot(player)
        .ok_or("missing mid snapshot")?;
    assert!(mid_snap.current_frame >= 20);
    assert!(mid_snap.events.frame_ready);

    let capture_later = runtime.capture_scene_frame(64, 64)?;
    let center_later = capture_later.image.get_pixel(32, 32);
    assert!(
        center_later[2] > 150 && center_later[0] < 90,
        "expected captured GPU surface to show blue later frame, got {center_later:?}"
    );
    assert_ne!(center_first, center_later);

    let _ = fs::remove_dir_all(&temp);
    Ok(())
}

fn configure_and_load_abi_video(handle: u64, player: u64, video_path: &Path) -> TestResult {
    let path_bytes = video_path.to_string_lossy().as_bytes().to_vec();
    let buf_capacity = path_bytes.len().max(VIDEO_STATE_BLOB_BYTES);
    let buf_ptr = unitas_runtime_path_buffer(handle, buf_capacity as u64);
    assert_ne!(buf_ptr, 0);
    test_write_path_buffer(handle, &path_bytes)?;
    assert_eq!(unitas_runtime_video_set_target_entity(handle, player, 0), 0);
    assert_eq!(unitas_runtime_video_set_looping(handle, player, 1), 0);
    assert_eq!(
        unitas_runtime_video_set_playback_speed(handle, player, 1.0),
        0
    );
    assert_eq!(
        unitas_runtime_video_set_send_frame_ready_events(handle, player, 1),
        0
    );
    assert_eq!(
        unitas_runtime_video_load_clip(
            handle,
            player,
            u64::try_from(buf_ptr)?,
            path_bytes.len() as u64
        ),
        0
    );
    assert_eq!(unitas_runtime_video_prepare(handle, player), 0);
    assert_eq!(unitas_runtime_video_wait_prepared(handle, player, 5000), 0);
    Ok(())
}

#[test]
fn abi_video_roundtrip_controls_playback_events_and_frame_buffer() -> TestResult {
    if !ffmpeg_libraries_available() {
        eprintln!("skipping FFmpeg ABI decode test: FFmpeg shared libraries not available on host");
        return Ok(());
    }
    let temp = std::env::temp_dir().join(format!(
        "unitas_runtime_abi_video_test_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp)?;
    let video_path = temp.join("abi_clip.mp4");
    if !generate_two_color_mp4(&video_path) {
        let _ = fs::remove_dir_all(&temp);
        eprintln!("skipping FFmpeg ABI decode test: ffmpeg CLI not available");
        return Ok(());
    }

    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    let player = unitas_runtime_video_create(handle, 1);
    assert_ne!(player, 0);

    configure_and_load_abi_video(handle, player, &video_path)?;
    assert_eq!(unitas_runtime_video_play(handle, player), 0);
    assert_eq!(unitas_runtime_video_advance(handle, player, 1.5), 0);
    let rgba_len = unitas_runtime_video_get_frame_rgba(handle, player);
    assert_eq!(rgba_len, 64 * 48 * 4);
    let mut first_pixel = [0u8; 4];
    test_read_path_buffer(handle, &mut first_pixel)?;
    assert!(
        first_pixel[2] > 180 && first_pixel[0] < 80,
        "expected blue RGBA pixel from path buffer at t=1.5s, got {first_pixel:?}"
    );

    assert_eq!(unitas_runtime_video_set_frame(handle, player, 0), 0);
    assert_eq!(unitas_runtime_video_step_forward(handle, player), 0);
    assert_eq!(unitas_runtime_video_set_time(handle, player, 0.0), 0);
    assert_eq!(unitas_runtime_video_pause(handle, player), 0);
    let state_ptr = unitas_runtime_path_buffer(handle, VIDEO_STATE_BLOB_BYTES as u64);
    assert_eq!(
        unitas_runtime_video_get_state(handle, player, u64::try_from(state_ptr)?),
        0
    );
    assert_eq!(unitas_runtime_video_stop(handle, player), 0);
    assert_eq!(unitas_runtime_video_load_clip(handle, player, 0, 10), -2);
    assert_eq!(unitas_runtime_video_destroy(handle, player), 0);
    assert_eq!(unitas_runtime_destroy(handle), 0);

    let _ = fs::remove_dir_all(&temp);
    Ok(())
}

#[test]
fn ffmpeg_decode_extracts_non_silent_audio_track() -> TestResult {
    if !ffmpeg_libraries_available() {
        eprintln!(
            "skipping FFmpeg audio decode test: FFmpeg shared libraries not available on host"
        );
        return Ok(());
    }
    let temp =
        std::env::temp_dir().join(format!("unitas_runtime_video_audio_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp)?;
    let video_path = temp.join("tone.mp4");
    if !generate_tone_mp4(&video_path) {
        let _ = fs::remove_dir_all(&temp);
        eprintln!("skipping FFmpeg audio decode test: ffmpeg CLI not available");
        return Ok(());
    }

    let cooked = load_or_cook_video_with_cache(&video_path, Some(&temp.join("cache")))
        .ok_or("failed to cook tone.mp4")?;
    let decoded = decode_cooked_video(&cooked)?;
    assert_eq!(decoded.frames_rgba.len(), 15);
    let audio = decoded
        .audio
        .as_ref()
        .ok_or("expected a decoded audio track")?;
    assert_eq!(audio.channels, 1);
    assert_eq!(audio.sample_rate, 44_100);
    assert!(
        audio.duration_seconds() > 0.5,
        "expected ~1s of audio, got {}",
        audio.duration_seconds()
    );
    assert!(
        !audio.is_silent(),
        "expected the sine-tone track to decode to non-silent PCM"
    );
    let peak = audio.samples.iter().fold(0.0f32, |acc, s| acc.max(s.abs()));
    assert!(peak > 0.1, "expected audible sine peak, got {peak}");

    let _ = fs::remove_dir_all(&temp);
    Ok(())
}

#[test]
fn video_playback_follows_mixer_clock_when_audio_track_exists() -> TestResult {
    if !ffmpeg_libraries_available() {
        eprintln!("skipping mixer-clock test: FFmpeg shared libraries not available on host");
        return Ok(());
    }
    let temp = std::env::temp_dir().join(format!(
        "unitas_runtime_video_mixer_clock_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp)?;
    let video_path = temp.join("tone.mp4");
    if !generate_tone_mp4(&video_path) {
        let _ = fs::remove_dir_all(&temp);
        eprintln!("skipping mixer-clock test: ffmpeg CLI not available");
        return Ok(());
    }

    let mut runtime = Runtime::new()?;
    let entity = EntityId::new(42);
    let player = runtime.create_video_player(entity);
    assert!(runtime.load_video_clip(player, &video_path));
    assert!(runtime.prepare_video_player(player));
    assert!(runtime.wait_video_player_prepared(player, Duration::from_secs(5)));

    let prepared = runtime
        .take_video_player_snapshot(player)
        .ok_or("missing prepared snapshot")?;
    assert!(prepared.has_audio_track);

    assert!(runtime.play_video_player(player));
    assert_eq!(
        runtime.audio().source_state(entity),
        AudioSourceState::Playing
    );

    // Wall-clock advance without mixer ticks must not move the position: the
    // audio clock is the playback master.
    assert!(runtime.advance_video_player(player, 0.5));
    let snap = runtime
        .video_player_snapshot(player)
        .ok_or("missing snapshot")?;
    assert!(
        snap.current_time < 0.05,
        "expected position to hold at zero while the mixer is silent, got {}",
        snap.current_time
    );

    // Advance the mixer clock by 0.5s; frame selection must follow with drift
    // correction (one 1/15s frame per mixer step, drop/repeat otherwise).
    // A listener makes the source audible so rendering advances its clock.
    runtime
        .audio_mut()
        .set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    runtime.audio_mut().mix(22_050);
    assert!(runtime.advance_video_player(player, 0.0));
    let snap = runtime
        .take_video_player_snapshot(player)
        .ok_or("missing snapshot")?;
    assert!(
        snap.current_time > 0.4,
        "expected position to follow the mixer clock, got {}",
        snap.current_time
    );
    let frame_after_half_second = snap.current_frame;
    assert!(
        frame_after_half_second >= 6,
        "got {frame_after_half_second}"
    );

    // Repeating: with no further mixer output the frame must hold.
    assert!(runtime.advance_video_player(player, 0.0));
    let snap = runtime
        .video_player_snapshot(player)
        .ok_or("missing snapshot")?;
    assert_eq!(snap.current_frame, frame_after_half_second);

    // Volume and mute round-trip through the player into the mixer source.
    assert!(runtime.set_video_player_volume(player, 0.25));
    assert!(runtime.set_video_player_mute(player, true));
    assert_eq!(runtime.audio().volume(entity), 0.25);
    assert!(runtime.audio().mute(entity));

    // audioOutputMode::None silences the source but keeps video playing.
    assert!(runtime.set_video_player_audio_output_mode(
        player,
        unitas_runtime::video::VideoAudioOutputMode::None
    ));
    assert!(runtime.advance_video_player(player, 0.1));
    assert_ne!(
        runtime.audio().source_state(entity),
        AudioSourceState::Playing
    );
    assert!(
        runtime
            .video_player_snapshot(player)
            .ok_or("missing snapshot")?
            .is_playing
    );

    assert!(runtime.stop_video_player(player));
    assert!(runtime.destroy_video_player(player));
    let _ = fs::remove_dir_all(&temp);
    Ok(())
}

fn read_state_blob(
    handle: u64,
    player: u64,
) -> Result<[u8; VIDEO_STATE_BLOB_BYTES], Box<dyn Error>> {
    let state_ptr = unitas_runtime_path_buffer(handle, VIDEO_STATE_BLOB_BYTES as u64);
    assert_ne!(state_ptr, 0);
    assert_eq!(
        unitas_runtime_video_get_state(handle, player, u64::try_from(state_ptr)?),
        0
    );
    let mut blob = [0u8; VIDEO_STATE_BLOB_BYTES];
    test_read_path_buffer(handle, &mut blob)?;
    Ok(blob)
}

#[test]
fn abi_video_audio_volume_mute_roundtrip_and_mixer_clock_position() -> TestResult {
    if !ffmpeg_libraries_available() {
        eprintln!("skipping ABI audio test: FFmpeg shared libraries not available on host");
        return Ok(());
    }
    let temp = std::env::temp_dir().join(format!(
        "unitas_runtime_abi_video_audio_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp)?;
    let video_path = temp.join("abi_tone.mp4");
    if !generate_tone_mp4(&video_path) {
        let _ = fs::remove_dir_all(&temp);
        eprintln!("skipping ABI audio test: ffmpeg CLI not available");
        return Ok(());
    }

    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    let player = unitas_runtime_video_create(handle, 7);
    assert_ne!(player, 0);

    configure_and_load_abi_video(handle, player, &video_path)?;

    // Volume/mute/audioOutputMode round-trip through the state blob.
    assert_eq!(unitas_runtime_video_set_volume(handle, player, 0.5), 0);
    assert_eq!(unitas_runtime_video_set_mute(handle, player, 1), 0);
    assert_eq!(
        unitas_runtime_video_set_audio_output_mode(handle, player, 1),
        0
    );
    assert_eq!(unitas_runtime_video_set_volume(handle, player, -1.0), -2);
    let blob = read_state_blob(handle, player)?;
    let volume = f32::from_le_bytes(blob[64..68].try_into()?);
    assert!((volume - 0.5).abs() < f32::EPSILON, "got {volume}");
    let audio_flags = u32::from_le_bytes(blob[68..72].try_into()?);
    assert_ne!(audio_flags & 1, 0, "expected muted flag");
    assert_ne!(audio_flags & 2, 0, "expected has-audio-track flag");
    assert_eq!(audio_flags >> 2, 1, "expected AudioSource output mode");
    // Unmute for playback.
    assert_eq!(unitas_runtime_video_set_mute(handle, player, 0), 0);

    assert_eq!(unitas_runtime_video_play(handle, player), 0);
    // Wall-clock advance without mixer ticks: position must hold (audio master).
    assert_eq!(unitas_runtime_video_advance(handle, player, 0.4), 0);
    let blob = read_state_blob(handle, player)?;
    let held_time = f64::from_le_bytes(blob[40..48].try_into()?);
    assert!(
        held_time < 0.05,
        "expected position to hold without mixer output, got {held_time}"
    );

    // Advance the mixer clock by 0.5s of rendered audio. A listener makes the
    // source audible so rendering advances its clock.
    assert_eq!(
        unitas_runtime_audio_set_listener(handle, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0),
        0
    );
    assert_eq!(unitas_runtime_audio_mix(handle, 22_050, 0), 22_050);
    assert_eq!(unitas_runtime_video_advance(handle, player, 0.0), 0);
    let blob = read_state_blob(handle, player)?;
    let mixer_time = f64::from_le_bytes(blob[40..48].try_into()?);
    assert!(
        mixer_time > 0.35,
        "expected position to advance with the mixer clock, got {mixer_time}"
    );
    let mixer_frame = i64::from_le_bytes(blob[32..40].try_into()?);
    assert!(mixer_frame >= 5, "got {mixer_frame}");

    assert_eq!(unitas_runtime_video_stop(handle, player), 0);
    assert_eq!(unitas_runtime_video_destroy(handle, player), 0);
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = fs::remove_dir_all(&temp);
    Ok(())
}

struct ControlledWorker {
    hook: VideoDecodeHook,
    entered: mpsc::Receiver<Vec<u8>>,
    release: mpsc::Sender<Vec<u8>>,
}

impl ControlledWorker {
    fn new() -> Self {
        let (entered_tx, entered_rx) = mpsc::channel::<Vec<u8>>();
        let (release_tx, release_rx) = mpsc::channel::<Vec<u8>>();
        let release_rx = Arc::new(Mutex::new(release_rx));
        let hook: VideoDecodeHook = Arc::new(
            move |cooked: &CookedVideo| -> Result<DecodedVideoClip, VideoDecodeError> {
                let tag = cooked.payload.clone();
                let _ = entered_tx.send(tag.clone());
                let released = release_rx.lock().ok().and_then(|rx| rx.recv().ok());
                if released.as_deref() != Some(tag.as_slice()) {
                    return Err(VideoDecodeError::IoError(format!(
                        "unexpected release tag {released:?}"
                    )));
                }
                Ok(clip_for_tag(&tag))
            },
        );
        Self {
            hook,
            entered: entered_rx,
            release: release_tx,
        }
    }

    fn await_entered(&self) -> Result<Vec<u8>, Box<dyn Error>> {
        Ok(self.entered.recv_timeout(Duration::from_secs(10))?)
    }

    fn release(&self, tag: &[u8]) -> Result<(), Box<dyn Error>> {
        self.release.send(tag.to_vec())?;
        Ok(())
    }
}

/// A decoded clip with one pixel per frame, so a test can tell the frames
/// apart without an encoder on the host.
fn pump_clip(frame_count: u32, fps: u32) -> DecodedVideoClip {
    let frames = usize::try_from(frame_count).unwrap_or(0);
    DecodedVideoClip {
        width: 1,
        height: 1,
        fps_num: fps,
        fps_den: 1,
        duration_micros: 1_000_000 * u64::from(frame_count) / u64::from(fps),
        frames_rgba: (0..frames)
            .map(|index| vec![u8::try_from(index % 256).unwrap_or(0), 0, 0, 255])
            .collect(),
        audio: None,
    }
}

#[test]
fn video_players_advance_once_per_tick() -> TestResult {
    // Eight ticks of an eighth of a second advance an 8 fps clip by exactly
    // one frame per tick: the native frame loop owns the advancement.
    const TICKS: u32 = 8;
    const DELTA: f64 = 0.125;

    let temp =
        std::env::temp_dir().join(format!("unitas_runtime_video_pump_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp)?;
    let clip_path = temp.join("pump.uvid");
    write_cooked_clip(&clip_path, b"pump")?;

    let hook: VideoDecodeHook = Arc::new(|_cooked: &CookedVideo| Ok(pump_clip(30, 8)));

    let mut runtime = Runtime::new()?;
    // f9e1e01 draws a CameraFarPlane video player on the camera plane, so
    // the runtime needs a camera for the frame to land on.
    runtime.register_render_camera(Some(EntityId::new(100)));
    let first_entity = EntityId::new(101);
    let second_entity = EntityId::new(102);
    let first_player = runtime.create_video_player(first_entity);
    let second_player = runtime.create_video_player(second_entity);
    for player in [first_player, second_player] {
        assert!(runtime.set_video_test_decode_hook(player, Some(hook.clone())));
        assert!(runtime.load_video_clip(player, &clip_path));
        assert!(runtime.prepare_video_player(player));
        assert!(runtime.wait_video_player_prepared(player, Duration::from_secs(10)));
        assert!(runtime.play_video_player(player));
    }

    // The first tick initializes the runtime; the frame loop runs from the next.
    runtime.tick(0.0)?;

    let first_before = runtime
        .video_player_snapshot(first_player)
        .ok_or("missing first player snapshot")?;
    let second_before = runtime
        .video_player_snapshot(second_player)
        .ok_or("missing second player snapshot")?;
    assert_eq!(first_before.current_frame, 0);
    assert_eq!(second_before.current_frame, 0);
    let overlay_before = runtime
        .video_camera_plane_overlay(first_player)
        .ok_or("missing camera plane overlay")?;
    assert_eq!(
        overlay_before.texture.pixels,
        vec![[0, 0, 0]],
        "the overlay starts on the first frame"
    );

    for _ in 0..TICKS {
        runtime.tick(DELTA)?;
    }

    let first_after = runtime
        .video_player_snapshot(first_player)
        .ok_or("missing first player snapshot")?;
    let second_after = runtime
        .video_player_snapshot(second_player)
        .ok_or("missing second player snapshot")?;
    assert_eq!(first_after.current_frame, i64::from(TICKS));
    assert_eq!(second_after.current_frame, i64::from(TICKS));
    assert_eq!(
        first_after.current_frame - first_before.current_frame,
        i64::from(TICKS)
    );
    assert_eq!(
        second_after.current_frame - second_before.current_frame,
        i64::from(TICKS)
    );
    let expected_time = f64::from(TICKS) * DELTA;
    assert!((first_after.current_time - expected_time).abs() < 1e-9);
    assert!((second_after.current_time - expected_time).abs() < 1e-9);

    // The advanced frames reached the camera plane overlay: f9e1e01 draws a
    // CameraFarPlane video player on the camera plane instead of a sprite.
    for player in [first_player, second_player] {
        let overlay = runtime
            .video_camera_plane_overlay(player)
            .ok_or("missing camera plane overlay")?;
        assert_eq!(
            overlay.texture.pixels,
            vec![[u8::try_from(TICKS % 256).unwrap_or_default(), 0, 0]],
            "the overlay carries the advanced frame"
        );
    }

    let _ = fs::remove_dir_all(&temp);
    Ok(())
}

fn clip_for_tag(tag: &[u8]) -> DecodedVideoClip {
    let pixel = if tag == b"clip-a" {
        vec![255, 0, 0, 255]
    } else {
        vec![0, 0, 255, 255]
    };
    DecodedVideoClip {
        width: 1,
        height: 1,
        fps_num: 15,
        fps_den: 1,
        duration_micros: 66_666,
        frames_rgba: vec![pixel],
        audio: None,
    }
}

fn write_cooked_clip(path: &Path, tag: &[u8]) -> TestResult {
    let cooked = CookedVideo {
        format_version: COOKED_VIDEO_FORMAT_VERSION,
        container: VideoContainerFormat::Mp4,
        codec_tag: *b"mp4v",
        width: 1,
        height: 1,
        fps_num: 15,
        fps_den: 1,
        frame_count: 1,
        duration_micros: 66_666,
        payload: tag.to_vec(),
    };
    fs::write(path, cooked.encode())?;
    Ok(())
}

fn wait_until(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if condition() {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn stale_worker_test_dir(name: &str) -> Result<std::path::PathBuf, Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!(
        "unitas_runtime_video_{name}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn stale_video_prepare_worker_cannot_publish_into_replacement_player() -> TestResult {
    let temp = stale_worker_test_dir("stale_replacement")?;
    let clip_a = temp.join("clip_a.uvid");
    let clip_b = temp.join("clip_b.uvid");
    write_cooked_clip(&clip_a, b"clip-a")?;
    write_cooked_clip(&clip_b, b"clip-b")?;

    let worker = ControlledWorker::new();
    let mut runtime = Runtime::new()?;
    let player = runtime.create_video_player(EntityId::new(31));
    assert!(runtime.set_video_test_decode_hook(player, Some(worker.hook.clone())));
    assert!(runtime.load_video_clip(player, &clip_a));
    assert!(runtime.prepare_video_player(player));
    assert_eq!(worker.await_entered()?, b"clip-a".to_vec());

    assert!(runtime.load_video_clip(player, &clip_b));
    worker.release(b"clip-a")?;

    let stale_published = wait_until(Duration::from_secs(2), || {
        runtime.video_player_current_frame_rgba(player).is_some()
    });
    assert!(
        !stale_published,
        "stale clip A was published into the replacement player"
    );
    let stale_snapshot = runtime
        .take_video_player_snapshot(player)
        .ok_or("missing snapshot after replacement")?;
    assert!(!stale_snapshot.is_prepared);
    assert!(!stale_snapshot.events.prepare_completed);

    assert!(runtime.prepare_video_player(player));
    assert_eq!(worker.await_entered()?, b"clip-b".to_vec());
    worker.release(b"clip-b")?;
    assert!(runtime.wait_video_player_prepared(player, Duration::from_secs(10)));
    let published = runtime
        .video_player_current_frame_rgba(player)
        .ok_or("replacement clip B was not published")?;
    assert_eq!(published, vec![0, 0, 255, 255]);
    let ready_snapshot = runtime
        .take_video_player_snapshot(player)
        .ok_or("missing snapshot after replacement prepare")?;
    assert!(ready_snapshot.is_prepared);
    assert!(ready_snapshot.events.prepare_completed);

    assert!(runtime.destroy_video_player(player));
    let _ = fs::remove_dir_all(&temp);
    Ok(())
}

#[test]
fn stale_video_prepare_worker_cannot_publish_into_stopped_player() -> TestResult {
    let temp = stale_worker_test_dir("stale_stopped")?;
    let clip_a = temp.join("clip_a.uvid");
    write_cooked_clip(&clip_a, b"clip-a")?;

    let worker = ControlledWorker::new();
    let mut runtime = Runtime::new()?;
    let player = runtime.create_video_player(EntityId::new(32));
    assert!(runtime.set_video_test_decode_hook(player, Some(worker.hook.clone())));
    assert!(runtime.load_video_clip(player, &clip_a));
    assert!(runtime.prepare_video_player(player));
    assert_eq!(worker.await_entered()?, b"clip-a".to_vec());

    assert!(runtime.stop_video_player(player));
    worker.release(b"clip-a")?;

    let stale_published = wait_until(Duration::from_secs(2), || {
        runtime.video_player_current_frame_rgba(player).is_some()
    });
    assert!(
        !stale_published,
        "stale clip A was published into the stopped player"
    );
    let stopped_snapshot = runtime
        .take_video_player_snapshot(player)
        .ok_or("missing snapshot after stop")?;
    assert!(!stopped_snapshot.is_prepared);
    assert!(!stopped_snapshot.is_playing);
    assert!(!stopped_snapshot.events.prepare_completed);

    assert!(runtime.destroy_video_player(player));
    let _ = fs::remove_dir_all(&temp);
    Ok(())
}

#[test]
fn a_destroyed_video_player_is_not_resurrected_by_a_late_decode_worker() -> TestResult {
    let temp = stale_worker_test_dir("stale_destroyed")?;
    let clip_a = temp.join("clip_a.uvid");
    write_cooked_clip(&clip_a, b"clip-a")?;

    let worker = ControlledWorker::new();
    let mut runtime = Runtime::new()?;
    let player = runtime.create_video_player(EntityId::new(33));
    assert!(runtime.set_video_test_decode_hook(player, Some(worker.hook.clone())));
    assert!(runtime.load_video_clip(player, &clip_a));
    assert!(runtime.prepare_video_player(player));
    assert_eq!(worker.await_entered()?, b"clip-a".to_vec());

    assert!(runtime.destroy_video_player(player));
    worker.release(b"clip-a")?;
    std::thread::sleep(Duration::from_millis(200));

    // The destroyed player left the runtime, and the late decode result does
    // not bring it back.
    assert!(runtime.video_player_current_frame_rgba(player).is_none());
    assert!(runtime.video_player_snapshot(player).is_none());
    assert!(runtime.take_video_player_snapshot(player).is_none());
    assert!(!runtime.destroy_video_player(player));
    let _ = fs::remove_dir_all(&temp);
    Ok(())
}

/// Two live players in two independent runtimes: a tick on one runtime must
/// advance only its own player and leave the other runtime's player, audio
/// world, and target entity alone.
#[test]
fn a_runtime_tick_advances_only_its_own_video_players() -> TestResult {
    const DELTA: f64 = 0.125;

    let temp = std::env::temp_dir().join(format!(
        "unitas_runtime_video_isolation_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp)?;
    let clip_path = temp.join("isolate.uvid");
    write_cooked_clip(&clip_path, b"isolate")?;

    let hook: VideoDecodeHook = Arc::new(|_cooked: &CookedVideo| Ok(pump_clip(30, 8)));

    let mut runtime_a = Runtime::new()?;
    let mut runtime_b = Runtime::new()?;
    let entity_a = EntityId::new(201);
    let entity_b = EntityId::new(202);

    let player_a = runtime_a.create_video_player(entity_a);
    let player_b = runtime_b.create_video_player(entity_b);
    for (runtime, player) in [(&mut runtime_a, player_a), (&mut runtime_b, player_b)] {
        assert!(runtime.set_video_test_decode_hook(player, Some(hook.clone())));
        assert!(runtime.load_video_clip(player, &clip_path));
        assert!(runtime.prepare_video_player(player));
        assert!(runtime.wait_video_player_prepared(player, Duration::from_secs(10)));
        assert!(runtime.play_video_player(player));
    }

    // The first tick initializes each runtime; the frame loop runs from the next.
    runtime_a.tick(0.0)?;
    runtime_b.tick(0.0)?;

    let before_b = runtime_b
        .video_player_snapshot(player_b)
        .ok_or("missing second player snapshot")?;
    let b_generation_before = runtime_b.sprite_texture_generation();
    let b_sprite_before = runtime_b.runtime_sprite_state(entity_b);
    // The second runtime's own player registers its audio source in its own
    // world, so isolation is proven by that world staying unchanged.
    let b_audio_source_before = runtime_b.audio().source(entity_b).is_some();
    let b_audio_state_before = runtime_b.audio().source_state(entity_b);
    let b_audio_time_before = runtime_b.audio().source_time(entity_b);

    runtime_a.tick(DELTA)?;

    let after_a = runtime_a
        .video_player_snapshot(player_a)
        .ok_or("missing first player snapshot")?;
    assert_eq!(
        after_a.current_frame, 1,
        "the ticking runtime must advance its own player by exactly one frame"
    );
    assert!((after_a.current_time - DELTA).abs() < 1e-9);

    let after_b = runtime_b
        .video_player_snapshot(player_b)
        .ok_or("missing second player snapshot")?;
    assert_eq!(
        after_b.current_frame, before_b.current_frame,
        "a tick must not advance another runtime's player"
    );
    assert_eq!(after_b.current_time, before_b.current_time);

    // The other runtime's audio world stays untouched.
    assert_eq!(
        runtime_b.audio().source(entity_b).is_some(),
        b_audio_source_before,
        "a tick must not add an audio source to another runtime's audio world"
    );
    assert_eq!(
        runtime_b.audio().source_state(entity_b),
        b_audio_state_before
    );
    assert_eq!(runtime_b.audio().source_time(entity_b), b_audio_time_before);
    assert!(
        runtime_a.audio().source(entity_b).is_none(),
        "a tick must not route another runtime's player into the ticking audio world"
    );

    // The other runtime's target entity stays untouched.
    assert_eq!(runtime_b.sprite_texture_generation(), b_generation_before);
    assert_eq!(runtime_b.runtime_sprite_state(entity_b), b_sprite_before);
    assert!(
        runtime_a.runtime_sprite_state(entity_b).is_none(),
        "a tick must not present another runtime's target entity"
    );

    let _ = fs::remove_dir_all(&temp);
    Ok(())
}

/// Destroying one runtime's player and its target leaves the other runtime's
/// player playing on its own runtime.
#[test]
fn destroying_one_runtime_player_leaves_the_other_runtime_player_playing() -> TestResult {
    const DELTA: f64 = 0.125;

    let temp = std::env::temp_dir().join(format!(
        "unitas_runtime_video_isolation_destroy_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp)?;
    let clip_path = temp.join("destroy.uvid");
    write_cooked_clip(&clip_path, b"destroy")?;

    let hook: VideoDecodeHook = Arc::new(|_cooked: &CookedVideo| Ok(pump_clip(30, 8)));

    let mut runtime_a = Runtime::new()?;
    let mut runtime_b = Runtime::new()?;
    // f9e1e01 draws a CameraFarPlane video player on the camera plane, so
    // each runtime needs a camera for its frame to land on.
    runtime_a.register_render_camera(Some(EntityId::new(210)));
    runtime_b.register_render_camera(Some(EntityId::new(214)));
    let entity_a = EntityId::new(211);
    let target_a = EntityId::new(212);
    let entity_b = EntityId::new(213);

    let player_a = runtime_a.create_video_player(entity_a);
    let player_b = runtime_b.create_video_player(entity_b);
    for (runtime, player) in [(&mut runtime_a, player_a), (&mut runtime_b, player_b)] {
        assert!(runtime.set_video_test_decode_hook(player, Some(hook.clone())));
        assert!(runtime.load_video_clip(player, &clip_path));
        assert!(runtime.prepare_video_player(player));
        assert!(runtime.wait_video_player_prepared(player, Duration::from_secs(10)));
        assert!(runtime.play_video_player(player));
    }
    assert!(runtime_a.set_video_player_target_entity(player_a, target_a));

    runtime_a.tick(0.0)?;
    runtime_b.tick(0.0)?;

    // The first runtime drops its player and the entity that player targeted.
    assert!(runtime_a.destroy_video_player(player_a));
    assert!(!runtime_a.destroy_video_player(player_a));

    // The second runtime keeps advancing its own player exactly once per tick.
    runtime_b.tick(DELTA)?;
    let after_b = runtime_b
        .video_player_snapshot(player_b)
        .ok_or("missing second player snapshot")?;
    assert_eq!(after_b.current_frame, 1);
    // f9e1e01 draws a CameraFarPlane video player on the camera plane instead
    // of a sprite, so the surviving player publishes its overlay.
    assert!(
        runtime_b.video_camera_plane_overlay(player_b).is_some(),
        "the surviving player publishes its camera plane overlay"
    );
    assert!(
        runtime_a.video_camera_plane_overlay(player_a).is_none(),
        "the destroyed player's camera plane overlay is gone"
    );

    // A tick on the runtime that lost its player still leaves the other
    // runtime's player alone.
    runtime_a.tick(DELTA)?;
    let after_b = runtime_b
        .video_player_snapshot(player_b)
        .ok_or("missing second player snapshot")?;
    assert_eq!(after_b.current_frame, 1);

    let _ = fs::remove_dir_all(&temp);
    Ok(())
}
