use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::path::Path;
use unitas_asset::audio_import::{load_or_cook_audio, CookedAudio};
use unitas_core::EntityId;

use crate::fx::{FilterChain, Reverb};
use crate::mixer::{GroupFilters, MixGraph};

pub mod dsp;
pub use dsp::ChorusParams;
pub mod fx;
pub mod mixer;
#[cfg(feature = "device")]
pub mod output;
pub mod producer;
pub mod ring;
#[cfg(test)]
mod starvation_tests;
pub mod tap;
#[cfg(target_arch = "wasm32")]
pub mod web_output;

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
pub use producer::{device_producer_frames, start_buffer_frames, DEFAULT_CAPACITY_FRAMES};
pub use stream::{MusicStream, ReadSeek};
pub use tap::{
    device_config_version, output_tap, spectrum_magnitudes, OutputTap, SPECTRUM_BINS,
    SPECTRUM_SAMPLES, TAP_CAPACITY_FRAMES, TAP_CHANNELS,
};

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
    pub temporary: bool,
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
            temporary: false,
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

/// A reverb zone as Unity authors it: a world-space box the listener sits
/// in or near. The zone's wet send follows the LISTENER's distance to the
/// box, not a source's: the reverb tail belongs to the room the listener
/// hears, so every source in the same zone shares one send.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReverbZone {
    /// The world-space center of the zone box.
    pub position: [f32; 3],
    /// The world-space size of the zone box.
    pub size: [f32; 3],
    pub min_distance: f32,
    pub max_distance: f32,
    pub enabled: bool,
    pub room_size: f32,
    pub damping: f32,
    pub wet_level: f32,
}

pub struct AudioWorld {
    clips: BTreeMap<AudioClipId, AudioClip>,
    /// The sample rate every clip was imported at. The stored clip follows
    /// the output rate once the device declares it, but a clip keeps the
    /// rate of its asset, so the imported rate is kept beside it.
    clip_asset_rates: BTreeMap<AudioClipId, u32>,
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
    time_scale_paused: bool,
    audio_deferred: bool,
    music_streams: BTreeMap<MusicStreamId, MusicStream>,
    next_music_stream_id: MusicStreamId,
    mixer_sample: u64,
    device_sample_rate: Option<u32>,
    doppler_factor: f32,
    speed_of_sound: f32,
    filters: BTreeMap<EntityId, FilterChain>,
    reverb: Option<Reverb>,
    reverb_zones: BTreeMap<EntityId, ReverbZone>,
    /// The wet send the listener's position gives the zones, resolved once
    /// per mixed block.
    reverb_zone_send: f32,
    reverb_send: Vec<f32>,
    lowpass_group_scratch: Vec<usize>,
    lowpass_bus_scratch: Vec<Vec<f32>>,
    transport_scratch: Vec<f32>,
    virtualization_scratch: Vec<(u8, EntityId)>,
    finished_source_scratch: Vec<EntityId>,
    bus_scratch_allocations: u64,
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
            clip_asset_rates: BTreeMap::new(),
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
            time_scale_paused: false,
            audio_deferred: false,
            music_streams: BTreeMap::new(),
            next_music_stream_id: 1,
            mixer_sample: 0,
            device_sample_rate: None,
            doppler_factor: DEFAULT_DOPPLER_FACTOR,
            speed_of_sound: DEFAULT_SPEED_OF_SOUND,
            filters: BTreeMap::new(),
            reverb: None,
            reverb_zones: BTreeMap::new(),
            reverb_zone_send: 1.0,
            reverb_send: Vec::new(),
            lowpass_group_scratch: Vec::new(),
            lowpass_bus_scratch: Vec::new(),
            transport_scratch: Vec::new(),
            virtualization_scratch: Vec::new(),
            finished_source_scratch: Vec::new(),
            bus_scratch_allocations: 0,
        }
    }

    pub fn lowpass_group_scratch_address(&self) -> usize {
        self.lowpass_group_scratch.as_ptr() as usize
    }

    pub fn lowpass_bus_scratch_addresses(&self) -> Vec<usize> {
        self.lowpass_bus_scratch
            .iter()
            .map(|bus| bus.as_ptr() as usize)
            .collect()
    }

    pub fn transport_scratch_address(&self) -> usize {
        self.transport_scratch.as_ptr() as usize
    }

    /// Number of bus scratch allocations this world has made since it was
    /// created. A warmed `mix_into` must not raise the count: the bus
    /// scratch buffers are reused across blocks instead of reallocated.
    pub fn bus_scratch_allocations(&self) -> u64 {
        self.bus_scratch_allocations
    }

    pub fn register_clip(&mut self, clip: AudioClip) -> AudioClipId {
        let id = self.next_clip_id;
        self.next_clip_id += 1;
        self.clip_asset_rates.insert(id, clip.sample_rate);
        let clip = match self.device_sample_rate {
            Some(rate) if rate != clip.sample_rate => resample_clip(&clip, rate),
            _ => clip,
        };
        self.clips.insert(id, clip);
        id
    }

    /// The sample rate the clip was imported at. The stored clip follows the
    /// output rate once the device declares it, while the clip itself keeps
    /// the rate of its asset.
    pub fn clip_asset_rate(&self, clip_id: AudioClipId) -> Option<u32> {
        self.clip_asset_rates.get(&clip_id).copied()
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

    pub fn set_gameplay_paused(&mut self, paused: bool) {
        self.gameplay_paused = paused;
    }

    /// The mix stops for a frozen game (`Time.timeScale` 0) the same way it
    /// stops for a paused listener. Both inputs report the same
    /// `GameplayPaused` reason, and either one alone pauses the mix.
    pub fn set_time_scale_paused(&mut self, paused: bool) {
        self.time_scale_paused = paused;
    }

    fn mix_paused(&self) -> bool {
        self.gameplay_paused || self.time_scale_paused
    }

    pub fn is_gameplay_paused(&self) -> bool {
        self.mix_paused()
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
            if rate != stream.sample_rate() {
                stream.resample(rate);
            }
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
            if rate != stream.sample_rate() {
                stream.resample(rate);
            }
        }
        let id = self.next_music_stream_id;
        self.next_music_stream_id += 1;
        self.music_streams.insert(id, stream);
        Ok(id)
    }

    /// Loads a music stream straight from a seekable artifact. Only the
    /// header and one refill window are resident, so the stream's memory
    /// does not grow with the track's length.
    pub fn load_music_storage(
        &mut self,
        reader: Box<dyn ReadSeek>,
    ) -> Result<MusicStreamId, AudioError> {
        let mut stream = MusicStream::from_storage(reader)?;
        if let Some(rate) = self.device_sample_rate {
            if rate != stream.sample_rate() {
                stream.resample(rate);
            }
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
                if sample_rate != stream.sample_rate() {
                    stream.resample(sample_rate);
                }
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

    /// The sample rate transport advancement budgets frames against: the
    /// device rate when set, otherwise the built-in default. Exposed for
    /// the runtime's frame producers, which size their virtual mix blocks
    /// from the same rate the clock reports.
    pub fn transport_sample_rate(&self) -> u32 {
        self.effective_sample_rate()
    }

    pub fn dsp_time(&self) -> f64 {
        self.mixer_sample as f64 / f64::from(self.effective_sample_rate())
    }

    pub fn play_clip_at_point(
        &mut self,
        entity: EntityId,
        clip_id: AudioClipId,
        position: [f32; 3],
        volume: f32,
    ) -> bool {
        if clip_id == 0 || !self.clips.contains_key(&clip_id) {
            return false;
        }
        self.ensure_source(entity);
        self.set_volume(entity, volume.clamp(0.0, 1.0));
        self.set_spatial_blend(entity, 1.0);
        self.set_looping(entity, false);
        self.set_source_position(entity, position);
        self.set_source_clip(entity, Some(clip_id));
        if let Some(source) = self.sources.get_mut(&entity) {
            source.temporary = true;
        }
        self.play(entity, true);
        true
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

    pub fn set_distortion_filter(&mut self, entity: EntityId, distortion_level: f32) -> bool {
        if !distortion_level.is_finite() {
            return false;
        }
        self.ensure_source(entity);
        let sample_rate = self.effective_sample_rate();
        let chain = self
            .filters
            .entry(entity)
            .or_insert_with(|| FilterChain::new(sample_rate));
        chain.set_distortion(distortion_level);
        true
    }

    pub fn set_reverb_filter(
        &mut self,
        entity: EntityId,
        room_size: f32,
        damping: f32,
        wet_level: f32,
        dry_level: f32,
    ) -> bool {
        if !room_size.is_finite()
            || !damping.is_finite()
            || !wet_level.is_finite()
            || !dry_level.is_finite()
        {
            return false;
        }
        self.ensure_source(entity);
        let sample_rate = self.effective_sample_rate();
        let chain = self
            .filters
            .entry(entity)
            .or_insert_with(|| FilterChain::new(sample_rate));
        chain.set_reverb(room_size, damping, wet_level, dry_level);
        true
    }

    pub fn set_chorus_filter(&mut self, entity: EntityId, params: ChorusParams) -> bool {
        if !params.is_finite() {
            return false;
        }
        self.ensure_source(entity);
        let sample_rate = self.effective_sample_rate();
        let chain = self
            .filters
            .entry(entity)
            .or_insert_with(|| FilterChain::new(sample_rate));
        chain.set_chorus(params);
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

    pub fn clear_distortion_filter(&mut self, entity: EntityId) {
        if let Some(chain) = self.filters.get_mut(&entity) {
            chain.clear_distortion();
        }
    }

    pub fn clear_echo_filter(&mut self, entity: EntityId) {
        if let Some(chain) = self.filters.get_mut(&entity) {
            chain.clear_echo();
        }
    }

    pub fn clear_reverb_filter(&mut self, entity: EntityId) {
        if let Some(chain) = self.filters.get_mut(&entity) {
            chain.clear_reverb();
        }
    }

    pub fn clear_chorus_filter(&mut self, entity: EntityId) {
        if let Some(chain) = self.filters.get_mut(&entity) {
            chain.clear_chorus();
        }
    }

    pub fn set_reverb_zone(&mut self, entity: EntityId, zone: ReverbZone) -> bool {
        let ReverbZone {
            position,
            size,
            min_distance,
            max_distance,
            enabled,
            room_size,
            damping,
            wet_level,
        } = zone;
        if position.iter().any(|value| !value.is_finite())
            || size.iter().any(|value| !value.is_finite())
            || !min_distance.is_finite()
            || !max_distance.is_finite()
            || !room_size.is_finite()
            || !damping.is_finite()
            || !wet_level.is_finite()
        {
            return false;
        }
        let min_d = min_distance.max(0.0);
        let max_d = max_distance.max(min_d);
        let zone = ReverbZone {
            position,
            size: [size[0].abs(), size[1].abs(), size[2].abs()],
            min_distance: min_d,
            max_distance: max_d,
            enabled,
            room_size: room_size.clamp(0.0, 1.0),
            damping: damping.clamp(0.0, 1.0),
            wet_level: wet_level.clamp(0.0, 1.0),
        };
        self.reverb_zones.insert(entity, zone);
        if enabled && self.reverb.is_none() {
            self.set_reverb(zone.room_size, zone.damping, zone.wet_level);
        }
        true
    }

    pub fn clear_reverb_zone(&mut self, entity: EntityId) {
        self.reverb_zones.remove(&entity);
    }

    pub fn reverb_zone(&self, entity: EntityId) -> Option<&ReverbZone> {
        self.reverb_zones.get(&entity)
    }

    /// The registered reverb zones with the entity that owns each.
    pub fn reverb_zones(&self) -> Vec<(EntityId, ReverbZone)> {
        self.reverb_zones
            .iter()
            .map(|(entity, zone)| (*entity, *zone))
            .collect()
    }

    /// The wet send the zones give the listener's current position: the
    /// strongest zone's ramp on the listener's distance to its box.
    pub fn reverb_zone_send(&self) -> f32 {
        self.reverb_zone_send
    }

    /// The listener's world position, or the origin when no listener is set.
    pub fn listener_position(&self) -> [f32; 3] {
        self.listener
            .as_ref()
            .map_or([0.0, 0.0, 0.0], |listener| listener.position)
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
        if self.mix_paused() && !self.mixer.is_pause_exempt(self.resolved_group(entity)) {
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

    /// Frame-side synchronization hook kept for API compatibility. The
    /// single-clock contract moved all transport advancement into `mix_into`
    /// (the only path that advances `mixer_sample`), so a frame tick no
    /// longer moves any source cursor or completion state; `dspTime` follows
    /// emitted samples exclusively and is unaffected by `timeScale` or the
    /// frame partition.
    pub fn tick(&mut self, _scaled_dt: f64, _time_scale: f64) {}

    /// Marks whether an output producer owns this block's transport mix
    /// (desktop device presenter or browser output). A deferred world keeps
    /// its clock and cursors frozen while the producer has not mixed yet, so
    /// one frame never emits two transport advances.
    pub fn set_audio_deferred(&mut self, deferred: bool) {
        self.audio_deferred = deferred;
    }

    pub fn audio_deferred(&self) -> bool {
        self.audio_deferred
    }

    pub fn mix(&mut self, n_frames: usize) -> Vec<f32> {
        let mut output = vec![0.0f32; n_frames * OUTPUT_CHANNELS];
        self.mix_into(&mut output);
        output
    }

    /// Mixes the transport block and publishes it to the post-mix tap.
    ///
    /// The tick path calls this when no output producer owns the mix (a
    /// headless scripted run has no device callback), so the tap the
    /// analysis reads holds the mixed signal there too. The block reuses the
    /// scratch buffer, so no block allocates.
    pub fn mix_transport(&mut self, n_frames: usize) {
        let mut output = std::mem::take(&mut self.transport_scratch);
        output.resize(n_frames * OUTPUT_CHANNELS, 0.0);
        self.mix_into(&mut output);
        crate::tap::output_tap().push(&output);
        self.transport_scratch = output;
    }

    pub fn mix_into(&mut self, output: &mut [f32]) {
        let n_frames = output.len() / OUTPUT_CHANNELS;
        output.fill(0.0);
        if n_frames == 0 {
            return;
        }
        // Single-clock contract: the rendering path that advances
        // `mixer_sample` is the only transport clock. A deferred world (its
        // producer mixes later this frame) and an application-paused world
        // emit no samples, so neither the clock nor any cursor moves.
        if self.application_paused || self.audio_deferred {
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
        // The zones shape the room the LISTENER hears: one send per block,
        // shared by every source.
        let zone_send = compute_reverb_zone_send(self.listener_position(), &self.reverb_zones);
        self.reverb_zone_send = zone_send;

        let mut filtered = std::mem::take(&mut self.lowpass_group_scratch);
        self.group_filters.set_effects(&self.mixer);
        self.mixer
            .groups_with_group_bus_into(start_sample, end_sample, &mut filtered);
        if filtered.is_empty() {
            for index in 0..self.source_order.len() {
                let entity = self.source_order[index];
                if self.render_source(entity, output, start_sample, n_frames, true) {
                    any_completed = true;
                }
            }
        } else {
            let mut buses = std::mem::take(&mut self.lowpass_bus_scratch);
            let needed = n_frames * OUTPUT_CHANNELS;
            while buses.len() < filtered.len() {
                buses.push(Vec::new());
                self.bus_scratch_allocations += 1;
            }
            for bus in buses.iter_mut().take(filtered.len()) {
                bus.clear();
                if bus.capacity() < needed {
                    self.bus_scratch_allocations += 1;
                }
                bus.resize(needed, 0.0);
            }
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
            self.lowpass_bus_scratch = buses;
        }
        self.lowpass_group_scratch = filtered;

        if let Some(reverb) = self.reverb.as_mut() {
            reverb.process_block(&self.reverb_send, output);
        }

        let silent_completed = self.advance_silent_sources(start_sample, n_frames);
        let any_completed = any_completed || silent_completed;

        self.mixer_sample = end_sample;
        self.mixer.advance_to(end_sample);
        if any_completed {
            self.recompute_virtualization();
        }
        self.remove_completed_temporary_sources();
    }

    fn remove_completed_temporary_sources(&mut self) {
        let mut finished = std::mem::take(&mut self.finished_source_scratch);
        finished.clear();
        finished.extend(self.sources.iter().filter_map(|(entity, source)| {
            if source.temporary
                && !source.wants_play
                && matches!(
                    source.state,
                    AudioSourceState::Completed
                        | AudioSourceState::Failed
                        | AudioSourceState::Stopped
                )
            {
                Some(*entity)
            } else {
                None
            }
        }));
        for entity in finished.drain(..) {
            self.remove_source(entity);
        }
        self.finished_source_scratch = finished;
    }

    /// Transport advancement for voices that emitted no PCM this block
    /// (virtualized, muted, zero-volume, out-of-range, listener-less, or
    /// gameplay-paused pause-exempt sources): they track the same emitted
    /// sample budget as audible voices, so moving a voice in or out of
    /// audibility never skips or repeats samples. Clip voices step their
    /// cursor once per output frame with the same pitch/wrap/completion
    /// rules as `render_clip_source`; music voices step once per frame like
    /// `render_music_source` and complete on their duration because a
    /// silent voice drains no stream. `timeScale` does not gate transport:
    /// `dspTime` and every source cursor follow emitted samples only.
    fn advance_silent_sources(&mut self, start_sample: u64, n_frames: usize) -> bool {
        let mut any_completed = false;
        for index in 0..self.source_order.len() {
            let entity = self.source_order[index];
            let group = self.resolved_group(entity);
            if self.mix_paused() && !self.mixer.is_pause_exempt(group) {
                continue;
            }
            if self.inaudible_reason(entity).is_none() {
                continue;
            }
            let state = self.sources.get(&entity).map(|source| source.state);
            if !matches!(
                state,
                Some(AudioSourceState::Playing | AudioSourceState::Virtualized)
            ) {
                continue;
            }
            let pitch_base = self
                .source(entity)
                .map(|source| source.pitch.max(0.0))
                .unwrap_or(1.0)
                * self.doppler_multiplier(entity);
            let clip_id = self.sources.get(&entity).and_then(|source| source.clip);
            let stream_id = self.sources.get(&entity).and_then(|source| source.music);
            if let Some(clip_id) = clip_id {
                let Some(clip) = self.clips.get(&clip_id) else {
                    continue;
                };
                let total_frames = clip.frame_count();
                let clip_duration = clip.duration;
                let clip_channels = clip.channels;
                if total_frames == 0 || clip.sample_rate == 0 {
                    continue;
                }
                let looping = self
                    .source(entity)
                    .map(|source| source.looping && !source.one_shot_active)
                    .unwrap_or(false);
                let Some(source) = self.sources.get_mut(&entity) else {
                    continue;
                };
                for frame in 0..n_frames {
                    let sample_index = start_sample + frame as u64;
                    let step = f64::from(
                        (pitch_base * self.mixer.effective_pitch_at(group, sample_index))
                            .clamp(0.0, MAX_EFFECTIVE_PITCH),
                    )
                    .max(0.0);
                    let Some(frame_idx) = clip_frame_index(source, total_frames, clip_duration)
                    else {
                        any_completed = true;
                        break;
                    };
                    let _ = clip_frame_samples(clip, frame_idx, clip_channels);
                    source.sample_cursor += step;
                    if source.sample_cursor >= total_frames as f64 {
                        if looping {
                            source.sample_cursor %= total_frames as f64;
                        } else if frame + 1 == n_frames {
                            source.time = clip_duration;
                            source.sample_cursor = total_frames as f64;
                            source.wants_play = false;
                            source.one_shot_active = false;
                            source.state = AudioSourceState::Completed;
                            any_completed = true;
                            break;
                        }
                    }
                    source.time = source.sample_cursor / f64::from(clip.sample_rate);
                }
                continue;
            }
            if let Some(stream_id) = stream_id {
                let stream_rate = self
                    .music_streams
                    .get(&stream_id)
                    .map(|stream| stream.sample_rate())
                    .unwrap_or(0);
                if stream_rate == 0 {
                    continue;
                }
                let duration = self.effective_duration(entity);
                let Some(source) = self.sources.get_mut(&entity) else {
                    continue;
                };
                source.sample_cursor += n_frames as f64;
                source.time = source.sample_cursor / f64::from(stream_rate);
                if let Some(d) = duration {
                    if d > 0.0 && source.time >= d - 1e-9 {
                        if source.looping && !source.one_shot_active {
                            source.time %= d;
                        } else {
                            source.time = d;
                            source.wants_play = false;
                            source.one_shot_active = false;
                            source.state = AudioSourceState::Completed;
                            any_completed = true;
                        }
                    }
                }
            }
        }
        any_completed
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
            pitch_base,
        } = render;

        let AudioWorld {
            sources,
            filters,
            mixer,
            master_volume,
            music_streams,
            reverb,
            reverb_zone_send,
            reverb_send,
            ..
        } = self;
        let Some(stream) = music_streams.get_mut(&stream_id) else {
            return false;
        };
        // The music voice reads the source at the pitch the clip path
        // uses: the source frames consumed per output frame.
        let speed = (pitch_base * mixer.effective_pitch_at(group, start_sample))
            .clamp(0.0, MAX_EFFECTIVE_PITCH);
        stream.set_pitch(f64::from(speed));
        let Some(source) = sources.get_mut(&entity) else {
            return false;
        };
        let mut chain = filters.get_mut(&entity);
        let reverb_mix = if reverb.is_some() {
            source.reverb_mix * *reverb_zone_send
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
                source.state = if stream.failure().is_some() {
                    AudioSourceState::Failed
                } else {
                    AudioSourceState::Completed
                };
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
        let device_sample_rate = self.device_sample_rate;
        let AudioWorld {
            clips,
            sources,
            filters,
            mixer,
            master_volume,
            reverb,
            reverb_zone_send,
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
        let rate_ratio = match device_sample_rate {
            Some(rate) if rate > 0 => f64::from(clip.sample_rate) / f64::from(rate),
            _ => 1.0,
        };
        let Some(source) = sources.get_mut(&entity) else {
            return false;
        };
        let mut chain = filters.get_mut(&entity);
        let reverb_mix = if reverb.is_some() {
            source.reverb_mix * *reverb_zone_send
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
            .max(0.0)
                * rate_ratio;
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
                } else {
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
        let mut active = std::mem::take(&mut self.virtualization_scratch);
        active.clear();
        active.extend(self.sources.iter().filter_map(|(entity, source)| {
            if source.wants_play
                && (source.state == AudioSourceState::Playing
                    || source.state == AudioSourceState::Virtualized)
            {
                Some((source.priority, *entity))
            } else {
                None
            }
        }));

        active.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        for (idx, &(_, entity)) in active.iter().enumerate() {
            if let Some(source) = self.sources.get_mut(&entity) {
                if idx < self.max_real_voices {
                    source.state = AudioSourceState::Playing;
                } else {
                    source.state = AudioSourceState::Virtualized;
                }
            }
        }
        self.virtualization_scratch = active;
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

/// The wet send the zones give a listener: the strongest zone's ramp on
/// the LISTENER's distance to the zone box. Unity's reverb zone shapes the
/// room the listener hears, so the send never depends on a source's place.
fn compute_reverb_zone_send(
    listener_position: [f32; 3],
    zones: &BTreeMap<EntityId, ReverbZone>,
) -> f32 {
    if zones.is_empty() {
        return 1.0;
    }
    let mut best = 0.0_f32;
    let mut any_enabled = false;
    for zone in zones.values() {
        if !zone.enabled {
            continue;
        }
        any_enabled = true;
        let dist = distance_to_zone_box(listener_position, zone);
        let send = if dist <= zone.min_distance {
            1.0
        } else if dist >= zone.max_distance || zone.max_distance <= zone.min_distance {
            0.0
        } else {
            (zone.max_distance - dist) / (zone.max_distance - zone.min_distance)
        };
        if send > best {
            best = send;
        }
    }
    if any_enabled {
        best
    } else {
        1.0
    }
}

/// The distance from a point to a zone box: zero inside the box, otherwise
/// the distance to the nearest face.
fn distance_to_zone_box(point: [f32; 3], zone: &ReverbZone) -> f32 {
    let mut sum = 0.0_f32;
    for (axis, point_axis) in point.iter().enumerate() {
        let half = zone.size[axis].abs() * 0.5;
        let delta = (*point_axis - zone.position[axis]).abs() - half;
        if delta > 0.0 {
            sum += delta * delta;
        }
    }
    sum.sqrt()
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
mod tests;

#[cfg(test)]
mod reverb_zone_tests {
    use super::*;

    fn zone() -> ReverbZone {
        ReverbZone {
            position: [0.0, 0.0, 0.0],
            size: [10.0, 10.0, 10.0],
            min_distance: 1.0,
            max_distance: 20.0,
            enabled: true,
            room_size: 0.5,
            damping: 0.5,
            wet_level: 1.0,
        }
    }

    /// A world with one zone box and a one-shot source that sits far
    /// outside the box, so only the listener's place can move the send.
    fn world_with_zone_and_source() -> AudioWorld {
        let mut world = AudioWorld::new();
        assert!(world.set_reverb_zone(EntityId::new(9), zone()));
        let entity = EntityId::new(1);
        world.ensure_source(entity);
        world.set_source_position(entity, [100.0, 0.0, 0.0]);
        let clip_id = world.register_clip(AudioClip::new(1, 48_000, vec![1.0; 480]));
        world.set_source_clip(entity, Some(clip_id));
        world.play(entity, false);
        world
    }

    #[test]
    fn the_wet_send_follows_the_listener_not_the_source() {
        let mut inside = world_with_zone_and_source();
        inside.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let inside_mix = inside.mix(4096);
        assert!(
            inside_mix[960..].iter().any(|sample| sample.abs() > 0.0),
            "a listener inside the zone must hear the zone's reverb tail"
        );

        let mut outside = world_with_zone_and_source();
        outside.set_listener([100.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let outside_mix = outside.mix(4096);
        assert!(
            outside_mix[960..].iter().all(|sample| sample.abs() == 0.0),
            "a listener outside the zone must hear no zone reverb"
        );

        // The dry signal is the same in both worlds: only the send moved.
        assert_eq!(inside_mix[..960], outside_mix[..960]);
    }

    #[test]
    fn the_zone_send_follows_the_listener_position() {
        let mut world = world_with_zone_and_source();
        world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        world.mix(16);
        let inside = world.reverb_zone_send();
        world.set_listener([12.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        world.mix(16);
        let outside = world.reverb_zone_send();
        assert!(
            inside > outside,
            "inside {inside} must exceed outside {outside}"
        );
        assert!((inside - 1.0).abs() < 1e-6);
        assert!(outside < 1.0 && outside > 0.0);
    }
}
