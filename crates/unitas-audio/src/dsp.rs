use std::f32::consts::TAU;

const CHANNELS: usize = 2;
const MIN_DELAY_MS: f32 = 0.0;
const MAX_DELAY_MS: f32 = 500.0;
const MIN_DEPTH: f32 = 0.0;
const MAX_DEPTH: f32 = 1.0;
const MIN_RATE_HZ: f32 = 0.0;
const MAX_RATE_HZ: f32 = 10.0;
const MIN_FEEDBACK: f32 = 0.0;
const MAX_FEEDBACK: f32 = 1.0;
const MIN_LEVEL: f32 = 0.0;
const MAX_LEVEL: f32 = 1.0;
const MAX_MODULATION_SECONDS: f32 = 0.02;
const STEREO_PHASE_OFFSET: f32 = 0.5;

/// The parameters of one chorus voice, named as Unity's `AudioChorusFilter`
/// names them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChorusParams {
    pub delay_ms: f32,
    pub depth: f32,
    pub rate_hz: f32,
    pub feedback: f32,
    pub dry_level: f32,
    pub wet_level: f32,
}

impl ChorusParams {
    /// Whether every parameter is a finite number.
    pub fn is_finite(&self) -> bool {
        self.delay_ms.is_finite()
            && self.depth.is_finite()
            && self.rate_hz.is_finite()
            && self.feedback.is_finite()
            && self.dry_level.is_finite()
            && self.wet_level.is_finite()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chorus {
    sample_rate: u32,
    delay_ms: f32,
    depth: f32,
    rate_hz: f32,
    feedback: f32,
    dry_level: f32,
    wet_level: f32,
    base_delay_frames: usize,
    modulation_frames: usize,
    lfo_phase: [f32; CHANNELS],
    lfo_increment: f32,
    lines: [Vec<f32>; CHANNELS],
    write_index: usize,
}

impl Chorus {
    pub fn new(sample_rate: u32, params: ChorusParams) -> Self {
        let mut chorus = Self {
            sample_rate: sample_rate.max(1),
            delay_ms: MIN_DELAY_MS,
            depth: MIN_DEPTH,
            rate_hz: MIN_RATE_HZ,
            feedback: MIN_FEEDBACK,
            dry_level: MIN_LEVEL,
            wet_level: MIN_LEVEL,
            base_delay_frames: 0,
            modulation_frames: 0,
            lfo_phase: [0.0, STEREO_PHASE_OFFSET],
            lfo_increment: 0.0,
            lines: [Vec::new(), Vec::new()],
            write_index: 0,
        };
        chorus.configure(sample_rate, params);
        chorus
    }

    pub fn delay_ms(&self) -> f32 {
        self.delay_ms
    }

    pub fn depth(&self) -> f32 {
        self.depth
    }

    pub fn rate_hz(&self) -> f32 {
        self.rate_hz
    }

    pub fn feedback(&self) -> f32 {
        self.feedback
    }

    pub fn dry_level(&self) -> f32 {
        self.dry_level
    }

    pub fn wet_level(&self) -> f32 {
        self.wet_level
    }

    pub fn configure(&mut self, sample_rate: u32, params: ChorusParams) {
        let rate = sample_rate.max(1);
        self.sample_rate = rate;
        self.delay_ms = clamp(params.delay_ms, MIN_DELAY_MS, MAX_DELAY_MS);
        self.depth = clamp(params.depth, MIN_DEPTH, MAX_DEPTH);
        self.rate_hz = clamp(params.rate_hz, MIN_RATE_HZ, MAX_RATE_HZ);
        self.feedback = clamp(params.feedback, MIN_FEEDBACK, MAX_FEEDBACK);
        self.dry_level = clamp(params.dry_level, MIN_LEVEL, MAX_LEVEL);
        self.wet_level = clamp(params.wet_level, MIN_LEVEL, MAX_LEVEL);
        self.base_delay_frames = ((self.delay_ms * 0.001) * rate as f32).round().max(0.0) as usize;
        self.modulation_frames = ((self.depth * MAX_MODULATION_SECONDS) * rate as f32)
            .round()
            .max(0.0) as usize;
        self.lfo_increment = self.rate_hz / rate as f32;
        let length = self.base_delay_frames + self.modulation_frames + 2;
        for channel in 0..CHANNELS {
            if self.lines[channel].len() != length {
                self.lines[channel] = vec![0.0; length];
            }
        }
        self.write_index = 0;
    }

    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let inputs = [left, right];
        let mut outputs = [0.0f32; CHANNELS];
        for channel in 0..CHANNELS {
            let lfo = (TAU * self.lfo_phase[channel]).sin();
            let delay =
                (self.base_delay_frames as f32 + lfo * self.modulation_frames as f32).max(0.0);
            let whole = delay.floor();
            let fraction = delay - whole;
            let back = whole as usize;
            let delayed = self.read(channel, back, fraction, inputs[channel]);
            self.lines[channel][self.write_index] = inputs[channel] + delayed * self.feedback;
            outputs[channel] = inputs[channel] * self.dry_level + delayed * self.wet_level;
            self.lfo_phase[channel] += self.lfo_increment;
            if self.lfo_phase[channel] >= 1.0 {
                self.lfo_phase[channel] -= 1.0;
            }
        }
        self.write_index = (self.write_index + 1) % self.lines[0].len();
        (outputs[0], outputs[1])
    }

    pub fn reset(&mut self) {
        for channel in 0..CHANNELS {
            self.lines[channel]
                .iter_mut()
                .for_each(|sample| *sample = 0.0);
        }
        self.lfo_phase = [0.0, STEREO_PHASE_OFFSET];
        self.write_index = 0;
    }

    fn read(&self, channel: usize, back: usize, fraction: f32, input: f32) -> f32 {
        let length = self.lines[channel].len();
        let read = if back == 0 {
            self.write_index
        } else {
            (self.write_index + length - back) % length
        };
        let earlier = (read + length - 1) % length;
        let current = if back == 0 {
            input
        } else {
            self.lines[channel][read]
        };
        current * (1.0 - fraction) + self.lines[channel][earlier] * fraction
    }
}

fn clamp(value: f32, minimum: f32, maximum: f32) -> f32 {
    if !value.is_finite() {
        return minimum;
    }
    value.clamp(minimum, maximum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dry_path_passes_the_input_through_when_the_wet_level_is_zero() {
        let mut chorus = Chorus::new(
            48000,
            ChorusParams {
                delay_ms: 20.0,
                depth: 1.0,
                rate_hz: 5.0,
                feedback: 0.5,
                dry_level: 1.0,
                wet_level: 0.0,
            },
        );
        for frame in 0..64 {
            let input = frame as f32 * 0.01;
            let (left, right) = chorus.process(input, -input);
            assert_eq!(left, input);
            assert_eq!(right, -input);
        }
    }

    #[test]
    fn the_wet_path_delays_the_signal_by_the_configured_delay() {
        let mut chorus = Chorus::new(
            48000,
            ChorusParams {
                delay_ms: 10.0,
                depth: 0.0,
                rate_hz: 5.0,
                feedback: 0.0,
                dry_level: 0.0,
                wet_level: 1.0,
            },
        );
        let delay_frames = 480;
        let mut first_signal = None;
        for frame in 0..(delay_frames * 2) {
            let input = if frame == 0 { 1.0 } else { 0.0 };
            let (left, _right) = chorus.process(input, input);
            if left.abs() > 0.0 && first_signal.is_none() {
                first_signal = Some(frame);
            }
        }
        assert_eq!(first_signal, Some(delay_frames));
    }

    #[test]
    fn the_depth_modulates_the_delay_over_time() {
        let mut chorus = Chorus::new(
            48000,
            ChorusParams {
                delay_ms: 20.0,
                depth: 1.0,
                rate_hz: 5.0,
                feedback: 0.0,
                dry_level: 0.0,
                wet_level: 1.0,
            },
        );
        let mut low = f32::MAX;
        let mut high = f32::MIN;
        for frame in 0..4800 {
            let time = frame as f32 / 48000.0;
            let input = (TAU * 200.0 * time).sin();
            let (left, right) = chorus.process(input, input);
            let difference = (left - right).abs();
            low = low.min(difference);
            high = high.max(difference);
        }
        assert!(high - low > 0.05, "the modulated delay stayed at {low}");
    }

    #[test]
    fn the_channels_stay_locked_without_modulation() {
        let mut chorus = Chorus::new(
            48000,
            ChorusParams {
                delay_ms: 20.0,
                depth: 0.0,
                rate_hz: 5.0,
                feedback: 0.0,
                dry_level: 0.0,
                wet_level: 1.0,
            },
        );
        for frame in 0..480 {
            let time = frame as f32 / 48000.0;
            let input = (TAU * 200.0 * time).sin();
            let (left, right) = chorus.process(input, input);
            assert_eq!(left, right);
        }
    }

    #[test]
    fn the_feedback_path_keeps_the_output_bounded() {
        let mut chorus = Chorus::new(
            48000,
            ChorusParams {
                delay_ms: 10.0,
                depth: 1.0,
                rate_hz: 5.0,
                feedback: 0.9,
                dry_level: 0.0,
                wet_level: 1.0,
            },
        );
        let mut state = 12345u32;
        for _frame in 0..4800 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let input = (state >> 16) as f32 / 32768.0 - 1.0;
            let (left, right) = chorus.process(input, input);
            assert!(left.is_finite() && right.is_finite());
            assert!(left.abs() < 64.0 && right.abs() < 64.0);
        }
    }
}
