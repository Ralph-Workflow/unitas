use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::path::Path;
use unitas_asset::audio_import::{load_or_cook_audio, CookedAudio};
use unitas_core::EntityId;

use crate::fx::{FilterChain, Reverb};
use crate::mixer::{GroupFilters, MixGraph, MixerError};

pub mod fx;
pub mod mixer;
#[cfg(feature = "device")]
pub mod output;
pub mod ring;

pub type AudioClipId = u64;
pub type MusicStreamId = u64;

pub const OUTPUT_CHANNELS: usize = 2;

const DEFAULT_DOPPLER_FACTOR: f32 = 1.0;
const DEFAULT_SPEED_OF_SOUND: f32 = 343.0;
const MAX_DOPPLER_FACTOR: f32 = 5.0;
const MIN_SPEED_OF_SOUND: f32 = 1.0;
const MAX_EFFECTIVE_PITCH: f32 = 4.0;
const MIN_AXIS_DISTANCE: f32 = 1e-6;
const DEFAULT_SAMPLE_RATE: u32 = 44100;

pub mod stream;

pub use mixer::AudioMixerGroup;
pub use stream::MusicStream;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioError {
    UnsupportedFormat(String),
    InvalidWav(String),
    Io(String),
    Device(String),
}

impl std::fmt::Display for AudioError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedFormat(detail) => {
                write!(formatter, "unsupported audio format: {detail}")
            }
            Self::InvalidWav(detail) => write!(formatter, "invalid wav data: {detail}"),
            Self::Io(detail) => write!(formatter, "audio io error: {detail}"),
            Self::Device(detail) => write!(formatter, "audio device error: {detail}"),
        }
    }
}

impl std::error::Error for AudioError {}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioSourceState {
    Scheduled = 0,
    Loading = 1,
    Playing = 2,
    Paused = 3,
    Virtualized = 4,
    Stopped = 5,
    Completed = 6,
    Failed = 7,
}

impl AudioSourceState {
    pub const fn as_i32(self) -> i32 {
        self as i32
    }
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SilenceReason {
    ZeroVolume = 0,
    Muted = 1,
    Paused = 2,
    Virtualized = 3,
    OutOfRange = 4,
    NoListener = 5,
    UnsupportedClip = 6,
    Stopped = 7,
    Completed = 8,
    GameplayPaused = 9,
}

impl SilenceReason {
    pub const fn as_i32(self) -> i32 {
        self as i32
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioClip {
    pub channels: u16,
    pub sample_rate: u32,
    pub samples: Vec<f32>,
    pub duration: f64,
}

impl AudioClip {
    pub fn new(channels: u16, sample_rate: u32, samples: Vec<f32>) -> Self {
        let ch = usize::from(channels.max(1));
        let frame_count = samples.len() / ch;
        let duration = if sample_rate > 0 {
            frame_count as f64 / f64::from(sample_rate)
        } else {
            0.0
        };
        Self {
            channels,
            sample_rate,
            samples,
            duration,
        }
    }

    pub fn frame_count(&self) -> usize {
        let ch = usize::from(self.channels.max(1));
        self.samples.len() / ch
    }

    pub fn parse_wav(bytes: &[u8]) -> Result<Self, AudioError> {
        parse_wav(bytes)
    }

    pub fn from_cooked(cooked: &CookedAudio) -> Result<Self, AudioError> {
        if cooked.channels == 0 || cooked.channels > 2 {
            return Err(AudioError::UnsupportedFormat(format!(
                "{} channels (only mono or stereo supported)",
                cooked.channels
            )));
        }
        if cooked.sample_rate == 0 {
            return Err(AudioError::UnsupportedFormat(
                "zero sample rate".to_string(),
            ));
        }
        let samples = cooked
            .samples
            .iter()
            .map(|sample| (f32::from(*sample) / 32768.0).clamp(-1.0, 1.0))
            .collect();
        Ok(Self::new(cooked.channels, cooked.sample_rate, samples))
    }

    pub fn from_cooked_bytes(bytes: &[u8]) -> Result<Self, AudioError> {
        let cooked = CookedAudio::decode(bytes)
            .map_err(|err| AudioError::UnsupportedFormat(err.to_string()))?;
        Self::from_cooked(&cooked)
    }
}

fn resample_clip(clip: &AudioClip, target_rate: u32) -> AudioClip {
    let channels = usize::from(clip.channels.max(1));
    let frames = clip.frame_count();
    if frames == 0 || clip.sample_rate == 0 || target_rate == 0 || clip.sample_rate == target_rate {
        return clip.clone();
    }
    let ratio = f64::from(target_rate) / f64::from(clip.sample_rate);
    let target_frames = ((frames as f64) * ratio).round().max(0.0) as usize;
    let mut samples = Vec::with_capacity(target_frames * channels);
    for index in 0..target_frames {
        let position = index as f64 / ratio;
        let base = position.floor() as usize;
        let fraction = (position - base as f64) as f32;
        for channel in 0..channels {
            let current = clip
                .samples
                .get(base * channels + channel)
                .copied()
                .unwrap_or(0.0);
            let next = clip
                .samples
                .get((base + 1) * channels + channel)
                .copied()
                .unwrap_or(current);
            samples.push(current + (next - current) * fraction);
        }
    }
    AudioClip::new(clip.channels, target_rate, samples)
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_i16_le(bytes: &[u8], offset: usize) -> Option<i16> {
    let slice = bytes.get(offset..offset + 2)?;
    Some(i16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

pub fn parse_cooked_audio(bytes: &[u8]) -> Result<AudioClip, AudioError> {
    AudioClip::from_cooked_bytes(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn import_source_bytes_to_clip(bytes: &[u8]) -> Result<AudioClip, AudioError> {
    if bytes.starts_with(&unitas_asset::audio_import::COOKED_AUDIO_MAGIC) {
        return AudioClip::from_cooked_bytes(bytes);
    }
    let file_name = if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        "clip.wav"
    } else if bytes.starts_with(b"OggS") {
        "clip.ogg"
    } else if bytes.starts_with(b"ID3")
        || (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0)
    {
        "clip.mp3"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"FORM" && &bytes[8..12] == b"AIFF" {
        "clip.aiff"
    } else {
        return Err(AudioError::UnsupportedFormat(
            "unrecognized audio container".to_string(),
        ));
    };
    let settings = unitas_asset::audio_import::AudioImportSettings::default();
    let imported = unitas_asset::audio_import::import_audio(bytes, file_name, &settings)
        .map_err(|err| AudioError::UnsupportedFormat(err.to_string()))?;
    if imported.state != unitas_asset::audio_import::AudioImportState::Imported {
        return Err(AudioError::UnsupportedFormat(imported.notes.join("; ")));
    }
    let cooked = CookedAudio::from_import(&imported);
    AudioClip::from_cooked(&cooked)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn decode_audio(bytes: &[u8]) -> Result<AudioClip, AudioError> {
    import_source_bytes_to_clip(bytes)
}

#[cfg(target_arch = "wasm32")]
pub fn decode_audio(bytes: &[u8]) -> Result<AudioClip, AudioError> {
    AudioClip::from_cooked_bytes(bytes)
}

pub fn parse_wav(bytes: &[u8]) -> Result<AudioClip, AudioError> {
    reject_non_wav_containers(bytes)?;
    validate_riff_header(bytes)?;

    let (fmt_fields, data_slice) = read_wav_chunks(bytes)?;

    let Some(fmt) = fmt_fields else {
        return Err(AudioError::InvalidWav("missing fmt chunk".to_string()));
    };
    validate_wav_format(fmt)?;

    let samples = decode_pcm_samples(data_slice, fmt.channels)?;

    Ok(AudioClip::new(fmt.channels, fmt.sample_rate, samples))
}

#[derive(Clone, Copy)]
struct WavFormat {
    audio_format: u16,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
}

fn reject_non_wav_containers(bytes: &[u8]) -> Result<(), AudioError> {
    if bytes.starts_with(b"OggS") {
        return Err(AudioError::UnsupportedFormat("OGG container".to_string()));
    }
    if bytes.starts_with(b"ID3")
        || (bytes.len() >= 2
            && bytes[0] == 0xFF
            && (bytes[1] == 0xFB
                || bytes[1] == 0xF3
                || bytes[1] == 0xF2
                || (bytes[1] & 0xE0) == 0xE0))
    {
        return Err(AudioError::UnsupportedFormat("MP3 audio".to_string()));
    }
    if bytes.starts_with(b"fLaC") {
        return Err(AudioError::UnsupportedFormat("FLAC audio".to_string()));
    }
    Ok(())
}

fn validate_riff_header(bytes: &[u8]) -> Result<(), AudioError> {
    if bytes.len() < 12 {
        return Err(AudioError::InvalidWav(
            "buffer shorter than 12-byte RIFF header".to_string(),
        ));
    }
    if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(AudioError::InvalidWav(
            "missing RIFF/WAVE header".to_string(),
        ));
    }
    Ok(())
}

fn read_wav_chunks(bytes: &[u8]) -> Result<(Option<WavFormat>, Option<&[u8]>), AudioError> {
    let mut offset = 12usize;
    let mut fmt_fields: Option<WavFormat> = None;
    let mut data_slice: Option<&[u8]> = None;

    while offset + 8 <= bytes.len() {
        let Some(chunk_id) = bytes.get(offset..offset + 4) else {
            break;
        };
        let Some(chunk_size_u32) = read_u32_le(bytes, offset + 4) else {
            break;
        };
        let chunk_size = chunk_size_u32 as usize;
        let payload_start = offset + 8;
        let Some(payload_end) = payload_start.checked_add(chunk_size) else {
            return Err(AudioError::InvalidWav("chunk size overflow".to_string()));
        };
        if payload_end > bytes.len() {
            return Err(AudioError::InvalidWav(
                "chunk extends past end of buffer".to_string(),
            ));
        }

        if chunk_id == b"fmt " {
            fmt_fields = Some(read_wav_format_chunk(bytes, payload_start, chunk_size)?);
        } else if chunk_id == b"data" {
            data_slice = bytes.get(payload_start..payload_end);
        }

        let pad = chunk_size % 2;
        offset = payload_end.saturating_add(pad);
    }

    Ok((fmt_fields, data_slice))
}

fn read_wav_format_chunk(
    bytes: &[u8],
    payload_start: usize,
    chunk_size: usize,
) -> Result<WavFormat, AudioError> {
    if chunk_size < 16 {
        return Err(AudioError::InvalidWav(
            "fmt chunk smaller than 16 bytes".to_string(),
        ));
    }
    let Some(audio_format) = read_u16_le(bytes, payload_start) else {
        return Err(AudioError::InvalidWav(
            "failed to read audio_format".to_string(),
        ));
    };
    let Some(channels) = read_u16_le(bytes, payload_start + 2) else {
        return Err(AudioError::InvalidWav(
            "failed to read channels".to_string(),
        ));
    };
    let Some(sample_rate) = read_u32_le(bytes, payload_start + 4) else {
        return Err(AudioError::InvalidWav(
            "failed to read sample_rate".to_string(),
        ));
    };
    let Some(bits_per_sample) = read_u16_le(bytes, payload_start + 14) else {
        return Err(AudioError::InvalidWav(
            "failed to read bits_per_sample".to_string(),
        ));
    };
    Ok(WavFormat {
        audio_format,
        channels,
        sample_rate,
        bits_per_sample,
    })
}

fn validate_wav_format(fmt: WavFormat) -> Result<(), AudioError> {
    if fmt.audio_format != 1 {
        return Err(AudioError::UnsupportedFormat(format!(
            "WAV audio_format {} (only PCM format 1 is supported)",
            fmt.audio_format
        )));
    }
    if fmt.channels != 1 && fmt.channels != 2 {
        return Err(AudioError::UnsupportedFormat(format!(
            "WAV channels {} (only mono 1 or stereo 2 supported)",
            fmt.channels
        )));
    }
    if fmt.bits_per_sample != 16 {
        return Err(AudioError::UnsupportedFormat(format!(
            "WAV bits_per_sample {} (only 16-bit PCM supported)",
            fmt.bits_per_sample
        )));
    }
    if fmt.sample_rate == 0 {
        return Err(AudioError::InvalidWav(
            "WAV sample_rate must be positive".to_string(),
        ));
    }
    Ok(())
}

fn decode_pcm_samples(data_slice: Option<&[u8]>, channels: u16) -> Result<Vec<f32>, AudioError> {
    let Some(raw_data) = data_slice else {
        return Err(AudioError::InvalidWav("missing data chunk".to_string()));
    };
    let bytes_per_frame = usize::from(channels) * 2;
    if raw_data.len() % bytes_per_frame != 0 {
        return Err(AudioError::InvalidWav(
            "data chunk not aligned to frame size".to_string(),
        ));
    }

    let sample_count = raw_data.len() / 2;
    let mut samples = Vec::with_capacity(sample_count);
    for idx in 0..sample_count {
        let Some(pcm) = read_i16_le(raw_data, idx * 2) else {
            return Err(AudioError::InvalidWav("truncated sample".to_string()));
        };
        samples.push((f32::from(pcm) / 32768.0).clamp(-1.0, 1.0));
    }
    Ok(samples)
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RolloffMode {
    #[default]
    Logarithmic = 0,
    Linear = 1,
    Custom = 2,
}

impl RolloffMode {
    pub const fn as_i32(self) -> i32 {
        self as i32
    }

    pub const fn from_u32(value: u32) -> Option<Self> {
        match value {
            0 => Some(Self::Logarithmic),
            1 => Some(Self::Linear),
            2 => Some(Self::Custom),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListenerPose {
    pub position: [f32; 3],
    pub forward: [f32; 3],
    pub velocity: Option<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioSource {
    pub clip: Option<AudioClipId>,
    pub custom_duration: Option<f64>,
    pub state: AudioSourceState,
    pub volume: f32,
    pub pitch: f32,
    pub mute: bool,
    pub looping: bool,
    pub play_on_awake: bool,
    pub priority: u8,
    pub spatial_blend: f32,
    pub min_distance: f32,
    pub max_distance: f32,
    pub time: f64,
    pub position: [f32; 3],
    pub ignore_time_scale: bool,
    pub one_shot_active: bool,
    pub unsupported_clip: bool,
    pub wants_play: bool,
    pub sample_cursor: f64,
    pub group: AudioMixerGroup,
    pub music: Option<MusicStreamId>,
    pub velocity: [f32; 3],
    pub scheduled_sample: Option<u64>,
    pub rolloff_mode: RolloffMode,
    pub custom_rolloff: Vec<(f32, f32)>,
    pub reverb_mix: f32,
}

impl Default for AudioSource {
    fn default() -> Self {
        Self {
            clip: None,
            custom_duration: None,
            state: AudioSourceState::Stopped,
            volume: 1.0,
            pitch: 1.0,
            mute: false,
            looping: false,
            play_on_awake: true,
            priority: 128,
            spatial_blend: 0.0,
            min_distance: 1.0,
            max_distance: 500.0,
            time: 0.0,
            position: [0.0, 0.0, 0.0],
            ignore_time_scale: false,
            one_shot_active: false,
            unsupported_clip: false,
            wants_play: false,
            sample_cursor: 0.0,
            group: AudioMixerGroup::Sfx,
            music: None,
            velocity: [0.0; 3],
            scheduled_sample: None,
            rolloff_mode: RolloffMode::Logarithmic,
            custom_rolloff: Vec::new(),
            reverb_mix: 1.0,
        }
    }
}

struct SourceRender<'a> {
    output: &'a mut [f32],
    start_sample: u64,
    n_frames: usize,
    render_offset: usize,
    group: usize,
    apply_bus: bool,
    gains: (f32, f32),
    pitch_base: f32,
}

pub struct AudioWorld {
    clips: BTreeMap<AudioClipId, AudioClip>,
    failed_clips: BTreeMap<AudioClipId, String>,
    next_clip_id: AudioClipId,
    sources: BTreeMap<EntityId, AudioSource>,
    source_order: Vec<EntityId>,
    listener: Option<ListenerPose>,
    max_real_voices: usize,
    application_paused: bool,
    master_volume: f32,
    mixer: MixGraph,
    group_filters: GroupFilters,
    gameplay_paused: bool,
    music_streams: BTreeMap<MusicStreamId, MusicStream>,
    next_music_stream_id: MusicStreamId,
    mixer_sample: u64,
    device_sample_rate: Option<u32>,
    doppler_factor: f32,
    speed_of_sound: f32,
    filters: BTreeMap<EntityId, FilterChain>,
    reverb: Option<Reverb>,
    reverb_send: Vec<f32>,
}

impl Default for AudioWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioWorld {
    pub fn new() -> Self {
        Self {
            clips: BTreeMap::new(),
            failed_clips: BTreeMap::new(),
            next_clip_id: 1,
            sources: BTreeMap::new(),
            source_order: Vec::new(),
            listener: Some(ListenerPose {
                position: [0.0, 0.0, 0.0],
                forward: [0.0, 0.0, 1.0],
                velocity: None,
            }),
            max_real_voices: 32,
            application_paused: false,
            master_volume: 1.0,
            mixer: MixGraph::default_graph(),
            group_filters: GroupFilters::new(),
            gameplay_paused: false,
            music_streams: BTreeMap::new(),
            next_music_stream_id: 1,
            mixer_sample: 0,
            device_sample_rate: None,
            doppler_factor: DEFAULT_DOPPLER_FACTOR,
            speed_of_sound: DEFAULT_SPEED_OF_SOUND,
            filters: BTreeMap::new(),
            reverb: None,
            reverb_send: Vec::new(),
        }
    }

    pub fn register_clip(&mut self, clip: AudioClip) -> AudioClipId {
        let id = self.next_clip_id;
        self.next_clip_id += 1;
        let clip = match self.device_sample_rate {
            Some(rate) if rate != clip.sample_rate => resample_clip(&clip, rate),
            _ => clip,
        };
        self.clips.insert(id, clip);
        id
    }

    pub fn register_failed_clip(&mut self, reason: impl Into<String>) -> AudioClipId {
        let id = self.next_clip_id;
        self.next_clip_id += 1;
        self.failed_clips.insert(id, reason.into());
        id
    }

    pub fn load_cooked_clip(&mut self, cooked: &CookedAudio) -> Result<AudioClipId, AudioError> {
        let clip = AudioClip::from_cooked(cooked)?;
        Ok(self.register_clip(clip))
    }

    pub fn load_cooked_bytes(&mut self, bytes: &[u8]) -> Result<AudioClipId, AudioError> {
        let clip = AudioClip::from_cooked_bytes(bytes)?;
        Ok(self.register_clip(clip))
    }

    pub fn load_wav_bytes(&mut self, bytes: &[u8]) -> Result<AudioClipId, AudioError> {
        if bytes.starts_with(&unitas_asset::audio_import::COOKED_AUDIO_MAGIC) {
            return self.load_cooked_bytes(bytes);
        }
        let clip = parse_wav(bytes)?;
        Ok(self.register_clip(clip))
    }

    pub fn load_wav_file(&mut self, path: &Path) -> Result<AudioClipId, AudioError> {
        if let Some(cooked) = load_or_cook_audio(path) {
            return self.load_cooked_clip(&cooked);
        }
        Err(AudioError::UnsupportedFormat(format!(
            "cannot load or cook audio clip '{}'",
            path.display()
        )))
    }

    pub fn load_audio_file(&mut self, path: &Path) -> Result<AudioClipId, AudioError> {
        self.load_wav_file(path)
    }

    pub fn clip(&self, clip_id: AudioClipId) -> Option<&AudioClip> {
        self.clips.get(&clip_id)
    }

    pub fn ensure_source(&mut self, entity: EntityId) -> &mut AudioSource {
        match self.sources.entry(entity) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                self.source_order.push(entity);
                entry.insert(AudioSource::default())
            }
        }
    }

    pub fn remove_source(&mut self, entity: EntityId) -> bool {
        let removed = self.sources.remove(&entity).is_some();
        self.filters.remove(&entity);
        self.mixer.clear_route(entity.as_u64());
        if removed {
            self.source_order.retain(|candidate| *candidate != entity);
            self.recompute_virtualization();
        }
        removed
    }

    pub fn source(&self, entity: EntityId) -> Option<&AudioSource> {
        self.sources.get(&entity)
    }

    pub fn set_source_clip(&mut self, entity: EntityId, clip_id: Option<AudioClipId>) {
        let is_failed = clip_id
            .map(|id| self.failed_clips.contains_key(&id))
            .unwrap_or(false);
        let source = self.ensure_source(entity);
        source.clip = clip_id;
        source.time = 0.0;
        source.sample_cursor = 0.0;
        if is_failed {
            source.unsupported_clip = true;
            source.wants_play = false;
            source.state = AudioSourceState::Failed;
        } else {
            source.unsupported_clip = false;
            if source.state == AudioSourceState::Failed {
                source.state = AudioSourceState::Stopped;
            }
        }
        self.recompute_virtualization();
    }

    pub fn set_custom_duration(&mut self, entity: EntityId, duration: Option<f64>) {
        let source = self.ensure_source(entity);
        source.custom_duration = duration.map(|d| d.max(0.0));
    }

    pub fn mark_source_unsupported_clip(&mut self, entity: EntityId) {
        let source = self.ensure_source(entity);
        source.unsupported_clip = true;
        source.wants_play = false;
        source.one_shot_active = false;
        source.state = AudioSourceState::Failed;
        self.recompute_virtualization();
    }

    pub fn set_listener(&mut self, position: [f32; 3], forward: [f32; 3]) {
        self.listener = Some(ListenerPose {
            position,
            forward,
            velocity: None,
        });
    }

    pub fn set_listener_with_velocity(
        &mut self,
        position: [f32; 3],
        forward: [f32; 3],
        velocity: [f32; 3],
    ) {
        self.listener = Some(ListenerPose {
            position,
            forward,
            velocity: Some(velocity),
        });
    }

    pub fn clear_listener(&mut self) {
        self.listener = None;
    }

    pub fn listener(&self) -> Option<ListenerPose> {
        self.listener
    }

    pub fn set_max_real_voices(&mut self, max_voices: usize) {
        self.max_real_voices = max_voices;
        self.recompute_virtualization();
    }

    pub fn max_real_voices(&self) -> usize {
        self.max_real_voices
    }

    pub fn set_application_paused(&mut self, paused: bool) {
        self.application_paused = paused;
    }

    pub fn is_application_paused(&self) -> bool {
        self.application_paused
    }

    pub fn set_master_volume(&mut self, volume: f32) {
        self.master_volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn master_volume(&self) -> f32 {
        self.master_volume
    }

    pub fn set_group_volume(&mut self, group: AudioMixerGroup, volume: f32) {
        let volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if let Some(index) = self.mixer.group_index(group.name()) {
            self.mixer.set_group_volume(index, volume);
        }
    }

    pub fn group_volume(&self, group: AudioMixerGroup) -> f32 {
        self.mixer
            .group(group.name())
            .map(|group| group.volume())
            .unwrap_or(1.0)
    }

    pub fn set_gameplay_paused(&mut self, paused: bool) {
        self.gameplay_paused = paused;
    }

    pub fn is_gameplay_paused(&self) -> bool {
        self.gameplay_paused
    }

    pub fn set_source_group(&mut self, entity: EntityId, group: AudioMixerGroup) {
        let source = self.ensure_source(entity);
        source.group = group;
        if let Some(index) = self.mixer.group_index(group.name()) {
            self.mixer.route_index(entity.as_u64(), index);
        }
    }

    pub fn source_group(&self, entity: EntityId) -> AudioMixerGroup {
        self.sources
            .get(&entity)
            .map(|s| s.group)
            .unwrap_or_default()
    }

    pub fn mixer(&self) -> &MixGraph {
        &self.mixer
    }

    pub fn mixer_mut(&mut self) -> &mut MixGraph {
        &mut self.mixer
    }

    pub fn set_mixer(&mut self, mixer: MixGraph) {
        self.mixer = mixer;
        self.mixer.set_sample_rate(self.effective_sample_rate());
        self.group_filters.clear();
    }

    pub fn route_source(&mut self, entity: EntityId, group: &str) -> Result<(), MixerError> {
        self.mixer.route(entity.as_u64(), group)
    }

    pub fn transition_to_snapshot(&mut self, name: &str, seconds: f32) -> Result<(), MixerError> {
        self.mixer.transition_to_snapshot(name, seconds)
    }

    pub fn set_float(&mut self, name: &str, value: f32) -> Result<(), MixerError> {
        self.mixer.set_float(name, value)
    }

    pub fn get_float(&self, name: &str) -> Option<f32> {
        self.mixer.get_float(name)
    }

    fn resolved_group(&self, entity: EntityId) -> usize {
        self.mixer
            .route_index_of(entity.as_u64())
            .unwrap_or_else(|| self.mixer.default_group_index())
    }

    fn bus_is_muted(&self, group: usize) -> bool {
        self.master_volume <= 0.0
            || self.mixer.effective_volume_at(group, self.mixer.sample()) <= 0.0
    }

    pub fn load_music_cooked(&mut self, cooked: &CookedAudio) -> Result<MusicStreamId, AudioError> {
        let mut stream = MusicStream::from_cooked(cooked)?;
        if let Some(rate) = self.device_sample_rate {
            stream.resample(rate);
        }
        let id = self.next_music_stream_id;
        self.next_music_stream_id += 1;
        self.music_streams.insert(id, stream);
        Ok(id)
    }

    pub fn load_music_bytes(&mut self, bytes: &[u8]) -> Result<MusicStreamId, AudioError> {
        let mut stream = if bytes.starts_with(&unitas_asset::audio_import::COOKED_AUDIO_MAGIC) {
            MusicStream::from_cooked_bytes(bytes)?
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            {
                MusicStream::new(bytes)?
            }
            #[cfg(target_arch = "wasm32")]
            {
                MusicStream::from_cooked_bytes(bytes)?
            }
        };
        if let Some(rate) = self.device_sample_rate {
            stream.resample(rate);
        }
        let id = self.next_music_stream_id;
        self.next_music_stream_id += 1;
        self.music_streams.insert(id, stream);
        Ok(id)
    }

    pub fn load_music_file(&mut self, path: &Path) -> Result<MusicStreamId, AudioError> {
        if let Some(cooked) = load_or_cook_audio(path) {
            return self.load_music_cooked(&cooked);
        }
        Err(AudioError::UnsupportedFormat(format!(
            "cannot load or cook music stream '{}'",
            path.display()
        )))
    }

    pub fn music_stream(&self, stream_id: MusicStreamId) -> Option<&MusicStream> {
        self.music_streams.get(&stream_id)
    }

    pub fn set_source_music(&mut self, entity: EntityId, stream: Option<MusicStreamId>) {
        let valid = stream
            .map(|id| self.music_streams.contains_key(&id))
            .unwrap_or(true);
        let source = self.ensure_source(entity);
        if !valid {
            source.music = None;
            return;
        }
        source.music = stream;
        if stream.is_some() {
            source.clip = None;
        }
        source.time = 0.0;
        source.sample_cursor = 0.0;
        if source.state == AudioSourceState::Completed {
            source.state = AudioSourceState::Stopped;
        }
    }

    pub fn mixer_sample(&self) -> u64 {
        self.mixer_sample
    }

    pub fn device_sample_rate(&self) -> Option<u32> {
        self.device_sample_rate
    }

    pub fn set_device_sample_rate(&mut self, sample_rate: u32) {
        if sample_rate == 0 {
            return;
        }
        self.device_sample_rate = Some(sample_rate);
        let clip_ids: Vec<AudioClipId> = self.clips.keys().copied().collect();
        for clip_id in clip_ids {
            let Some(clip) = self.clips.get(&clip_id) else {
                continue;
            };
            if clip.sample_rate == sample_rate {
                continue;
            }
            let resampled = resample_clip(clip, sample_rate);
            self.clips.insert(clip_id, resampled);
        }
        let stream_ids: Vec<MusicStreamId> = self.music_streams.keys().copied().collect();
        for stream_id in stream_ids {
            if let Some(stream) = self.music_streams.get_mut(&stream_id) {
                stream.resample(sample_rate);
            }
        }
        for chain in self.filters.values_mut() {
            chain.set_sample_rate(sample_rate);
        }
        self.mixer.set_sample_rate(sample_rate);
        if let Some(reverb) = self.reverb.as_mut() {
            reverb.set_sample_rate(sample_rate);
        }
    }

    fn effective_sample_rate(&self) -> u32 {
        self.device_sample_rate.unwrap_or(DEFAULT_SAMPLE_RATE)
    }

    pub fn dsp_time(&self) -> f64 {
        self.mixer_sample as f64 / f64::from(self.effective_sample_rate())
    }

    pub fn play(&mut self, entity: EntityId, one_shot: bool) {
        self.start_playback(entity, one_shot, None);
    }

    pub fn play_scheduled(&mut self, entity: EntityId, one_shot: bool, start_sample: u64) {
        self.start_playback(entity, one_shot, Some(start_sample));
    }

    pub fn play_delayed(&mut self, entity: EntityId, one_shot: bool, delay_seconds: f64) {
        let delay = if delay_seconds.is_finite() {
            delay_seconds.max(0.0)
        } else {
            0.0
        };
        let frames = (delay * f64::from(self.effective_sample_rate())).round() as u64;
        let start_sample = self.mixer_sample.saturating_add(frames);
        self.play_scheduled(entity, one_shot, start_sample);
    }

    fn start_playback(&mut self, entity: EntityId, one_shot: bool, scheduled_sample: Option<u64>) {
        self.ensure_source(entity);
        let duration = self.effective_duration(entity);
        let sample_rate = self.source_sample_rate(entity);
        let source = self.ensure_source(entity);
        if source.unsupported_clip {
            source.state = AudioSourceState::Failed;
            source.wants_play = false;
            source.scheduled_sample = None;
            return;
        }
        let was_finished = source.state == AudioSourceState::Completed
            || source.state == AudioSourceState::Stopped;
        if one_shot {
            source.time = 0.0;
            source.sample_cursor = 0.0;
        } else if source.state == AudioSourceState::Completed
            || source.state == AudioSourceState::Stopped
        {
            if let Some(d) = duration {
                if source.time >= d {
                    source.time = 0.0;
                    source.sample_cursor = 0.0;
                }
            }
        }
        source.sample_cursor = source.time * f64::from(sample_rate);
        source.one_shot_active = one_shot;
        source.wants_play = true;
        source.scheduled_sample = scheduled_sample;
        source.state = if scheduled_sample.is_some() {
            AudioSourceState::Scheduled
        } else {
            AudioSourceState::Playing
        };
        let restart_music = if was_finished { source.music } else { None };
        if let Some(stream_id) = restart_music {
            if let Some(stream) = self.music_streams.get_mut(&stream_id) {
                stream.restart();
                let source = self.ensure_source(entity);
                source.time = 0.0;
                source.sample_cursor = 0.0;
            }
        }
        self.recompute_virtualization();
    }

    pub fn pause(&mut self, entity: EntityId) {
        let Some(source) = self.sources.get_mut(&entity) else {
            return;
        };
        if source.state == AudioSourceState::Playing
            || source.state == AudioSourceState::Virtualized
        {
            source.wants_play = false;
            source.state = AudioSourceState::Paused;
            self.recompute_virtualization();
        }
    }

    pub fn unpause(&mut self, entity: EntityId) {
        let Some(source) = self.sources.get_mut(&entity) else {
            return;
        };
        if source.state == AudioSourceState::Paused {
            source.wants_play = true;
            source.state = AudioSourceState::Playing;
            self.recompute_virtualization();
        }
    }

    pub fn stop(&mut self, entity: EntityId) {
        let source = self.ensure_source(entity);
        if source.unsupported_clip {
            source.state = AudioSourceState::Failed;
            source.wants_play = false;
            return;
        }
        source.wants_play = false;
        source.one_shot_active = false;
        source.time = 0.0;
        source.sample_cursor = 0.0;
        source.scheduled_sample = None;
        source.state = AudioSourceState::Stopped;
        if let Some(chain) = self.filters.get_mut(&entity) {
            chain.reset();
        }
        self.recompute_virtualization();
    }

    pub fn set_low_pass_filter(
        &mut self,
        entity: EntityId,
        cutoff_hz: f32,
        resonance_q: f32,
    ) -> bool {
        if !cutoff_hz.is_finite() || !resonance_q.is_finite() {
            return false;
        }
        self.ensure_source(entity);
        let sample_rate = self.effective_sample_rate();
        let chain = self
            .filters
            .entry(entity)
            .or_insert_with(|| FilterChain::new(sample_rate));
        chain.set_low_pass(cutoff_hz, resonance_q);
        true
    }

    pub fn set_high_pass_filter(
        &mut self,
        entity: EntityId,
        cutoff_hz: f32,
        resonance_q: f32,
    ) -> bool {
        if !cutoff_hz.is_finite() || !resonance_q.is_finite() {
            return false;
        }
        self.ensure_source(entity);
        let sample_rate = self.effective_sample_rate();
        let chain = self
            .filters
            .entry(entity)
            .or_insert_with(|| FilterChain::new(sample_rate));
        chain.set_high_pass(cutoff_hz, resonance_q);
        true
    }

    pub fn set_echo_filter(
        &mut self,
        entity: EntityId,
        delay_seconds: f32,
        dry_db: f32,
        feedback_db: f32,
        wet_db: f32,
    ) -> bool {
        if !delay_seconds.is_finite()
            || !dry_db.is_finite()
            || !feedback_db.is_finite()
            || !wet_db.is_finite()
        {
            return false;
        }
        self.ensure_source(entity);
        let sample_rate = self.effective_sample_rate();
        let chain = self
            .filters
            .entry(entity)
            .or_insert_with(|| FilterChain::new(sample_rate));
        chain.set_echo(delay_seconds, dry_db, feedback_db, wet_db);
        true
    }

    pub fn clear_filters(&mut self, entity: EntityId) {
        self.filters.remove(&entity);
    }

    pub fn clear_low_pass_filter(&mut self, entity: EntityId) {
        if let Some(chain) = self.filters.get_mut(&entity) {
            chain.clear_low_pass();
        }
    }

    pub fn clear_high_pass_filter(&mut self, entity: EntityId) {
        if let Some(chain) = self.filters.get_mut(&entity) {
            chain.clear_high_pass();
        }
    }

    pub fn clear_echo_filter(&mut self, entity: EntityId) {
        if let Some(chain) = self.filters.get_mut(&entity) {
            chain.clear_echo();
        }
    }

    pub fn has_filters(&self, entity: EntityId) -> bool {
        self.filters
            .get(&entity)
            .is_some_and(|chain| chain.is_active())
    }

    pub fn set_reverb(&mut self, room_size: f32, damping: f32, wet_level: f32) -> bool {
        if !room_size.is_finite() || !damping.is_finite() || !wet_level.is_finite() {
            return false;
        }
        let sample_rate = self.effective_sample_rate();
        match self.reverb.as_mut() {
            Some(reverb) => reverb.configure(room_size, damping, wet_level),
            None => {
                self.reverb = Some(Reverb::new(sample_rate, room_size, damping, wet_level));
            }
        }
        true
    }

    pub fn clear_reverb(&mut self) {
        self.reverb = None;
    }

    pub fn reverb(&self) -> Option<(f32, f32, f32)> {
        self.reverb
            .as_ref()
            .map(|reverb| (reverb.room_size(), reverb.damping(), reverb.wet_level()))
    }

    pub fn set_reverb_mix(&mut self, entity: EntityId, mix: f32) {
        let source = self.ensure_source(entity);
        source.reverb_mix = if mix.is_finite() {
            mix.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn reverb_mix(&self, entity: EntityId) -> f32 {
        self.sources
            .get(&entity)
            .map(|source| source.reverb_mix)
            .unwrap_or(1.0)
    }

    pub fn set_volume(&mut self, entity: EntityId, volume: f32) {
        let source = self.ensure_source(entity);
        source.volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn volume(&self, entity: EntityId) -> f32 {
        self.sources.get(&entity).map(|s| s.volume).unwrap_or(1.0)
    }

    pub fn set_pitch(&mut self, entity: EntityId, pitch: f32) {
        let source = self.ensure_source(entity);
        if pitch.is_finite() {
            source.pitch = pitch;
        }
    }

    pub fn pitch(&self, entity: EntityId) -> f32 {
        self.sources.get(&entity).map(|s| s.pitch).unwrap_or(1.0)
    }

    pub fn set_doppler_factor(&mut self, factor: f32) {
        if factor.is_finite() {
            self.doppler_factor = factor.clamp(0.0, MAX_DOPPLER_FACTOR);
        }
    }

    pub fn doppler_factor(&self) -> f32 {
        self.doppler_factor
    }

    pub fn set_speed_of_sound(&mut self, speed: f32) {
        if speed.is_finite() {
            self.speed_of_sound = speed.max(MIN_SPEED_OF_SOUND);
        }
    }

    pub fn speed_of_sound(&self) -> f32 {
        self.speed_of_sound
    }

    pub fn set_source_velocity(&mut self, entity: EntityId, velocity: [f32; 3]) {
        let source = self.ensure_source(entity);
        if velocity.iter().all(|value| value.is_finite()) {
            source.velocity = velocity;
        }
    }

    pub fn source_velocity(&self, entity: EntityId) -> [f32; 3] {
        self.sources
            .get(&entity)
            .map(|s| s.velocity)
            .unwrap_or([0.0; 3])
    }

    pub fn doppler_multiplier(&self, entity: EntityId) -> f32 {
        let Some(source) = self.sources.get(&entity) else {
            return 1.0;
        };
        let Some(listener) = self.listener else {
            return 1.0;
        };
        let listener_velocity = listener.velocity.unwrap_or([0.0; 3]);
        if !source.velocity.iter().all(|value| value.is_finite())
            || !listener_velocity.iter().all(|value| value.is_finite())
        {
            return 1.0;
        }
        let offset = [
            listener.position[0] - source.position[0],
            listener.position[1] - source.position[1],
            listener.position[2] - source.position[2],
        ];
        let distance =
            (offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2]).sqrt();
        if distance <= MIN_AXIS_DISTANCE {
            return 1.0;
        }
        let axis = [
            offset[0] / distance,
            offset[1] / distance,
            offset[2] / distance,
        ];
        let relative = [
            source.velocity[0] - listener_velocity[0],
            source.velocity[1] - listener_velocity[1],
            source.velocity[2] - listener_velocity[2],
        ];
        let radial = relative[0] * axis[0] + relative[1] * axis[1] + relative[2] * axis[2];
        let clamped = radial.clamp(-self.speed_of_sound, self.speed_of_sound);
        self.doppler_factor * (1.0 + clamped / self.speed_of_sound)
    }

    pub fn effective_pitch(&self, entity: EntityId) -> f32 {
        let Some(source) = self.sources.get(&entity) else {
            return 1.0;
        };
        let base = source.pitch.max(0.0);
        let group = self.resolved_group(entity);
        let group_pitch = self.mixer.effective_pitch_at(group, self.mixer.sample());
        (base * self.doppler_multiplier(entity) * group_pitch).clamp(0.0, MAX_EFFECTIVE_PITCH)
    }

    pub fn set_mute(&mut self, entity: EntityId, mute: bool) {
        let source = self.ensure_source(entity);
        source.mute = mute;
    }

    pub fn mute(&self, entity: EntityId) -> bool {
        self.sources.get(&entity).map(|s| s.mute).unwrap_or(false)
    }

    pub fn set_looping(&mut self, entity: EntityId, looping: bool) {
        let source = self.ensure_source(entity);
        source.looping = looping;
    }

    pub fn looping(&self, entity: EntityId) -> bool {
        self.sources
            .get(&entity)
            .map(|s| s.looping)
            .unwrap_or(false)
    }

    pub fn set_play_on_awake(&mut self, entity: EntityId, play_on_awake: bool) {
        let source = self.ensure_source(entity);
        source.play_on_awake = play_on_awake;
    }

    pub fn play_on_awake(&self, entity: EntityId) -> bool {
        self.sources
            .get(&entity)
            .map(|s| s.play_on_awake)
            .unwrap_or(true)
    }

    pub fn set_priority(&mut self, entity: EntityId, priority: u8) {
        let source = self.ensure_source(entity);
        source.priority = priority;
        self.recompute_virtualization();
    }

    pub fn priority(&self, entity: EntityId) -> u8 {
        self.sources.get(&entity).map(|s| s.priority).unwrap_or(128)
    }

    pub fn set_spatial_blend(&mut self, entity: EntityId, blend: f32) {
        let source = self.ensure_source(entity);
        source.spatial_blend = if blend.is_finite() {
            blend.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn spatial_blend(&self, entity: EntityId) -> f32 {
        self.sources
            .get(&entity)
            .map(|s| s.spatial_blend)
            .unwrap_or(0.0)
    }

    pub fn set_min_distance(&mut self, entity: EntityId, min_distance: f32) {
        let source = self.ensure_source(entity);
        if min_distance.is_finite() {
            source.min_distance = min_distance.max(0.0);
        }
    }

    pub fn min_distance(&self, entity: EntityId) -> f32 {
        self.sources
            .get(&entity)
            .map(|s| s.min_distance)
            .unwrap_or(1.0)
    }

    pub fn set_max_distance(&mut self, entity: EntityId, max_distance: f32) {
        let source = self.ensure_source(entity);
        if max_distance.is_finite() {
            source.max_distance = max_distance.max(0.0);
        }
    }

    pub fn max_distance(&self, entity: EntityId) -> f32 {
        self.sources
            .get(&entity)
            .map(|s| s.max_distance)
            .unwrap_or(500.0)
    }

    pub fn set_rolloff_mode(&mut self, entity: EntityId, mode: RolloffMode) {
        let source = self.ensure_source(entity);
        source.rolloff_mode = mode;
    }

    pub fn rolloff_mode(&self, entity: EntityId) -> RolloffMode {
        self.sources
            .get(&entity)
            .map(|s| s.rolloff_mode)
            .unwrap_or_default()
    }

    pub fn set_custom_rolloff(&mut self, entity: EntityId, points: Vec<(f32, f32)>) {
        let mut sanitized: Vec<(f32, f32)> = points
            .into_iter()
            .filter(|(d, g)| d.is_finite() && g.is_finite())
            .map(|(d, g)| (d.max(0.0), g.clamp(0.0, 1.0)))
            .collect();
        sanitized.sort_by(|a, b| a.0.total_cmp(&b.0));
        let source = self.ensure_source(entity);
        source.custom_rolloff = sanitized;
        source.rolloff_mode = RolloffMode::Custom;
    }

    pub fn custom_rolloff(&self, entity: EntityId) -> &[(f32, f32)] {
        self.sources
            .get(&entity)
            .map_or(&[], |s| s.custom_rolloff.as_slice())
    }

    pub fn set_source_time(&mut self, entity: EntityId, time: f64) {
        let sample_rate = self.source_sample_rate(entity);
        let duration = self.effective_duration(entity);
        let source = self.ensure_source(entity);
        let clamped = if time.is_finite() { time.max(0.0) } else { 0.0 };
        source.time = if let Some(d) = duration {
            clamped.min(d)
        } else {
            clamped
        };
        source.sample_cursor = source.time * f64::from(sample_rate);
    }

    pub fn source_time(&self, entity: EntityId) -> f64 {
        self.sources.get(&entity).map(|s| s.time).unwrap_or(0.0)
    }

    pub fn set_source_position(&mut self, entity: EntityId, position: [f32; 3]) {
        let source = self.ensure_source(entity);
        if position.iter().all(|v| v.is_finite()) {
            source.position = position;
        }
    }

    pub fn source_position(&self, entity: EntityId) -> [f32; 3] {
        self.sources
            .get(&entity)
            .map(|s| s.position)
            .unwrap_or([0.0, 0.0, 0.0])
    }

    pub fn set_ignore_time_scale(&mut self, entity: EntityId, ignore: bool) {
        let source = self.ensure_source(entity);
        source.ignore_time_scale = ignore;
    }

    pub fn ignore_time_scale(&self, entity: EntityId) -> bool {
        self.sources
            .get(&entity)
            .map(|s| s.ignore_time_scale)
            .unwrap_or(false)
    }

    pub fn source_state(&self, entity: EntityId) -> AudioSourceState {
        self.sources
            .get(&entity)
            .map(|s| s.state)
            .unwrap_or(AudioSourceState::Stopped)
    }

    pub fn inaudible_reason(&self, entity: EntityId) -> Option<SilenceReason> {
        let Some(source) = self.sources.get(&entity) else {
            return Some(SilenceReason::Stopped);
        };
        if source.unsupported_clip || source.state == AudioSourceState::Failed {
            return Some(SilenceReason::UnsupportedClip);
        }
        match source.state {
            AudioSourceState::Paused => return Some(SilenceReason::Paused),
            AudioSourceState::Virtualized => return Some(SilenceReason::Virtualized),
            AudioSourceState::Stopped | AudioSourceState::Scheduled | AudioSourceState::Loading => {
                return Some(SilenceReason::Stopped)
            }
            AudioSourceState::Completed => return Some(SilenceReason::Completed),
            AudioSourceState::Failed => return Some(SilenceReason::UnsupportedClip),
            AudioSourceState::Playing => {}
        }
        if self.listener.is_none() {
            return Some(SilenceReason::NoListener);
        }
        if source.mute {
            return Some(SilenceReason::Muted);
        }
        if source.volume <= 0.0 {
            return Some(SilenceReason::ZeroVolume);
        }
        if self.gameplay_paused && !self.mixer.is_pause_exempt(self.resolved_group(entity)) {
            return Some(SilenceReason::GameplayPaused);
        }
        if self.bus_is_muted(self.resolved_group(entity)) {
            return Some(SilenceReason::Muted);
        }
        if source.spatial_blend > 0.0 {
            let dist = self.distance_to_listener(source.position);
            if dist >= source.max_distance {
                return Some(SilenceReason::OutOfRange);
            }
        }
        None
    }

    pub fn source_gains(&self, entity: EntityId) -> Option<(f32, f32)> {
        let source = self.sources.get(&entity)?;
        if source.mute || source.volume <= 0.0 || self.listener.is_none() {
            return Some((0.0, 0.0));
        }
        let b = source.spatial_blend.clamp(0.0, 1.0);
        let dist = self.distance_to_listener(source.position);
        let attenuation_3d = compute_distance_attenuation(source, dist);
        let distance_gain = (1.0 - b) + b * attenuation_3d;
        let pan_3d = self.compute_pan_3d(source.position);
        let pan_left = (1.0 - b) + b * (0.5 * (1.0 - pan_3d));
        let pan_right = (1.0 - b) + b * (0.5 * (1.0 + pan_3d));
        let base = source.volume * distance_gain;
        Some((base * pan_left, base * pan_right))
    }

    pub fn tick(&mut self, scaled_dt: f64, time_scale: f64) {
        if self.application_paused || !scaled_dt.is_finite() || scaled_dt < 0.0 {
            return;
        }
        let scale = if time_scale.is_finite() {
            time_scale.max(0.0)
        } else {
            0.0
        };
        let entities: Vec<EntityId> = self.sources.keys().copied().collect();
        let mut any_completed = false;

        for entity in entities {
            if self.advance_source(entity, scaled_dt, scale) {
                any_completed = true;
            }
        }

        if any_completed {
            self.recompute_virtualization();
        }
    }

    fn advance_source(&mut self, entity: EntityId, scaled_dt: f64, scale: f64) -> bool {
        let duration = self.effective_duration(entity);
        let sample_rate = self.source_sample_rate(entity);
        let pitch = f64::from(self.effective_pitch(entity)).max(0.0);
        let group = self.resolved_group(entity);
        let unscaled_group = self.mixer.is_pause_exempt(group);
        let Some(source) = self.sources.get_mut(&entity) else {
            return false;
        };
        if source.state != AudioSourceState::Playing
            && source.state != AudioSourceState::Virtualized
        {
            return false;
        }
        if self.gameplay_paused && !unscaled_group {
            return false;
        }
        let dt = if source.ignore_time_scale || unscaled_group {
            scaled_dt
        } else {
            scaled_dt * scale
        };
        let delta = dt * pitch;
        if delta <= 0.0 {
            return false;
        }
        source.time += delta;
        let mut completed = false;
        if let Some(d) = duration {
            if d > 0.0 && source.time >= d {
                if source.looping && !source.one_shot_active {
                    source.time %= d;
                } else {
                    source.time = d;
                    source.wants_play = false;
                    source.one_shot_active = false;
                    source.state = AudioSourceState::Completed;
                    completed = true;
                }
            }
        }
        source.sample_cursor = source.time * f64::from(sample_rate);
        completed
    }

    pub fn mix(&mut self, n_frames: usize) -> Vec<f32> {
        let mut output = vec![0.0f32; n_frames * OUTPUT_CHANNELS];
        self.mix_into(&mut output);
        output
    }

    pub fn mix_into(&mut self, output: &mut [f32]) {
        let n_frames = output.len() / OUTPUT_CHANNELS;
        output.fill(0.0);
        if n_frames == 0 {
            return;
        }
        let mut any_completed = false;
        let start_sample = self.mixer_sample;
        let end_sample = start_sample + n_frames as u64;

        if self.advance_scheduled_sources(start_sample, end_sample) {
            self.recompute_virtualization();
        }

        self.reverb_send.clear();
        if self.reverb.is_some() {
            self.reverb_send.resize(n_frames * OUTPUT_CHANNELS, 0.0);
        }

        let filtered = self.mixer.groups_with_lowpass(start_sample, end_sample);
        if filtered.is_empty() {
            for index in 0..self.source_order.len() {
                let entity = self.source_order[index];
                if self.render_source(entity, output, start_sample, n_frames, true) {
                    any_completed = true;
                }
            }
        } else {
            let mut buses: Vec<Vec<f32>> = filtered
                .iter()
                .map(|_| vec![0.0; n_frames * OUTPUT_CHANNELS])
                .collect();
            for index in 0..self.source_order.len() {
                let entity = self.source_order[index];
                let group = self.resolved_group(entity);
                match filtered.iter().position(|candidate| *candidate == group) {
                    Some(slot) => {
                        let bus = &mut buses[slot];
                        if self.render_source(entity, bus, start_sample, n_frames, false) {
                            any_completed = true;
                        }
                    }
                    None => {
                        if self.render_source(entity, output, start_sample, n_frames, true) {
                            any_completed = true;
                        }
                    }
                }
            }
            for (slot, group) in filtered.iter().enumerate() {
                let bus = &mut buses[slot];
                self.apply_group_bus(*group, bus, output, start_sample, n_frames);
            }
        }

        if let Some(reverb) = self.reverb.as_mut() {
            reverb.process_block(&self.reverb_send, output);
        }

        self.mixer_sample = end_sample;
        self.mixer.advance_to(end_sample);
        if any_completed {
            self.recompute_virtualization();
        }
    }

    fn render_source(
        &mut self,
        entity: EntityId,
        output: &mut [f32],
        start_sample: u64,
        n_frames: usize,
        apply_bus: bool,
    ) -> bool {
        let Some(source_summary) = self.sources.get(&entity) else {
            return false;
        };
        let scheduled_sample = source_summary.scheduled_sample;
        let music = source_summary.music;
        let clip_id = source_summary.clip;
        let render_offset = match scheduled_sample {
            Some(scheduled) if scheduled > start_sample => (scheduled - start_sample) as usize,
            _ => 0,
        };
        if render_offset >= n_frames {
            return false;
        }
        if self.inaudible_reason(entity).is_some() {
            return false;
        }
        let Some(gains) = self.source_gains(entity) else {
            return false;
        };
        let group = self.resolved_group(entity);
        let pitch_base = self
            .source(entity)
            .map(|source| source.pitch.max(0.0))
            .unwrap_or(1.0)
            * self.doppler_multiplier(entity);
        let render = SourceRender {
            output,
            start_sample,
            n_frames,
            render_offset,
            group,
            apply_bus,
            gains,
            pitch_base,
        };
        if let Some(stream_id) = music {
            return self.render_music_source(entity, stream_id, render);
        }
        let Some(clip_id) = clip_id else {
            return false;
        };
        self.render_clip_source(entity, clip_id, render)
    }

    fn render_music_source(
        &mut self,
        entity: EntityId,
        stream_id: MusicStreamId,
        render: SourceRender<'_>,
    ) -> bool {
        let SourceRender {
            output,
            start_sample,
            n_frames,
            render_offset,
            group,
            apply_bus,
            gains,
            ..
        } = render;
        let AudioWorld {
            sources,
            filters,
            mixer,
            master_volume,
            music_streams,
            reverb,
            reverb_send,
            ..
        } = self;
        let Some(stream) = music_streams.get_mut(&stream_id) else {
            return false;
        };
        let Some(source) = sources.get_mut(&entity) else {
            return false;
        };
        let mut chain = filters.get_mut(&entity);
        let reverb_mix = if reverb.is_some() {
            source.reverb_mix
        } else {
            0.0
        };
        let looping = source.looping && !source.one_shot_active;
        for frame_out in render_offset..n_frames {
            let sample_index = start_sample + frame_out as u64;
            let bus = *master_volume * mixer.effective_volume_at(group, sample_index);
            let out_l = if apply_bus { gains.0 * bus } else { gains.0 };
            let out_r = if apply_bus { gains.1 * bus } else { gains.1 };
            let send_l = gains.0 * bus;
            let send_r = gains.1 * bus;
            let Some((sample_l, sample_r)) = stream.next_frame(looping) else {
                source.wants_play = false;
                source.one_shot_active = false;
                source.state = AudioSourceState::Completed;
                return true;
            };
            let (sample_l, sample_r) = apply_filter_chain(chain.as_deref_mut(), sample_l, sample_r);
            output[frame_out * OUTPUT_CHANNELS] += sample_l * out_l;
            output[frame_out * OUTPUT_CHANNELS + 1] += sample_r * out_r;
            if reverb_mix > 0.0 {
                reverb_send[frame_out * OUTPUT_CHANNELS] += sample_l * send_l * reverb_mix;
                reverb_send[frame_out * OUTPUT_CHANNELS + 1] += sample_r * send_r * reverb_mix;
            }
            source.sample_cursor += 1.0;
            source.time = source.sample_cursor / f64::from(stream.sample_rate());
        }
        false
    }

    fn apply_group_bus(
        &mut self,
        group: usize,
        bus: &mut [f32],
        output: &mut [f32],
        start_sample: u64,
        n_frames: usize,
    ) {
        let AudioWorld {
            mixer,
            group_filters,
            master_volume,
            ..
        } = self;
        for frame in 0..n_frames {
            let sample_index = start_sample + frame as u64;
            let cutoff = mixer.effective_lowpass_at(group, sample_index);
            let gain = *master_volume * mixer.effective_volume_at(group, sample_index);
            let (left, right) = group_filters.process(
                group,
                mixer.sample_rate(),
                cutoff,
                bus[frame * OUTPUT_CHANNELS],
                bus[frame * OUTPUT_CHANNELS + 1],
            );
            output[frame * OUTPUT_CHANNELS] += left * gain;
            output[frame * OUTPUT_CHANNELS + 1] += right * gain;
        }
    }

    fn render_clip_source(
        &mut self,
        entity: EntityId,
        clip_id: AudioClipId,
        render: SourceRender<'_>,
    ) -> bool {
        let SourceRender {
            output,
            start_sample,
            n_frames,
            render_offset,
            group,
            apply_bus,
            gains,
            pitch_base,
        } = render;
        let AudioWorld {
            clips,
            sources,
            filters,
            mixer,
            master_volume,
            reverb,
            reverb_send,
            ..
        } = self;
        let Some(clip) = clips.get(&clip_id) else {
            return false;
        };
        let total_frames = clip.frame_count();
        if total_frames == 0 || clip.sample_rate == 0 {
            return false;
        }
        let clip_duration = clip.duration;
        let clip_channels = clip.channels;
        let Some(source) = sources.get_mut(&entity) else {
            return false;
        };
        let mut chain = filters.get_mut(&entity);
        let reverb_mix = if reverb.is_some() {
            source.reverb_mix
        } else {
            0.0
        };

        for frame_out in render_offset..n_frames {
            let sample_index = start_sample + frame_out as u64;
            let bus = *master_volume * mixer.effective_volume_at(group, sample_index);
            let out_l = if apply_bus { gains.0 * bus } else { gains.0 };
            let out_r = if apply_bus { gains.1 * bus } else { gains.1 };
            let send_l = gains.0 * bus;
            let send_r = gains.1 * bus;
            let step = f64::from(
                (pitch_base * mixer.effective_pitch_at(group, sample_index))
                    .clamp(0.0, MAX_EFFECTIVE_PITCH),
            )
            .max(0.0);
            let Some(frame_idx) = clip_frame_index(source, total_frames, clip_duration) else {
                return true;
            };
            let (sample_l, sample_r) = clip_frame_samples(clip, frame_idx, clip_channels);
            let (sample_l, sample_r) = apply_filter_chain(chain.as_deref_mut(), sample_l, sample_r);

            output[frame_out * OUTPUT_CHANNELS] += sample_l * out_l;
            output[frame_out * OUTPUT_CHANNELS + 1] += sample_r * out_r;
            if reverb_mix > 0.0 {
                reverb_send[frame_out * OUTPUT_CHANNELS] += sample_l * send_l * reverb_mix;
                reverb_send[frame_out * OUTPUT_CHANNELS + 1] += sample_r * send_r * reverb_mix;
            }

            source.sample_cursor += step;
            if source.sample_cursor >= total_frames as f64 {
                if source.looping && !source.one_shot_active {
                    source.sample_cursor %= total_frames as f64;
                } else if frame_out + 1 == n_frames {
                    source.time = clip_duration;
                    source.sample_cursor = total_frames as f64;
                    source.wants_play = false;
                    source.one_shot_active = false;
                    source.state = AudioSourceState::Completed;
                    return true;
                }
            }
            source.time = source.sample_cursor / f64::from(clip.sample_rate);
        }
        false
    }

    fn advance_scheduled_sources(&mut self, start_sample: u64, end_sample: u64) -> bool {
        let mut promoted = false;
        for source in self.sources.values_mut() {
            let Some(scheduled) = source.scheduled_sample else {
                continue;
            };
            if source.state == AudioSourceState::Scheduled && scheduled < end_sample {
                source.state = AudioSourceState::Playing;
                promoted = true;
            }
            if scheduled < start_sample {
                source.scheduled_sample = None;
            }
        }
        promoted
    }

    fn effective_duration(&self, entity: EntityId) -> Option<f64> {
        let source = self.sources.get(&entity)?;
        if let Some(clip_id) = source.clip {
            if let Some(clip) = self.clips.get(&clip_id) {
                return Some(clip.duration);
            }
        }
        source.custom_duration
    }

    fn source_sample_rate(&self, entity: EntityId) -> u32 {
        self.sources
            .get(&entity)
            .and_then(|s| s.clip)
            .and_then(|id| self.clips.get(&id))
            .map(|c| c.sample_rate)
            .unwrap_or(44100)
    }

    fn distance_to_listener(&self, source_pos: [f32; 3]) -> f32 {
        let Some(listener) = self.listener else {
            return 0.0;
        };
        let dx = source_pos[0] - listener.position[0];
        let dy = source_pos[1] - listener.position[1];
        let dz = source_pos[2] - listener.position[2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    fn compute_pan_3d(&self, source_pos: [f32; 3]) -> f32 {
        let Some(listener) = self.listener else {
            return 0.0;
        };
        let dx = source_pos[0] - listener.position[0];
        let dy = source_pos[1] - listener.position[1];
        let dz = source_pos[2] - listener.position[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist <= 1e-6 {
            return 0.0;
        }
        let dir = [dx / dist, dy / dist, dz / dist];
        let up = [0.0f32, 1.0, 0.0];
        let f = listener.forward;
        let rx = up[1] * f[2] - up[2] * f[1];
        let ry = up[2] * f[0] - up[0] * f[2];
        let rz = up[0] * f[1] - up[1] * f[0];
        let r_len = (rx * rx + ry * ry + rz * rz).sqrt();
        let right = if r_len > 1e-6 {
            [rx / r_len, ry / r_len, rz / r_len]
        } else {
            [1.0, 0.0, 0.0]
        };
        let dot = dir[0] * right[0] + dir[1] * right[1] + dir[2] * right[2];
        dot.clamp(-1.0, 1.0)
    }

    fn recompute_virtualization(&mut self) {
        let mut active: Vec<(u8, EntityId)> = self
            .sources
            .iter()
            .filter_map(|(entity, source)| {
                if source.wants_play
                    && (source.state == AudioSourceState::Playing
                        || source.state == AudioSourceState::Virtualized)
                {
                    Some((source.priority, *entity))
                } else {
                    None
                }
            })
            .collect();

        active.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        for (idx, (_, entity)) in active.into_iter().enumerate() {
            if let Some(source) = self.sources.get_mut(&entity) {
                if idx < self.max_real_voices {
                    source.state = AudioSourceState::Playing;
                } else {
                    source.state = AudioSourceState::Virtualized;
                }
            }
        }
    }
}

fn clip_frame_index(
    source: &mut AudioSource,
    total_frames: usize,
    clip_duration: f64,
) -> Option<usize> {
    let mut frame_idx = source.sample_cursor.floor() as usize;
    if frame_idx >= total_frames {
        if source.looping && !source.one_shot_active {
            frame_idx %= total_frames;
            source.sample_cursor %= total_frames as f64;
        } else {
            source.time = clip_duration;
            source.sample_cursor = total_frames as f64;
            source.wants_play = false;
            source.one_shot_active = false;
            source.state = AudioSourceState::Completed;
            return None;
        }
    }
    Some(frame_idx)
}

fn clip_frame_samples(clip: &AudioClip, frame_idx: usize, channels: u16) -> (f32, f32) {
    if channels == 1 {
        let sample = clip.samples.get(frame_idx).copied().unwrap_or(0.0);
        (sample, sample)
    } else {
        let left = clip.samples.get(frame_idx * 2).copied().unwrap_or(0.0);
        let right = clip.samples.get(frame_idx * 2 + 1).copied().unwrap_or(0.0);
        (left, right)
    }
}

fn apply_filter_chain(chain: Option<&mut FilterChain>, left: f32, right: f32) -> (f32, f32) {
    match chain {
        Some(filter) => filter.process(left, right),
        None => (left, right),
    }
}

fn compute_distance_attenuation(source: &AudioSource, dist: f32) -> f32 {
    if dist >= source.max_distance || source.max_distance <= 0.0 {
        return 0.0;
    }
    match source.rolloff_mode {
        RolloffMode::Logarithmic => {
            let min_d = source.min_distance.max(1e-6);
            if dist <= min_d {
                1.0
            } else {
                (min_d / dist).clamp(0.0, 1.0)
            }
        }
        RolloffMode::Linear => {
            if dist <= source.min_distance {
                1.0
            } else if source.max_distance <= source.min_distance {
                0.0
            } else {
                ((source.max_distance - dist) / (source.max_distance - source.min_distance))
                    .clamp(0.0, 1.0)
            }
        }
        RolloffMode::Custom => {
            sample_custom_rolloff(&source.custom_rolloff, dist, source.max_distance)
        }
    }
}

fn sample_custom_rolloff(points: &[(f32, f32)], dist: f32, max_distance: f32) -> f32 {
    let Some(first) = points.first() else {
        return 0.0;
    };
    let Some(last) = points.last() else {
        return 0.0;
    };
    let query = if last.0 <= 1.0 + 1e-6 && max_distance > 1.0 + 1e-6 {
        (dist / max_distance).clamp(0.0, 1.0)
    } else {
        dist
    };
    if query <= first.0 {
        return first.1.clamp(0.0, 1.0);
    }
    if query >= last.0 {
        return last.1.clamp(0.0, 1.0);
    }
    for window in points.windows(2) {
        let (x0, y0) = window[0];
        let (x1, y1) = window[1];
        if query >= x0 && query <= x1 {
            let span = x1 - x0;
            if span <= 1e-6 {
                return y1.clamp(0.0, 1.0);
            }
            let t = (query - x0) / span;
            return (y0 + t * (y1 - y0)).clamp(0.0, 1.0);
        }
    }
    last.1.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use unitas_core::EntityId;

    fn build_wav(
        audio_format: u16,
        channels: u16,
        sample_rate: u32,
        bits_per_sample: u16,
        pcm_samples: &[i16],
        extra_chunk: Option<(&[u8; 4], &[u8])>,
    ) -> Vec<u8> {
        let byte_rate = sample_rate * u32::from(channels) * (u32::from(bits_per_sample) / 8);
        let block_align = channels * (bits_per_sample / 8);
        let data_size = (pcm_samples.len() * 2) as u32;
        let extra_len = extra_chunk
            .map(|(_, data)| 8 + data.len() as u32 + (data.len() as u32 % 2))
            .unwrap_or(0);
        let riff_size = 4 + (8 + 16) + extra_len + (8 + data_size);

        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&riff_size.to_le_bytes());
        bytes.extend_from_slice(b"WAVE");

        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&audio_format.to_le_bytes());
        bytes.extend_from_slice(&channels.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&byte_rate.to_le_bytes());
        bytes.extend_from_slice(&block_align.to_le_bytes());
        bytes.extend_from_slice(&bits_per_sample.to_le_bytes());

        if let Some((tag, chunk_data)) = extra_chunk {
            bytes.extend_from_slice(tag);
            bytes.extend_from_slice(&(chunk_data.len() as u32).to_le_bytes());
            bytes.extend_from_slice(chunk_data);
            if chunk_data.len() % 2 == 1 {
                bytes.push(0);
            }
        }

        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_size.to_le_bytes());
        for sample in pcm_samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn parse_wav_parses_16bit_mono_and_stereo_with_extra_chunks() -> Result<(), AudioError> {
        let mono_bytes = build_wav(
            1,
            1,
            44100,
            16,
            &[0, 16384, -16384, -32768],
            Some((b"JUNK", &[1, 2, 3])),
        );
        let mono = parse_wav(&mono_bytes)?;
        assert_eq!(mono.channels, 1);
        assert_eq!(mono.sample_rate, 44100);
        assert_eq!(mono.frame_count(), 4);
        assert!((mono.duration - (4.0 / 44100.0)).abs() < 1e-9);
        assert!((mono.samples[0] - 0.0).abs() < 1e-6);
        assert!((mono.samples[1] - 0.5).abs() < 1e-6);
        assert!((mono.samples[2] - (-0.5)).abs() < 1e-6);
        assert!((mono.samples[3] - (-1.0)).abs() < 1e-6);

        let stereo_bytes = build_wav(1, 2, 48000, 16, &[16384, -16384, 8192, -8192], None);
        let stereo = parse_wav(&stereo_bytes)?;
        assert_eq!(stereo.channels, 2);
        assert_eq!(stereo.sample_rate, 48000);
        assert_eq!(stereo.frame_count(), 2);
        assert!((stereo.duration - (2.0 / 48000.0)).abs() < 1e-9);
        assert_eq!(stereo.samples.len(), 4);
        Ok(())
    }

    #[test]
    fn parse_wav_rejects_ogg_mp3_and_non_pcm_wav_with_named_unsupported_format() {
        let ogg_res = parse_wav(b"OggS\x00\x02\x00\x00\x00\x00\x00\x00");
        assert!(
            matches!(ogg_res, Err(AudioError::UnsupportedFormat(ref msg)) if msg.contains("OGG"))
        );

        let mp3_id3_res = parse_wav(b"ID3\x04\x00\x00\x00\x00\x00\x00");
        assert!(
            matches!(mp3_id3_res, Err(AudioError::UnsupportedFormat(ref msg)) if msg.contains("MP3"))
        );

        let mp3_sync_res = parse_wav(&[0xFF, 0xFB, 0x90, 0x64, 0x00]);
        assert!(
            matches!(mp3_sync_res, Err(AudioError::UnsupportedFormat(ref msg)) if msg.contains("MP3"))
        );

        let float_wav = build_wav(3, 1, 44100, 16, &[0, 0], None);
        let float_res = parse_wav(&float_wav);
        assert!(
            matches!(float_res, Err(AudioError::UnsupportedFormat(ref msg)) if msg.contains('3'))
        );

        let bit24_wav = build_wav(1, 1, 44100, 24, &[0, 0, 0], None);
        let bit24_res = parse_wav(&bit24_wav);
        assert!(matches!(bit24_res, Err(AudioError::UnsupportedFormat(_))));

        let ch4_wav = build_wav(1, 4, 44100, 16, &[0, 0, 0, 0], None);
        let ch4_res = parse_wav(&ch4_wav);
        assert!(matches!(ch4_res, Err(AudioError::UnsupportedFormat(_))));
    }

    #[test]
    fn loop_wraps_with_no_sample_loss_and_pause_resume_and_pitch_work() {
        let mut world = AudioWorld::new();
        let clip = AudioClip {
            channels: 1,
            sample_rate: 4,
            samples: vec![0.25, 0.5, 0.75, 1.0],
            duration: 1.0,
        };
        let clip_id = world.register_clip(clip);
        let entity = EntityId::new(1);
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
        world.set_looping(entity, true);
        world.play(entity, false);

        let mixed = world.mix(8);
        assert_eq!(mixed.len(), 16);
        let expected_frames = [0.25, 0.5, 0.75, 1.0, 0.25, 0.5, 0.75, 1.0];
        for (frame_idx, expected) in expected_frames.iter().enumerate() {
            let left = mixed[frame_idx * 2];
            let right = mixed[frame_idx * 2 + 1];
            assert!((left - expected).abs() < 1e-6);
            assert!((right - expected).abs() < 1e-6);
        }

        world.stop(entity);
        assert_eq!(world.source_state(entity), AudioSourceState::Stopped);
        world.set_looping(entity, false);
        world.play(entity, false);
        world.tick(0.25, 1.0);
        assert!((world.source_time(entity) - 0.25).abs() < 1e-9);

        world.pause(entity);
        assert_eq!(world.source_state(entity), AudioSourceState::Paused);
        world.tick(0.5, 1.0);
        assert!((world.source_time(entity) - 0.25).abs() < 1e-9);

        world.unpause(entity);
        assert_eq!(world.source_state(entity), AudioSourceState::Playing);
        world.set_pitch(entity, 2.0);
        world.tick(0.25, 1.0);
        assert!((world.source_time(entity) - 0.75).abs() < 1e-9);

        world.tick(0.25, 1.0);
        assert_eq!(world.source_state(entity), AudioSourceState::Completed);
        assert!((world.source_time(entity) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn time_scale_zero_freezes_scaled_source_while_unscaled_advances() {
        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: 100,
            samples: vec![0.5; 200],
            duration: 2.0,
        });

        let scaled = EntityId::new(10);
        let unscaled = EntityId::new(11);
        world.ensure_source(scaled);
        world.set_source_clip(scaled, Some(clip_id));
        world.play(scaled, false);

        world.ensure_source(unscaled);
        world.set_source_clip(unscaled, Some(clip_id));
        world.set_ignore_time_scale(unscaled, true);
        world.play(unscaled, false);

        world.tick(0.5, 0.0);
        assert!((world.source_time(scaled) - 0.0).abs() < 1e-9);
        assert!((world.source_time(unscaled) - 0.5).abs() < 1e-9);

        world.set_application_paused(true);
        world.tick(0.5, 1.0);
        assert!((world.source_time(scaled) - 0.0).abs() < 1e-9);
        assert!((world.source_time(unscaled) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn spatial_gain_and_pan_move_monotonically_and_2d_ignores_distance() {
        let mut world = AudioWorld::new();
        world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

        let src_3d = EntityId::new(20);
        world.ensure_source(src_3d);
        world.set_spatial_blend(src_3d, 1.0);
        world.set_min_distance(src_3d, 1.0);
        world.set_max_distance(src_3d, 11.0);
        world.play(src_3d, false);

        assert_gain_falls_with_distance(&mut world, src_3d);
        assert_pan_follows_azimuth(&mut world, src_3d);
        assert_2d_source_ignores_distance(&mut world);
    }

    fn assert_gain_falls_with_distance(world: &mut AudioWorld, entity: EntityId) {
        let distances = [0.0f32, 1.0, 3.5, 6.0, 8.5, 11.0];
        let mut prev_total = f32::MAX;
        for d in distances {
            world.set_source_position(entity, [0.0, 0.0, d]);
            let (left, right) = world.source_gains(entity).unwrap_or((0.0, 0.0));
            let total = left + right;
            assert!(total <= prev_total + 1e-6);
            prev_total = total;
        }
        assert!(prev_total.abs() < 1e-6);
        assert_eq!(
            world.inaudible_reason(entity),
            Some(SilenceReason::OutOfRange)
        );
    }

    fn assert_pan_follows_azimuth(world: &mut AudioWorld, entity: EntityId) {
        let azimuth_x = [-5.0f32, -2.0, 0.0, 2.0, 5.0];
        let mut prev_pan_ratio = -1.0f32;
        for x in azimuth_x {
            world.set_source_position(entity, [x, 0.0, 5.0]);
            let (left, right) = world.source_gains(entity).unwrap_or((0.0, 0.0));
            let total = left + right;
            assert!(total > 0.0);
            let pan_ratio = right / total;
            assert!(pan_ratio > prev_pan_ratio);
            prev_pan_ratio = pan_ratio;
        }
        world.set_source_position(entity, [-5.0, 0.0, 0.0]);
        let (full_l_left, full_l_right) = world.source_gains(entity).unwrap_or((0.0, 0.0));
        assert!(full_l_left > 0.0);
        assert!(full_l_right.abs() < 1e-6);
        world.set_source_position(entity, [5.0, 0.0, 0.0]);
        let (full_r_left, full_r_right) = world.source_gains(entity).unwrap_or((0.0, 0.0));
        assert!(full_r_left.abs() < 1e-6);
        assert!(full_r_right > 0.0);
    }

    fn assert_2d_source_ignores_distance(world: &mut AudioWorld) {
        let src_2d = EntityId::new(21);
        world.ensure_source(src_2d);
        world.set_spatial_blend(src_2d, 0.0);
        world.set_min_distance(src_2d, 1.0);
        world.set_max_distance(src_2d, 10.0);
        world.set_source_position(src_2d, [1000.0, 0.0, 1000.0]);
        world.play(src_2d, false);
        let (l2d, r2d) = world.source_gains(src_2d).unwrap_or((0.0, 0.0));
        assert!((l2d - 1.0).abs() < 1e-6);
        assert!((r2d - 1.0).abs() < 1e-6);
        assert_eq!(world.inaudible_reason(src_2d), None);
    }

    #[test]
    fn voice_limit_virtualizes_lowest_priority_and_promotes_when_freed() {
        let mut world = AudioWorld::new();
        world.set_max_real_voices(2);

        let high = EntityId::new(1);
        let mid = EntityId::new(2);
        let low = EntityId::new(3);

        for (entity, prio) in [(high, 10u8), (mid, 128u8), (low, 200u8)] {
            world.ensure_source(entity);
            world.set_priority(entity, prio);
            world.play(entity, false);
        }

        assert_eq!(world.source_state(high), AudioSourceState::Playing);
        assert_eq!(world.source_state(mid), AudioSourceState::Playing);
        assert_eq!(world.source_state(low), AudioSourceState::Virtualized);
        assert_eq!(
            world.inaudible_reason(low),
            Some(SilenceReason::Virtualized)
        );

        world.stop(high);
        assert_eq!(world.source_state(mid), AudioSourceState::Playing);
        assert_eq!(world.source_state(low), AudioSourceState::Playing);
        assert_eq!(world.inaudible_reason(low), None);
    }

    #[test]
    fn silence_reasons_cover_all_distinct_variants() {
        let mut world = AudioWorld::new();
        let e = EntityId::new(100);
        world.ensure_source(e);

        assert_eq!(world.inaudible_reason(e), Some(SilenceReason::Stopped));

        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: 10,
            samples: vec![1.0; 10],
            duration: 1.0,
        });
        world.set_source_clip(e, Some(clip_id));
        world.play(e, false);
        assert_eq!(world.inaudible_reason(e), None);

        world.pause(e);
        assert_eq!(world.inaudible_reason(e), Some(SilenceReason::Paused));
        world.unpause(e);

        world.set_mute(e, true);
        assert_eq!(world.inaudible_reason(e), Some(SilenceReason::Muted));
        world.set_mute(e, false);

        world.set_volume(e, 0.0);
        assert_eq!(world.inaudible_reason(e), Some(SilenceReason::ZeroVolume));
        world.set_volume(e, 1.0);

        world.set_spatial_blend(e, 1.0);
        world.set_max_distance(e, 5.0);
        world.set_source_position(e, [0.0, 0.0, 10.0]);
        assert_eq!(world.inaudible_reason(e), Some(SilenceReason::OutOfRange));
        world.set_source_position(e, [0.0, 0.0, 0.0]);

        world.clear_listener();
        assert_eq!(world.inaudible_reason(e), Some(SilenceReason::NoListener));
        world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

        world.tick(1.5, 1.0);
        assert_eq!(world.inaudible_reason(e), Some(SilenceReason::Completed));

        world.mark_source_unsupported_clip(e);
        assert_eq!(world.source_state(e), AudioSourceState::Failed);
        assert_eq!(
            world.inaudible_reason(e),
            Some(SilenceReason::UnsupportedClip)
        );
    }

    const OGG_FIXTURE: &[u8] = include_bytes!("../tests/fixtures/sine_mono.ogg");

    fn reference_ogg_samples() -> Result<(u16, Vec<i16>), AudioError> {
        let clip = unitas_asset::audio_import::decode_ogg_vorbis(OGG_FIXTURE)
            .map_err(|err| AudioError::UnsupportedFormat(err.to_string()))?;
        Ok((clip.channels, clip.samples))
    }

    #[test]
    fn streamed_ogg_loop_repeats_with_no_gap_or_overrun_at_the_seam() -> Result<(), AudioError> {
        let (channels, reference) = reference_ogg_samples()?;
        assert_eq!(channels, 1);
        let total_frames = reference.len();
        assert!(total_frames > 0);

        let mut world = AudioWorld::new();
        let stream_id = world.load_music_bytes(OGG_FIXTURE)?;
        let entity = EntityId::new(1);
        world.ensure_source(entity);
        world.set_source_music(entity, Some(stream_id));
        world.set_source_group(entity, AudioMixerGroup::Music);
        world.set_looping(entity, true);
        world.play(entity, false);

        let mixed = world.mix(total_frames * 2);
        assert_eq!(mixed.len(), total_frames * 4);
        for frame in 0..total_frames * 2 {
            let expected = (f32::from(reference[frame % total_frames]) / 32768.0).clamp(-1.0, 1.0);
            assert_eq!(mixed[frame * 2], expected, "left sample at frame {frame}");
            assert_eq!(
                mixed[frame * 2 + 1],
                expected,
                "right sample at frame {frame}"
            );
        }
        assert_eq!(world.source_state(entity), AudioSourceState::Playing);

        world.set_gameplay_paused(true);
        let silenced = world.mix(total_frames);
        assert!(silenced.iter().all(|sample| *sample == 0.0));
        world.set_gameplay_paused(false);
        Ok(())
    }

    #[test]
    fn streamed_ogg_without_loop_completes_pads_silence_and_replays_from_start(
    ) -> Result<(), AudioError> {
        let (channels, reference) = reference_ogg_samples()?;
        let total_frames = reference.len() / usize::from(channels);

        let mut world = AudioWorld::new();
        let stream_id = world.load_music_bytes(OGG_FIXTURE)?;
        let entity = EntityId::new(2);
        world.ensure_source(entity);
        world.set_source_music(entity, Some(stream_id));
        world.set_source_group(entity, AudioMixerGroup::Music);
        world.play(entity, false);

        let mixed = world.mix(total_frames + 8);
        assert_eq!(mixed.len(), (total_frames + 8) * 2);
        for tail in 0..8 {
            let index = (total_frames + tail) * 2;
            assert_eq!(mixed[index], 0.0);
            assert_eq!(mixed[index + 1], 0.0);
        }
        assert_eq!(world.source_state(entity), AudioSourceState::Completed);

        world.play(entity, false);
        assert_eq!(world.source_state(entity), AudioSourceState::Playing);
        let remixed = world.mix(4);
        for frame in 0..4.min(total_frames) {
            let expected = f32::from(reference[frame]) / 32768.0;
            assert_eq!(remixed[frame * 2], expected);
        }
        Ok(())
    }

    fn setup_group_gains_world() -> (AudioWorld, EntityId, EntityId) {
        let mut world = AudioWorld::new();
        assert_eq!(world.master_volume(), 1.0);
        assert_eq!(world.group_volume(AudioMixerGroup::Sfx), 1.0);

        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: 100,
            samples: vec![0.5; 400],
            duration: 4.0,
        });
        let sfx = EntityId::new(10);
        let menu = EntityId::new(11);
        for entity in [sfx, menu] {
            world.ensure_source(entity);
            world.set_source_clip(entity, Some(clip_id));
            world.play(entity, false);
        }
        world.set_source_group(menu, AudioMixerGroup::Menu);
        assert_eq!(world.source_group(menu), AudioMixerGroup::Menu);
        assert_eq!(world.source_group(sfx), AudioMixerGroup::Sfx);
        (world, sfx, menu)
    }

    #[test]
    fn group_gains_apply_only_to_their_own_bus() {
        let (mut world, _sfx, _menu) = setup_group_gains_world();
        let baseline = world.mix(4);

        world.set_group_volume(AudioMixerGroup::Music, 0.1);
        world.set_group_volume(AudioMixerGroup::Menu, 0.5);
        let after_menu = world.mix(4);
        for frame in 0..4 {
            assert!((after_menu[frame * 2] - 0.75).abs() < 1e-6);
            assert!((after_menu[frame * 2 + 1] - 0.75).abs() < 1e-6);
        }

        world.set_group_volume(AudioMixerGroup::Sfx, 0.25);
        let after_sfx = world.mix(4);
        for frame in 0..4 {
            assert!((after_sfx[frame * 2] - (0.125 + 0.25)).abs() < 1e-6);
        }

        world.set_master_volume(0.5);
        let after_master = world.mix(4);
        for frame in 0..4 {
            assert!((after_master[frame * 2] - (0.0625 + 0.125)).abs() < 1e-6);
        }

        world.set_group_volume(AudioMixerGroup::Sfx, 1.0);
        world.set_group_volume(AudioMixerGroup::Menu, 1.0);
        world.set_master_volume(1.0);
        let restored = world.mix(4);
        for frame in 0..4 {
            assert!((restored[frame * 2] - baseline[frame * 2]).abs() < 1e-6);
        }
    }

    fn setup_gameplay_pause_world() -> (AudioWorld, EntityId, EntityId, EntityId) {
        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: 100,
            samples: vec![0.1, 0.2, 0.3, 0.4, 0.0, 0.0, 0.0, 0.0],
            duration: 0.08,
        });
        let music_entity = EntityId::new(20);
        let sfx_entity = EntityId::new(21);
        let menu_entity = EntityId::new(22);
        for entity in [music_entity, sfx_entity, menu_entity] {
            world.ensure_source(entity);
            world.set_source_clip(entity, Some(clip_id));
        }
        world.set_source_group(music_entity, AudioMixerGroup::Music);
        world.set_source_group(menu_entity, AudioMixerGroup::Menu);
        for entity in [music_entity, sfx_entity, menu_entity] {
            world.play(entity, false);
        }
        (world, music_entity, sfx_entity, menu_entity)
    }

    #[test]
    fn gameplay_pause_silences_music_and_sfx_keeps_menu_and_freezes_gameplay() {
        let (mut world, music_entity, sfx_entity, menu_entity) = setup_gameplay_pause_world();

        let active = world.mix(2);
        for frame in 0..2 {
            let expected = 3.0 * [0.1f32, 0.2][frame];
            assert!((active[frame * 2] - expected).abs() < 1e-6);
        }

        world.set_gameplay_paused(true);
        assert!(world.is_gameplay_paused());
        assert_eq!(
            world.inaudible_reason(music_entity),
            Some(SilenceReason::GameplayPaused)
        );
        assert_eq!(
            world.inaudible_reason(sfx_entity),
            Some(SilenceReason::GameplayPaused)
        );
        assert_eq!(world.inaudible_reason(menu_entity), None);
        let paused = world.mix(2);
        for frame in 0..2 {
            let menu_expected = [0.3f32, 0.4][frame];
            assert!((paused[frame * 2] - menu_expected).abs() < 1e-6);
            assert!((paused[frame * 2 + 1] - menu_expected).abs() < 1e-6);
        }

        world.set_gameplay_paused(false);
        assert!(!world.is_gameplay_paused());
        assert_eq!(world.inaudible_reason(music_entity), None);
        assert_eq!(world.inaudible_reason(sfx_entity), None);
        let resumed = world.mix(2);
        for frame in 0..2 {
            let expected = 2.0 * [0.3f32, 0.4][frame];
            assert!((resumed[frame * 2] - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn gameplay_pause_tick_freezes_sfx_and_music_while_advancing_menu() {
        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: 100,
            samples: vec![0.25; 10],
            duration: 0.10,
        });
        let sfx_entity = EntityId::new(30);
        let music_entity = EntityId::new(31);
        let menu_entity = EntityId::new(32);
        for entity in [sfx_entity, music_entity, menu_entity] {
            world.ensure_source(entity);
            world.set_source_clip(entity, Some(clip_id));
        }
        world.set_source_group(music_entity, AudioMixerGroup::Music);
        world.set_source_group(menu_entity, AudioMixerGroup::Menu);
        for entity in [sfx_entity, music_entity, menu_entity] {
            world.play(entity, false);
        }

        world.set_gameplay_paused(true);
        world.tick(0.05, 0.0);
        assert_eq!(world.source(sfx_entity).map(|s| s.time), Some(0.0));
        assert_eq!(world.source(music_entity).map(|s| s.time), Some(0.0));
        assert_eq!(world.source(menu_entity).map(|s| s.time), Some(0.05));

        world.tick(0.05, 1.0);
        assert_eq!(world.source(sfx_entity).map(|s| s.time), Some(0.0));
        assert_eq!(world.source(music_entity).map(|s| s.time), Some(0.0));
        assert_eq!(
            world.source(menu_entity).map(|s| s.state),
            Some(AudioSourceState::Completed)
        );
    }

    #[test]
    fn doppler_raises_pitch_for_an_approaching_source_and_lowers_it_for_a_receding_one() {
        let mut world = AudioWorld::new();
        world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let entity = EntityId::new(50);
        world.ensure_source(entity);
        world.set_source_position(entity, [0.0, 0.0, -20.0]);

        world.set_source_velocity(entity, [0.0, 0.0, 100.0]);
        let approaching = world.doppler_multiplier(entity);
        assert!(approaching > 1.0);
        assert!((world.effective_pitch(entity) - approaching).abs() < 1e-6);
        assert!((world.effective_pitch(entity) - world.pitch(entity) * approaching).abs() < 1e-6);

        world.set_source_velocity(entity, [0.0, 0.0, -100.0]);
        let receding = world.doppler_multiplier(entity);
        assert!(receding < 1.0);
        assert!(receding > 0.0);
        assert!((world.effective_pitch(entity) - receding).abs() < 1e-6);

        world.set_source_velocity(entity, [0.0, 0.0, 0.0]);
        assert!((world.doppler_multiplier(entity) - 1.0).abs() < 1e-6);

        world.set_listener_with_velocity([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 100.0]);
        let listener_receding = world.doppler_multiplier(entity);
        assert!(listener_receding < 1.0);
        assert!((listener_receding - receding).abs() < 1e-6);
    }

    #[test]
    fn doppler_pitch_shift_changes_the_mixed_playback_rate() {
        let mut world = AudioWorld::new();
        world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: 100,
            samples: vec![0.5; 1000],
            duration: 10.0,
        });
        let entity = EntityId::new(51);
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
        world.set_source_position(entity, [0.0, 0.0, -20.0]);
        world.set_source_velocity(entity, [0.0, 0.0, 343.0]);
        world.play(entity, false);

        let multiplier = world.doppler_multiplier(entity);
        assert!((multiplier - 2.0).abs() < 1e-6);

        world.mix(10);
        let expected_time = 10.0 * f64::from(multiplier) / 100.0;
        assert!((world.source_time(entity) - expected_time).abs() < 1e-6);
    }

    #[test]
    fn scheduled_playback_starts_at_the_scheduled_mixer_sample() {
        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: 8,
            samples: vec![1.0; 8],
            duration: 1.0,
        });
        let entity = EntityId::new(52);
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));

        world.mix(2);
        assert_eq!(world.mixer_sample(), 2);
        let scheduled_at = world.mixer_sample() + 3;
        world.play_scheduled(entity, false, scheduled_at);
        assert_eq!(world.source_state(entity), AudioSourceState::Scheduled);
        assert_eq!(world.inaudible_reason(entity), Some(SilenceReason::Stopped));

        let mixed = world.mix(6);
        assert_eq!(mixed.len(), 12);
        for frame in 0..3 {
            assert_eq!(mixed[frame * 2], 0.0);
            assert_eq!(mixed[frame * 2 + 1], 0.0);
        }
        for frame in 3..6 {
            assert_eq!(mixed[frame * 2], 1.0);
            assert_eq!(mixed[frame * 2 + 1], 1.0);
        }
        assert_eq!(world.source_state(entity), AudioSourceState::Playing);
        assert_eq!(world.mixer_sample(), 8);
    }

    #[test]
    fn sources_scheduled_at_adjacent_samples_render_without_gap_or_overlap() {
        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: 8,
            samples: vec![0.25; 8],
            duration: 1.0,
        });
        let first = EntityId::new(53);
        let second = EntityId::new(54);
        for entity in [first, second] {
            world.ensure_source(entity);
            world.set_source_clip(entity, Some(clip_id));
        }

        world.play_scheduled(first, false, world.mixer_sample());
        world.play_scheduled(second, false, world.mixer_sample() + 1);

        let mixed = world.mix(4);
        assert_eq!(mixed[0], 0.25);
        assert!((mixed[2] - 0.5).abs() < 1e-6);
        assert!((mixed[4] - 0.5).abs() < 1e-6);
        assert!((mixed[6] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn muted_mixer_group_reports_the_muted_inaudible_reason() {
        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: 10,
            samples: vec![0.5; 10],
            duration: 1.0,
        });
        let entity = EntityId::new(55);
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
        world.set_source_group(entity, AudioMixerGroup::Music);
        world.play(entity, false);
        assert_eq!(world.inaudible_reason(entity), None);

        world.set_group_volume(AudioMixerGroup::Music, 0.0);
        assert_eq!(world.inaudible_reason(entity), Some(SilenceReason::Muted));
        assert!(world.mix(4).iter().all(|sample| *sample == 0.0));

        world.set_group_volume(AudioMixerGroup::Music, 1.0);
        assert_eq!(world.inaudible_reason(entity), None);
        world.set_master_volume(0.0);
        assert_eq!(world.inaudible_reason(entity), Some(SilenceReason::Muted));
    }

    fn chime_bus_world() -> (AudioWorld, EntityId, EntityId) {
        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: 8,
            samples: vec![0.5, 0.25, 0.125, 0.0625],
            duration: 0.5,
        });
        let sfx = EntityId::new(60);
        let menu = EntityId::new(61);
        for entity in [sfx, menu] {
            world.ensure_source(entity);
            world.set_source_clip(entity, Some(clip_id));
            world.play(entity, true);
        }
        world.set_source_group(sfx, AudioMixerGroup::Sfx);
        world.set_source_group(menu, AudioMixerGroup::Menu);
        (world, sfx, menu)
    }

    #[test]
    fn chime_mixes_through_the_sfx_bus_with_group_volume_and_gameplay_pause() {
        let (mut world, _sfx, _menu) = chime_bus_world();
        let mixed = world.mix(4);
        assert!((mixed[0] - 1.0).abs() < 1e-6);
        assert!((mixed[2] - 0.5).abs() < 1e-6);

        let (mut world, _sfx, _menu) = chime_bus_world();
        world.set_group_volume(AudioMixerGroup::Sfx, 0.25);
        let mixed = world.mix(4);
        assert!((mixed[0] - 0.625).abs() < 1e-6);
        assert!((mixed[2] - 0.3125).abs() < 1e-6);

        let (mut world, sfx, _menu) = chime_bus_world();
        world.set_group_volume(AudioMixerGroup::Sfx, 0.0);
        assert_eq!(world.inaudible_reason(sfx), Some(SilenceReason::Muted));
        let mixed = world.mix(4);
        assert!((mixed[0] - 0.5).abs() < 1e-6);
        assert!((mixed[2] - 0.25).abs() < 1e-6);

        let (mut world, sfx, menu) = chime_bus_world();
        world.set_gameplay_paused(true);
        assert_eq!(
            world.inaudible_reason(sfx),
            Some(SilenceReason::GameplayPaused)
        );
        assert_eq!(world.inaudible_reason(menu), None);
        let mixed = world.mix(4);
        assert!((mixed[0] - 0.5).abs() < 1e-6);
        assert!((mixed[2] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn shipped_collect_chime_asset_decodes_and_mixes_audible_samples() -> Result<(), AudioError> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/marble-rush/Assets/Audio/PickupChime.wav");
        let bytes = std::fs::read(&path).map_err(|err| AudioError::Io(err.to_string()))?;
        let clip = parse_wav(&bytes)?;
        assert!(clip.frame_count() > 0);
        assert!(clip.samples.iter().any(|sample| sample.abs() > 0.1));

        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(clip);
        let entity = EntityId::new(70);
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
        world.play(entity, true);
        assert_eq!(world.inaudible_reason(entity), None);

        let mixed = world.mix(1024);
        assert!(mixed.iter().any(|sample| sample.abs() > 0.01));
        Ok(())
    }

    #[test]
    fn shipped_music_loop_decodes_seamless_and_loops_sample_accurately_across_mix_buffer_sizes(
    ) -> Result<(), AudioError> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/marble-rush/Assets/Audio/MusicLoop.wav");
        let bytes = std::fs::read(&path).map_err(|err| AudioError::Io(err.to_string()))?;
        let clip = parse_wav(&bytes)?;
        assert_eq!(clip.channels, 2);
        assert_eq!(clip.sample_rate, 44100);
        assert_eq!(clip.frame_count(), 88200);
        let frame_count = clip.frame_count();
        let expected = clip.samples.clone();
        let seam = (expected[(frame_count - 1) * 2] - expected[0])
            .abs()
            .max((expected[(frame_count - 1) * 2 + 1] - expected[1]).abs());
        assert!(seam < 1e-3, "shipped loop seam discontinuity {seam}");
        assert!(expected.iter().any(|sample| sample.abs() > 0.1));

        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(clip);
        let entity = EntityId::new(71);
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
        world.set_source_group(entity, AudioMixerGroup::Music);
        world.set_looping(entity, true);
        world.play(entity, false);

        let mut bus = 1.0f32;
        let mut absolute = 0usize;
        let chunk_sizes = [7usize, 512, 44100, 333, 1024, 88200];
        for (index, chunk) in chunk_sizes.iter().enumerate() {
            if index == chunk_sizes.len() - 1 {
                world.set_group_volume(AudioMixerGroup::Music, 0.25);
                bus = 0.25;
            }
            let mixed = world.mix(*chunk);
            for frame in 0..*chunk {
                let expected_frame = (absolute + frame) % frame_count;
                for channel in 0..2 {
                    let actual = mixed[frame * OUTPUT_CHANNELS + channel];
                    let wanted = expected[expected_frame * 2 + channel] * bus;
                    assert!(
                        (actual - wanted).abs() < 1e-6,
                        "frame {} channel {channel}: actual {actual} wanted {wanted}",
                        absolute + frame
                    );
                }
            }
            absolute += *chunk;
        }
        assert!(absolute > frame_count, "the mix must span the loop seam");
        assert_eq!(world.source_state(entity), AudioSourceState::Playing);
        let duration = frame_count as f64 / 44100.0;
        assert!(world.source_time(entity) < duration);
        Ok(())
    }

    #[cfg(feature = "device")]
    #[test]
    fn looping_music_reaches_the_device_capture_without_a_seam_gap() -> Result<(), AudioError> {
        use crate::output::{arm_capture, FrameHandoff};
        // Serializes with the DeviceOutput-start test: both touch the global
        // ARMED_CAPTURE slot, which races under parallel test threads.
        let _capture_guard = crate::output::CAPTURE_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/marble-rush/Assets/Audio/MusicLoop.wav");
        let bytes = std::fs::read(&path).map_err(|err| AudioError::Io(err.to_string()))?;
        let clip = parse_wav(&bytes)?;
        let frame_count = clip.frame_count();
        let expected = clip.samples.clone();

        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(clip);
        let entity = EntityId::new(72);
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
        world.set_source_group(entity, AudioMixerGroup::Music);
        world.set_looping(entity, true);
        world.play(entity, false);

        let handoff = FrameHandoff::new(1 << 20);
        let capture = arm_capture(3);
        handoff.enable_capture(capture.clone(), 44100);
        let mut total = 0usize;
        for chunk in [44100usize, 512, 44100] {
            let mut mixed = vec![0.0f32; chunk * OUTPUT_CHANNELS];
            world.mix_into(&mut mixed);
            let report = handoff.push(&mixed);
            assert_eq!(report.dropped_frames, 0);
            total += chunk;
        }
        assert!(total > frame_count && total < frame_count * 2);
        assert_eq!(capture.sample_rate(), 44100);

        let captured = capture.mono_samples();
        assert_eq!(captured.len(), total);
        for (frame, actual) in captured.iter().enumerate() {
            let expected_frame = frame % frame_count;
            let wanted = (expected[expected_frame * 2] + expected[expected_frame * 2 + 1]) * 0.5;
            assert!(
                (actual - wanted).abs() < 1e-6,
                "captured frame {frame}: actual {actual} wanted {wanted}"
            );
        }
        assert!(captured.iter().any(|sample| sample.abs() > 0.1));
        assert_eq!(world.source_state(entity), AudioSourceState::Playing);
        Ok(())
    }
}
