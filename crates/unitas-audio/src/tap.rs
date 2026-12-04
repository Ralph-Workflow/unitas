//! The post-mix output tap and its spectrum analysis.
//!
//! The mixed signal enters the fixed ring from the producer that owns the
//! mix: the device callback writes the frames it delivers, and the tick
//! path writes the block it renders when no output producer owns the mix.
//! The ring is allocated once and never resized, so the callback stays
//! allocation free. Readers copy out of the ring on the cold path, and the
//! spectrum is the magnitude of a forward FFT over the latest window of
//! samples.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// The tap keeps the interleaved stereo frames the device callback mixes.
pub const TAP_CHANNELS: usize = 2;
/// The number of frames the ring keeps before it overwrites the oldest.
pub const TAP_CAPACITY_FRAMES: usize = 4096;
/// The number of samples one spectrum analysis reads.
pub const SPECTRUM_SAMPLES: usize = 512;
/// The number of magnitude bins one spectrum analysis produces.
pub const SPECTRUM_BINS: usize = 256;

#[derive(Debug)]
struct TapState {
    slots: Box<[AtomicU32]>,
    written_frames: AtomicUsize,
}

/// The post-mix tap the device callback writes and the analysis reads.
#[derive(Clone, Debug)]
pub struct OutputTap {
    state: Arc<TapState>,
}

impl OutputTap {
    pub fn new() -> Self {
        let slots = (0..TAP_CAPACITY_FRAMES * TAP_CHANNELS)
            .map(|_| AtomicU32::new(0))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            state: Arc::new(TapState {
                slots,
                written_frames: AtomicUsize::new(0),
            }),
        }
    }

    /// Writes interleaved frames into the ring.
    ///
    /// The device callback and the tick path call this: it only stores into
    /// the preallocated slots, so it never allocates and never resizes the
    /// ring.
    pub fn push(&self, interleaved: &[f32]) {
        let mut index = self.state.written_frames.load(Ordering::Relaxed);
        for frame in interleaved.chunks_exact(TAP_CHANNELS) {
            let slot = (index % TAP_CAPACITY_FRAMES) * TAP_CHANNELS;
            self.state.slots[slot].store(frame[0].to_bits(), Ordering::Relaxed);
            self.state.slots[slot + 1].store(frame[1].to_bits(), Ordering::Relaxed);
            index += 1;
        }
        self.state.written_frames.store(index, Ordering::Release);
    }

    /// Copies the newest frames of one channel into `out`.
    ///
    /// Returns the number of frames written: a tap that never saw a frame
    /// writes nothing.
    pub fn read_channel(&self, channel: usize, out: &mut [f32]) -> usize {
        let channel = channel.min(TAP_CHANNELS - 1);
        let written = self.state.written_frames.load(Ordering::Acquire);
        let count = written.min(TAP_CAPACITY_FRAMES).min(out.len());
        let start = written - count;
        for (offset, value) in out.iter_mut().take(count).enumerate() {
            let slot = ((start + offset) % TAP_CAPACITY_FRAMES) * TAP_CHANNELS + channel;
            *value = f32::from_bits(self.state.slots[slot].load(Ordering::Relaxed));
        }
        count
    }

    /// The number of frames the ring holds.
    pub fn frames(&self) -> usize {
        self.state.written_frames.load(Ordering::Acquire)
    }
}

impl Default for OutputTap {
    fn default() -> Self {
        Self::new()
    }
}

static OUTPUT_TAP: OnceLock<OutputTap> = OnceLock::new();

static DEVICE_ERROR: Mutex<Option<String>> = Mutex::new(None);
static DEVICE_CONFIG_VERSION: AtomicU64 = AtomicU64::new(0);

/// Records a device error on the cold path.
///
/// The device callback reports a stream error here: the hot callback path
/// stays allocation free, the supervisor reads the slot and rebuilds.
pub fn record_device_error(message: String) {
    let mut slot = match DEVICE_ERROR.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if slot.is_none() {
        *slot = Some(message);
    }
}

/// Takes the pending device error, if the device reported one.
pub fn take_device_error() -> Option<String> {
    let mut slot = match DEVICE_ERROR.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    slot.take()
}

/// Whether the device reported an error the supervisor has not handled.
pub fn device_error_pending() -> bool {
    let slot = match DEVICE_ERROR.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    slot.is_some()
}

/// The version of the device configuration.
///
/// The version changes when the device stream is rebuilt, so a reader can
/// observe that the configuration changed.
pub fn device_config_version() -> u64 {
    DEVICE_CONFIG_VERSION.load(Ordering::Acquire)
}

/// Bumps the device configuration version and returns the new version.
pub fn bump_device_config_version() -> u64 {
    DEVICE_CONFIG_VERSION.fetch_add(1, Ordering::AcqRel) + 1
}

/// The process wide post-mix tap.
///
/// The device callback and the analysis read the same tap, so the tap is
/// created once and shared.
pub fn output_tap() -> &'static OutputTap {
    OUTPUT_TAP.get_or_init(OutputTap::new)
}

fn fft_plan() -> &'static Arc<dyn Fft<f32>> {
    static PLAN: OnceLock<Arc<dyn Fft<f32>>> = OnceLock::new();
    PLAN.get_or_init(|| {
        let mut planner = FftPlanner::<f32>::new();
        planner.plan_fft_forward(SPECTRUM_SAMPLES)
    })
}

/// Writes the magnitude of a forward FFT over `samples` into `out`.
///
/// A short input is zero padded to the analysis length. Only the first
/// [`SPECTRUM_BINS`] magnitudes are written; the caller owns the rest.
pub fn spectrum_magnitudes(samples: &[f32], out: &mut [f32]) -> usize {
    let count = samples.len().min(SPECTRUM_SAMPLES);
    let mut buffer = vec![Complex::new(0.0f32, 0.0f32); SPECTRUM_SAMPLES];
    for (slot, sample) in buffer.iter_mut().zip(samples.iter().take(count)) {
        slot.re = *sample;
    }
    fft_plan().process(&mut buffer);
    let bins = out.len().min(SPECTRUM_BINS);
    for (value, bin) in out.iter_mut().take(bins).zip(buffer.iter()) {
        *value = bin.norm();
    }
    bins
}

/// Reads the newest window of one channel and writes its spectrum.
///
/// Returns the number of bins written.
pub fn channel_spectrum(tap: &OutputTap, channel: usize, out: &mut [f32]) -> usize {
    let mut samples = vec![0.0f32; SPECTRUM_SAMPLES];
    let count = tap.read_channel(channel, &mut samples);
    if count < samples.len() {
        for sample in samples.iter_mut().skip(count) {
            *sample = 0.0;
        }
    }
    spectrum_magnitudes(&samples, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tap_keeps_the_newest_frames_of_a_channel() -> Result<(), String> {
        let tap = OutputTap::new();
        let mut interleaved = Vec::new();
        for frame in 0..4 {
            interleaved.push(frame as f32);
            interleaved.push(-(frame as f32));
        }
        tap.push(&interleaved);
        let mut out = vec![0.0f32; 4];
        let written = tap.read_channel(0, &mut out);
        assert_eq!(written, 4);
        assert_eq!(out, vec![0.0, 1.0, 2.0, 3.0]);
        let mut right = vec![0.0f32; 4];
        assert_eq!(tap.read_channel(1, &mut right), 4);
        assert_eq!(right, vec![0.0, -1.0, -2.0, -3.0]);
        Ok(())
    }

    #[test]
    fn tap_overwrites_the_oldest_frames_when_it_wraps() -> Result<(), String> {
        let tap = OutputTap::new();
        let mut interleaved = Vec::new();
        for frame in 0..TAP_CAPACITY_FRAMES + 2 {
            interleaved.push(frame as f32);
            interleaved.push(0.0);
        }
        tap.push(&interleaved);
        let mut out = vec![0.0f32; 2];
        assert_eq!(tap.read_channel(0, &mut out), 2);
        assert_eq!(
            out,
            vec![
                (TAP_CAPACITY_FRAMES) as f32,
                (TAP_CAPACITY_FRAMES + 1) as f32
            ]
        );
        Ok(())
    }

    #[test]
    fn spectrum_reports_the_peak_of_a_tone() -> Result<(), String> {
        let sample_rate = 48_000.0f32;
        let frequency = 3_000.0f32;
        let samples = (0..SPECTRUM_SAMPLES)
            .map(|index| {
                let time = index as f32 / sample_rate;
                (2.0 * std::f32::consts::PI * frequency * time).sin()
            })
            .collect::<Vec<f32>>();
        let mut bins = vec![0.0f32; SPECTRUM_BINS];
        let written = spectrum_magnitudes(&samples, &mut bins);
        assert_eq!(written, SPECTRUM_BINS);
        let peak = bins
            .iter()
            .enumerate()
            .max_by(|left, right| {
                left.1
                    .partial_cmp(right.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(index, _)| index)
            .unwrap_or(0);
        let expected = (frequency * SPECTRUM_SAMPLES as f32 / sample_rate).round() as usize;
        assert!(
            peak.abs_diff(expected) <= 1,
            "the peak bin {peak} is not the tone bin {expected}"
        );
        assert!(bins[expected.min(SPECTRUM_BINS - 1)] > 1.0);
        Ok(())
    }

    #[test]
    fn spectrum_of_silence_is_silent() -> Result<(), String> {
        let samples = vec![0.0f32; SPECTRUM_SAMPLES];
        let mut bins = vec![1.0f32; SPECTRUM_BINS];
        let written = spectrum_magnitudes(&samples, &mut bins);
        assert_eq!(written, SPECTRUM_BINS);
        assert!(bins.iter().all(|value| *value < 1e-6));
        Ok(())
    }
}
