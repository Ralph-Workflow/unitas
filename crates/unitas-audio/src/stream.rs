//! Bounded-memory music streaming (AUD-001). The cooked artifact is decoded
//! incrementally into a fixed-capacity SPSC ring; playback reads only from
//! the ring. Refill runs on the mixer thread inside `next_frame` — never on
//! the device callback, which only drains the output handoff ring. The read
//! path performs no allocation and takes no locks.

use std::io::{Read, Seek, SeekFrom};

use unitas_asset::audio_import::{CookedAudio, COOKED_AUDIO_FORMAT_VERSION, COOKED_AUDIO_MAGIC};

use crate::ring::SampleRing;
use crate::{AudioError, OUTPUT_CHANNELS};

/// Header layout of the cooked audio artifact: magic(4), version(4),
/// channels(2), reserved(2), sample_rate(4), sample_count(4).
// Mirror of the private unitas-asset constant; the format is versioned by
// COOKED_AUDIO_FORMAT_VERSION, so a mismatch fails header parsing loudly.
const COOKED_HEADER_BYTES: usize = 20;
const COOKED_SAMPLE_SCALE: f32 = 32768.0;

/// Maximum frames the stream buffers ahead of playback. At 44.1 kHz this is
/// ~186 ms of stereo audio; the decoded float buffer of the old whole-track
/// design is gone, so this cap bounds the stream's memory regardless of
/// track length.
pub const MUSIC_RING_CAPACITY_FRAMES: usize = 8192;
/// Refill trigger: once pending drops below this mark, `top_up` feeds the
/// ring forward to capacity. The trigger must sit strictly below the fill
/// target — using the same mark for both forces a one-frame refill on every
/// `next_frame` and starves the mixer thread under storage-backed decode.
const REFILL_LOW_WATER_FRAMES: usize = MUSIC_RING_CAPACITY_FRAMES / 2;
/// Per-call decode/convert batch. Sized at half the ring so a refill lands
/// in one or two pushes instead of dripping a frame at a time.
const REFILL_CHUNK_FRAMES: usize = REFILL_LOW_WATER_FRAMES;

/// Frames a storage-backed stream keeps in its refill window. The window
/// is the only part of the artifact that is resident, so its size — not
/// the track length — bounds the stream's memory.
const STORAGE_WINDOW_FRAMES: usize = REFILL_CHUNK_FRAMES;

/// Smallest pitch the stream accepts. A zero pitch would divide the
/// output ratio by zero, so the floor keeps the rate arithmetic finite
/// and the source holds its position instead of advancing.
const MIN_STREAM_PITCH: f64 = 1.0 / 1024.0;

/// A byte source a cooked music artifact can be streamed from. The
/// blanket impl covers `File`, `Cursor` and every other reader that can
/// seek. `Send` keeps the audio world movable into the runtime's shared
/// state.
pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

pub struct MusicStream {
    source: CookedSource,
    sample_rate: u32,
    converter: Option<RateConverter>,
    delivered: usize,
    ring: SampleRing,
    chunk: Vec<f32>,
    /// Source frames consumed per output frame: the playback speed.
    pitch: f64,
}

struct RateConverter {
    origin: f64,
    /// Output index this pass continues from: the carried count frozen at
    /// the last restart/resample, so the output grid never restarts at 0.
    base_outputs: u64,
    pass_outputs: u64,
    generated_total: u64,
}

impl MusicStream {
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
        Self::from_cooked_bytes(&cooked.encode())
    }

    pub fn from_cooked_bytes(bytes: &[u8]) -> Result<Self, AudioError> {
        let header = parse_cooked_header(bytes)?;
        Ok(Self {
            source: CookedSource::new(bytes.to_vec(), header),
            sample_rate: header.sample_rate,
            converter: None,
            delivered: 0,
            ring: SampleRing::new(MUSIC_RING_CAPACITY_FRAMES),
            chunk: Vec::with_capacity(REFILL_CHUNK_FRAMES * OUTPUT_CHANNELS),
            pitch: 1.0,
        })
    }

    /// Builds a stream over a seekable artifact. Only the header and one
    /// refill window are resident: the track itself is read from storage
    /// on demand, so the stream's memory does not grow with its length.
    pub fn from_storage(reader: Box<dyn ReadSeek>) -> Result<Self, AudioError> {
        let mut reader = reader;
        let mut header_bytes = [0u8; COOKED_HEADER_BYTES];
        reader.read_exact(&mut header_bytes).map_err(|err| {
            AudioError::UnsupportedFormat(format!("cannot read cooked audio header: {err}"))
        })?;
        let header = parse_cooked_header_fields(&header_bytes)?;
        let expected_total = cooked_artifact_bytes(header.channels, header.total_frames)?;
        let length = reader.seek(SeekFrom::End(0)).map_err(|err| {
            AudioError::UnsupportedFormat(format!("storage is not seekable: {err}"))
        })?;
        if length != expected_total as u64 {
            return Err(AudioError::UnsupportedFormat(
                "cooked audio length does not match its header".to_string(),
            ));
        }
        Ok(Self {
            source: CookedSource::new_storage(reader, header),
            sample_rate: header.sample_rate,
            converter: None,
            delivered: 0,
            ring: SampleRing::new(MUSIC_RING_CAPACITY_FRAMES),
            chunk: Vec::with_capacity(REFILL_CHUNK_FRAMES * OUTPUT_CHANNELS),
            pitch: 1.0,
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn new(bytes: &[u8]) -> Result<Self, AudioError> {
        let settings = unitas_asset::audio_import::AudioImportSettings::default();
        let imported = unitas_asset::audio_import::import_audio(bytes, "stream.ogg", &settings)
            .map_err(|err| AudioError::UnsupportedFormat(err.to_string()))?;
        if imported.state != unitas_asset::audio_import::AudioImportState::Imported {
            return Err(AudioError::UnsupportedFormat(imported.notes.join("; ")));
        }
        let cooked = CookedAudio::from_import(&imported);
        Self::from_cooked(&cooked)
    }

    pub fn channels(&self) -> u16 {
        self.source.channels as u16
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Frames currently decoded ahead of the playback position. Bounded by
    /// `MUSIC_RING_CAPACITY_FRAMES`.
    pub fn buffered_frames(&self) -> usize {
        self.ring.pending_frames()
    }

    /// Bytes the stream keeps resident: the music ring, the refill chunk
    /// and the source window. A storage-backed stream retains the same
    /// amount whatever the track length is.
    pub fn retained_bytes(&self) -> usize {
        let ring = MUSIC_RING_CAPACITY_FRAMES * OUTPUT_CHANNELS * std::mem::size_of::<f32>();
        let chunk = self.chunk.capacity() * std::mem::size_of::<f32>();
        ring + chunk + self.source.retained_bytes()
    }

    /// The failure that stopped the stream, if the source could not be
    /// read. A failed read ends the stream instead of being retried.
    pub fn failure(&self) -> Option<AudioError> {
        self.source
            .failure()
            .map(|detail| AudioError::Io(detail.to_string()))
    }

    pub(crate) fn restart(&mut self) {
        self.source.rewind();
        if let Some(converter) = self.converter.as_mut() {
            converter.origin = 0.0;
            converter.base_outputs = 0;
            converter.pass_outputs = 0;
            converter.generated_total = 0;
        }
        self.delivered = 0;
        self.ring.reset();
    }

    pub(crate) fn resample(&mut self, target_rate: u32) {
        if target_rate == 0 || target_rate == self.sample_rate {
            return;
        }
        if self.source.total_frames == 0 {
            return;
        }
        let ratio = f64::from(target_rate) / f64::from(self.source_rate()) / self.pitch;
        self.retune(ratio);
        self.sample_rate = target_rate;
    }

    /// Sets the playback speed: the source frames consumed per output
    /// frame. The clip path advances its cursor by the same factor.
    pub(crate) fn set_pitch(&mut self, pitch: f64) {
        let pitch = pitch.max(MIN_STREAM_PITCH);
        if pitch == self.pitch {
            return;
        }
        if self.source.total_frames == 0 {
            self.pitch = pitch;
            return;
        }
        let ratio = f64::from(self.sample_rate) / f64::from(self.source_rate()) / pitch;
        self.retune(ratio);
        self.pitch = pitch;
    }

    /// Output frames per source frame under the current rate and pitch.
    fn output_ratio(&self) -> f64 {
        f64::from(self.sample_rate) / f64::from(self.source_rate()) / self.pitch
    }

    /// Re-bases the converter so playback continues from the current
    /// source position under a new output-to-source ratio.
    fn retune(&mut self, ratio: f64) {
        let consumed = self.source_position_frames();
        let carried = (consumed * ratio).floor().max(0.0) as usize;
        let origin = consumed - carried as f64 / ratio;
        match self.converter.as_mut() {
            Some(converter) => {
                converter.origin = origin;
                converter.base_outputs = carried as u64;
                converter.pass_outputs = 0;
                converter.generated_total = 0;
            }
            None => {
                self.converter = Some(RateConverter {
                    origin,
                    base_outputs: carried as u64,
                    pass_outputs: 0,
                    generated_total: 0,
                });
            }
        }
        self.delivered = carried;
        self.ring.reset();
    }

    pub fn source_rate(&self) -> u32 {
        self.source.sample_rate
    }

    pub fn source_frames(&self) -> usize {
        self.source.total_frames
    }

    pub fn source_position_frames(&self) -> f64 {
        let frames = self.source.total_frames.max(1);
        match &self.converter {
            Some(converter) => {
                (converter.origin + self.delivered_frames() as f64 / self.output_ratio())
                    % frames as f64
            }
            None => self.delivered as f64 % frames as f64,
        }
    }

    pub fn delivered_frames(&self) -> usize {
        self.delivered
    }

    pub fn converted_frames(&self) -> u64 {
        self.converter
            .as_ref()
            .map_or(0, |converter| converter.generated_total)
    }

    /// Upper bound on converter frames buffered ahead of playback: the ring
    /// capacity. Refill batches (`REFILL_CHUNK_FRAMES`) are smaller; this
    /// ceiling is what keeps converter lookahead independent of track length.
    pub fn conversion_window_frames(&self) -> usize {
        MUSIC_RING_CAPACITY_FRAMES
    }

    pub fn expected_output_frames(&self) -> usize {
        match &self.converter {
            Some(_) => {
                ((self.source_frames() as f64 * self.output_ratio())
                    .round()
                    .max(0.0)) as usize
            }
            None => self.source.total_frames,
        }
    }

    pub(crate) fn next_frame(&mut self, looping: bool) -> Option<(f32, f32)> {
        if self.source.total_frames == 0 {
            return None;
        }
        if !looping && self.delivered >= self.expected_output_frames() {
            return None;
        }
        self.top_up(looping);
        let mut frame = [0.0f32; OUTPUT_CHANNELS];
        if self.ring.fill(&mut frame) == 0 {
            return None;
        }
        self.delivered += 1;
        Some((frame[0], frame[1]))
    }

    fn convert_window(&mut self, looping: bool, window: usize) -> bool {
        let frames = self.source.total_frames;
        if frames == 0 {
            return false;
        }
        let ratio = self.output_ratio();
        let channels = self.source.channels;
        let frames_f64 = frames as f64;
        let expected = f64::from(u32::try_from(self.expected_output_frames()).unwrap_or(u32::MAX));
        self.chunk.clear();
        for _ in 0..window {
            let Some(converter) = self.converter.as_mut() else {
                break;
            };
            // The generator's own output index: base (carried at reset)
            // plus what this pass has produced. self.delivered must not
            // enter here — frames it counts were already generated, so
            // adding them double-counts and jumps the read position ahead.
            let consumed = (converter.base_outputs + converter.pass_outputs) as f64;
            if !looping && consumed >= expected {
                break;
            }
            let position = converter.origin + consumed / ratio;
            let wrapped = position % frames_f64;
            let base = (wrapped.floor().max(0.0) as usize).min(frames - 1);
            let fraction = (position - position.floor()) as f32;
            for channel in 0..channels {
                let current = self.source.sample_at(base, channel);
                let next = if base + 1 < frames {
                    self.source.sample_at(base + 1, channel)
                } else {
                    current
                };
                let value = current + (next - current) * fraction;
                self.chunk.push(value);
                if channels == 1 {
                    self.chunk.push(value);
                }
            }
            converter.pass_outputs += 1;
            converter.generated_total += 1;
        }
        if self.chunk.is_empty() {
            return false;
        }
        if self.source.failure().is_some() {
            // A failed read ends the stream: the window it produced is
            // dropped instead of filling the ring with silence.
            return false;
        }
        let report = self.ring.push(&self.chunk);
        debug_assert_eq!(
            report.dropped_frames, 0,
            "conversion stays under the ring cap"
        );
        true
    }

    fn top_up(&mut self, looping: bool) {
        if self.source.failure().is_some() {
            // The source already failed: stop refilling so the ring drains
            // and the stream ends instead of retrying a broken read.
            return;
        }
        if self.ring.pending_frames() >= REFILL_LOW_WATER_FRAMES {
            return;
        }
        // Feed the ring ahead to capacity in chunk-sized batches. Triggering
        // at the low-water mark and filling to capacity (not back to the same
        // mark) keeps ~½–1 ring of decoded audio ready so the mixer thread
        // is not decoding one frame per output sample.
        while self.ring.pending_frames() < MUSIC_RING_CAPACITY_FRAMES {
            let room = MUSIC_RING_CAPACITY_FRAMES - self.ring.pending_frames();
            let take = REFILL_CHUNK_FRAMES.min(room);
            if take == 0 {
                break;
            }
            if self.converter.is_some() {
                if !self.convert_window(looping, take) {
                    break;
                }
            } else {
                if !self.source.has_undecoded_frames(looping) {
                    break;
                }
                if !self.source.decode_into(&mut self.chunk, take, looping) {
                    break;
                }
                let report = self.ring.push(&self.chunk);
                debug_assert_eq!(report.dropped_frames, 0, "refill stays under the ring cap");
            }
        }
    }
}

#[derive(Clone, Copy)]
struct CookedHeader {
    channels: usize,
    sample_rate: u32,
    total_frames: usize,
}

/// Incremental decoder over a cooked-audio artifact. Frames are read
/// straight out of the i16 payload on demand; nothing is decoded ahead of
/// what the ring accepts.
struct CookedSource {
    backend: CookedBackend,
    channels: usize,
    sample_rate: u32,
    total_frames: usize,
    decoded: u64,
}

/// Where the cooked payload lives: resident bytes, or a seekable reader
/// read through one fixed-size window.
enum CookedBackend {
    Memory(Vec<u8>),
    Storage(StorageWindow),
}

/// A seekable artifact read through a single preallocated window. The
/// window holds the frames the decoder is working on, so the resident
/// bytes never grow with the track.
struct StorageWindow {
    reader: Box<dyn ReadSeek>,
    scratch: Vec<u8>,
    total_frames: usize,
    /// Frame the scratch starts at, and how many frames it holds.
    start: usize,
    held: usize,
    /// The read or seek failure that stopped the window, if any.
    failure: Option<String>,
}

impl StorageWindow {
    fn new(reader: Box<dyn ReadSeek>, header: CookedHeader) -> Self {
        let stride = header.channels * 2;
        Self {
            reader,
            scratch: vec![0u8; STORAGE_WINDOW_FRAMES * stride],
            total_frames: header.total_frames,
            start: 0,
            held: 0,
            failure: None,
        }
    }

    /// Returns the raw payload bytes from `frame` onward, reading them
    /// from storage when the window does not cover them yet. The slice
    /// holds at least `frames` frames when the track has them.
    fn load(&mut self, frame: usize, frames: usize, channels: usize) -> Option<&[u8]> {
        let stride = channels * 2;
        let capacity = self.scratch.len() / stride;
        let frames = frames.min(capacity);
        let end = frame.checked_add(frames)?;
        if frame >= self.start && end <= self.start + self.held {
            let offset = (frame - self.start) * stride;
            return Some(&self.scratch[offset..offset + frames * stride]);
        }
        let take = self.total_frames.saturating_sub(frame).min(capacity);
        if take == 0 {
            return None;
        }
        let byte_offset = COOKED_HEADER_BYTES + frame * stride;
        if let Err(err) = self.reader.seek(SeekFrom::Start(byte_offset as u64)) {
            self.failure = Some(err.to_string());
            return None;
        }
        if let Err(err) = self.reader.read_exact(&mut self.scratch[..take * stride]) {
            self.failure = Some(err.to_string());
            return None;
        }
        self.start = frame;
        self.held = take;
        Some(&self.scratch[..take * stride])
    }
}

impl CookedSource {
    fn new(bytes: Vec<u8>, header: CookedHeader) -> Self {
        Self {
            backend: CookedBackend::Memory(bytes),
            channels: header.channels,
            sample_rate: header.sample_rate,
            total_frames: header.total_frames,
            decoded: 0,
        }
    }

    fn new_storage(reader: Box<dyn ReadSeek>, header: CookedHeader) -> Self {
        Self {
            backend: CookedBackend::Storage(StorageWindow::new(reader, header)),
            channels: header.channels,
            sample_rate: header.sample_rate,
            total_frames: header.total_frames,
            decoded: 0,
        }
    }

    fn sample_at(&mut self, frame: usize, channel: usize) -> f32 {
        let channels = self.channels;
        match &mut self.backend {
            CookedBackend::Memory(bytes) => {
                let offset = COOKED_HEADER_BYTES + (frame * channels + channel) * 2;
                f32::from(read_i16_le(&bytes[offset..offset + 2])) / COOKED_SAMPLE_SCALE
            }
            CookedBackend::Storage(window) => {
                let Some(raw) = window.load(frame, 1, channels) else {
                    return 0.0;
                };
                let offset = channel * 2;
                f32::from(read_i16_le(&raw[offset..offset + 2])) / COOKED_SAMPLE_SCALE
            }
        }
    }

    fn rewind(&mut self) {
        self.decoded = 0;
        if let CookedBackend::Storage(window) = &mut self.backend {
            window.start = 0;
            window.held = 0;
        }
    }

    fn has_undecoded_frames(&self, looping: bool) -> bool {
        looping || (self.decoded as usize) < self.total_frames
    }

    /// The read or seek failure that stopped the source, if any.
    fn failure(&self) -> Option<&str> {
        match &self.backend {
            CookedBackend::Memory(_) => None,
            CookedBackend::Storage(window) => window.failure.as_deref(),
        }
    }

    /// Bytes the source keeps resident: the whole artifact for an
    /// in-memory stream, one window for a storage-backed one.
    fn retained_bytes(&self) -> usize {
        match &self.backend {
            CookedBackend::Memory(bytes) => bytes.capacity(),
            CookedBackend::Storage(window) => window.scratch.capacity(),
        }
    }

    /// Decodes up to `max_frames` frames into `out`. Returns false when
    /// the source could not advance: the refill must stop instead of
    /// asking for the same window again.
    fn decode_into(&mut self, out: &mut Vec<f32>, max_frames: usize, looping: bool) -> bool {
        out.clear();
        if self.total_frames == 0 {
            return true;
        }
        let remaining = self.total_frames.saturating_sub(self.decoded as usize);
        let take = if looping {
            max_frames
        } else {
            remaining.min(max_frames)
        };
        if take == 0 {
            return true;
        }
        out.reserve(take * OUTPUT_CHANNELS);
        let channels = self.channels;
        let stride = channels * 2;
        match &mut self.backend {
            CookedBackend::Memory(bytes) => {
                for _ in 0..take {
                    // Looping wraps the read index modulo the track, so the decode
                    // stream into the ring is gapless across the seam.
                    let frame = (self.decoded % self.total_frames as u64) as usize;
                    let offset = COOKED_HEADER_BYTES + frame * stride;
                    push_frame(out, channels, &bytes[offset..offset + stride]);
                    self.decoded += 1;
                }
            }
            CookedBackend::Storage(window) => {
                let mut produced = 0usize;
                while produced < take {
                    let frame = (self.decoded % self.total_frames as u64) as usize;
                    let run = (self.total_frames - frame)
                        .min(take - produced)
                        .min(STORAGE_WINDOW_FRAMES);
                    let Some(raw) = window.load(frame, run, channels) else {
                        // The read failed: the window recorded it, so the
                        // stream reports the failure and stops instead of
                        // asking for the same window again.
                        return false;
                    };
                    let frames = (raw.len() / stride).min(run);
                    for index in 0..frames {
                        let offset = index * stride;
                        push_frame(out, channels, &raw[offset..offset + stride]);
                    }
                    self.decoded += frames as u64;
                    produced += frames;
                    if frames < run {
                        // Storage ended early: stop instead of looping on
                        // frames that never arrived.
                        break;
                    }
                }
            }
        }
        true
    }
}

/// Decodes one interleaved frame into `out`. The clamp and the mono
/// duplication match the in-memory decoder exactly.
fn push_frame(out: &mut Vec<f32>, channels: usize, raw: &[u8]) {
    let left = (f32::from(read_i16_le(&raw[0..2])) / COOKED_SAMPLE_SCALE).clamp(-1.0, 1.0);
    out.push(left);
    if channels == 2 {
        let right = (f32::from(read_i16_le(&raw[2..4])) / COOKED_SAMPLE_SCALE).clamp(-1.0, 1.0);
        out.push(right);
    } else {
        out.push(left);
    }
}

fn read_i16_le(bytes: &[u8]) -> i16 {
    i16::from_le_bytes([bytes[0], bytes[1]])
}

fn parse_cooked_header(bytes: &[u8]) -> Result<CookedHeader, AudioError> {
    let header = parse_cooked_header_fields(bytes)?;
    let expected_total = cooked_artifact_bytes(header.channels, header.total_frames)?;
    if bytes.len() != expected_total {
        return Err(AudioError::UnsupportedFormat(
            "cooked audio length does not match its header".to_string(),
        ));
    }
    Ok(header)
}

/// Parses the fixed header of a cooked artifact. Storage-backed streams
/// read the same header from a reader, so the length check stays with
/// the caller that knows the artifact's size.
fn parse_cooked_header_fields(bytes: &[u8]) -> Result<CookedHeader, AudioError> {
    let invalid = |detail: &str| AudioError::UnsupportedFormat(detail.to_string());
    if bytes.len() < COOKED_HEADER_BYTES {
        return Err(invalid("truncated cooked audio header"));
    }
    if bytes[0..4] != COOKED_AUDIO_MAGIC {
        return Err(invalid("missing cooked audio magic"));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != COOKED_AUDIO_FORMAT_VERSION {
        return Err(invalid("unsupported cooked audio format version"));
    }
    let channels = u16::from_le_bytes([bytes[8], bytes[9]]);
    if channels == 0 || channels > 2 {
        return Err(invalid("cooked audio must have 1 or 2 channels"));
    }
    let sample_rate = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    if sample_rate == 0 {
        return Err(invalid("zero sample rate"));
    }
    let sample_count = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize;
    let channels = usize::from(channels);
    if !sample_count.is_multiple_of(channels) {
        return Err(invalid("cooked audio sample count is not whole frames"));
    }
    Ok(CookedHeader {
        channels,
        sample_rate,
        total_frames: sample_count / channels,
    })
}

/// Total size of a cooked artifact with the given frame layout.
fn cooked_artifact_bytes(channels: usize, total_frames: usize) -> Result<usize, AudioError> {
    total_frames
        .checked_mul(channels)
        .and_then(|samples| samples.checked_mul(2))
        .and_then(|payload| payload.checked_add(COOKED_HEADER_BYTES))
        .ok_or_else(|| AudioError::UnsupportedFormat("truncated cooked audio".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_RATE: u32 = 8;

    fn cooked_track(channels: u16, frames: &[&[i16]]) -> Vec<u8> {
        let mut samples = Vec::new();
        for frame in frames {
            for channel in 0..usize::from(channels) {
                samples.push(frame[channel]);
            }
        }
        CookedAudio {
            format_version: COOKED_AUDIO_FORMAT_VERSION,
            channels,
            sample_rate: TEST_RATE,
            samples,
        }
        .encode()
    }

    fn full_track_resample_oracle(bytes: &[u8], target_rate: u32) -> Result<Vec<f32>, AudioError> {
        let header = parse_cooked_header(bytes)?;
        let channels = header.channels;
        let frames = header.total_frames;
        let ratio = f64::from(target_rate) / f64::from(header.sample_rate);
        let target_frames = ((frames as f64) * ratio).round().max(0.0) as usize;
        let mut samples = Vec::with_capacity(target_frames * channels);
        for index in 0..target_frames {
            let position = index as f64 / ratio;
            let base = position.floor() as usize;
            let fraction = (position - base as f64) as f32;
            for channel in 0..channels {
                let offset = COOKED_HEADER_BYTES + (base * channels + channel) * 2;
                let current = i16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
                let current = f32::from(current) / COOKED_SAMPLE_SCALE;
                let next_offset = offset + channels * 2;
                let next = if base + 1 < frames {
                    let next = i16::from_le_bytes([bytes[next_offset], bytes[next_offset + 1]]);
                    f32::from(next) / COOKED_SAMPLE_SCALE
                } else {
                    current
                };
                samples.push(current + (next - current) * fraction);
            }
        }
        Ok(samples)
    }

    fn drain(stream: &mut MusicStream, looping: bool) -> Vec<f32> {
        let mut out = Vec::new();
        while let Some((left, right)) = stream.next_frame(looping) {
            out.push(left);
            out.push(right);
        }
        out
    }

    #[test]
    fn incremental_window_matches_reference() -> Result<(), AudioError> {
        let frames: Vec<Vec<i16>> = (0..97)
            .map(|frame| {
                [
                    (frame * 331) as i16 - 16000,
                    ((frame * 977) % 4096) as i16 - 2048,
                ]
                .to_vec()
            })
            .collect();
        let bytes = cooked_track(2, &frames.iter().map(Vec::as_slice).collect::<Vec<_>>());
        for target in [3u32, 5, 11, 16, 8] {
            let expected = full_track_resample_oracle(&bytes, target)?;
            let mut stream = MusicStream::from_cooked_bytes(&bytes)?;
            stream.resample(target);
            let actual = drain(&mut stream, false);
            assert_eq!(actual.len(), expected.len(), "frame count at {target} Hz");
            for (index, (got, want)) in actual.iter().zip(expected.iter()).enumerate() {
                let tolerance = 1.0 / COOKED_SAMPLE_SCALE + 1e-6;
                assert!(
                    (got - want).abs() <= tolerance,
                    "sample {index} at {target} Hz: {got} vs {want}"
                );
            }
            assert_eq!(
                stream.conversion_window_frames(),
                MUSIC_RING_CAPACITY_FRAMES
            );
            assert_eq!(stream.source_frames(), 97);
            assert_eq!(stream.source_rate(), TEST_RATE);
            assert_eq!(stream.expected_output_frames(), expected.len() / 2);
        }
        Ok(())
    }

    #[test]
    fn equal_rate_is_noop() -> Result<(), AudioError> {
        let bytes = cooked_track(2, &[&[100, -100], &[200, -200], &[300, -300]]);
        let mut stream = MusicStream::from_cooked_bytes(&bytes)?;
        stream.resample(TEST_RATE);
        stream.resample(0);
        assert_eq!(stream.source_rate(), TEST_RATE);
        assert_eq!(stream.source_position_frames(), 0.0);
        assert_eq!(stream.converted_frames(), 0);
        assert_eq!(stream.buffered_frames(), 0);
        let drained = drain(&mut stream, false);
        let raw: [i16; 6] = [100, -100, 200, -200, 300, -300];
        let expected: Vec<f32> = raw
            .iter()
            .map(|sample| f32::from(*sample) / COOKED_SAMPLE_SCALE)
            .collect();
        assert_eq!(drained, expected);
        Ok(())
    }

    #[test]
    fn rate_change_preserves_position() -> Result<(), AudioError> {
        let frames: Vec<Vec<i16>> = (0..32)
            .map(|frame| vec![((frame * 41) % 200) as i16 - 100; 2])
            .collect();
        let bytes = cooked_track(2, &frames.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let mut stream = MusicStream::from_cooked_bytes(&bytes)?;
        stream.resample(16);
        for _ in 0..7 {
            assert!(stream.next_frame(false).is_some());
        }
        let source_before = stream.source_position_frames();
        stream.resample(4);
        let source_after = stream.source_position_frames();
        assert!(
            (source_before - source_after).abs() < 1e-9,
            "source position must survive the switch: {source_before} vs {source_after}"
        );
        let logical_before = source_before / f64::from(TEST_RATE);
        let carried = stream.delivered_frames();
        let expected_total = stream.expected_output_frames();
        let resumed = drain(&mut stream, false);
        assert!(!resumed.is_empty());
        let logical_total = 32.0 / f64::from(TEST_RATE);
        let logical_now =
            ((logical_total - logical_before) * f64::from(4) / f64::from(TEST_RATE)).floor();
        assert!(
            resumed.len() / OUTPUT_CHANNELS >= logical_now as usize,
            "resumed {} must cover at least the mapped remaining {logical_now}",
            resumed.len() / OUTPUT_CHANNELS
        );
        assert_eq!(resumed.len() / OUTPUT_CHANNELS, expected_total - carried);
        let end_phase = stream.source_position_frames();
        let phase_before = source_before % 32.0;
        let quantum = 1.0 / f64::from(4) * f64::from(TEST_RATE);
        assert!(
            (end_phase - phase_before).abs() <= quantum + 1e-9,
            "end phase {end_phase} must sit within one {quantum}-frame quantum of {phase_before}"
        );
        assert_eq!(stream.converted_frames(), (expected_total - carried) as u64);
        Ok(())
    }

    #[test]
    fn loop_wraps_converter_state() -> Result<(), AudioError> {
        let frames: Vec<Vec<i16>> = (0..8)
            .map(|frame| vec![((frame * 53) % 251) as i16 - 125; 2])
            .collect();
        let bytes = cooked_track(2, &frames.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let mut stream = MusicStream::from_cooked_bytes(&bytes)?;
        stream.resample(16);
        let expected = full_track_resample_oracle(&bytes, 16)?;
        let total = expected.len() * 2 + 8;
        let mut out = Vec::new();
        for _ in 0..total {
            let (left, right) = stream
                .next_frame(true)
                .ok_or_else(|| AudioError::UnsupportedFormat("looping ended early".into()))?;
            out.push(left);
            out.push(right);
        }
        assert_eq!(out.len(), total * 2);
        for (index, want) in expected.iter().enumerate() {
            for (pass, got) in out[index..]
                .iter()
                .step_by(expected.len() * 2)
                .take(total / expected.len())
                .enumerate()
            {
                let tolerance = 1.0 / COOKED_SAMPLE_SCALE + 1e-6;
                assert!(
                    (got - *want).abs() <= tolerance,
                    "pass {pass} sample {index}: {got} vs {want}"
                );
            }
        }
        assert!(
            (stream.source_position_frames() - (total as f64 / 2.0) % 8.0).abs() < 1e-9,
            "loop position must map through the ratio: {}",
            stream.source_position_frames()
        );
        Ok(())
    }

    #[test]
    fn stereo_channels_independent() -> Result<(), AudioError> {
        let frames: Vec<Vec<i16>> = (0..11)
            .map(|frame| {
                let left = ((frame * 17) % 300) as i16 - 150;
                let right = -left;
                vec![left, right]
            })
            .collect();
        let bytes = cooked_track(2, &frames.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let mut stream = MusicStream::from_cooked_bytes(&bytes)?;
        stream.resample(5);
        let drained = drain(&mut stream, false);
        let frame_count = drained.len() / OUTPUT_CHANNELS;
        assert_eq!(frame_count, 7);
        for frame in 0..frame_count {
            let left = drained[frame * 2];
            let right = drained[frame * 2 + 1];
            assert!(
                (left + right).abs() < 1e-6,
                "frame {frame}: {left} vs {right}"
            );
        }
        Ok(())
    }
}
