//! Bounded-memory music streaming (AUD-001). The cooked artifact is decoded
//! incrementally into a fixed-capacity SPSC ring; playback reads only from
//! the ring. Refill runs on the mixer thread inside `next_frame` — never on
//! the device callback, which only drains the output handoff ring. The read
//! path performs no allocation and takes no locks.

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
const REFILL_LOW_WATER_FRAMES: usize = MUSIC_RING_CAPACITY_FRAMES / 2;
const REFILL_CHUNK_FRAMES: usize = REFILL_LOW_WATER_FRAMES;

pub struct MusicStream {
    source: CookedSource,
    sample_rate: u32,
    delivered: usize,
    ring: SampleRing,
    chunk: Vec<f32>,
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
            delivered: 0,
            ring: SampleRing::new(MUSIC_RING_CAPACITY_FRAMES),
            chunk: Vec::new(),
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

    pub(crate) fn restart(&mut self) {
        self.source.rewind();
        self.delivered = 0;
        self.ring.reset();
    }

    pub(crate) fn resample(&mut self, target_rate: u32) {
        if target_rate == 0 || target_rate == self.sample_rate {
            return;
        }
        let channels = self.source.channels;
        let frames = self.source.total_frames;
        if frames == 0 {
            return;
        }
        self.source.rewind();
        let mut track = Vec::new();
        self.source.decode_into(&mut track, frames, false);
        let ratio = f64::from(target_rate) / f64::from(self.sample_rate);
        let target_frames = ((frames as f64) * ratio).round().max(0.0) as usize;
        let mut samples = Vec::with_capacity(target_frames * channels);
        for index in 0..target_frames {
            let position = index as f64 / ratio;
            let base = position.floor() as usize;
            let fraction = (position - base as f64) as f32;
            for channel in 0..channels {
                let current = track.get(base * channels + channel).copied().unwrap_or(0.0);
                let next = track
                    .get((base + 1) * channels + channel)
                    .copied()
                    .unwrap_or(current);
                samples.push(current + (next - current) * fraction);
            }
        }
        let bytes = encode_cooked(channels as u16, target_rate, &samples);
        self.source = CookedSource::new(
            bytes,
            CookedHeader {
                channels,
                sample_rate: target_rate,
                total_frames: samples.len() / channels,
            },
        );
        self.sample_rate = target_rate;
        self.delivered = 0;
        self.ring.reset();
    }

    pub(crate) fn next_frame(&mut self, looping: bool) -> Option<(f32, f32)> {
        if self.source.total_frames == 0 {
            return None;
        }
        if !looping && self.delivered >= self.source.total_frames {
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

    fn top_up(&mut self, looping: bool) {
        while self.source.has_undecoded_frames(looping)
            && self.ring.pending_frames() < REFILL_LOW_WATER_FRAMES
        {
            self.source
                .decode_into(&mut self.chunk, REFILL_CHUNK_FRAMES, looping);
            let report = self.ring.push(&self.chunk);
            debug_assert_eq!(report.dropped_frames, 0, "refill stays under the ring cap");
        }
    }
}

#[derive(Clone, Copy)]
struct CookedHeader {
    channels: usize,
    sample_rate: u32,
    total_frames: usize,
}

/// Incremental decoder over an owned cooked-audio artifact. Frames are read
/// straight out of the i16 payload on demand; nothing is decoded ahead of
/// what the ring accepts.
struct CookedSource {
    bytes: Vec<u8>,
    channels: usize,
    total_frames: usize,
    decoded: u64,
}

impl CookedSource {
    fn new(bytes: Vec<u8>, header: CookedHeader) -> Self {
        Self {
            bytes,
            channels: header.channels,
            total_frames: header.total_frames,
            decoded: 0,
        }
    }

    fn rewind(&mut self) {
        self.decoded = 0;
    }

    fn has_undecoded_frames(&self, looping: bool) -> bool {
        looping || (self.decoded as usize) < self.total_frames
    }

    fn decode_into(&mut self, out: &mut Vec<f32>, max_frames: usize, looping: bool) {
        out.clear();
        let remaining = self.total_frames.saturating_sub(self.decoded as usize);
        let take = if looping {
            max_frames
        } else {
            remaining.min(max_frames)
        };
        if take == 0 {
            return;
        }
        out.reserve(take * OUTPUT_CHANNELS);
        let stride = self.channels * 2;
        for _ in 0..take {
            // Looping wraps the read index modulo the track, so the decode
            // stream into the ring is gapless across the seam.
            let frame = (self.decoded % self.total_frames as u64) as usize;
            let offset = COOKED_HEADER_BYTES + frame * stride;
            let left = read_i16_le(&self.bytes[offset..offset + 2]);
            out.push((f32::from(left) / COOKED_SAMPLE_SCALE).clamp(-1.0, 1.0));
            if self.channels == 2 {
                let right = read_i16_le(&self.bytes[offset + 2..offset + 4]);
                out.push((f32::from(right) / COOKED_SAMPLE_SCALE).clamp(-1.0, 1.0));
            } else {
                out.push(out[out.len() - 1]);
            }
            self.decoded += 1;
        }
    }
}

fn read_i16_le(bytes: &[u8]) -> i16 {
    i16::from_le_bytes([bytes[0], bytes[1]])
}

fn parse_cooked_header(bytes: &[u8]) -> Result<CookedHeader, AudioError> {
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
    let expected_total = sample_count
        .checked_mul(2)
        .and_then(|payload| payload.checked_add(COOKED_HEADER_BYTES))
        .ok_or_else(|| invalid("truncated cooked audio"))?;
    if bytes.len() != expected_total {
        return Err(invalid("cooked audio length does not match its header"));
    }
    Ok(CookedHeader {
        channels,
        sample_rate,
        total_frames: sample_count / channels,
    })
}

fn encode_cooked(channels: u16, sample_rate: u32, samples: &[f32]) -> Vec<u8> {
    let sample_count = u32::try_from(samples.len()).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(COOKED_HEADER_BYTES + samples.len() * 2);
    out.extend_from_slice(&COOKED_AUDIO_MAGIC);
    out.extend_from_slice(&COOKED_AUDIO_FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&sample_count.to_le_bytes());
    for sample in samples {
        let quantized = (*sample * COOKED_SAMPLE_SCALE)
            .round()
            .clamp(-32768.0, 32767.0);
        out.extend_from_slice(&(quantized as i16).to_le_bytes());
    }
    out
}
