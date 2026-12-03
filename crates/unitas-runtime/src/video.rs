use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use unitas_asset::video_import::{CookedVideo, load_or_cook_video};
use unitas_audio::{AudioClip, AudioSourceState, AudioWorld};
use unitas_core::EntityId;
use unitas_render::image::{Image, Rgba8};

use crate::runtime::{Runtime, SceneCamera};
use crate::time::Instant;

#[cfg(not(target_arch = "wasm32"))]
use self::ffi::FfmpegApi;

static VIDEO_PLAYER_ID_SEQ: AtomicU64 = AtomicU64::new(1);
static VIDEO_GENERATION_SEQ: AtomicU64 = AtomicU64::new(1);
#[cfg(not(target_arch = "wasm32"))]
static VIDEO_TEMP_SEQ: AtomicU64 = AtomicU64::new(1);
static VIDEO_PLAYERS: OnceLock<Mutex<BTreeMap<u64, Arc<Mutex<VideoPlayerInternal>>>>> =
    OnceLock::new();
static VIDEO_RUNTIME_SEQ: AtomicU64 = AtomicU64::new(1);

thread_local! {
    // The runtime that last addressed this thread; the ABI creates players
    // without a runtime argument, so the owner comes from this context.
    static CURRENT_VIDEO_OWNER: Cell<u64> = const { Cell::new(0) };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoDecodeError {
    PlatformLimited(String),
    LibraryUnavailable(String),
    IoError(String),
    CorruptStream(String),
    UnsupportedCodec(String),
}

impl fmt::Display for VideoDecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlatformLimited(detail) => write!(formatter, "platform-limited video: {detail}"),
            Self::LibraryUnavailable(detail) => {
                write!(formatter, "FFmpeg libraries unavailable: {detail}")
            }
            Self::IoError(detail) => write!(formatter, "video I/O failed: {detail}"),
            Self::CorruptStream(detail) => write!(formatter, "corrupt video stream: {detail}"),
            Self::UnsupportedCodec(detail) => {
                write!(formatter, "unsupported video codec: {detail}")
            }
        }
    }
}

impl std::error::Error for VideoDecodeError {}

/// Decoded video frames with their dimensions and the optional decoded audio track.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) type DecodedVideoFrames = (Vec<Vec<u8>>, u32, u32, Option<DecodedAudioTrack>);

/// Decoded PCM audio track extracted from a video container.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedAudioTrack {
    pub channels: u16,
    pub sample_rate: u32,
    /// Interleaved `f32` samples.
    pub samples: Vec<f32>,
}

impl DecodedAudioTrack {
    pub fn duration_seconds(&self) -> f64 {
        if self.sample_rate > 0 {
            let frames = self.samples.len() as f64 / f64::from(self.channels.max(1));
            frames / f64::from(self.sample_rate)
        } else {
            0.0
        }
    }

    pub fn is_silent(&self) -> bool {
        self.samples.iter().all(|sample| sample.abs() < 1e-6)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedVideoClip {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub duration_micros: u64,
    pub frames_rgba: Vec<Vec<u8>>,
    pub audio: Option<DecodedAudioTrack>,
}

impl DecodedVideoClip {
    pub fn frame_count(&self) -> u64 {
        self.frames_rgba.len() as u64
    }

    pub fn frame_rate(&self) -> f64 {
        if self.fps_den == 0 {
            0.0
        } else {
            f64::from(self.fps_num) / f64::from(self.fps_den)
        }
    }

    pub fn duration_seconds(&self) -> f64 {
        if self.duration_micros > 0 {
            self.duration_micros as f64 / 1_000_000.0
        } else {
            let rate = self.frame_rate();
            if rate > 0.0 {
                self.frames_rgba.len() as f64 / rate
            } else {
                0.0
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoEvents {
    pub prepare_completed: bool,
    pub started: bool,
    pub frame_ready: bool,
    pub loop_point_reached: bool,
    pub seek_completed: bool,
    pub error_received: bool,
}

impl VideoEvents {
    pub fn to_bits(self) -> u32 {
        let mut bits = 0u32;
        if self.prepare_completed {
            bits |= 1 << 0;
        }
        if self.started {
            bits |= 1 << 1;
        }
        if self.frame_ready {
            bits |= 1 << 2;
        }
        if self.loop_point_reached {
            bits |= 1 << 3;
        }
        if self.seek_completed {
            bits |= 1 << 4;
        }
        if self.error_received {
            bits |= 1 << 5;
        }
        bits
    }

    pub fn from_bits(bits: u32) -> Self {
        Self {
            prepare_completed: (bits & (1 << 0)) != 0,
            started: (bits & (1 << 1)) != 0,
            frame_ready: (bits & (1 << 2)) != 0,
            loop_point_reached: (bits & (1 << 3)) != 0,
            seek_completed: (bits & (1 << 4)) != 0,
            error_received: (bits & (1 << 5)) != 0,
        }
    }
}

/// Where decoded video audio is routed, mirroring Unity's VideoAudioOutputMode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoAudioOutputMode {
    /// Decode and play the audio track (the default).
    #[default]
    AudioSource,
    /// Keep playback silent.
    None,
}

impl VideoAudioOutputMode {
    pub fn to_bits(self) -> u32 {
        match self {
            Self::AudioSource => 1,
            Self::None => 0,
        }
    }

    pub fn from_bits(bits: u32) -> Self {
        if bits == 0 {
            Self::None
        } else {
            Self::AudioSource
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VideoPlayerSnapshot {
    pub width: u32,
    pub height: u32,
    pub frame_count: u64,
    pub frame_rate: f64,
    pub length_seconds: f64,
    pub current_frame: i64,
    pub current_time: f64,
    pub playback_speed: f32,
    pub is_prepared: bool,
    pub is_playing: bool,
    pub is_paused: bool,
    pub is_looping: bool,
    pub send_frame_ready_events: bool,
    pub volume: f32,
    pub muted: bool,
    pub audio_output_mode: VideoAudioOutputMode,
    pub has_audio_track: bool,
    pub events: VideoEvents,
    pub last_error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoPlayerState {
    Idle,
    Preparing,
    Prepared,
    Playing,
    Paused,
    Stopped,
    Failed,
}

/// The camera-plane overlay a `CameraFarPlane` video player draws: the
/// decoded frame as a textured quad in front of the active camera, sized to
/// the camera frame.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoCameraPlaneOverlay {
    /// The entity the video player draws the frame for.
    pub entity: EntityId,
    /// The decoded frame the quad shows.
    pub texture: Arc<Image>,
    /// The width and height of the quad in world units, sized to the camera
    /// frame at the overlay distance.
    pub size: [f32; 2],
    /// How far in front of the camera the quad sits, in world units.
    pub distance: f32,
    /// The camera the quad was sized for.
    pub camera: Option<EntityId>,
}

enum WorkerStatus {
    Idle {
        generation: u64,
    },
    Decoding {
        generation: u64,
    },
    Ready {
        generation: u64,
        clip: Arc<DecodedVideoClip>,
    },
    Failed {
        generation: u64,
        message: String,
    },
}

impl WorkerStatus {
    fn generation(&self) -> u64 {
        match self {
            WorkerStatus::Idle { generation }
            | WorkerStatus::Decoding { generation }
            | WorkerStatus::Ready { generation, .. }
            | WorkerStatus::Failed { generation, .. } => *generation,
        }
    }
}

struct VideoPlayerInternal {
    owner_entity: EntityId,
    owner_runtime: u64,
    target_entity: EntityId,
    clip_path: Option<PathBuf>,
    cooked: Option<CookedVideo>,
    decoded: Option<Arc<DecodedVideoClip>>,
    worker_state: Arc<Mutex<WorkerStatus>>,
    generation: u64,
    alive: bool,
    test_decode_hook: Option<VideoDecodeHook>,
    state: VideoPlayerState,
    current_time: f64,
    current_frame: i64,
    presented_frame: i64,
    playback_speed: f32,
    is_looping: bool,
    play_when_prepared: bool,
    send_frame_ready_events: bool,
    volume: f32,
    muted: bool,
    audio_output_mode: VideoAudioOutputMode,
    audio_clip_id: Option<u64>,
    audio_attached: bool,
    pending_events: VideoEvents,
    last_error: Option<String>,
    camera_plane_overlay: Option<VideoCameraPlaneOverlay>,
}

fn video_players_map() -> &'static Mutex<BTreeMap<u64, Arc<Mutex<VideoPlayerInternal>>>> {
    VIDEO_PLAYERS.get_or_init(|| Mutex::new(BTreeMap::new()))
}

pub(crate) fn next_video_runtime_owner() -> u64 {
    VIDEO_RUNTIME_SEQ.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn set_current_video_owner(owner: u64) {
    CURRENT_VIDEO_OWNER.set(owner);
}

fn current_video_owner() -> u64 {
    CURRENT_VIDEO_OWNER.get()
}

fn new_video_player_internal(owner_entity: EntityId, owner_runtime: u64) -> VideoPlayerInternal {
    VideoPlayerInternal {
        owner_entity,
        owner_runtime,
        target_entity: owner_entity,
        clip_path: None,
        cooked: None,
        decoded: None,
        worker_state: Arc::new(Mutex::new(WorkerStatus::Idle { generation: 0 })),
        generation: 0,
        alive: true,
        test_decode_hook: None,
        state: VideoPlayerState::Idle,
        current_time: 0.0,
        current_frame: -1,
        presented_frame: -1,
        playback_speed: 1.0,
        is_looping: false,
        play_when_prepared: false,
        send_frame_ready_events: false,
        volume: 1.0,
        muted: false,
        audio_output_mode: VideoAudioOutputMode::AudioSource,
        audio_clip_id: None,
        audio_attached: false,
        pending_events: VideoEvents::default(),
        last_error: None,
        camera_plane_overlay: None,
    }
}

pub type VideoDecodeHook =
    Arc<dyn Fn(&CookedVideo) -> Result<DecodedVideoClip, VideoDecodeError> + Send + Sync>;

fn next_video_generation() -> u64 {
    VIDEO_GENERATION_SEQ.fetch_add(1, Ordering::Relaxed)
}

fn invalidate_video_preparation(player: &mut VideoPlayerInternal) {
    player.generation = next_video_generation();
    let generation = player.generation;
    if let Ok(mut ws) = player.worker_state.lock() {
        *ws = WorkerStatus::Idle { generation };
    }
}

fn retire_video_player(player_id: u64) {
    let Some(player_arc) = get_player_arc(player_id) else {
        return;
    };
    let Ok(mut player) = player_arc.lock() else {
        return;
    };
    player.alive = false;
    invalidate_video_preparation(&mut player);
}

fn spawn_prepare_worker(
    cooked: CookedVideo,
    generation: u64,
    worker_state: Arc<Mutex<WorkerStatus>>,
    hook: Option<VideoDecodeHook>,
) {
    std::thread::spawn(move || {
        let decoded = match hook {
            Some(hook) => hook(&cooked),
            None => decode_cooked_video(&cooked),
        };
        let Ok(mut ws) = worker_state.lock() else {
            return;
        };
        if ws.generation() > generation {
            return;
        }
        match decoded {
            Ok(clip) => {
                *ws = WorkerStatus::Ready {
                    generation,
                    clip: Arc::new(clip),
                }
            }
            Err(err) => {
                *ws = WorkerStatus::Failed {
                    generation,
                    message: err.to_string(),
                }
            }
        }
    });
}

#[cfg(target_arch = "wasm32")]
pub fn ffmpeg_libraries_available() -> bool {
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub fn ffmpeg_libraries_available() -> bool {
    FfmpegApi::get().is_ok()
}

#[cfg(target_arch = "wasm32")]
pub fn decode_cooked_video(_cooked: &CookedVideo) -> Result<DecodedVideoClip, VideoDecodeError> {
    Err(VideoDecodeError::PlatformLimited(
        "FFmpeg dynamic decoding is not available on wasm32".to_string(),
    ))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn decode_cooked_video(cooked: &CookedVideo) -> Result<DecodedVideoClip, VideoDecodeError> {
    let api = FfmpegApi::get()?;
    let seq = VIDEO_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_path = std::env::temp_dir().join(format!(
        "unitas_video_decode_{}_{seq}.{}",
        std::process::id(),
        cooked.container.as_str()
    ));
    fs::write(&temp_path, &cooked.payload)
        .map_err(|err| VideoDecodeError::IoError(err.to_string()))?;
    let result = api.decode_container_file(&temp_path, cooked);
    let _ = fs::remove_file(&temp_path);
    result
}

impl Runtime {
    pub fn create_video_player(&mut self, entity: EntityId) -> u64 {
        let player_id = VIDEO_PLAYER_ID_SEQ.fetch_add(1, Ordering::Relaxed);
        let internal = new_video_player_internal(entity, self.video_owner);
        if let Ok(mut map) = video_players_map().lock() {
            map.insert(player_id, Arc::new(Mutex::new(internal)));
        }
        player_id
    }

    pub fn destroy_video_player(&mut self, player_id: u64) -> bool {
        let owner = get_player_arc(player_id)
            .and_then(|player_arc| player_arc.lock().ok().map(|player| player.owner_entity));
        retire_video_player(player_id);
        let Ok(mut map) = video_players_map().lock() else {
            return false;
        };
        let removed = map.remove(&player_id).is_some();
        if removed && let Some(owner) = owner {
            self.audio.stop(owner);
        }
        removed
    }

    pub fn load_video_clip(&mut self, player_id: u64, path: &Path) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        let cooked = load_or_cook_video(path);
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        player.clip_path = Some(path.to_path_buf());
        player.decoded = None;
        player.current_time = 0.0;
        player.current_frame = -1;
        player.presented_frame = -1;
        player.audio_clip_id = None;
        player.audio_attached = false;
        self.audio.stop(player.owner_entity);
        invalidate_video_preparation(&mut player);
        if let Some(cooked_clip) = cooked {
            player.cooked = Some(cooked_clip);
            player.state = VideoPlayerState::Idle;
            player.last_error = None;
            true
        } else {
            let msg = format!("failed to load or cook video clip '{}'", path.display());
            player.cooked = None;
            player.state = VideoPlayerState::Failed;
            player.pending_events.error_received = true;
            player.last_error = Some(msg.clone());
            self.record_video_diagnostic(player.owner_entity, msg);
            false
        }
    }

    pub fn prepare_video_player(&mut self, player_id: u64) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        if player.decoded.is_some() {
            player.pending_events.prepare_completed = true;
            return true;
        }
        let Some(cooked) = player.cooked.clone() else {
            let msg = "cannot prepare VideoPlayer without a valid video clip".to_string();
            player.state = VideoPlayerState::Failed;
            player.pending_events.error_received = true;
            player.last_error = Some(msg.clone());
            self.record_video_diagnostic(player.owner_entity, msg);
            return false;
        };
        player.state = VideoPlayerState::Preparing;
        invalidate_video_preparation(&mut player);
        let generation = player.generation;
        let hook = player.test_decode_hook.clone();
        let worker_state = Arc::clone(&player.worker_state);
        if let Ok(mut ws) = worker_state.lock() {
            *ws = WorkerStatus::Decoding { generation };
        }
        spawn_prepare_worker(cooked, generation, worker_state, hook);
        true
    }

    pub fn set_video_test_decode_hook(
        &mut self,
        player_id: u64,
        hook: Option<VideoDecodeHook>,
    ) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        player.test_decode_hook = hook;
        true
    }

    pub fn wait_video_player_prepared(&mut self, player_id: u64, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            let _ = self.advance_video_player(player_id, 0.0);
            if let Some(snap) = self.video_player_snapshot(player_id) {
                if snap.is_prepared {
                    return true;
                }
                if snap.last_error.is_some() {
                    return false;
                }
            } else {
                return false;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn play_video_player(&mut self, player_id: u64) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        let needs_prepare = {
            let Ok(mut player) = player_arc.lock() else {
                return false;
            };
            sync_worker_into_player(&mut player);
            if player.decoded.is_some() {
                player.state = VideoPlayerState::Playing;
                player.pending_events.started = true;
                if player.current_frame < 0 {
                    player.current_frame = 0;
                    player.current_time = 0.0;
                }
                false
            } else {
                player.play_when_prepared = true;
                !matches!(player.state, VideoPlayerState::Preparing)
            }
        };
        if needs_prepare && !self.prepare_video_player(player_id) {
            return false;
        }
        self.sync_video_player_audio(player_id);
        self.present_current_video_frame(player_id);
        true
    }

    pub fn pause_video_player(&mut self, player_id: u64) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        {
            let Ok(mut player) = player_arc.lock() else {
                return false;
            };
            player.play_when_prepared = false;
            if player.state == VideoPlayerState::Playing {
                player.state = VideoPlayerState::Paused;
            }
        }
        self.sync_video_player_audio(player_id);
        true
    }

    pub fn stop_video_player(&mut self, player_id: u64) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        player.play_when_prepared = false;
        player.state = VideoPlayerState::Stopped;
        player.decoded = None;
        player.current_time = 0.0;
        player.current_frame = -1;
        player.presented_frame = -1;
        player.audio_attached = false;
        self.audio.stop(player.owner_entity);
        invalidate_video_preparation(&mut player);
        true
    }

    pub fn step_forward_video_player(&mut self, player_id: u64) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        {
            let Ok(mut player) = player_arc.lock() else {
                return false;
            };
            sync_worker_into_player(&mut player);
            let Some(decoded) = player.decoded.as_ref() else {
                return false;
            };
            let total = decoded.frames_rgba.len() as i64;
            if total <= 0 {
                return false;
            }
            let rate = decoded.frame_rate().max(1.0);
            let next_frame = (player.current_frame + 1).clamp(0, total - 1);
            player.current_frame = next_frame;
            player.current_time = next_frame as f64 / rate;
            if player.state == VideoPlayerState::Playing {
                player.state = VideoPlayerState::Paused;
            }
            if player.send_frame_ready_events {
                player.pending_events.frame_ready = true;
            }
        }
        self.sync_video_player_audio(player_id);
        self.present_current_video_frame(player_id);
        true
    }

    pub fn set_video_player_time(&mut self, player_id: u64, seconds: f64) -> bool {
        if !seconds.is_finite() || seconds < 0.0 {
            return false;
        }
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        {
            let Ok(mut player) = player_arc.lock() else {
                return false;
            };
            sync_worker_into_player(&mut player);
            player.current_time = seconds;
            if let Some(decoded) = player.decoded.as_ref() {
                let total = decoded.frames_rgba.len() as i64;
                let rate = decoded.frame_rate().max(1.0);
                if total > 0 {
                    let idx = ((seconds * rate).floor() as i64).clamp(0, total - 1);
                    player.current_frame = idx;
                }
            }
            player.pending_events.seek_completed = true;
            if player.send_frame_ready_events {
                player.pending_events.frame_ready = true;
            }
        }
        self.sync_video_player_audio(player_id);
        self.present_current_video_frame(player_id);
        true
    }

    pub fn set_video_player_frame(&mut self, player_id: u64, frame_index: i64) -> bool {
        if frame_index < 0 {
            return false;
        }
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        {
            let Ok(mut player) = player_arc.lock() else {
                return false;
            };
            sync_worker_into_player(&mut player);
            let frame_info = player.decoded.as_ref().map(|decoded| {
                (
                    decoded.frames_rgba.len() as i64,
                    decoded.frame_rate().max(1.0),
                )
            });
            if let Some((total, rate)) = frame_info {
                if total == 0 {
                    return false;
                }
                let clamped = frame_index.clamp(0, total - 1);
                player.current_frame = clamped;
                player.current_time = clamped as f64 / rate;
            } else {
                player.current_frame = frame_index;
            }
            player.pending_events.seek_completed = true;
            if player.send_frame_ready_events {
                player.pending_events.frame_ready = true;
            }
        }
        self.sync_video_player_audio(player_id);
        self.present_current_video_frame(player_id);
        true
    }

    pub fn set_video_player_looping(&mut self, player_id: u64, looping: bool) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        {
            let Ok(mut player) = player_arc.lock() else {
                return false;
            };
            player.is_looping = looping;
        }
        self.sync_video_player_audio(player_id);
        true
    }

    pub fn set_video_player_playback_speed(&mut self, player_id: u64, speed: f32) -> bool {
        if !speed.is_finite() || speed < 0.0 {
            return false;
        }
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        player.playback_speed = speed;
        drop(player);
        self.sync_video_player_audio(player_id);
        true
    }

    pub fn set_video_player_send_frame_ready_events(
        &mut self,
        player_id: u64,
        enabled: bool,
    ) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        player.send_frame_ready_events = enabled;
        true
    }

    pub fn set_video_player_target_entity(&mut self, player_id: u64, target: EntityId) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        {
            let Ok(mut player) = player_arc.lock() else {
                return false;
            };
            player.target_entity = target;
            player.presented_frame = -1;
        }
        self.present_current_video_frame(player_id);
        true
    }

    pub(crate) fn advance_all_video_players(&mut self, delta_seconds: f64) {
        let ids: Vec<u64> = video_players_map()
            .lock()
            .map(|map| map.keys().copied().collect())
            .unwrap_or_default();
        for id in ids {
            if video_player_owner(id) != Some(self.video_owner) {
                continue;
            }
            let _ = self.advance_video_player(id, delta_seconds);
        }
    }

    pub fn advance_video_player(&mut self, player_id: u64, delta_seconds: f64) -> bool {
        if !delta_seconds.is_finite() || delta_seconds < 0.0 {
            return false;
        }
        if get_player_arc(player_id).is_none() {
            return false;
        }
        if let Some((entity, msg)) = self.sync_video_player_audio(player_id) {
            self.record_video_diagnostic(entity, msg);
        }
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        {
            let Ok(mut player) = player_arc.lock() else {
                return false;
            };
            if player.state == VideoPlayerState::Playing
                && let Some(decoded) = player.decoded.clone()
            {
                let clock = audio_master_clock(&player, &decoded).then(|| VideoAudioClock {
                    time: self.audio.source_time(player.owner_entity),
                    completed: self.audio.source_state(player.owner_entity)
                        == AudioSourceState::Completed,
                });
                advance_playing_state(&mut player, &decoded, delta_seconds, clock);
            }
        }
        self.present_current_video_frame(player_id);
        true
    }

    pub fn video_player_snapshot(&self, player_id: u64) -> Option<VideoPlayerSnapshot> {
        let player_arc = get_player_arc(player_id)?;
        let mut player = player_arc.lock().ok()?;
        let _ = sync_worker_into_player(&mut player);
        Some(snapshot_from_player(&player))
    }

    pub fn take_video_player_snapshot(&mut self, player_id: u64) -> Option<VideoPlayerSnapshot> {
        let player_arc = get_player_arc(player_id)?;
        if let Some((entity, msg)) = self.sync_video_player_audio(player_id) {
            self.record_video_diagnostic(entity, msg);
        }
        let mut player = player_arc.lock().ok()?;
        let snap = snapshot_from_player(&player);
        player.pending_events = VideoEvents::default();
        Some(snap)
    }

    /// Sets the direct-audio volume (0..=1) applied to the decoded audio track.
    pub fn set_video_player_volume(&mut self, player_id: u64, volume: f32) -> bool {
        if !volume.is_finite() || volume < 0.0 {
            return false;
        }
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        player.volume = volume.min(1.0);
        self.audio.set_volume(player.owner_entity, player.volume);
        true
    }

    /// Sets whether the decoded audio track is muted.
    pub fn set_video_player_mute(&mut self, player_id: u64, mute: bool) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        player.muted = mute;
        self.audio.set_mute(player.owner_entity, mute);
        true
    }

    /// Selects where decoded audio is routed: the entity's audio source, or nowhere.
    pub fn set_video_player_audio_output_mode(
        &mut self,
        player_id: u64,
        mode: VideoAudioOutputMode,
    ) -> bool {
        let Some(player_arc) = get_player_arc(player_id) else {
            return false;
        };
        {
            let Ok(mut player) = player_arc.lock() else {
                return false;
            };
            player.audio_output_mode = mode;
        }
        self.sync_video_player_audio(player_id);
        true
    }

    /// Adopts a finished decode worker, registers decoded audio on the player's
    /// entity, and mirrors playback state into the mixer.
    fn sync_video_player_audio(&mut self, player_id: u64) -> Option<(EntityId, String)> {
        let mut sink = WorldAudioSink {
            world: &mut self.audio,
        };
        sync_video_player_audio_with(&mut sink, player_id)
    }

    fn record_video_diagnostic(&mut self, entity: EntityId, message: String) {
        if let Some(index) = self.active_scene
            && let Some(scene) = self.scenes.get_mut(index)
        {
            if !scene
                .diagnostics
                .iter()
                .any(|(id, text)| *id == entity && *text == message)
            {
                scene.diagnostics.push((entity, message));
            }
            return;
        }
        if !self
            .extra_diagnostics
            .iter()
            .any(|(id, text)| *id == entity && *text == message)
        {
            self.extra_diagnostics.push((entity, message));
        }
    }

    pub fn video_player_current_frame_rgba(&self, player_id: u64) -> Option<Vec<u8>> {
        let player_arc = get_player_arc(player_id)?;
        let mut player = player_arc.lock().ok()?;
        let _ = sync_worker_into_player(&mut player);
        let decoded = player.decoded.as_ref()?;
        let idx = usize::try_from(player.current_frame.max(0)).ok()?;
        decoded.frames_rgba.get(idx).cloned()
    }

    fn present_current_video_frame(&mut self, player_id: u64) {
        let Some(player_arc) = get_player_arc(player_id) else {
            return;
        };
        let frame_to_present = {
            let Ok(mut player) = player_arc.lock() else {
                return;
            };
            let Some(decoded) = player.decoded.as_ref() else {
                return;
            };
            if player.target_entity.as_u64() == 0 || player.current_frame < 0 {
                return;
            }
            if player.presented_frame == player.current_frame {
                return;
            }
            let Ok(idx) = usize::try_from(player.current_frame) else {
                return;
            };
            let Some(rgba) = decoded.frames_rgba.get(idx).cloned() else {
                return;
            };
            let width = decoded.width;
            let height = decoded.height;
            player.presented_frame = player.current_frame;
            Some((player.target_entity, width, height, rgba))
        };
        let Some((target_entity, width, height, rgba)) = frame_to_present else {
            return;
        };
        // A target that draws with a scene renderer takes the frame as the
        // albedo of its material; any other target draws it on the camera
        // plane, the way a CameraFarPlane video player does, and keeps the
        // sprite fallback.
        if self.has_render_renderer(target_entity) {
            let image = Image::from_rgba8(Rgba8 {
                width,
                height,
                pixels: rgba,
            });
            if !self.set_scene_renderer_albedo(target_entity, image) {
                let name = self
                    .entity_name(target_entity)
                    .unwrap_or("unnamed")
                    .to_string();
                let message = format!(
                    "VideoPlayer material override target '{}' (entity {}) has no material for the decoded frame",
                    name,
                    target_entity.as_u64()
                );
                self.record_video_diagnostic(target_entity, message);
            }
            return;
        }
        if let Some(camera) = self.scene_camera() {
            let overlay =
                self.camera_plane_overlay(camera, target_entity, width, height, rgba.clone());
            self.set_video_camera_plane_overlay(player_id, overlay);
        }
        let _ = self.set_runtime_sprite_pixels(target_entity, width, height, rgba);
    }

    /// The camera-plane overlay a `CameraFarPlane` video player draws: the
    /// decoded frame as a quad in front of the given camera, sized to the
    /// camera frame.
    fn camera_plane_overlay(
        &self,
        camera: SceneCamera,
        entity: EntityId,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> VideoCameraPlaneOverlay {
        let params = camera.params;
        let [screen_width, screen_height] = self.ui_screen_size();
        let aspect = if screen_height > 0.0 {
            screen_width / screen_height
        } else {
            1.0
        };
        let distance = params.far_clip_plane.max(params.near_clip_plane);
        let frame_height = if params.orthographic {
            2.0 * params.orthographic_size.max(0.001)
        } else {
            2.0 * distance * (params.field_of_view.max(1.0) * 0.5).to_radians().tan()
        };
        VideoCameraPlaneOverlay {
            entity,
            texture: Arc::new(Image::from_rgba8(Rgba8 {
                width,
                height,
                pixels: rgba,
            })),
            size: [frame_height * aspect, frame_height],
            distance,
            camera: camera.entity,
        }
    }

    /// Publishes the camera-plane overlay the player draws.
    fn set_video_camera_plane_overlay(&mut self, player_id: u64, overlay: VideoCameraPlaneOverlay) {
        let Some(player_arc) = get_player_arc(player_id) else {
            return;
        };
        let Ok(mut player) = player_arc.lock() else {
            return;
        };
        player.camera_plane_overlay = Some(overlay);
    }

    /// The camera-plane overlay the player draws, when the video draws on the
    /// camera plane.
    pub fn video_camera_plane_overlay(&self, player_id: u64) -> Option<VideoCameraPlaneOverlay> {
        let player_arc = get_player_arc(player_id)?;
        let player = player_arc.lock().ok()?;
        player.camera_plane_overlay.clone()
    }

    /// The camera-plane overlays the live video players draw, so a staging
    /// seam can place every overlay in front of the camera it draws with.
    pub fn video_camera_plane_overlays(&self) -> Vec<VideoCameraPlaneOverlay> {
        let Ok(map) = video_players_map().lock() else {
            return Vec::new();
        };
        let mut overlays = Vec::new();
        for player_arc in map.values() {
            let Ok(player) = player_arc.lock() else {
                continue;
            };
            if !player.alive {
                continue;
            }
            if let Some(overlay) = &player.camera_plane_overlay {
                overlays.push(overlay.clone());
            }
        }
        overlays
    }
}

fn get_player_arc(player_id: u64) -> Option<Arc<Mutex<VideoPlayerInternal>>> {
    let map = video_players_map().lock().ok()?;
    map.get(&player_id).cloned()
}

fn video_player_owner(player_id: u64) -> Option<u64> {
    let player_arc = get_player_arc(player_id)?;
    let player = player_arc.lock().ok()?;
    Some(player.owner_runtime)
}

fn sync_worker_into_player(player: &mut VideoPlayerInternal) -> Option<String> {
    if player.decoded.is_some() {
        return None;
    }
    if !player.alive {
        return None;
    }
    let current_generation = player.generation;
    let taken = {
        let Ok(mut ws) = player.worker_state.lock() else {
            return None;
        };
        match &*ws {
            WorkerStatus::Ready { generation, clip } => {
                if *generation == current_generation {
                    Some(Ok(Arc::clone(clip)))
                } else {
                    None
                }
            }
            WorkerStatus::Failed {
                generation,
                message,
            } => {
                if *generation == current_generation {
                    let cloned = message.clone();
                    let failed_generation = *generation;
                    *ws = WorkerStatus::Idle {
                        generation: failed_generation,
                    };
                    Some(Err(cloned))
                } else {
                    None
                }
            }
            _ => None,
        }
    }?;
    match taken {
        Ok(clip) => {
            player.decoded = Some(clip);
            player.pending_events.prepare_completed = true;
            if player.current_frame < 0 {
                player.current_frame = 0;
                player.current_time = 0.0;
            }
            if player.send_frame_ready_events {
                player.pending_events.frame_ready = true;
            }
            if player.play_when_prepared {
                player.play_when_prepared = false;
                player.state = VideoPlayerState::Playing;
                player.pending_events.started = true;
            } else {
                player.state = VideoPlayerState::Prepared;
            }
            None
        }
        Err(err_msg) => {
            player.state = VideoPlayerState::Failed;
            player.pending_events.error_received = true;
            player.last_error = Some(err_msg.clone());
            Some(err_msg)
        }
    }
}

/// The mixer's idea of where the video's audio source currently is.
#[derive(Clone, Copy, Debug)]
struct VideoAudioClock {
    time: f64,
    completed: bool,
}

/// True when an audio track is decoded, routed to the audio source, and
/// registered — then the mixer clock drives frame selection.
fn audio_master_clock(player: &VideoPlayerInternal, decoded: &DecodedVideoClip) -> bool {
    decoded.audio.is_some()
        && player.audio_output_mode == VideoAudioOutputMode::AudioSource
        && player.audio_clip_id.is_some()
}

fn advance_playing_state(
    player: &mut VideoPlayerInternal,
    decoded: &DecodedVideoClip,
    delta_seconds: f64,
    audio_clock: Option<VideoAudioClock>,
) {
    let total_frames = decoded.frames_rgba.len();
    if total_frames == 0 {
        return;
    }
    let rate = decoded.frame_rate().max(1.0);
    let duration = (total_frames as f64) / rate;
    if let Some(clock) = audio_clock {
        advance_from_audio_clock(player, total_frames, rate, duration, clock);
        return;
    }
    let scaled_delta = delta_seconds * f64::from(player.playback_speed);
    if scaled_delta <= 0.0 {
        return;
    }
    let prev_frame = player.current_frame;
    let mut new_time = player.current_time + scaled_delta;
    if duration > 0.0 && new_time >= duration {
        player.pending_events.loop_point_reached = true;
        if player.is_looping {
            new_time %= duration;
        } else {
            new_time = duration;
            player.state = VideoPlayerState::Paused;
        }
    }
    player.current_time = new_time;
    let computed_frame = ((new_time * rate).floor() as i64).clamp(0, (total_frames - 1) as i64);
    player.current_frame = computed_frame;
    if player.send_frame_ready_events && computed_frame != prev_frame {
        player.pending_events.frame_ready = true;
    }
}

/// Frame selection driven by the mixer clock: the video position follows the audio
/// source time, dropping frames the audio clock skips and repeating the current
/// frame while the audio clock catches up.
fn advance_from_audio_clock(
    player: &mut VideoPlayerInternal,
    total_frames: usize,
    rate: f64,
    duration: f64,
    clock: VideoAudioClock,
) {
    let prev_frame = player.current_frame;
    if clock.completed {
        player.current_time = duration;
        player.current_frame = (total_frames - 1) as i64;
        player.state = VideoPlayerState::Paused;
        player.pending_events.loop_point_reached = true;
        if player.send_frame_ready_events && player.current_frame != prev_frame {
            player.pending_events.frame_ready = true;
        }
        return;
    }
    let audio_time = clock.time;
    // The audio clock jumped backwards: the mixer looped the track.
    let wrapped = audio_time + 0.25 < player.current_time;
    if wrapped {
        player.pending_events.loop_point_reached = true;
    }
    player.current_time = audio_time;
    let computed_frame = ((audio_time * rate).floor() as i64).clamp(0, (total_frames - 1) as i64);
    if wrapped || computed_frame > player.current_frame {
        player.current_frame = computed_frame;
    }
    if player.send_frame_ready_events && player.current_frame != prev_frame {
        player.pending_events.frame_ready = true;
    }
}

fn snapshot_from_player(player: &VideoPlayerInternal) -> VideoPlayerSnapshot {
    let (width, height, frame_count, frame_rate, length_seconds) =
        if let Some(decoded) = player.decoded.as_ref() {
            (
                decoded.width,
                decoded.height,
                decoded.frame_count(),
                decoded.frame_rate(),
                decoded.duration_seconds(),
            )
        } else if let Some(cooked) = player.cooked.as_ref() {
            (
                cooked.width,
                cooked.height,
                cooked.frame_count,
                cooked.frame_rate(),
                cooked.duration_seconds(),
            )
        } else {
            (0, 0, 0, 0.0, 0.0)
        };
    VideoPlayerSnapshot {
        width,
        height,
        frame_count,
        frame_rate,
        length_seconds,
        current_frame: player.current_frame,
        current_time: player.current_time,
        playback_speed: player.playback_speed,
        is_prepared: player.decoded.is_some(),
        is_playing: player.state == VideoPlayerState::Playing,
        is_paused: player.state == VideoPlayerState::Paused,
        is_looping: player.is_looping,
        send_frame_ready_events: player.send_frame_ready_events,
        volume: player.volume,
        muted: player.muted,
        audio_output_mode: player.audio_output_mode,
        has_audio_track: player
            .decoded
            .as_ref()
            .is_some_and(|clip| clip.audio.is_some()),
        events: player.pending_events,
        last_error: player.last_error.clone(),
    }
}

/// Operations the video player needs on the mixer, so the sync logic can run both
/// against the embedded `AudioWorld` (Runtime API) and through the exported audio
/// FFI (ABI layer, which has no direct runtime access).
trait VideoAudioSink {
    fn register_clip(&mut self, track: &DecodedAudioTrack) -> u64;
    fn attach_clip(&mut self, owner: EntityId, clip_id: u64);
    fn set_controls(
        &mut self,
        owner: EntityId,
        volume: f32,
        muted: bool,
        looping: bool,
        pitch: f32,
    );
    fn source_state(&self, owner: EntityId) -> AudioSourceState;
    fn source_time(&self, owner: EntityId) -> f64;
    fn play(&mut self, owner: EntityId);
    fn pause(&mut self, owner: EntityId);
    fn stop(&mut self, owner: EntityId);
    fn seek(&mut self, owner: EntityId, time: f64);
}

struct WorldAudioSink<'a> {
    world: &'a mut AudioWorld,
}

impl VideoAudioSink for WorldAudioSink<'_> {
    fn register_clip(&mut self, track: &DecodedAudioTrack) -> u64 {
        self.world.register_clip(AudioClip::new(
            track.channels,
            track.sample_rate,
            track.samples.clone(),
        ))
    }

    fn attach_clip(&mut self, owner: EntityId, clip_id: u64) {
        self.world.ensure_source(owner);
        self.world.set_source_clip(owner, Some(clip_id));
    }

    fn set_controls(
        &mut self,
        owner: EntityId,
        volume: f32,
        muted: bool,
        looping: bool,
        pitch: f32,
    ) {
        self.world.set_volume(owner, volume);
        self.world.set_mute(owner, muted);
        self.world.set_looping(owner, looping);
        self.world.set_pitch(owner, pitch);
    }

    fn source_state(&self, owner: EntityId) -> AudioSourceState {
        self.world.source_state(owner)
    }

    fn source_time(&self, owner: EntityId) -> f64 {
        self.world.source_time(owner)
    }

    fn play(&mut self, owner: EntityId) {
        self.world.play(owner, false);
    }

    fn pause(&mut self, owner: EntityId) {
        self.world.pause(owner);
    }

    fn stop(&mut self, owner: EntityId) {
        self.world.stop(owner);
    }

    fn seek(&mut self, owner: EntityId, time: f64) {
        self.world.set_source_time(owner, time);
    }
}

/// Routes mixer operations through the exported audio FFI so the ABI layer can
/// reach the runtime that owns the mixer without private registry access.
struct AbiAudioSink {
    handle: u64,
}

impl VideoAudioSink for AbiAudioSink {
    fn register_clip(&mut self, track: &DecodedAudioTrack) -> u64 {
        let channels = u32::from(track.channels.max(1));
        // The register-samples ABI accepts mono and stereo clips.
        if channels != 1 && channels != 2 {
            return 0;
        }
        let frames = (track.samples.len() as u64) / u64::from(channels);
        let Some(byte_len) = track.samples.len().checked_mul(4) else {
            return 0;
        };
        let ptr = crate::unitas_runtime_path_buffer(self.handle, byte_len as u64);
        if ptr == 0 {
            return 0;
        }
        let mut bytes = Vec::with_capacity(byte_len);
        for sample in &track.samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        if crate::abi::test_write_path_buffer(self.handle, &bytes).is_err() {
            return 0;
        }
        crate::unitas_runtime_audio_register_clip_samples(
            self.handle,
            channels,
            track.sample_rate,
            frames,
            ptr as u64,
        )
    }

    fn attach_clip(&mut self, owner: EntityId, clip_id: u64) {
        crate::unitas_runtime_audio_set_clip(self.handle, owner.as_u64(), clip_id);
    }

    fn set_controls(
        &mut self,
        owner: EntityId,
        volume: f32,
        muted: bool,
        looping: bool,
        pitch: f32,
    ) {
        crate::unitas_runtime_audio_set_volume(self.handle, owner.as_u64(), volume);
        crate::unitas_runtime_audio_set_mute(self.handle, owner.as_u64(), u32::from(muted));
        crate::unitas_runtime_audio_set_loop(self.handle, owner.as_u64(), u32::from(looping));
        crate::unitas_runtime_audio_set_pitch(self.handle, owner.as_u64(), pitch);
    }

    fn source_state(&self, owner: EntityId) -> AudioSourceState {
        match crate::unitas_runtime_audio_state(self.handle, owner.as_u64()) {
            0 => AudioSourceState::Scheduled,
            1 => AudioSourceState::Loading,
            2 => AudioSourceState::Playing,
            3 => AudioSourceState::Paused,
            4 => AudioSourceState::Virtualized,
            6 => AudioSourceState::Completed,
            7 => AudioSourceState::Failed,
            _ => AudioSourceState::Stopped,
        }
    }

    fn source_time(&self, owner: EntityId) -> f64 {
        crate::unitas_runtime_audio_time(self.handle, owner.as_u64())
    }

    fn play(&mut self, owner: EntityId) {
        crate::unitas_runtime_audio_play(self.handle, owner.as_u64(), 0);
    }

    fn pause(&mut self, owner: EntityId) {
        crate::unitas_runtime_audio_pause(self.handle, owner.as_u64());
    }

    fn stop(&mut self, owner: EntityId) {
        crate::unitas_runtime_audio_stop(self.handle, owner.as_u64());
    }

    fn seek(&mut self, owner: EntityId, time: f64) {
        crate::unitas_runtime_audio_set_time(self.handle, owner.as_u64(), time);
    }
}

/// Adopts a finished decode worker, registers the decoded audio track as a clip on
/// the player's entity, and mirrors play/pause/volume/mute/loop state into the
/// mixer. While an audio track is attached and routed, the mixer clock is the
/// playback master. Returns `(owner, message)` when the decode worker failed.
fn sync_video_player_audio_with(
    sink: &mut dyn VideoAudioSink,
    player_id: u64,
) -> Option<(EntityId, String)> {
    let player_arc = get_player_arc(player_id)?;
    let mut player = player_arc.lock().ok()?;
    let diag = sync_worker_into_player(&mut player);
    let owner = player.owner_entity;
    let track = player.decoded.as_ref().and_then(|clip| clip.audio.as_ref());
    let route_audio =
        track.is_some() && player.audio_output_mode == VideoAudioOutputMode::AudioSource;
    let Some(track) = track.filter(|_| route_audio) else {
        if player.decoded.is_none() && player.audio_clip_id.is_some() {
            // The clip was discarded (stop); silence the source but keep the
            // registration so a replay of the same clip can reuse it.
            sink.stop(owner);
        }
        let audio_playing = matches!(
            sink.source_state(owner),
            AudioSourceState::Playing | AudioSourceState::Virtualized
        );
        if player.audio_output_mode == VideoAudioOutputMode::None && audio_playing {
            sink.pause(owner);
        }
        return diag.map(|msg| (owner, msg));
    };
    if player.audio_clip_id.is_none() {
        let clip_id = sink.register_clip(track);
        if clip_id != 0 {
            player.audio_clip_id = Some(clip_id);
            player.audio_attached = false;
        }
    }
    if !player.audio_attached
        && let Some(clip_id) = player.audio_clip_id
    {
        // Attaching resets the source time to zero, which matches a fresh prepare.
        sink.attach_clip(owner, clip_id);
        player.audio_attached = true;
    }
    sink.set_controls(
        owner,
        player.volume,
        player.muted,
        player.is_looping,
        player.playback_speed,
    );
    let wants_play = player.state == VideoPlayerState::Playing;
    let audio_playing = matches!(
        sink.source_state(owner),
        AudioSourceState::Playing | AudioSourceState::Virtualized
    );
    if wants_play && !audio_playing {
        sink.play(owner);
    } else if !wants_play {
        if audio_playing {
            sink.pause(owner);
        }
        // While the video is paused the video position leads; reflect it back into
        // the mixer so resume and seeks stay in sync.
        sink.seek(owner, player.current_time);
    }
    diag.map(|msg| (owner, msg))
}

fn sync_video_player_audio_handle(handle: u64, player_id: u64) -> Option<(EntityId, String)> {
    let mut sink = AbiAudioSink { handle };
    sync_video_player_audio_with(&mut sink, player_id)
}

pub(crate) fn create_video_player_by_id(entity: EntityId) -> u64 {
    let player_id = VIDEO_PLAYER_ID_SEQ.fetch_add(1, Ordering::Relaxed);
    let internal = new_video_player_internal(entity, current_video_owner());
    if let Ok(mut map) = video_players_map().lock() {
        map.insert(player_id, Arc::new(Mutex::new(internal)));
    }
    player_id
}

pub(crate) fn destroy_video_player_by_id(handle: u64, player_id: u64) -> bool {
    let owner = get_player_arc(player_id)
        .and_then(|player_arc| player_arc.lock().ok().map(|player| player.owner_entity));
    retire_video_player(player_id);
    let Ok(mut map) = video_players_map().lock() else {
        return false;
    };
    let removed = map.remove(&player_id).is_some();
    if removed && let Some(owner) = owner {
        let mut sink = AbiAudioSink { handle };
        sink.stop(owner);
    }
    removed
}

pub(crate) fn load_video_clip_by_id(handle: u64, player_id: u64, path: &Path) -> bool {
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let cooked = load_or_cook_video(path);
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    player.clip_path = Some(path.to_path_buf());
    player.decoded = None;
    player.current_time = 0.0;
    player.current_frame = -1;
    player.presented_frame = -1;
    player.audio_clip_id = None;
    player.audio_attached = false;
    let mut sink = AbiAudioSink { handle };
    sink.stop(player.owner_entity);
    invalidate_video_preparation(&mut player);
    if let Some(cooked_clip) = cooked {
        player.cooked = Some(cooked_clip);
        player.state = VideoPlayerState::Idle;
        player.last_error = None;
        true
    } else {
        let msg = format!("failed to load or cook video clip '{}'", path.display());
        player.cooked = None;
        player.state = VideoPlayerState::Failed;
        player.pending_events.error_received = true;
        player.last_error = Some(msg);
        false
    }
}

pub(crate) fn prepare_video_player_by_id(player_id: u64) -> bool {
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    if player.decoded.is_some() {
        player.pending_events.prepare_completed = true;
        return true;
    }
    let Some(cooked) = player.cooked.clone() else {
        let msg = "cannot prepare VideoPlayer without a valid video clip".to_string();
        player.state = VideoPlayerState::Failed;
        player.pending_events.error_received = true;
        player.last_error = Some(msg);
        return false;
    };
    player.state = VideoPlayerState::Preparing;
    invalidate_video_preparation(&mut player);
    let generation = player.generation;
    let hook = player.test_decode_hook.clone();
    let worker_state = Arc::clone(&player.worker_state);
    if let Ok(mut ws) = worker_state.lock() {
        *ws = WorkerStatus::Decoding { generation };
    }
    spawn_prepare_worker(cooked, generation, worker_state, hook);
    true
}

pub(crate) fn wait_video_player_prepared_by_id(
    handle: u64,
    player_id: u64,
    timeout: Duration,
) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        let _ = advance_video_player_by_id(handle, player_id, 0.0);
        if let Some(player_arc) = get_player_arc(player_id)
            && let Ok(mut player) = player_arc.lock()
        {
            let _ = sync_worker_into_player(&mut player);
            if player.decoded.is_some() {
                return true;
            }
            if player.last_error.is_some() {
                return false;
            }
        } else {
            return false;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub(crate) fn play_video_player_by_id(handle: u64, player_id: u64) -> bool {
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let needs_prepare = {
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        sync_worker_into_player(&mut player);
        if player.decoded.is_some() {
            player.state = VideoPlayerState::Playing;
            player.pending_events.started = true;
            if player.current_frame < 0 {
                player.current_frame = 0;
                player.current_time = 0.0;
            }
            false
        } else {
            player.play_when_prepared = true;
            !matches!(player.state, VideoPlayerState::Preparing)
        }
    };
    if needs_prepare && !prepare_video_player_by_id(player_id) {
        return false;
    }
    sync_video_player_audio_handle(handle, player_id);
    true
}

pub(crate) fn pause_video_player_by_id(handle: u64, player_id: u64) -> bool {
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    {
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        player.play_when_prepared = false;
        if player.state == VideoPlayerState::Playing {
            player.state = VideoPlayerState::Paused;
        }
    }
    sync_video_player_audio_handle(handle, player_id);
    true
}

pub(crate) fn stop_video_player_by_id(handle: u64, player_id: u64) -> bool {
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    player.play_when_prepared = false;
    player.state = VideoPlayerState::Stopped;
    player.decoded = None;
    player.current_time = 0.0;
    player.current_frame = -1;
    player.presented_frame = -1;
    player.audio_attached = false;
    let mut sink = AbiAudioSink { handle };
    sink.stop(player.owner_entity);
    invalidate_video_preparation(&mut player);
    true
}

pub(crate) fn step_forward_video_player_by_id(handle: u64, player_id: u64) -> bool {
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    sync_worker_into_player(&mut player);
    let Some(decoded) = player.decoded.as_ref() else {
        return false;
    };
    let total = decoded.frames_rgba.len() as i64;
    if total <= 0 {
        return false;
    }
    let rate = decoded.frame_rate().max(1.0);
    let next_frame = (player.current_frame + 1).clamp(0, total - 1);
    player.current_frame = next_frame;
    player.current_time = next_frame as f64 / rate;
    if player.state == VideoPlayerState::Playing {
        player.state = VideoPlayerState::Paused;
    }
    if player.send_frame_ready_events {
        player.pending_events.frame_ready = true;
    }
    drop(player);
    sync_video_player_audio_handle(handle, player_id);
    true
}

pub(crate) fn set_video_player_time_by_id(handle: u64, player_id: u64, seconds: f64) -> bool {
    if !seconds.is_finite() || seconds < 0.0 {
        return false;
    }
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    sync_worker_into_player(&mut player);
    player.current_time = seconds;
    if let Some(decoded) = player.decoded.as_ref() {
        let total = decoded.frames_rgba.len() as i64;
        let rate = decoded.frame_rate().max(1.0);
        if total > 0 {
            let idx = ((seconds * rate).floor() as i64).clamp(0, total - 1);
            player.current_frame = idx;
        }
    }
    player.pending_events.seek_completed = true;
    if player.send_frame_ready_events {
        player.pending_events.frame_ready = true;
    }
    drop(player);
    sync_video_player_audio_handle(handle, player_id);
    true
}

pub(crate) fn set_video_player_frame_by_id(handle: u64, player_id: u64, frame_index: i64) -> bool {
    if frame_index < 0 {
        return false;
    }
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    sync_worker_into_player(&mut player);
    let frame_info = player.decoded.as_ref().map(|decoded| {
        (
            decoded.frames_rgba.len() as i64,
            decoded.frame_rate().max(1.0),
        )
    });
    if let Some((total, rate)) = frame_info {
        if total == 0 {
            return false;
        }
        let clamped = frame_index.clamp(0, total - 1);
        player.current_frame = clamped;
        player.current_time = clamped as f64 / rate;
    } else {
        player.current_frame = frame_index;
    }
    player.pending_events.seek_completed = true;
    if player.send_frame_ready_events {
        player.pending_events.frame_ready = true;
    }
    drop(player);
    sync_video_player_audio_handle(handle, player_id);
    true
}

pub(crate) fn set_video_player_looping_by_id(handle: u64, player_id: u64, looping: bool) -> bool {
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    player.is_looping = looping;
    drop(player);
    sync_video_player_audio_handle(handle, player_id);
    true
}

pub(crate) fn set_video_player_playback_speed_by_id(
    handle: u64,
    player_id: u64,
    speed: f32,
) -> bool {
    if !speed.is_finite() || speed < 0.0 {
        return false;
    }
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    player.playback_speed = speed;
    drop(player);
    sync_video_player_audio_handle(handle, player_id);
    true
}

pub(crate) fn set_video_player_volume_by_id(handle: u64, player_id: u64, volume: f32) -> bool {
    if !volume.is_finite() || volume < 0.0 {
        return false;
    }
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    player.volume = volume.min(1.0);
    let owner = player.owner_entity;
    let applied = player.volume;
    drop(player);
    crate::unitas_runtime_audio_set_volume(handle, owner.as_u64(), applied);
    true
}

pub(crate) fn set_video_player_mute_by_id(handle: u64, player_id: u64, mute: bool) -> bool {
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    player.muted = mute;
    let owner = player.owner_entity;
    drop(player);
    crate::unitas_runtime_audio_set_mute(handle, owner.as_u64(), u32::from(mute));
    true
}

pub(crate) fn set_video_player_audio_output_mode_by_id(
    handle: u64,
    player_id: u64,
    mode: VideoAudioOutputMode,
) -> bool {
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    {
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        player.audio_output_mode = mode;
    }
    sync_video_player_audio_handle(handle, player_id);
    true
}

pub(crate) fn set_video_player_send_frame_ready_events_by_id(
    player_id: u64,
    enabled: bool,
) -> bool {
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    player.send_frame_ready_events = enabled;
    true
}

pub(crate) fn set_video_player_target_entity_by_id(player_id: u64, target: EntityId) -> bool {
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    let Ok(mut player) = player_arc.lock() else {
        return false;
    };
    player.target_entity = target;
    player.presented_frame = -1;
    true
}

pub(crate) fn advance_video_player_by_id(handle: u64, player_id: u64, delta_seconds: f64) -> bool {
    if !delta_seconds.is_finite() || delta_seconds < 0.0 {
        return false;
    }
    if get_player_arc(player_id).is_none() {
        return false;
    }
    sync_video_player_audio_handle(handle, player_id);
    let Some(player_arc) = get_player_arc(player_id) else {
        return false;
    };
    {
        let Ok(mut player) = player_arc.lock() else {
            return false;
        };
        if player.state == VideoPlayerState::Playing
            && let Some(decoded) = player.decoded.clone()
        {
            let sink = AbiAudioSink { handle };
            let clock = audio_master_clock(&player, &decoded).then(|| VideoAudioClock {
                time: sink.source_time(player.owner_entity),
                completed: sink.source_state(player.owner_entity) == AudioSourceState::Completed,
            });
            advance_playing_state(&mut player, &decoded, delta_seconds, clock);
        }
    }
    true
}

pub(crate) fn take_video_player_snapshot_by_id(
    handle: u64,
    player_id: u64,
) -> Option<VideoPlayerSnapshot> {
    let player_arc = get_player_arc(player_id)?;
    sync_video_player_audio_handle(handle, player_id);
    let mut player = player_arc.lock().ok()?;
    let snap = snapshot_from_player(&player);
    player.pending_events = VideoEvents::default();
    Some(snap)
}

pub(crate) fn video_player_current_frame_rgba_by_id(player_id: u64) -> Option<Vec<u8>> {
    let player_arc = get_player_arc(player_id)?;
    let mut player = player_arc.lock().ok()?;
    let _ = sync_worker_into_player(&mut player);
    let decoded = player.decoded.as_ref()?;
    let idx = usize::try_from(player.current_frame.max(0)).ok()?;
    decoded.frames_rgba.get(idx).cloned()
}

#[cfg(not(target_arch = "wasm32"))]
mod ffi;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presented_video_frame_updates_sprite_texture_without_temp_file()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut runtime = Runtime::new()?;
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("unitas_runtime_video_frames"));
        let entity = EntityId::new(7);
        let player_id = runtime.create_video_player(entity);
        let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
        {
            let player_arc = get_player_arc(player_id).ok_or("player missing")?;
            let mut player = player_arc
                .lock()
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
            player.decoded = Some(Arc::new(DecodedVideoClip {
                width: 2,
                height: 1,
                fps_num: 30,
                fps_den: 1,
                duration_micros: 66_666,
                frames_rgba: vec![rgba.clone()],
                audio: None,
            }));
        }
        assert!(runtime.play_video_player(player_id));
        let sprite = runtime
            .render
            .sprites
            .iter()
            .find(|sprite| sprite.entity == entity)
            .ok_or("sprite not created")?;
        let texture = sprite.texture.as_ref().ok_or("sprite has no texture")?;
        assert_eq!(texture.width, 2);
        assert_eq!(texture.height, 1);
        assert_eq!(texture.pixels, vec![[10, 20, 30], [40, 50, 60]]);
        assert_eq!(sprite.size, [0.02, 0.01]);
        assert!(
            !std::env::temp_dir()
                .join("unitas_runtime_video_frames")
                .exists()
        );
        Ok(())
    }

    #[test]
    fn a_video_frame_updates_the_target_material_and_fabricates_no_sprite()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut runtime = Runtime::new()?;
        let owner = EntityId::new(7);
        let target = EntityId::new(11);
        let material = runtime.register_render_material([1.0, 1.0, 1.0, 1.0]);
        let _renderer = runtime.register_render_renderer(Some(target), None, Some(material));
        let player_id = runtime.create_video_player(owner);
        assert!(runtime.set_video_player_target_entity(player_id, target));
        let revision = runtime.material_revision(material);
        let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
        {
            let player_arc = get_player_arc(player_id).ok_or("player missing")?;
            let mut player = player_arc
                .lock()
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
            player.decoded = Some(Arc::new(DecodedVideoClip {
                width: 2,
                height: 1,
                fps_num: 30,
                fps_den: 1,
                duration_micros: 66_666,
                frames_rgba: vec![rgba.clone()],
                audio: None,
            }));
        }
        assert!(runtime.play_video_player(player_id));
        let material_state = runtime
            .render_material(material)
            .ok_or("material missing")?;
        let albedo = material_state.albedo.as_ref().ok_or("albedo missing")?;
        assert_eq!(albedo.width, 2);
        assert_eq!(albedo.height, 1);
        assert_eq!(albedo.pixels, vec![[10, 20, 30], [40, 50, 60]]);
        assert!(
            runtime.material_revision(material) > revision,
            "the written frame bumps the material revision"
        );
        assert!(
            runtime
                .render
                .sprites
                .iter()
                .all(|sprite| sprite.entity != target),
            "a renderer target takes no sprite"
        );
        Ok(())
    }

    #[test]
    fn a_camera_far_plane_video_draws_an_overlay_sized_to_the_camera_frame()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut runtime = Runtime::new()?;
        let camera_entity = EntityId::new(3);
        runtime.register_render_camera(Some(camera_entity));
        let entity = EntityId::new(7);
        let player_id = runtime.create_video_player(entity);
        let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
        {
            let player_arc = get_player_arc(player_id).ok_or("player missing")?;
            let mut player = player_arc
                .lock()
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
            player.decoded = Some(Arc::new(DecodedVideoClip {
                width: 2,
                height: 1,
                fps_num: 30,
                fps_den: 1,
                duration_micros: 66_666,
                frames_rgba: vec![rgba.clone()],
                audio: None,
            }));
        }
        assert!(runtime.play_video_player(player_id));
        let overlay = runtime
            .video_camera_plane_overlay(player_id)
            .ok_or("the camera plane overlay is missing")?;
        assert_eq!(overlay.entity, entity);
        assert_eq!(overlay.camera, Some(camera_entity));
        assert_eq!(overlay.texture.width, 2);
        assert_eq!(overlay.texture.height, 1);
        assert_eq!(overlay.texture.pixels, vec![[10, 20, 30], [40, 50, 60]]);
        // The quad sits on the far plane of the camera and covers the camera
        // frame there.
        let [screen_width, screen_height] = runtime.ui_screen_size();
        let aspect = screen_width / screen_height;
        let expected_height = 2.0 * 1000.0 * (30.0f32.to_radians().tan());
        assert!(
            (overlay.distance - 1000.0).abs() < 1e-3,
            "the quad sits at the far plane, got {}",
            overlay.distance
        );
        assert!(
            (overlay.size[1] - expected_height).abs() < 1e-2,
            "the quad is as tall as the camera frame, got {}",
            overlay.size[1]
        );
        assert!(
            (overlay.size[0] - expected_height * aspect).abs() < 1e-2,
            "the quad is as wide as the camera frame, got {}",
            overlay.size[0]
        );
        assert!(
            runtime
                .render
                .sprites
                .iter()
                .any(|sprite| sprite.entity == entity),
            "the sprite fallback still draws the frame"
        );
        Ok(())
    }

    #[test]
    fn a_material_override_video_keeps_the_albedo_and_takes_no_camera_plane_overlay()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut runtime = Runtime::new()?;
        runtime.register_render_camera(Some(EntityId::new(3)));
        let owner = EntityId::new(7);
        let target = EntityId::new(11);
        let material = runtime.register_render_material([1.0, 1.0, 1.0, 1.0]);
        let _renderer = runtime.register_render_renderer(Some(target), None, Some(material));
        let player_id = runtime.create_video_player(owner);
        assert!(runtime.set_video_player_target_entity(player_id, target));
        let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
        {
            let player_arc = get_player_arc(player_id).ok_or("player missing")?;
            let mut player = player_arc
                .lock()
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
            player.decoded = Some(Arc::new(DecodedVideoClip {
                width: 2,
                height: 1,
                fps_num: 30,
                fps_den: 1,
                duration_micros: 66_666,
                frames_rgba: vec![rgba.clone()],
                audio: None,
            }));
        }
        assert!(runtime.play_video_player(player_id));
        let albedo = runtime
            .render_material(material)
            .ok_or("material missing")?
            .albedo
            .as_ref()
            .ok_or("albedo missing")?;
        assert_eq!(albedo.width, 2);
        assert_eq!(albedo.pixels, vec![[10, 20, 30], [40, 50, 60]]);
        assert!(
            runtime.video_camera_plane_overlay(player_id).is_none(),
            "a material override video takes no camera plane overlay"
        );
        Ok(())
    }
}
