use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

use crate::OUTPUT_CHANNELS;

// Bound the producer's wait for a stalled consumer. Normal playback drains the
// ring every few milliseconds, so this only binds when the output callback is
// seriously descheduled; it must outlive scheduler delays on shared CI hosts
// (observed >50 ms at load 35+) or the ring drops frames a live consumer would
// have taken.
#[cfg(not(target_arch = "wasm32"))]
const PUSH_WAIT_DEADLINE: Duration = Duration::from_millis(250);
#[cfg(not(target_arch = "wasm32"))]
const PUSH_YIELD_INTERVAL: u32 = 64;
/// Frames the declick ramp spans: the starved output fades toward silence
/// over this many delivered frames and the resumed output ramps back up over
/// the same span, so a starvation seam stays a fade instead of a tear.
pub const DECLICK_FADE_FRAMES: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PushReport {
    pub accepted_frames: u64,
    pub dropped_frames: u64,
}

/// What one output-callback pull got from the ring: how many frames the
/// caller requested, how many came from queued audio, and how many were
/// zero-filled because the ring ran short (callback starvation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PullReport {
    pub requested_frames: u64,
    pub supplied_frames: u64,
    pub silent_frames: u64,
}

#[derive(Debug)]
pub struct SampleRing {
    slots: Box<[AtomicU32]>,
    capacity_frames: usize,
    write_frame: AtomicUsize,
    read_frame: AtomicUsize,
    accepted_frames: AtomicU64,
    dropped_frames: AtomicU64,
    drained_frames: AtomicU64,
    // Cumulative starvation counters: frames an output callback requested but
    // queued audio could not supply. Same relaxed discipline as the others;
    // they are observability, not synchronization.
    callback_frames: AtomicU64,
    silent_frames: AtomicU64,
    underflow_frames: AtomicU64,
    // Frames of resumed audio still to ramp up from the seam value after a
    // starvation. Zero means the ring plays continuously. Only the callback
    // thread touches it, so the relaxed discipline of the counters holds.
    ramp_up_remaining: AtomicU32,
    // The values the callback emitted last, one per channel. The starvation
    // ramp starts from them so the seam is a ramp and not a step, and the
    // resumed audio ramps back up from them.
    last_left: AtomicU32,
    last_right: AtomicU32,
}

impl SampleRing {
    pub fn new(capacity_frames: usize) -> Self {
        let capacity_frames = capacity_frames.max(1);
        let slot_count = capacity_frames * OUTPUT_CHANNELS;
        let slots = (0..slot_count)
            .map(|_| AtomicU32::new(0))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            slots,
            capacity_frames,
            write_frame: AtomicUsize::new(0),
            read_frame: AtomicUsize::new(0),
            accepted_frames: AtomicU64::new(0),
            dropped_frames: AtomicU64::new(0),
            drained_frames: AtomicU64::new(0),
            callback_frames: AtomicU64::new(0),
            silent_frames: AtomicU64::new(0),
            underflow_frames: AtomicU64::new(0),
            ramp_up_remaining: AtomicU32::new(0),
            last_left: AtomicU32::new(0),
            last_right: AtomicU32::new(0),
        }
    }

    pub fn capacity_frames(&self) -> usize {
        self.capacity_frames
    }

    pub fn push(&self, interleaved: &[f32]) -> PushReport {
        let total_frames = interleaved.len() / OUTPUT_CHANNELS;
        if total_frames == 0 {
            return PushReport::default();
        }
        let mut written = 0usize;
        while written < total_frames {
            let write = self.write_frame.load(Ordering::Relaxed);
            let read = self.read_frame.load(Ordering::Acquire);
            let used = write.saturating_sub(read);
            let space = self.capacity_frames.saturating_sub(used);
            if space == 0 {
                if !self.wait_for_space() {
                    let dropped = (total_frames - written) as u64;
                    self.dropped_frames.fetch_add(dropped, Ordering::Relaxed);
                    return PushReport {
                        accepted_frames: written as u64,
                        dropped_frames: dropped,
                    };
                }
                continue;
            }
            let chunk = space.min(total_frames - written);
            let base = write % self.capacity_frames;
            for (offset, frame) in (written..written + chunk).enumerate() {
                let slot = (base + offset) % self.capacity_frames;
                let left = interleaved[frame * OUTPUT_CHANNELS];
                let right = interleaved[frame * OUTPUT_CHANNELS + 1];
                self.slots[slot * OUTPUT_CHANNELS].store(left.to_bits(), Ordering::Relaxed);
                self.slots[slot * OUTPUT_CHANNELS + 1].store(right.to_bits(), Ordering::Relaxed);
            }
            self.write_frame.store(write + chunk, Ordering::Release);
            self.accepted_frames
                .fetch_add(chunk as u64, Ordering::Relaxed);
            written += chunk;
        }
        PushReport {
            accepted_frames: written as u64,
            dropped_frames: 0,
        }
    }

    pub fn fill(&self, out: &mut [f32]) -> usize {
        let capacity_frames = out.len() / OUTPUT_CHANNELS;
        out.fill(0.0);
        if capacity_frames == 0 {
            return 0;
        }
        let read = self.read_frame.load(Ordering::Relaxed);
        let write = self.write_frame.load(Ordering::Acquire);
        let available = write.saturating_sub(read).min(capacity_frames);
        for frame in 0..available {
            let slot = (read + frame) % self.capacity_frames;
            let left = f32::from_bits(self.slots[slot * OUTPUT_CHANNELS].load(Ordering::Relaxed));
            let right =
                f32::from_bits(self.slots[slot * OUTPUT_CHANNELS + 1].load(Ordering::Relaxed));
            out[frame * OUTPUT_CHANNELS] = left;
            out[frame * OUTPUT_CHANNELS + 1] = right;
        }
        self.read_frame.store(read + available, Ordering::Release);
        self.drained_frames
            .fetch_add(available as u64, Ordering::Relaxed);
        let silent = capacity_frames - available;
        self.callback_frames
            .fetch_add(capacity_frames as u64, Ordering::Relaxed);
        self.silent_frames
            .fetch_add(silent as u64, Ordering::Relaxed);
        if silent > 0 {
            self.underflow_frames.fetch_add(1, Ordering::Relaxed);
        }
        self.apply_declick(out, available, capacity_frames);
        available
    }
    /// Shapes a starvation seam so the callback never hard-zeros a tone.
    ///
    /// A starved pull fades its delivered tail toward silence when it holds a
    /// full declick window, and the frames the ring could not supply ramp
    /// down from the value the callback emitted last. The next pull ramps the
    /// resumed audio back up from that same value, so both seams are ramps
    /// and not steps. Atomics only, no locks and no allocation: this runs
    /// inside the device callback.
    fn apply_declick(&self, out: &mut [f32], available: usize, capacity_frames: usize) {
        if capacity_frames == 0 {
            return;
        }
        let starved = available < capacity_frames;
        let seam_left = f32::from_bits(self.last_left.load(Ordering::Relaxed));
        let seam_right = f32::from_bits(self.last_right.load(Ordering::Relaxed));
        let mut remaining = self.ramp_up_remaining.load(Ordering::Relaxed);

        // The resumed audio ramps up from the value the starvation ended on,
        // so the seam back into the signal is a ramp and not a step.
        if remaining > 0 && available > 0 {
            let start = DECLICK_FADE_FRAMES - remaining as usize;
            let frames = available.min(remaining as usize);
            for frame in 0..frames {
                let gain = (start + frame) as f32 / DECLICK_FADE_FRAMES as f32;
                blend_frame(out, frame, seam_left, seam_right, gain);
            }
            remaining = remaining.saturating_sub(frames as u32);
        }

        // A starvation with a full window of delivered audio fades that tail
        // toward silence, so the frames behind it are already at silence.
        if starved && available >= DECLICK_FADE_FRAMES {
            let fade = DECLICK_FADE_FRAMES;
            let start = available - fade;
            let span = (fade - 1).max(1) as f32;
            for offset in 0..fade {
                let gain = (fade - 1 - offset) as f32 / span;
                scale_frame(out, start + offset, gain);
            }
        }

        if starved {
            // The seam is what the callback emitted last: the faded tail when
            // the delivered audio reached silence, the last delivered frame
            // when it did not, and the previous pull when nothing arrived.
            let (seam_left, seam_right) = if available > 0 {
                let index = (available - 1) * OUTPUT_CHANNELS;
                (out[index], out[index + 1])
            } else {
                (seam_left, seam_right)
            };
            // The frames the ring could not supply ramp down from the seam.
            for frame in available..capacity_frames {
                let done = frame - available;
                if done >= DECLICK_FADE_FRAMES {
                    break;
                }
                let level = 1.0 - done as f32 / DECLICK_FADE_FRAMES as f32;
                let index = frame * OUTPUT_CHANNELS;
                out[index] = seam_left * level;
                out[index + 1] = seam_right * level;
            }
            // The next audio resumes from the seam and ramps up over a window.
            remaining = DECLICK_FADE_FRAMES as u32;
        }

        let last = (capacity_frames - 1) * OUTPUT_CHANNELS;
        self.last_left.store(out[last].to_bits(), Ordering::Relaxed);
        self.last_right
            .store(out[last + 1].to_bits(), Ordering::Relaxed);
        self.ramp_up_remaining.store(remaining, Ordering::Relaxed);
    }

    /// Drains into `out` exactly like [`Self::fill`] but returns the pull
    /// report instead of the supplied frame count.
    pub fn pull(&self, out: &mut [f32]) -> PullReport {
        let requested_frames = (out.len() / OUTPUT_CHANNELS) as u64;
        let supplied_frames = self.fill(out) as u64;
        PullReport {
            requested_frames,
            supplied_frames,
            silent_frames: requested_frames - supplied_frames,
        }
    }

    /// Drops every queued frame and restarts the frame counters. Only safe
    /// when no concurrent producer or consumer is active; the music stream
    /// calls it from the mixer thread between renders.
    pub fn reset(&self) {
        self.write_frame.store(0, Ordering::Release);
        self.read_frame.store(0, Ordering::Release);
        self.ramp_up_remaining.store(0, Ordering::Relaxed);
        self.last_left.store(0, Ordering::Relaxed);
        self.last_right.store(0, Ordering::Relaxed);
    }

    pub fn pending_frames(&self) -> usize {
        let write = self.write_frame.load(Ordering::Acquire);
        let read = self.read_frame.load(Ordering::Acquire);
        write.saturating_sub(read).min(self.capacity_frames)
    }

    pub fn accepted_frames(&self) -> u64 {
        self.accepted_frames.load(Ordering::Relaxed)
    }

    pub fn dropped_frames(&self) -> u64 {
        self.dropped_frames.load(Ordering::Relaxed)
    }

    pub fn drained_frames(&self) -> u64 {
        self.drained_frames.load(Ordering::Relaxed)
    }

    /// Frames requested across all pulls (every output callback's demand).
    pub fn callback_frames(&self) -> u64 {
        self.callback_frames.load(Ordering::Relaxed)
    }

    /// Cumulative zero-filled frames the queue could not supply.
    pub fn silent_frames(&self) -> u64 {
        self.silent_frames.load(Ordering::Relaxed)
    }

    /// Cumulative number of pulls that served at least one silent frame
    /// (i.e. callback starvation events).
    pub fn underflow_frames(&self) -> u64 {
        self.underflow_frames.load(Ordering::Relaxed)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn wait_for_space(&self) -> bool {
        let deadline = Instant::now() + PUSH_WAIT_DEADLINE;
        let mut rounds = 0u32;
        while Instant::now() < deadline {
            if self.space_available() {
                return true;
            }
            rounds += 1;
            if rounds.is_multiple_of(PUSH_YIELD_INTERVAL) {
                std::thread::yield_now();
            } else {
                std::hint::spin_loop();
            }
        }
        false
    }

    #[cfg(target_arch = "wasm32")]
    fn wait_for_space(&self) -> bool {
        false
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn space_available(&self) -> bool {
        let write = self.write_frame.load(Ordering::Relaxed);
        let read = self.read_frame.load(Ordering::Acquire);
        write.saturating_sub(read) < self.capacity_frames
    }
}

/// Scales one interleaved frame; the declick keeps both channels in step.
fn scale_frame(out: &mut [f32], frame: usize, gain: f32) {
    let index = frame * OUTPUT_CHANNELS;
    if let Some(sample) = out.get_mut(index) {
        *sample *= gain;
    }
    if let Some(sample) = out.get_mut(index + 1) {
        *sample *= gain;
    }
}

/// Moves one interleaved frame from the seam value toward its own value, so
/// a resumed frame starts where the starvation ended.
fn blend_frame(out: &mut [f32], frame: usize, seam_left: f32, seam_right: f32, gain: f32) {
    let index = frame * OUTPUT_CHANNELS;
    if let Some(sample) = out.get_mut(index) {
        *sample = seam_left + (*sample - seam_left) * gain;
    }
    if let Some(sample) = out.get_mut(index + 1) {
        *sample = seam_right + (*sample - seam_right) * gain;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn push_and_fill_move_every_frame_in_order() {
        let ring = SampleRing::new(8);
        let report = ring.push(&[0.25, -0.25, 0.5, -0.5]);
        assert_eq!(report.accepted_frames, 2);
        assert_eq!(report.dropped_frames, 0);
        assert_eq!(ring.pending_frames(), 2);

        let mut out = vec![9.0f32; 6];
        let frames = ring.fill(&mut out);
        assert_eq!(frames, 2);
        // The frame the ring could not supply ramps down from the seam value
        // instead of hard-zeroing a live tone, so the shortfall starts where
        // the delivered audio ended.
        assert_eq!(out, vec![0.25, -0.25, 0.5, -0.5, 0.5, -0.5]);
        assert_eq!(ring.pending_frames(), 0);
        assert_eq!(ring.drained_frames(), 2);
    }

    #[test]
    fn fill_reports_requested_supplied_and_silent_frames() {
        let ring = SampleRing::new(8);
        ring.push(&[0.25, -0.25, 0.5, -0.5]);
        let mut out = vec![9.0f32; 12];
        let report = ring.pull(&mut out);
        assert_eq!(
            report,
            PullReport {
                requested_frames: 6,
                supplied_frames: 2,
                silent_frames: 4,
            }
        );
        assert_eq!(
            out,
            vec![
                0.25, -0.25, 0.5, -0.5, 0.5, -0.5, 0.4921875, -0.4921875, 0.484375, -0.484375,
                0.4765625, -0.4765625
            ]
        );
    }

    #[test]
    fn cumulative_counters_track_starvation_over_repeated_short_pulls() {
        let ring = SampleRing::new(8);
        ring.push(&[1.0, 1.0, 2.0, 2.0]);
        let mut out = vec![0.0f32; 4];
        for _ in 0..3 {
            ring.pull(&mut out);
        }
        assert_eq!(ring.callback_frames(), 6);
        assert_eq!(ring.silent_frames(), 4);
        assert_eq!(ring.underflow_frames(), 2);
        assert_eq!(ring.drained_frames(), 2);
    }

    #[test]
    fn repeated_fully_empty_pulls_count_every_frame_silent() {
        let ring = SampleRing::new(8);
        let mut out = vec![0.0f32; 4];
        for _ in 0..5 {
            let report = ring.pull(&mut out);
            assert_eq!(report.supplied_frames, 0);
            assert_eq!(report.silent_frames, 2);
        }
        assert_eq!(out, vec![0.0f32; 4]);
        assert_eq!(ring.callback_frames(), 10);
        assert_eq!(ring.silent_frames(), 10);
        assert_eq!(ring.underflow_frames(), 5);
        assert_eq!(ring.drained_frames(), 0);
    }

    #[test]
    fn fully_fed_pulls_have_no_underflow() {
        let ring = SampleRing::new(8);
        ring.push(&[1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0]);
        let mut out = vec![0.0f32; 8];
        let report = ring.pull(&mut out);
        assert_eq!(
            report,
            PullReport {
                requested_frames: 4,
                supplied_frames: 4,
                silent_frames: 0,
            }
        );
        assert_eq!(out, vec![1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0]);
        assert_eq!(ring.callback_frames(), 4);
        assert_eq!(ring.silent_frames(), 0);
        assert_eq!(ring.underflow_frames(), 0);
    }

    #[test]
    fn a_full_ring_keeps_the_queued_frames_and_counts_the_overflow() {
        let ring = SampleRing::new(2);
        ring.push(&[1.0, 1.0, 2.0, 2.0]);
        let report = ring.push(&[3.0, 3.0]);
        assert_eq!(report.accepted_frames, 0);
        assert_eq!(report.dropped_frames, 1);
        assert_eq!(ring.dropped_frames(), 1);
        assert_eq!(ring.pending_frames(), 2);

        let mut out = vec![0.0f32; 4];
        assert_eq!(ring.fill(&mut out), 2);
        assert_eq!(out, vec![1.0, 1.0, 2.0, 2.0]);
    }

    #[test]
    fn fill_returns_every_queued_frame_while_the_producer_keeps_writing() {
        let ring = std::sync::Arc::new(SampleRing::new(256));
        let producer = std::sync::Arc::clone(&ring);
        let handle = std::thread::spawn(move || {
            for frame in 0..256u32 {
                let value = frame as f32 / 256.0;
                producer.push(&[value, value]);
            }
        });
        let mut drained = Vec::new();
        let mut out = vec![0.0f32; 8];
        // Wait until the producer queued every frame before draining: a pull
        // that finds the ring short is a starvation, and the declick shapes
        // the frames around that seam, so the drain has to see a full ring to
        // compare the delivered frames verbatim.
        while ring.pending_frames() < 256 {
            std::thread::yield_now();
        }
        while drained.len() < 256 {
            let frames = ring.fill(&mut out);
            for frame in 0..frames {
                drained.push(out[frame * OUTPUT_CHANNELS]);
            }
        }
        assert!(handle.join().is_ok());
        assert_eq!(drained.len(), 256);
        for (frame, value) in drained.iter().enumerate() {
            assert_eq!(*value, frame as f32 / 256.0);
        }
        assert_eq!(ring.dropped_frames(), 0);
    }

    #[test]
    fn a_full_ring_waits_for_the_consumer_instead_of_discarding_queued_frames() {
        let ring = std::sync::Arc::new(SampleRing::new(4));
        let consumer = std::sync::Arc::clone(&ring);
        let handle = std::thread::spawn(move || {
            // Wait until the producer has filled the ring (so `push` must
            // block) instead of sleeping a fixed time: the bounded push
            // deadline can expire before a fixed-sleep consumer is scheduled
            // on a loaded machine.
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while consumer.pending_frames() < 4 && std::time::Instant::now() < deadline {
                std::thread::yield_now();
            }
            let mut out = vec![0.0f32; 8];
            consumer.fill(&mut out);
            out
        });
        let report = ring.push(&[
            1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 5.0, 5.0, 6.0, 6.0, 7.0, 7.0, 8.0, 8.0,
        ]);
        let mut out = vec![0.0f32; 8];
        ring.fill(&mut out);
        let consumed = handle.join().unwrap_or_default();
        assert_eq!(report.accepted_frames, 8);
        assert_eq!(report.dropped_frames, 0);
        assert_eq!(ring.dropped_frames(), 0);
        assert_eq!(consumed[0], 1.0);
        assert_eq!(consumed[2], 2.0);
        assert_eq!(out[0], 5.0);
        assert_eq!(out[2], 6.0);
    }
}
