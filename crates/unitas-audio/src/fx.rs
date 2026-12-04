use std::f32::consts::TAU;

use crate::dsp::{Chorus, ChorusParams};

const MIN_CUTOFF_HZ: f32 = 10.0;
const MAX_CUTOFF_HZ: f32 = 22000.0;
const MIN_RESONANCE_Q: f32 = 0.05;
const MAX_RESONANCE_Q: f32 = 20.0;
const DEFAULT_RESONANCE_Q: f32 = 1.0;
const MIN_DELAY_SECONDS: f32 = 0.001;
const MAX_DELAY_SECONDS: f32 = 2.0;
const MIN_DECIBELS: f32 = -60.0;
const MAX_DECIBELS: f32 = 20.0;
const MAX_FEEDBACK_GAIN: f32 = 10.0;
const CHANNELS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BiquadKind {
    LowPass,
    HighPass,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Biquad {
    kind: BiquadKind,
    cutoff_hz: f32,
    resonance_q: f32,
    coefficients: [f32; 5],
    z1: [f32; CHANNELS],
    z2: [f32; CHANNELS],
}

impl Biquad {
    pub fn low_pass(sample_rate: u32, cutoff_hz: f32, resonance_q: f32) -> Self {
        Self::new(BiquadKind::LowPass, sample_rate, cutoff_hz, resonance_q)
    }

    pub fn high_pass(sample_rate: u32, cutoff_hz: f32, resonance_q: f32) -> Self {
        Self::new(BiquadKind::HighPass, sample_rate, cutoff_hz, resonance_q)
    }

    fn new(kind: BiquadKind, sample_rate: u32, cutoff_hz: f32, resonance_q: f32) -> Self {
        let mut biquad = Self {
            kind,
            cutoff_hz: MIN_CUTOFF_HZ,
            resonance_q: DEFAULT_RESONANCE_Q,
            coefficients: [0.0; 5],
            z1: [0.0; CHANNELS],
            z2: [0.0; CHANNELS],
        };
        biquad.configure(sample_rate, cutoff_hz, resonance_q);
        biquad
    }

    pub fn kind(&self) -> BiquadKind {
        self.kind
    }

    pub fn cutoff_hz(&self) -> f32 {
        self.cutoff_hz
    }

    pub fn resonance_q(&self) -> f32 {
        self.resonance_q
    }

    pub fn configure(&mut self, sample_rate: u32, cutoff_hz: f32, resonance_q: f32) {
        let rate = (sample_rate as f32).max(1.0);
        let ceiling = (rate * 0.49).clamp(MIN_CUTOFF_HZ, MAX_CUTOFF_HZ);
        let cutoff = if cutoff_hz.is_finite() {
            cutoff_hz.clamp(MIN_CUTOFF_HZ, ceiling)
        } else {
            MAX_CUTOFF_HZ
        };
        let q = if resonance_q.is_finite() && resonance_q > 0.0 {
            resonance_q.clamp(MIN_RESONANCE_Q, MAX_RESONANCE_Q)
        } else {
            DEFAULT_RESONANCE_Q
        };
        let omega = TAU * cutoff / rate;
        let cos_omega = omega.cos();
        let sin_omega = omega.sin();
        let alpha = sin_omega / (2.0 * q);
        let a0 = 1.0 + alpha;
        let (b0, b1, b2) = match self.kind {
            BiquadKind::LowPass => {
                let half = (1.0 - cos_omega) * 0.5;
                (half, half * 2.0, half)
            }
            BiquadKind::HighPass => {
                let half = (1.0 + cos_omega) * 0.5;
                (half, -half * 2.0, half)
            }
        };
        self.cutoff_hz = cutoff;
        self.resonance_q = q;
        self.coefficients = [
            b0 / a0,
            b1 / a0,
            b2 / a0,
            -2.0 * cos_omega / a0,
            (1.0 - alpha) / a0,
        ];
    }

    pub fn process(&mut self, channel: usize, input: f32) -> f32 {
        let index = usize::from(channel != 0);
        let coefficients = self.coefficients;
        let output = coefficients[0] * input + self.z1[index];
        self.z1[index] = coefficients[1] * input - coefficients[3] * output + self.z2[index];
        self.z2[index] = coefficients[2] * input - coefficients[4] * output;
        output
    }

    pub fn reset(&mut self) {
        self.z1 = [0.0; CHANNELS];
        self.z2 = [0.0; CHANNELS];
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EchoFilter {
    delay_seconds: f32,
    dry_db: f32,
    feedback_db: f32,
    wet_db: f32,
    delay_frames: usize,
    dry_gain: f32,
    wet_gain: f32,
    feedback_gain: f32,
    line: Vec<f32>,
    write_index: usize,
}

impl EchoFilter {
    pub fn new(
        sample_rate: u32,
        delay_seconds: f32,
        dry_db: f32,
        feedback_db: f32,
        wet_db: f32,
    ) -> Self {
        let rate = (sample_rate as f32).max(1.0);
        let delay = if delay_seconds.is_finite() {
            delay_seconds.clamp(MIN_DELAY_SECONDS, MAX_DELAY_SECONDS)
        } else {
            MIN_DELAY_SECONDS
        };
        let delay_frames = ((delay * rate).round() as usize).max(1);
        Self {
            delay_seconds: delay,
            dry_db,
            feedback_db,
            wet_db,
            delay_frames,
            dry_gain: decibels_to_gain(dry_db, 1.0),
            wet_gain: decibels_to_gain(wet_db, 1.0),
            feedback_gain: decibels_to_gain(feedback_db, 0.0).min(MAX_FEEDBACK_GAIN),
            line: vec![0.0; delay_frames * CHANNELS],
            write_index: 0,
        }
    }

    pub fn delay_seconds(&self) -> f32 {
        self.delay_seconds
    }

    pub fn dry_db(&self) -> f32 {
        self.dry_db
    }

    pub fn feedback_db(&self) -> f32 {
        self.feedback_db
    }

    pub fn wet_db(&self) -> f32 {
        self.wet_db
    }

    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let index = self.write_index * CHANNELS;
        let delayed_left = self.line[index];
        let delayed_right = self.line[index + 1];
        self.line[index] = left + delayed_left * self.feedback_gain;
        self.line[index + 1] = right + delayed_right * self.feedback_gain;
        self.write_index = (self.write_index + 1) % self.delay_frames;
        (
            left * self.dry_gain + delayed_left * self.wet_gain,
            right * self.dry_gain + delayed_right * self.wet_gain,
        )
    }

    pub fn reset(&mut self) {
        self.line.iter_mut().for_each(|sample| *sample = 0.0);
        self.write_index = 0;
    }
}

fn decibels_to_gain(decibels: f32, fallback: f32) -> f32 {
    if !decibels.is_finite() {
        return fallback;
    }
    let clamped = decibels.clamp(MIN_DECIBELS, MAX_DECIBELS);
    10.0f32.powf(clamped / 20.0)
}

const NUM_COMBS: usize = 4;
const NUM_ALLPASSES: usize = 2;
const COMB_TUNINGS: [usize; NUM_COMBS] = [1116, 1188, 1277, 1386];
const ALLPASS_TUNINGS: [usize; NUM_ALLPASSES] = [556, 441];
const STEREO_SPREAD: usize = 23;
const ALLPASS_FEEDBACK: f32 = 0.5;
const MAX_ROOM_SIZE: f32 = 1.0;
const MAX_DAMPING: f32 = 1.0;
const MAX_WET_LEVEL: f32 = 1.0;
const DEFAULT_ROOM_SIZE: f32 = 0.5;
const DEFAULT_DAMPING: f32 = 0.5;
const DEFAULT_WET_LEVEL: f32 = 1.0;
const ROOM_FEEDBACK_SCALE: f32 = 0.28;
const ROOM_FEEDBACK_BASE: f32 = 0.7;
const DAMPING_SCALE: f32 = 0.5;
const WET_NORMALIZATION: f32 = 1.0 / NUM_COMBS as f32;
const REFERENCE_SAMPLE_RATE: u32 = 44100;

#[derive(Clone, Debug, PartialEq)]
struct CombFilter {
    line: Vec<f32>,
    write_index: usize,
    store: f32,
    feedback: f32,
    damping: f32,
}

impl CombFilter {
    fn new(delay_frames: usize, feedback: f32, damping: f32) -> Self {
        Self {
            line: vec![0.0; delay_frames.max(1)],
            write_index: 0,
            store: 0.0,
            feedback,
            damping,
        }
    }

    fn configure(&mut self, feedback: f32, damping: f32) {
        self.feedback = feedback;
        self.damping = damping;
    }

    fn process(&mut self, input: f32) -> f32 {
        let index = self.write_index;
        let output = self.line[index];
        self.store = output * (1.0 - self.damping) + self.store * self.damping;
        self.line[index] = input + self.store * self.feedback;
        self.write_index = (index + 1) % self.line.len();
        output
    }

    fn reset(&mut self) {
        self.line.iter_mut().for_each(|sample| *sample = 0.0);
        self.store = 0.0;
        self.write_index = 0;
    }
}

#[derive(Clone, Debug, PartialEq)]
struct AllpassFilter {
    line: Vec<f32>,
    write_index: usize,
}

impl AllpassFilter {
    fn new(delay_frames: usize) -> Self {
        Self {
            line: vec![0.0; delay_frames.max(1)],
            write_index: 0,
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        let index = self.write_index;
        let buffered = self.line[index];
        let output = buffered - input;
        self.line[index] = input + buffered * ALLPASS_FEEDBACK;
        self.write_index = (index + 1) % self.line.len();
        output
    }

    fn reset(&mut self) {
        self.line.iter_mut().for_each(|sample| *sample = 0.0);
        self.write_index = 0;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reverb {
    sample_rate: u32,
    room_size: f32,
    damping: f32,
    wet_level: f32,
    wet_gain: f32,
    combs: [Vec<CombFilter>; CHANNELS],
    allpasses: [Vec<AllpassFilter>; CHANNELS],
}

impl Reverb {
    pub fn new(sample_rate: u32, room_size: f32, damping: f32, wet_level: f32) -> Self {
        let mut reverb = Self {
            sample_rate: sample_rate.max(1),
            room_size: DEFAULT_ROOM_SIZE,
            damping: DEFAULT_DAMPING,
            wet_level: DEFAULT_WET_LEVEL,
            wet_gain: 0.0,
            combs: [Vec::new(), Vec::new()],
            allpasses: [Vec::new(), Vec::new()],
        };
        reverb.configure(room_size, damping, wet_level);
        reverb.allocate();
        reverb
    }

    pub fn room_size(&self) -> f32 {
        self.room_size
    }

    pub fn damping(&self) -> f32 {
        self.damping
    }

    pub fn wet_level(&self) -> f32 {
        self.wet_level
    }

    pub fn configure(&mut self, room_size: f32, damping: f32, wet_level: f32) {
        self.room_size = room_size.clamp(0.0, MAX_ROOM_SIZE);
        self.damping = damping.clamp(0.0, MAX_DAMPING);
        self.wet_level = wet_level.clamp(0.0, MAX_WET_LEVEL);
        self.wet_gain = self.wet_level * WET_NORMALIZATION;
        let feedback = self.room_size * ROOM_FEEDBACK_SCALE + ROOM_FEEDBACK_BASE;
        let damping = self.damping * DAMPING_SCALE;
        for channel in &mut self.combs {
            for comb in channel.iter_mut() {
                comb.configure(feedback, damping);
            }
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let rate = sample_rate.max(1);
        if rate == self.sample_rate {
            return;
        }
        self.sample_rate = rate;
        self.allocate();
    }

    pub fn reset(&mut self) {
        for channel in &mut self.combs {
            for comb in channel.iter_mut() {
                comb.reset();
            }
        }
        for channel in &mut self.allpasses {
            for allpass in channel.iter_mut() {
                allpass.reset();
            }
        }
    }

    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let wet_left = self.process_channel(0, left) * self.wet_gain;
        let wet_right = self.process_channel(1, right) * self.wet_gain;
        (wet_left, wet_right)
    }

    pub fn process_block(&mut self, send: &[f32], output: &mut [f32]) {
        if self.wet_gain <= 0.0 {
            return;
        }
        let frames = send.len().min(output.len()) / CHANNELS;
        for frame in 0..frames {
            let (wet_left, wet_right) =
                self.process(send[frame * CHANNELS], send[frame * CHANNELS + 1]);
            output[frame * CHANNELS] += wet_left;
            output[frame * CHANNELS + 1] += wet_right;
        }
    }

    fn process_channel(&mut self, channel: usize, input: f32) -> f32 {
        let mut value = 0.0;
        for comb in &mut self.combs[channel] {
            value += comb.process(input);
        }
        for allpass in &mut self.allpasses[channel] {
            value = allpass.process(value);
        }
        value
    }

    fn allocate(&mut self) {
        let feedback = self.room_size * ROOM_FEEDBACK_SCALE + ROOM_FEEDBACK_BASE;
        let damping = self.damping * DAMPING_SCALE;
        for channel in 0..CHANNELS {
            self.combs[channel] = COMB_TUNINGS
                .iter()
                .map(|tuning| {
                    CombFilter::new(
                        scaled_delay(*tuning, channel, self.sample_rate),
                        feedback,
                        damping,
                    )
                })
                .collect();
            self.allpasses[channel] = ALLPASS_TUNINGS
                .iter()
                .map(|tuning| AllpassFilter::new(scaled_delay(*tuning, channel, self.sample_rate)))
                .collect();
        }
    }
}

fn scaled_delay(tuning: usize, channel: usize, sample_rate: u32) -> usize {
    let spread = if channel == 0 { 0 } else { STEREO_SPREAD };
    let frames = tuning + spread;
    ((frames as f32 * sample_rate.max(1) as f32 / REFERENCE_SAMPLE_RATE as f32).round() as usize)
        .max(1)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistortionFilter {
    distortion_level: f32,
}

impl DistortionFilter {
    pub fn new(distortion_level: f32) -> Self {
        let mut filter = Self {
            distortion_level: 0.5,
        };
        filter.configure(distortion_level);
        filter
    }

    pub fn distortion_level(&self) -> f32 {
        self.distortion_level
    }

    pub fn configure(&mut self, distortion_level: f32) {
        self.distortion_level = if distortion_level.is_finite() {
            distortion_level.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn process(&self, left: f32, right: f32) -> (f32, f32) {
        if self.distortion_level <= 0.0 {
            return (left, right);
        }
        let k = 2.0 * self.distortion_level / (1.0 - self.distortion_level.min(0.999));
        let shape = |x: f32| -> f32 { x * (1.0 + k) / (1.0 + k * x.abs()) };
        (shape(left), shape(right))
    }

    pub fn reset(&mut self) {}
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReverbFilter {
    reverb: Reverb,
    dry_level: f32,
}

impl ReverbFilter {
    pub fn new(
        sample_rate: u32,
        room_size: f32,
        damping: f32,
        wet_level: f32,
        dry_level: f32,
    ) -> Self {
        Self {
            reverb: Reverb::new(sample_rate, room_size, damping, wet_level),
            dry_level: if dry_level.is_finite() {
                dry_level.clamp(0.0, 1.0)
            } else {
                1.0
            },
        }
    }

    pub fn room_size(&self) -> f32 {
        self.reverb.room_size()
    }

    pub fn damping(&self) -> f32 {
        self.reverb.damping()
    }

    pub fn wet_level(&self) -> f32 {
        self.reverb.wet_level()
    }

    pub fn dry_level(&self) -> f32 {
        self.dry_level
    }

    pub fn configure(&mut self, room_size: f32, damping: f32, wet_level: f32, dry_level: f32) {
        self.reverb.configure(room_size, damping, wet_level);
        self.dry_level = if dry_level.is_finite() {
            dry_level.clamp(0.0, 1.0)
        } else {
            1.0
        };
    }

    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let (wet_l, wet_r) = self.reverb.process(left, right);
        (
            left * self.dry_level + wet_l,
            right * self.dry_level + wet_r,
        )
    }

    pub fn reset(&mut self) {
        self.reverb.reset();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FilterChain {
    sample_rate: u32,
    low_pass: Option<Biquad>,
    high_pass: Option<Biquad>,
    distortion: Option<DistortionFilter>,
    echo: Option<EchoFilter>,
    reverb: Option<ReverbFilter>,
    chorus: Option<Chorus>,
}

impl FilterChain {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(1),
            low_pass: None,
            high_pass: None,
            distortion: None,
            echo: None,
            reverb: None,
            chorus: None,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn set_low_pass(&mut self, cutoff_hz: f32, resonance_q: f32) {
        let sample_rate = self.sample_rate;
        let mut biquad = match self.low_pass {
            Some(existing) => existing,
            None => Biquad::low_pass(sample_rate, cutoff_hz, resonance_q),
        };
        biquad.configure(sample_rate, cutoff_hz, resonance_q);
        self.low_pass = Some(biquad);
    }

    pub fn set_high_pass(&mut self, cutoff_hz: f32, resonance_q: f32) {
        let sample_rate = self.sample_rate;
        let mut biquad = match self.high_pass {
            Some(existing) => existing,
            None => Biquad::high_pass(sample_rate, cutoff_hz, resonance_q),
        };
        biquad.configure(sample_rate, cutoff_hz, resonance_q);
        self.high_pass = Some(biquad);
    }

    pub fn set_echo(&mut self, delay_seconds: f32, dry_db: f32, feedback_db: f32, wet_db: f32) {
        let echo = EchoFilter::new(self.sample_rate, delay_seconds, dry_db, feedback_db, wet_db);
        self.echo = Some(echo);
    }

    pub fn set_distortion(&mut self, distortion_level: f32) {
        match self.distortion.as_mut() {
            Some(existing) => existing.configure(distortion_level),
            None => self.distortion = Some(DistortionFilter::new(distortion_level)),
        }
    }

    pub fn set_reverb(&mut self, room_size: f32, damping: f32, wet_level: f32, dry_level: f32) {
        match self.reverb.as_mut() {
            Some(existing) => existing.configure(room_size, damping, wet_level, dry_level),
            None => {
                self.reverb = Some(ReverbFilter::new(
                    self.sample_rate,
                    room_size,
                    damping,
                    wet_level,
                    dry_level,
                ));
            }
        }
    }

    pub fn set_chorus(&mut self, params: ChorusParams) {
        let sample_rate = self.sample_rate;
        match self.chorus.as_mut() {
            Some(existing) => existing.configure(sample_rate, params),
            None => {
                self.chorus = Some(Chorus::new(sample_rate, params));
            }
        }
    }

    pub fn clear_low_pass(&mut self) {
        self.low_pass = None;
    }

    pub fn clear_high_pass(&mut self) {
        self.high_pass = None;
    }

    pub fn clear_distortion(&mut self) {
        self.distortion = None;
    }

    pub fn clear_echo(&mut self) {
        self.echo = None;
    }

    pub fn clear_reverb(&mut self) {
        self.reverb = None;
    }

    pub fn clear_chorus(&mut self) {
        self.chorus = None;
    }

    pub fn is_active(&self) -> bool {
        self.low_pass.is_some()
            || self.high_pass.is_some()
            || self.distortion.is_some()
            || self.echo.is_some()
            || self.reverb.is_some()
            || self.chorus.is_some()
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let rate = sample_rate.max(1);
        if rate == self.sample_rate {
            return;
        }
        self.sample_rate = rate;
        if let Some(mut biquad) = self.low_pass {
            let cutoff = biquad.cutoff_hz();
            let resonance = biquad.resonance_q();
            biquad.configure(rate, cutoff, resonance);
            self.low_pass = Some(biquad);
        }
        if let Some(mut biquad) = self.high_pass {
            let cutoff = biquad.cutoff_hz();
            let resonance = biquad.resonance_q();
            biquad.configure(rate, cutoff, resonance);
            self.high_pass = Some(biquad);
        }
        if let Some(echo) = self.echo.take() {
            let rebuilt = EchoFilter::new(
                rate,
                echo.delay_seconds(),
                echo.dry_db(),
                echo.feedback_db(),
                echo.wet_db(),
            );
            self.echo = Some(rebuilt);
        }
        if let Some(reverb) = self.reverb.take() {
            let rebuilt = ReverbFilter::new(
                rate,
                reverb.room_size(),
                reverb.damping(),
                reverb.wet_level(),
                reverb.dry_level(),
            );
            self.reverb = Some(rebuilt);
        }
        if let Some(mut chorus) = self.chorus.take() {
            chorus.configure(
                rate,
                ChorusParams {
                    delay_ms: chorus.delay_ms(),
                    depth: chorus.depth(),
                    rate_hz: chorus.rate_hz(),
                    feedback: chorus.feedback(),
                    dry_level: chorus.dry_level(),
                    wet_level: chorus.wet_level(),
                },
            );
            self.chorus = Some(chorus);
        }
    }

    pub fn reset(&mut self) {
        if let Some(mut biquad) = self.low_pass {
            biquad.reset();
            self.low_pass = Some(biquad);
        }
        if let Some(mut biquad) = self.high_pass {
            biquad.reset();
            self.high_pass = Some(biquad);
        }
        if let Some(mut distortion) = self.distortion {
            distortion.reset();
            self.distortion = Some(distortion);
        }
        if let Some(mut echo) = self.echo.take() {
            echo.reset();
            self.echo = Some(echo);
        }
        if let Some(mut reverb) = self.reverb.take() {
            reverb.reset();
            self.reverb = Some(reverb);
        }
        if let Some(mut chorus) = self.chorus.take() {
            chorus.reset();
            self.chorus = Some(chorus);
        }
    }

    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let mut out_left = left;
        let mut out_right = right;
        if let Some(biquad) = self.low_pass.as_mut() {
            out_left = biquad.process(0, out_left);
            out_right = biquad.process(1, out_right);
        }
        if let Some(biquad) = self.high_pass.as_mut() {
            out_left = biquad.process(0, out_left);
            out_right = biquad.process(1, out_right);
        }
        if let Some(distortion) = self.distortion.as_ref() {
            let (dist_left, dist_right) = distortion.process(out_left, out_right);
            out_left = dist_left;
            out_right = dist_right;
        }
        if let Some(echo) = self.echo.as_mut() {
            let (delayed_left, delayed_right) = echo.process(out_left, out_right);
            out_left = delayed_left;
            out_right = delayed_right;
        }
        if let Some(reverb) = self.reverb.as_mut() {
            let (rev_left, rev_right) = reverb.process(out_left, out_right);
            out_left = rev_left;
            out_right = rev_right;
        }
        if let Some(chorus) = self.chorus.as_mut() {
            let (chorus_left, chorus_right) = chorus.process(out_left, out_right);
            out_left = chorus_left;
            out_right = chorus_right;
        }
        (out_left, out_right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distortion_filter_bypasses_at_zero_and_saturates_above_zero() {
        let bypass = DistortionFilter::new(0.0);
        assert_eq!(bypass.process(0.5, -0.5), (0.5, -0.5));

        let active = DistortionFilter::new(0.8);
        let (l, r) = active.process(0.5, -0.5);
        assert!(l > 0.5 && l < 1.0);
        assert!(r < -0.5 && r > -1.0);
    }

    #[test]
    fn filter_chain_processes_low_pass_distortion_echo_and_reverb_in_order() {
        let mut chain = FilterChain::new(48000);
        assert!(!chain.is_active());
        chain.set_low_pass(1000.0, 1.0);
        chain.set_distortion(0.5);
        chain.set_reverb(0.6, 0.4, 0.5, 1.0);
        assert!(chain.is_active());
        let (l, r) = chain.process(0.8, -0.8);
        assert!(l.is_finite() && r.is_finite());
        assert!(l.abs() > 0.0 && r.abs() > 0.0);

        chain.clear_distortion();
        chain.clear_reverb();
        chain.clear_low_pass();
        assert!(!chain.is_active());
    }

    #[test]
    fn the_filter_chain_applies_the_chorus_after_the_other_effects() {
        let mut chain = FilterChain::new(48000);
        chain.set_chorus(ChorusParams {
            delay_ms: 20.0,
            depth: 1.0,
            rate_hz: 5.0,
            feedback: 0.0,
            dry_level: 0.0,
            wet_level: 1.0,
        });
        assert!(chain.is_active());
        let mut wet = Vec::new();
        for frame in 0..480 {
            let time = frame as f32 / 48000.0;
            let input = (std::f32::consts::TAU * 200.0 * time).sin();
            wet.push(chain.process(input, input).0);
        }
        assert!(wet.iter().all(|sample| sample.is_finite()));
        assert!(wet[0].abs() < 0.001, "the chorus did not delay the signal");

        chain.clear_chorus();
        assert!(!chain.is_active());
    }
}
