use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use crate::ring::SampleRing;
use crate::tap::{
    bump_device_config_version, device_error_pending, record_device_error, take_device_error,
    OutputTap,
};
use crate::{AudioError, AudioWorld};

pub use crate::producer::{device_producer_frames, start_buffer_frames, DEFAULT_CAPACITY_FRAMES};
pub use crate::ring::PushReport;
pub use crate::OUTPUT_CHANNELS;

const MAX_CALLBACK_FRAMES: usize = 4096;
const STREAM_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug)]
pub struct DeviceCapture {
    state: Arc<CaptureState>,
}

#[derive(Debug)]
struct CaptureState {
    seconds: u32,
    sample_rate: AtomicU32,
    capacity_samples: AtomicUsize,
    write_samples: AtomicUsize,
    slots: OnceLock<Box<[AtomicU32]>>,
}

impl CaptureState {
    fn new(seconds: u32) -> Self {
        Self {
            seconds,
            sample_rate: AtomicU32::new(0),
            capacity_samples: AtomicUsize::new(0),
            write_samples: AtomicUsize::new(0),
            slots: OnceLock::new(),
        }
    }
}

static ARMED_CAPTURE: Mutex<Option<DeviceCapture>> = Mutex::new(None);

pub fn arm_capture(seconds: u32) -> DeviceCapture {
    let capture = DeviceCapture {
        state: Arc::new(CaptureState::new(seconds)),
    };
    let mut armed = match ARMED_CAPTURE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *armed = Some(capture.clone());
    capture
}

fn take_armed_capture() -> Option<DeviceCapture> {
    let mut armed = match ARMED_CAPTURE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    match armed.take() {
        Some(capture) if capture.sample_rate() != 0 => None,
        other => other,
    }
}

#[cfg(test)]
pub(crate) static CAPTURE_TEST_LOCK: Mutex<()> = Mutex::new(());

impl DeviceCapture {
    pub fn sample_rate(&self) -> u32 {
        self.state.sample_rate.load(Ordering::Acquire)
    }

    pub fn mono_samples(&self) -> Vec<f32> {
        let samples = self.delivered_samples();
        samples
            .chunks_exact(OUTPUT_CHANNELS)
            .map(|frame| (frame[0] + frame[1]) * 0.5)
            .collect()
    }

    pub fn write_wav(&self, path: &Path) -> Result<(), io::Error> {
        let mono = self.mono_samples();
        let sample_rate = self.sample_rate();
        let data_bytes = mono.len() * 2;
        let mut bytes: Vec<u8> = Vec::with_capacity(44 + data_bytes);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&((36 + data_bytes) as u32).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(data_bytes as u32).to_le_bytes());
        for sample in mono {
            let scaled = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            bytes.extend_from_slice(&scaled.to_le_bytes());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)
    }

    fn prepare(&self, sample_rate: u32, capacity_samples: usize) {
        self.state.sample_rate.store(sample_rate, Ordering::Release);
        self.state
            .capacity_samples
            .store(capacity_samples, Ordering::Release);
        if capacity_samples == 0 {
            return;
        }
        let slots = (0..capacity_samples)
            .map(|_| AtomicU32::new(0))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let _ = self.state.slots.set(slots);
    }

    fn record_delivered(&self, interleaved: &[f32]) {
        let Some(slots) = self.state.slots.get() else {
            return;
        };
        let capacity = self.state.capacity_samples.load(Ordering::Relaxed);
        if capacity == 0 {
            return;
        }
        for &sample in interleaved {
            let index = self.state.write_samples.fetch_add(1, Ordering::Relaxed);
            slots[index % capacity].store(sample.to_bits(), Ordering::Relaxed);
        }
    }

    fn delivered_samples(&self) -> Vec<f32> {
        let Some(slots) = self.state.slots.get() else {
            return Vec::new();
        };
        let capacity = self.state.capacity_samples.load(Ordering::Acquire);
        if capacity == 0 {
            return Vec::new();
        }
        let written = self.state.write_samples.load(Ordering::Acquire);
        let count = written.min(capacity);
        let start = written.saturating_sub(count);
        let mut samples = Vec::with_capacity(count);
        for offset in 0..count {
            let bits = slots[(start + offset) % capacity].load(Ordering::Relaxed);
            samples.push(f32::from_bits(bits));
        }
        samples
    }
}

#[derive(Clone, Debug)]
pub struct FrameHandoff {
    ring: Arc<SampleRing>,
    capture: OnceLock<DeviceCapture>,
    capacity_frames: usize,
}

impl FrameHandoff {
    pub fn new(capacity_frames: usize) -> Self {
        let capacity_frames = capacity_frames.max(1);
        Self {
            ring: Arc::new(SampleRing::new(capacity_frames)),
            capture: OnceLock::new(),
            capacity_frames,
        }
    }

    pub fn capacity_frames(&self) -> usize {
        self.capacity_frames
    }

    pub fn enable_capture(&self, capture: DeviceCapture, sample_rate: u32) {
        let capacity_samples =
            capture.state.seconds as usize * sample_rate as usize * OUTPUT_CHANNELS;
        let stored = self.capture.get_or_init(|| capture);
        stored.prepare(sample_rate, capacity_samples);
    }

    pub fn push(&self, interleaved: &[f32]) -> PushReport {
        self.ring.push(interleaved)
    }

    pub fn fill(&self, out: &mut [f32]) -> usize {
        let frames = self.ring.fill(out);
        if let Some(capture) = self.capture.get() {
            let delivered = frames.saturating_mul(OUTPUT_CHANNELS);
            capture.record_delivered(&out[..delivered.min(out.len())]);
        }
        frames
    }

    pub fn pending_frames(&self) -> usize {
        self.ring.pending_frames()
    }

    pub fn accepted_frames(&self) -> u64 {
        self.ring.accepted_frames()
    }

    pub fn dropped_frames(&self) -> u64 {
        self.ring.dropped_frames()
    }

    pub fn drained_frames(&self) -> u64 {
        self.ring.drained_frames()
    }

    pub fn underflow_frames(&self) -> u64 {
        self.ring.silent_frames()
    }
}

pub struct DeviceOutput {
    stream: Stream,
    handoff: FrameHandoff,
    sample_rate: u32,
    channels: u16,
    paused: bool,
    started: AtomicBool,
}

impl DeviceOutput {
    pub fn start() -> Result<Self, AudioError> {
        Self::start_with_capacity(DEFAULT_CAPACITY_FRAMES)
    }

    pub fn start_with_capacity(capacity_frames: usize) -> Result<Self, AudioError> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or_else(|| {
            AudioError::Device("no default output device is available".to_string())
        })?;
        let supported = device
            .default_output_config()
            .map_err(|error| AudioError::Device(error.to_string()))?;
        let sample_rate = supported.sample_rate();
        let channels = supported.channels();
        let config = supported.config();
        let handoff = FrameHandoff::new(capacity_frames);
        if let Some(capture) = take_armed_capture() {
            handoff.enable_capture(capture, sample_rate);
        }
        // The device starts with the producer's first frames: a callback that
        // runs before the first mix drains an empty ring and counts
        // starvation the producer never caused.
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build_stream::<f32>(&device, config, handoff.clone())?,
            SampleFormat::I16 => build_stream::<i16>(&device, config, handoff.clone())?,
            SampleFormat::U16 => build_stream::<u16>(&device, config, handoff.clone())?,
            format => {
                return Err(AudioError::Device(format!(
                    "unsupported output sample format {format}"
                )))
            }
        };
        Ok(Self {
            stream,
            handoff,
            sample_rate,
            channels,
            paused: false,
            started: AtomicBool::new(false),
        })
    }

    pub fn handoff(&self) -> &FrameHandoff {
        &self.handoff
    }

    pub fn push_mixed(&self, interleaved: &[f32]) -> PushReport {
        let report = self.handoff.push(interleaved);
        self.start_playback();
        report
    }

    fn start_playback(&self) {
        if self.started.load(Ordering::Acquire) {
            return;
        }
        if self.paused {
            return;
        }
        if self.handoff.pending_frames() < self.start_threshold_frames() {
            return;
        }
        if self.started.swap(true, Ordering::AcqRel) {
            return;
        }
        finish_stream_start(
            &self.started,
            self.stream.play().map_err(|error| error.to_string()),
        );
    }

    fn start_threshold_frames(&self) -> usize {
        start_buffer_frames(self.sample_rate).min(self.handoff.capacity_frames())
    }

    pub fn started(&self) -> bool {
        self.started.load(Ordering::Acquire)
    }

    /// Stops the device playback.
    ///
    /// A device that keeps running after the producer stopped drains the
    /// handoff ring and counts starvation the producer never caused.
    pub fn stop(&mut self) {
        if !self.started.swap(false, Ordering::AcqRel) {
            return;
        }
        let _ = self.stream.pause();
    }

    /// Rebuilds the stream from the current default device.
    ///
    /// The device callback reports a stream error in the cold-path error
    /// slot; the supervisor reads the slot here, rebuilds the stream from
    /// the current default device and bumps the configuration version, so a
    /// reader observes that the configuration changed.
    pub fn ensure_stream(&mut self) -> bool {
        if !device_error_pending() {
            return false;
        }
        let Some(error) = take_device_error() else {
            return false;
        };
        match self.rebuild_from_default_device() {
            Ok(()) => {
                bump_device_config_version();
                true
            }
            Err(rebuild) => {
                record_device_error(format!("{error}; rebuild failed: {rebuild}"));
                false
            }
        }
    }

    fn rebuild_from_default_device(&mut self) -> Result<(), AudioError> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or_else(|| {
            AudioError::Device("no default output device is available".to_string())
        })?;
        let supported = device
            .default_output_config()
            .map_err(|error| AudioError::Device(error.to_string()))?;
        let sample_rate = supported.sample_rate();
        let channels = supported.channels();
        let config = supported.config();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build_stream::<f32>(&device, config, self.handoff.clone())?,
            SampleFormat::I16 => build_stream::<i16>(&device, config, self.handoff.clone())?,
            SampleFormat::U16 => build_stream::<u16>(&device, config, self.handoff.clone())?,
            format => {
                return Err(AudioError::Device(format!(
                    "unsupported output sample format {format}"
                )))
            }
        };
        self.stream = stream;
        self.sample_rate = sample_rate;
        self.channels = channels;
        self.started.store(false, Ordering::Release);
        Ok(())
    }

    pub fn pump_world(&self, world: &mut AudioWorld, n_frames: usize) -> PushReport {
        world.set_device_sample_rate(self.sample_rate);
        let mut mixed = vec![0.0f32; n_frames * OUTPUT_CHANNELS];
        world.mix_into(&mut mixed);
        self.push_mixed(&mixed)
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    pub fn pending_frames(&self) -> usize {
        self.handoff.pending_frames()
    }

    pub fn accepted_frames(&self) -> u64 {
        self.handoff.accepted_frames()
    }

    pub fn dropped_frames(&self) -> u64 {
        self.handoff.dropped_frames()
    }

    pub fn drained_frames(&self) -> u64 {
        self.handoff.drained_frames()
    }

    pub fn underflow_frames(&self) -> u64 {
        self.handoff.underflow_frames()
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn set_paused(&mut self, paused: bool) -> Result<(), AudioError> {
        if paused == self.paused {
            return Ok(());
        }
        // A device that has not started yet stays stopped: the producer's
        // first frames start it.
        if self.started.load(Ordering::Acquire) {
            let outcome = if paused {
                self.stream.pause()
            } else {
                self.stream.play()
            };
            outcome.map_err(|error| AudioError::Device(error.to_string()))?;
        }
        self.paused = paused;
        Ok(())
    }
}

fn finish_stream_start(started: &AtomicBool, play: Result<(), String>) {
    if let Err(error) = play {
        started.store(false, Ordering::Release);
        eprintln!("audio device playback failed to start: {error}");
    }
}

fn build_stream<T>(
    device: &Device,
    config: StreamConfig,
    handoff: FrameHandoff,
) -> Result<Stream, AudioError>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels.max(1));
    // One allocation, fixed size: callbacks only slice this buffer, never
    // resize it. Requests beyond the bound fall back to silence in write_output.
    let mut scratch = vec![0.0f32; MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS];
    // The tap is created before the stream: the callback only stores into
    // its preallocated ring, so it never allocates.
    let tap = crate::tap::output_tap().clone();
    device
        .build_output_stream::<T, _, _>(
            config,
            move |output: &mut [T], _info: &cpal::OutputCallbackInfo| {
                serve_output(&mut scratch, &handoff, &tap, output, channels);
            },
            move |error| {
                record_device_error(error.to_string());
            },
            Some(STREAM_TIMEOUT),
        )
        .map_err(|error| AudioError::Device(error.to_string()))
}

fn serve_output(
    scratch: &mut [f32],
    handoff: &FrameHandoff,
    tap: &OutputTap,
    output: &mut [impl SizedSample + FromSample<f32>],
    channels: usize,
) {
    let frames = (output.len() / channels).min(MAX_CALLBACK_FRAMES);
    let bounded = &mut scratch[..frames * OUTPUT_CHANNELS];
    handoff.fill(bounded);
    tap.push(bounded);
    write_output(output, bounded, channels);
    // Scratch keeps its full length; over-bound frames were already written
    // silent by write_output via the sample_at fallback.
}

fn write_output<T>(output: &mut [T], mixed: &[f32], channels: usize)
where
    T: SizedSample + FromSample<f32>,
{
    for (frame_index, frame) in output.chunks_mut(channels).enumerate() {
        let left = sample_at(mixed, frame_index * OUTPUT_CHANNELS);
        let right = sample_at(mixed, frame_index * OUTPUT_CHANNELS + 1);
        let first = if channels == 1 {
            (left + right) * 0.5
        } else {
            left
        };
        if let Some(slot) = frame.first_mut() {
            *slot = T::from_sample(first);
        }
        if let Some(slot) = frame.get_mut(1) {
            *slot = T::from_sample(right);
        }
        for slot in frame.iter_mut().skip(2) {
            *slot = T::from_sample(0.0f32);
        }
    }
}

fn sample_at(mixed: &[f32], index: usize) -> f32 {
    match mixed.get(index) {
        Some(value) => *value,
        None => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handoff_reports_pending_frames_after_push() {
        let handoff = FrameHandoff::new(8);
        assert_eq!(handoff.pending_frames(), 0);
        let report = handoff.push(&[0.25, -0.5, 1.0, -1.0]);
        assert_eq!(report.accepted_frames, 2);
        assert_eq!(report.dropped_frames, 0);
        assert_eq!(handoff.pending_frames(), 2);
        assert_eq!(handoff.accepted_frames(), 2);
        assert_eq!(handoff.dropped_frames(), 0);
    }

    #[test]
    fn handoff_drains_the_exact_frames_that_were_pushed() {
        let handoff = FrameHandoff::new(8);
        handoff.push(&[0.25, -0.5, 1.0, -1.0]);
        let mut out = vec![9.0f32; 8];
        let frames = handoff.fill(&mut out);
        assert_eq!(frames, 2);
        // The frames the ring could not supply ramp down from the last
        // delivered frame: the seam itself, then one declick step below it.
        assert_eq!(
            out,
            vec![
                0.25,
                -0.5,
                1.0,
                -1.0,
                1.0,
                -1.0,
                63.0 / 64.0,
                -(63.0 / 64.0)
            ]
        );
        assert_eq!(handoff.pending_frames(), 0);
        assert_eq!(handoff.drained_frames(), 2);
    }

    #[test]
    fn handoff_ramps_the_remainder_down_from_the_seam() {
        let handoff = FrameHandoff::new(8);
        handoff.push(&[0.25, -0.5]);
        let mut out = vec![9.0f32; 4];
        let frames = handoff.fill(&mut out);
        assert_eq!(frames, 1);
        // The frame the ring could not supply starts the ramp at its full
        // level, so it repeats the last delivered frame instead of silencing.
        assert_eq!(out, vec![0.25, -0.5, 0.25, -0.5]);
    }

    #[test]
    fn handoff_keeps_the_queued_frames_when_the_ring_is_full() {
        let handoff = FrameHandoff::new(2);
        handoff.push(&[1.0, 1.0, 2.0, 2.0]);
        let report = handoff.push(&[3.0, 3.0]);
        assert_eq!(report.accepted_frames, 0);
        assert_eq!(report.dropped_frames, 1);
        assert_eq!(handoff.dropped_frames(), 1);
        assert_eq!(handoff.pending_frames(), 2);
        let mut out = vec![0.0f32; 4];
        handoff.fill(&mut out);
        assert_eq!(out, vec![1.0, 1.0, 2.0, 2.0]);
    }

    #[test]
    fn handoff_writes_the_batch_up_to_the_capacity_and_reports_the_remainder() {
        let handoff = FrameHandoff::new(2);
        let report = handoff.push(&[1.0, 1.0, 2.0, 2.0, 3.0, 3.0]);
        assert_eq!(report.accepted_frames, 2);
        assert_eq!(report.dropped_frames, 1);
        let mut out = vec![0.0f32; 4];
        handoff.fill(&mut out);
        assert_eq!(out, vec![1.0, 1.0, 2.0, 2.0]);
    }

    #[test]
    fn handoff_is_shared_between_the_producer_and_the_consumer() {
        let handoff = FrameHandoff::new(8);
        let producer = handoff.clone();
        let handle = std::thread::spawn(move || producer.push(&[0.25, -0.5, 1.0, -1.0]));
        assert!(handle.join().is_ok());
        assert_eq!(handoff.pending_frames(), 2);
        let mut out = vec![0.0f32; 4];
        assert_eq!(handoff.fill(&mut out), 2);
        assert_eq!(out, vec![0.25, -0.5, 1.0, -1.0]);
    }

    #[test]
    fn handoff_reports_the_cumulative_silent_frames_the_ring_synthesized() {
        let handoff = FrameHandoff::new(2);
        assert_eq!(handoff.underflow_frames(), 0);
        handoff.push(&[1.0, 1.0, 2.0, 2.0]);
        let mut out = vec![0.0f32; 8];
        assert_eq!(handoff.fill(&mut out), 2);
        assert_eq!(handoff.underflow_frames(), 2);
        assert_eq!(handoff.fill(&mut out), 0);
        assert_eq!(handoff.underflow_frames(), 6);
        handoff.push(&[3.0, 3.0, 4.0, 4.0]);
        let mut served = vec![0.0f32; 4];
        assert_eq!(handoff.fill(&mut served), 2);
        assert_eq!(handoff.underflow_frames(), 6);
        assert_eq!(handoff.fill(&mut out), 0);
        assert_eq!(handoff.underflow_frames(), 10);
    }

    #[test]
    fn write_output_emits_the_mixed_samples_verbatim() {
        let handoff = FrameHandoff::new(8);
        handoff.push(&[0.25, -0.5, 1.0, -1.0]);
        let mut mixed = vec![0.0f32; 4];
        handoff.fill(&mut mixed);
        let mut device_samples = vec![0.0f32; 4];
        write_output(&mut device_samples, &mixed, 2);
        assert_eq!(device_samples, vec![0.25, -0.5, 1.0, -1.0]);
    }

    #[test]
    fn write_output_downmixes_to_mono() {
        let mut device_samples = vec![0.0f32; 1];
        write_output(&mut device_samples, &[0.25, -0.75], 1);
        assert_eq!(device_samples, vec![-0.25]);
    }

    #[test]
    fn write_output_keeps_the_stereo_pair_and_silences_the_surround_channels() {
        let mut device_samples = vec![9.0f32; 12];
        write_output(&mut device_samples, &[0.25, -0.75, 0.5, -1.0], 6);
        assert_eq!(
            device_samples,
            vec![0.25, -0.75, 0.0, 0.0, 0.0, 0.0, 0.5, -1.0, 0.0, 0.0, 0.0, 0.0]
        );
    }

    fn push_pattern(handoff: &FrameHandoff, frames: usize) {
        let mut batch = Vec::with_capacity(frames * OUTPUT_CHANNELS);
        for frame in 0..frames {
            let value = (frame as f32 + 1.0) / 8192.0;
            batch.push(value);
            batch.push(value * 0.25);
        }
        handoff.push(&batch);
    }

    fn expected_stereo(frame: usize) -> [f32; 2] {
        let left = (frame as f32 + 1.0) / 8192.0;
        [left, left * 0.25]
    }

    #[test]
    fn callback_serves_short_pulls_from_a_preallocated_scratch() {
        let handoff = FrameHandoff::new(16);
        push_pattern(&handoff, 2);
        let mut scratch = vec![0.0f32; MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS];
        let mut output = vec![9.0f32; 8];
        serve_output(
            &mut scratch,
            &handoff,
            crate::tap::output_tap(),
            &mut output,
            2,
        );
        assert_eq!(output[0], 1.0 / 8192.0);
        assert_eq!(output[1], (1.0 / 8192.0) * 0.25);
        assert_eq!(output[3], (2.0 / 8192.0) * 0.25);
        // The frames the ring could not supply ramp down from the last
        // delivered frame: the seam itself, then one declick step below it.
        assert_eq!(output[4], 2.0 / 8192.0);
        assert_eq!(output[7], (2.0 / 8192.0) * 0.25 * (63.0 / 64.0));
        assert_eq!(handoff.pending_frames(), 0);
        assert_eq!(scratch.len(), MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS);
        push_pattern(&handoff, 2);
        let mut again = vec![0.0f32; 8];
        serve_output(
            &mut scratch,
            &handoff,
            crate::tap::output_tap(),
            &mut again,
            2,
        );
        // The resumed audio ramps up from the seam the starved pull ended on,
        // so the first frame is that seam and the next is one declick step
        // along the way to the audio it carries.
        let [frame_left, frame_right] = expected_stereo(1);
        let seam_left = frame_left * (63.0 / 64.0);
        let seam_right = frame_right * (63.0 / 64.0);
        assert_eq!(again[0], seam_left);
        assert_eq!(again[1], seam_right);
        let resumed_left = seam_left + (frame_left - seam_left) * (1.0 / 64.0);
        let resumed_right = seam_right + (frame_right - seam_right) * (1.0 / 64.0);
        assert_eq!(again[2], resumed_left);
        assert_eq!(again[3], resumed_right);
        // The frames this pull could not supply ramp down from the frame the
        // ramp up ended on.
        assert_eq!(again[4], resumed_left);
        assert_eq!(again[5], resumed_right);
        assert_eq!(again[6], resumed_left * (63.0 / 64.0));
        assert_eq!(again[7], resumed_right * (63.0 / 64.0));
        assert_eq!(scratch.len(), MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS);
    }

    #[test]
    fn callback_serves_a_mono_device_from_the_same_bounded_scratch() {
        let handoff = FrameHandoff::new(8);
        push_pattern(&handoff, 3);
        let mut scratch = vec![0.0f32; MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS];
        let mut output = vec![0.5f32; 5];
        serve_output(
            &mut scratch,
            &handoff,
            crate::tap::output_tap(),
            &mut output,
            1,
        );
        for (frame, sample) in output.iter().enumerate().take(3) {
            let [left, right] = expected_stereo(frame);
            assert_eq!(*sample, (left + right) * 0.5);
        }
        // The frames the ring could not supply ramp down from the last
        // delivered frame: the seam itself, then one declick step below it.
        let [seam_left, seam_right] = expected_stereo(2);
        assert_eq!(output[3], (seam_left + seam_right) * 0.5);
        assert_eq!(output[4], (seam_left + seam_right) * 0.5 * (63.0 / 64.0));
        assert_eq!(scratch.len(), MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS);
    }

    #[test]
    fn callback_serves_differing_bounded_request_sizes_without_resizing_the_scratch() {
        let handoff = FrameHandoff::new(MAX_CALLBACK_FRAMES);
        push_pattern(&handoff, 2048);
        let mut scratch = vec![0.0f32; MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS];
        let mut consumed = 0usize;
        for requested in [32usize, 128, 1024] {
            let mut output = vec![0.25f32; requested * 2];
            serve_output(
                &mut scratch,
                &handoff,
                crate::tap::output_tap(),
                &mut output,
                2,
            );
            for frame in 0..requested {
                let [left, right] = expected_stereo(consumed + frame);
                assert_eq!(output[frame * 2], left);
                assert_eq!(output[frame * 2 + 1], right);
            }
            consumed += requested;
        }
        assert_eq!(consumed, 1184);
        assert_eq!(scratch.len(), MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS);
    }

    #[test]
    fn callback_serves_exactly_the_maximum_bound_frames() {
        let handoff = FrameHandoff::new(MAX_CALLBACK_FRAMES);
        push_pattern(&handoff, MAX_CALLBACK_FRAMES);
        let mut scratch = vec![0.0f32; MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS];
        let mut output = vec![0.0f32; MAX_CALLBACK_FRAMES * 2];
        serve_output(
            &mut scratch,
            &handoff,
            crate::tap::output_tap(),
            &mut output,
            2,
        );
        for frame in 0..MAX_CALLBACK_FRAMES {
            let [left, right] = expected_stereo(frame);
            assert_eq!(output[frame * 2], left);
            assert_eq!(output[frame * 2 + 1], right);
        }
        assert_eq!(scratch.len(), MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS);
    }

    #[test]
    fn callback_requests_beyond_the_bound_are_silent_and_stay_in_bounds() {
        let handoff = FrameHandoff::new(MAX_CALLBACK_FRAMES);
        push_pattern(&handoff, MAX_CALLBACK_FRAMES);
        let mut scratch = vec![0.0f32; MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS];
        let extra = 16usize;
        let mut output = vec![0.75f32; (MAX_CALLBACK_FRAMES + extra) * 2];
        serve_output(
            &mut scratch,
            &handoff,
            crate::tap::output_tap(),
            &mut output,
            2,
        );
        for frame in 0..MAX_CALLBACK_FRAMES {
            let [left, right] = expected_stereo(frame);
            assert_eq!(output[frame * 2], left);
            assert_eq!(output[frame * 2 + 1], right);
        }
        for frame in MAX_CALLBACK_FRAMES..MAX_CALLBACK_FRAMES + extra {
            assert_eq!(output[frame * 2], 0.0);
            assert_eq!(output[frame * 2 + 1], 0.0);
        }
        assert_eq!(scratch.len(), MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS);
    }

    fn test_capture(seconds: u32) -> DeviceCapture {
        DeviceCapture {
            state: Arc::new(CaptureState::new(seconds)),
        }
    }

    fn drain_delivered(handoff: &FrameHandoff, frames: usize) {
        let mut scratch = vec![0.0f32; MAX_CALLBACK_FRAMES * OUTPUT_CHANNELS];
        let mut output = vec![0.0f32; frames * OUTPUT_CHANNELS];
        serve_output(
            &mut scratch,
            handoff,
            crate::tap::output_tap(),
            &mut output,
            OUTPUT_CHANNELS,
        );
    }

    #[test]
    fn capture_ignores_producer_accepted_samples_until_the_callback_delivers() {
        let handoff = FrameHandoff::new(8);
        let capture = test_capture(1);
        handoff.enable_capture(capture.clone(), 48000);
        handoff.push(&[0.5, -0.5, 1.0, 1.0]);
        assert_eq!(capture.sample_rate(), 48000);
        assert!(
            capture.mono_samples().is_empty(),
            "producer-accepted samples must not populate the device proof capture"
        );
        drain_delivered(&handoff, 2);
        assert_eq!(capture.mono_samples(), vec![0.0, 1.0]);
    }

    #[test]
    fn capture_keeps_the_newest_callback_delivered_samples_within_its_bound() {
        let handoff = FrameHandoff::new(8);
        let capture = test_capture(1);
        handoff.enable_capture(capture.clone(), 2);
        handoff.push(&[0.1, 0.1, 0.2, 0.2]);
        drain_delivered(&handoff, 2);
        handoff.push(&[0.3, 0.3, 0.4, 0.4]);
        drain_delivered(&handoff, 2);
        assert_eq!(capture.mono_samples(), vec![0.3, 0.4]);
    }

    #[test]
    fn capture_writes_a_16_bit_mono_wav_of_callback_delivered_samples(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let handoff = FrameHandoff::new(8);
        let capture = test_capture(1);
        handoff.enable_capture(capture.clone(), 48000);
        handoff.push(&[0.5, 0.5]);
        drain_delivered(&handoff, 1);
        let path =
            std::env::temp_dir().join(format!("unitas_capture_test_{}.wav", std::process::id()));
        capture.write_wav(&path)?;
        let bytes = std::fs::read(&path)?;
        let _ = std::fs::remove_file(&path);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 1);
        assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 1);
        assert_eq!(
            u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
            48000
        );
        assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16);
        assert_eq!(bytes.len(), 46);
        Ok(())
    }

    #[test]
    fn a_failed_stream_play_clears_the_started_claim() {
        let started = AtomicBool::new(false);
        assert!(!started.swap(true, Ordering::AcqRel));
        finish_stream_start(&started, Err("refused".to_string()));
        assert!(
            !started.load(Ordering::Acquire),
            "a failed stream.play must leave started false so a later push can retry"
        );
        assert!(!started.swap(true, Ordering::AcqRel));
        finish_stream_start(&started, Ok(()));
        assert!(started.load(Ordering::Acquire));
    }

    #[test]
    fn device_start_returns_a_typed_error_instead_of_panicking() {
        let _capture_guard = crate::output::CAPTURE_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match DeviceOutput::start() {
            Ok(output) => {
                assert!(output.sample_rate() > 0);
                assert!(output.channels() >= 1);
                let report = output.push_mixed(&[0.25, -0.5]);
                assert_eq!(report.accepted_frames, 1);
            }
            Err(error) => {
                assert!(matches!(error, AudioError::Device(_)));
            }
        }
    }

    #[test]
    fn capture_records_gameplay_and_menu_audio_separation_across_pause() {
        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(crate::AudioClip::new(1, 8, vec![0.5, 0.5, 0.5, 0.5]));
        let gameplay = unitas_core::EntityId::new(1);
        let menu = unitas_core::EntityId::new(2);
        for entity in [gameplay, menu] {
            world.ensure_source(entity);
            world.set_source_clip(entity, Some(clip_id));
        }
        world.set_source_group(gameplay, crate::AudioMixerGroup::Sfx);
        world.set_source_group(menu, crate::AudioMixerGroup::Menu);

        let handoff = FrameHandoff::new(32);
        let capture = test_capture(2);
        handoff.enable_capture(capture.clone(), 8);

        let lead_in = world.mix(2);
        handoff.push(&lead_in);
        drain_delivered(&handoff, 2);

        world.play(gameplay, true);
        let gameplay_active = world.mix(2);
        handoff.push(&gameplay_active);
        drain_delivered(&handoff, 2);

        world.set_gameplay_paused(true);
        world.play(gameplay, true);
        let gameplay_paused = world.mix(2);
        handoff.push(&gameplay_paused);
        drain_delivered(&handoff, 2);

        world.play(menu, true);
        let menu_paused = world.mix(2);
        handoff.push(&menu_paused);
        drain_delivered(&handoff, 2);

        assert_eq!(
            capture.mono_samples(),
            vec![0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 0.5, 0.5]
        );
    }

    /// A device that never received frames must not count producer starvation.
    ///
    /// The device callback drains the handoff ring as fast as the hardware
    /// consumes it. Before the producer's first mix the ring is empty, so a
    /// device that runs anyway synthesizes silence and counts starvation the
    /// producer never caused.
    #[test]
    fn a_device_without_producer_frames_does_not_starve_the_ring() {
        let Ok(output) = DeviceOutput::start() else {
            // No default output device on this host: the device lane owns
            // that proof on a machine that has one.
            return;
        };
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(
            !output.started(),
            "the device must wait for the producer's buffered frames"
        );
        assert_eq!(
            output.underflow_frames(),
            0,
            "a device that ran before the producer's first frames starves the ring"
        );
    }

    fn start_threshold_frames_for_rate(sample_rate: u32, capacity_frames: usize) -> usize {
        start_buffer_frames(sample_rate).min(capacity_frames)
    }

    const NAMED_START_BUFFER_MILLIS: u32 = 250;

    #[test]
    fn device_lane_callback_cadence_does_not_synthesize_silence() {
        const SAMPLE_RATE: u32 = 48_000;
        const FIXED_DT: f64 = 1.0 / 60.0;
        const WALL_FPS: f64 = 56.7;
        const VIDEO_FRAMES: usize = 240;
        const CALLBACK_FRAMES: usize = 512;
        const HITCH_AT: usize = 60;
        const HITCH_SECS: f64 = 0.200;

        let capacity = DEFAULT_CAPACITY_FRAMES;
        let handoff = FrameHandoff::new(capacity);
        let lead = start_buffer_frames(SAMPLE_RATE).min(capacity);
        let callback_secs =
            f64::from(u32::try_from(CALLBACK_FRAMES).unwrap_or(1)) / f64::from(SAMPLE_RATE);
        let frame_wall = 1.0 / WALL_FPS;
        let mut pushed = 0u64;
        let mut started = false;
        let mut wall = 0.0f64;
        let mut callback_due = 0.0f64;
        let mut scratch = vec![0.0f32; CALLBACK_FRAMES * OUTPUT_CHANNELS];

        for video in 0..VIDEO_FRAMES {
            let hitch = if video == HITCH_AT { HITCH_SECS } else { 0.0 };
            wall += frame_wall + hitch;
            while started && callback_due + callback_secs <= wall {
                handoff.fill(&mut scratch);
                callback_due += callback_secs;
            }
            let frames = device_producer_frames(
                SAMPLE_RATE,
                FIXED_DT,
                wall,
                pushed,
                handoff.pending_frames(),
                capacity,
            );
            let batch = vec![0.01f32; frames * OUTPUT_CHANNELS];
            let report = handoff.push(&batch);
            pushed += report.accepted_frames;
            if !started && handoff.pending_frames() >= lead {
                started = true;
                callback_due = wall;
            }
        }
        while started && callback_due + callback_secs <= wall {
            handoff.fill(&mut scratch);
            callback_due += callback_secs;
        }

        assert!(
            started,
            "the device must start once the start buffer filled"
        );
        assert_eq!(
            handoff.underflow_frames(),
            0,
            "device-lane fixed-dt producer under realtime callback drain must not synthesize silence"
        );
    }

    #[test]
    fn fixed_dt_only_producer_starves_under_device_lane_callback_cadence() {
        const SAMPLE_RATE: u32 = 48_000;
        const FIXED_DT: f64 = 1.0 / 60.0;
        const WALL_FPS: f64 = 56.7;
        const VIDEO_FRAMES: usize = 240;
        const CALLBACK_FRAMES: usize = 512;
        const HITCH_AT: usize = 60;
        const HITCH_SECS: f64 = 0.150;
        const CAPACITY_FRAMES: usize = 4_096;

        let capacity = CAPACITY_FRAMES;
        let handoff = FrameHandoff::new(capacity);
        let lead = start_buffer_frames(SAMPLE_RATE).min(capacity);
        let callback_secs =
            f64::from(u32::try_from(CALLBACK_FRAMES).unwrap_or(1)) / f64::from(SAMPLE_RATE);
        let frame_wall = 1.0 / WALL_FPS;
        let dt_frames = ((FIXED_DT * f64::from(SAMPLE_RATE)).round() as usize).clamp(1, capacity);
        let mut started = false;
        let mut wall = 0.0f64;
        let mut callback_due = 0.0f64;
        let mut scratch = vec![0.0f32; CALLBACK_FRAMES * OUTPUT_CHANNELS];

        for video in 0..VIDEO_FRAMES {
            let hitch = if video == HITCH_AT { HITCH_SECS } else { 0.0 };
            wall += frame_wall + hitch;
            while started && callback_due + callback_secs <= wall {
                handoff.fill(&mut scratch);
                callback_due += callback_secs;
            }
            let batch = vec![0.01f32; dt_frames * OUTPUT_CHANNELS];
            handoff.push(&batch);
            if !started && handoff.pending_frames() >= lead {
                started = true;
                callback_due = wall;
            }
        }
        while started && callback_due + callback_secs <= wall {
            handoff.fill(&mut scratch);
            callback_due += callback_secs;
        }

        assert!(
            handoff.underflow_frames() > 8_000,
            "dt-only producer must reproduce device-lane starvation, got {}",
            handoff.underflow_frames()
        );
    }

    #[test]
    fn device_does_not_start_until_start_buffer_millis_threshold() {
        assert_eq!(
            crate::producer::START_BUFFER_MILLIS,
            NAMED_START_BUFFER_MILLIS,
            "regression test names the start-buffer threshold in milliseconds"
        );
        let Ok(output) = DeviceOutput::start() else {
            return;
        };
        let threshold = start_threshold_frames_for_rate(
            output.sample_rate(),
            output.handoff().capacity_frames(),
        );
        assert!(
            threshold > 1,
            "threshold must require more than one frame of slack at typical sample rates"
        );
        let below = threshold.saturating_sub(1);
        let samples = vec![0.0f32; below * OUTPUT_CHANNELS];
        output.push_mixed(&samples);
        assert!(
            !output.started(),
            "device must not start with {below} pending frames when threshold is {threshold}"
        );
        output.push_mixed(&[0.0, 0.0]);
        assert!(
            output.started(),
            "device must start once pending frames reach {threshold}"
        );
        assert_eq!(output.underflow_frames(), 0);
        let mut stopped = output;
        stopped.stop();
    }

    #[test]
    fn a_device_starts_once_the_producer_buffered_audio() {
        let Ok(output) = DeviceOutput::start() else {
            return;
        };
        let threshold = start_threshold_frames_for_rate(
            output.sample_rate(),
            output.handoff().capacity_frames(),
        );
        let frames = threshold + 1;
        let samples = vec![0.0f32; frames * OUTPUT_CHANNELS];
        output.push_mixed(&samples);
        assert!(
            output.started(),
            "the device must start once the producer reached the start-buffer threshold"
        );
        assert_eq!(
            output.underflow_frames(),
            0,
            "the device must not starve the ring it just started for"
        );
        let mut stopped = output;
        stopped.stop();
        assert!(
            !stopped.started(),
            "a stopped device reports itself stopped"
        );
    }
}
