//! Starvation declick coverage: a starved callback fades toward silence and
//! ramps back up instead of hard-zeroing a tone in the middle of playback.

use crate::producer::{device_producer_frames, start_buffer_frames};
use crate::ring::{SampleRing, DECLICK_FADE_FRAMES};
use crate::OUTPUT_CHANNELS;

const SAMPLE_RATE: f32 = 44_100.0;
const TONE_HZ: f32 = 120.0;
const TONE_AMPLITUDE: f32 = 0.6;
const BUFFER_FRAMES: usize = 1024;
const STARVED_FRAMES: usize = 600;
const MAX_SEAM_STEP: f32 = 0.05;
const EPSILON: f32 = 1e-6;

/// A gentle tone: its own sample step stays far below the seam bound, so a
/// step over the bound can only come from the starvation.
fn tone(frame: usize) -> f32 {
    let phase = 2.0 * std::f32::consts::PI * TONE_HZ * frame as f32 / SAMPLE_RATE;
    TONE_AMPLITUDE * phase.sin()
}

/// The interleaved tone block the producer pushes into the ring.
fn tone_block(frames: usize, start: usize) -> Vec<f32> {
    let mut block = Vec::with_capacity(frames * OUTPUT_CHANNELS);
    for frame in start..start + frames {
        let value = tone(frame);
        block.push(value);
        block.push(value);
    }
    block
}

/// The left channel of a delivered block.
fn mono(samples: &[f32]) -> Vec<f32> {
    samples
        .chunks_exact(OUTPUT_CHANNELS)
        .map(|frame| frame[0])
        .collect()
}

/// The largest jump between consecutive delivered frames.
fn max_step(samples: &[f32]) -> f32 {
    mono(samples)
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0f32, f32::max)
}

/// The conversion the device callback applies to the mixed block.
fn to_i16(sample: f32) -> i16 {
    (sample * 32_768.0) as i16
}

/// The largest jump between consecutive frames after the i16 conversion.
fn max_i16_step(samples: &[f32]) -> f32 {
    let converted: Vec<f32> = mono(samples)
        .iter()
        .map(|sample| f32::from(to_i16(*sample)))
        .collect();
    converted
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0f32, f32::max)
        / 32_768.0
}

/// Frames whose value differs from the tone the producer pushed.
fn changed_frames(delivered: &[f32], reference: &[f32]) -> usize {
    delivered
        .iter()
        .zip(reference.iter())
        .filter(|(got, want)| (**got - **want).abs() > EPSILON)
        .count()
}

#[test]
fn starvation_fades_the_seam_and_ramps_the_recovery() {
    let ring = SampleRing::new(4096);

    // A healthy ring delivers every frame verbatim.
    let healthy_tone = tone_block(BUFFER_FRAMES, 0);
    ring.push(&healthy_tone);
    let mut healthy = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(ring.fill(&mut healthy), BUFFER_FRAMES);
    assert_eq!(healthy, healthy_tone);
    assert_eq!(ring.silent_frames(), 0);
    assert_eq!(ring.underflow_frames(), 0);

    // The producer falls behind and the ring can only supply part of the next
    // buffer: the callback starves in the middle of playback.
    let starved_tone = tone_block(STARVED_FRAMES, BUFFER_FRAMES);
    ring.push(&starved_tone);
    let mut starved = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(ring.fill(&mut starved), STARVED_FRAMES);
    let starved_mono = mono(&starved);
    let reference = mono(&starved_tone);

    // Everything before the fade window is delivered untouched.
    let fade_start = STARVED_FRAMES - DECLICK_FADE_FRAMES;
    assert_eq!(&starved_mono[..fade_start], &reference[..fade_start]);

    // The fade window ramps the delivered tail down to silence and the
    // shortfall behind it stays silent.
    let fade = &starved_mono[fade_start..STARVED_FRAMES];
    assert_eq!(
        fade[DECLICK_FADE_FRAMES - 1],
        0.0,
        "the fade must reach silence at the seam"
    );
    assert!(
        starved_mono[STARVED_FRAMES..]
            .iter()
            .all(|sample| *sample == 0.0),
        "the frames the ring could not supply stay silent"
    );
    let faded = changed_frames(&starved_mono, &reference);
    assert!(
        faded <= DECLICK_FADE_FRAMES,
        "the fade window must not exceed {DECLICK_FADE_FRAMES} frames, got {faded}"
    );

    // The seam stays inside the bound, in f32 and after the i16 conversion.
    assert!(
        max_step(&starved) <= MAX_SEAM_STEP,
        "seam step {} over the bound",
        max_step(&starved)
    );
    assert!(
        max_i16_step(&starved) <= MAX_SEAM_STEP,
        "i16 seam step {} over the bound",
        max_i16_step(&starved)
    );
    assert!(starved.iter().all(|sample| (-1.0..=1.0).contains(sample)));

    // The counters still measure the starvation exactly.
    assert_eq!(ring.callback_frames(), 2 * BUFFER_FRAMES as u64);
    assert_eq!(
        ring.silent_frames(),
        (BUFFER_FRAMES - STARVED_FRAMES) as u64
    );
    assert_eq!(ring.underflow_frames(), 1);
    assert_eq!(
        ring.drained_frames(),
        (BUFFER_FRAMES + STARVED_FRAMES) as u64
    );

    // The producer catches up: the next buffer is served in full, but the
    // audio resumes from the silence the starvation left behind.
    let recover_start = BUFFER_FRAMES + STARVED_FRAMES;
    let recovered_tone = tone_block(BUFFER_FRAMES, recover_start);
    ring.push(&recovered_tone);
    let mut recovered = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(ring.fill(&mut recovered), BUFFER_FRAMES);
    let recovered_mono = mono(&recovered);
    let recovered_reference = mono(&recovered_tone);

    // The ramp window is bounded and the audio is verbatim after it.
    let ramped = changed_frames(&recovered_mono, &recovered_reference);
    assert!(ramped > 0, "the recovery must ramp up from silence");
    assert!(
        ramped <= DECLICK_FADE_FRAMES,
        "the ramp window must not exceed {DECLICK_FADE_FRAMES} frames, got {ramped}"
    );
    assert_eq!(
        &recovered_mono[DECLICK_FADE_FRAMES..],
        &recovered_reference[DECLICK_FADE_FRAMES..]
    );
    assert!(
        max_step(&recovered) <= MAX_SEAM_STEP,
        "recovery step {} over the bound",
        max_step(&recovered)
    );
    assert!(
        max_i16_step(&recovered) <= MAX_SEAM_STEP,
        "i16 recovery step {} over the bound",
        max_i16_step(&recovered)
    );
    assert!(recovered.iter().all(|sample| (-1.0..=1.0).contains(sample)));

    // The starvation counters keep their meaning after the recovery.
    assert_eq!(
        ring.silent_frames(),
        (BUFFER_FRAMES - STARVED_FRAMES) as u64
    );
    assert_eq!(ring.underflow_frames(), 1);
    assert_eq!(ring.callback_frames(), 3 * BUFFER_FRAMES as u64);

    // The seam itself spans the two buffers: the starved pull ends at
    // silence and the recovery starts from it.
    let mut seam = starved.clone();
    seam.extend_from_slice(&recovered);
    assert!(
        max_step(&seam) <= MAX_SEAM_STEP,
        "seam step {} over the bound",
        max_step(&seam)
    );
    assert!(
        max_i16_step(&seam) <= MAX_SEAM_STEP,
        "i16 seam step {} over the bound",
        max_i16_step(&seam)
    );
    println!(
        "measurement=starvation seam_step={:.6} i16_seam_step={:.6} fade_frames={} ramp_frames={} peak={:.6} silent_frames={} underflow_frames={}",
        max_step(&seam),
        max_i16_step(&seam),
        faded,
        ramped,
        seam.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs())),
        ring.silent_frames(),
        ring.underflow_frames()
    );

    // The producer pacing is untouched by the declick: it still repays the
    // wall clock debt beyond one frame.
    let sample_rate = 48_000u32;
    let dt = 1.0 / 60.0;
    let wall = 57.0 / 56.7;
    let dt_frames = ((dt * f64::from(sample_rate)).round() as u64).max(1);
    let pushed = 57 * dt_frames;
    let owed = (wall * f64::from(sample_rate)).ceil() as u64 - pushed;
    let capacity = crate::producer::DEFAULT_CAPACITY_FRAMES as u64;
    let pending = start_buffer_frames(sample_rate) as u64;
    let free = capacity.saturating_sub(pending).saturating_sub(1);
    let frames = device_producer_frames(
        sample_rate,
        dt,
        wall,
        pushed,
        pending as usize,
        capacity as usize,
    );
    assert_eq!(frames as u64, owed.min(capacity).min(free));
}

#[cfg(feature = "device")]
#[test]
fn starvation_declicks_through_the_device_handoff() {
    use crate::output::{arm_capture, FrameHandoff};
    use cpal::Sample;

    // The armed capture slot is global: serialize with the other capture
    // tests, exactly like the device capture test in the crate test module.
    let _capture_guard = crate::output::CAPTURE_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let handoff = FrameHandoff::new(4096);
    let capture = arm_capture(1);
    handoff.enable_capture(capture.clone(), 44_100);

    // The device callback path serves a healthy buffer verbatim.
    handoff.push(&tone_block(BUFFER_FRAMES, 0));
    let mut healthy = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(handoff.fill(&mut healthy), BUFFER_FRAMES);
    assert_eq!(healthy, tone_block(BUFFER_FRAMES, 0));

    // The callback starves: the ring can only supply part of the buffer.
    let starved_tone = tone_block(STARVED_FRAMES, BUFFER_FRAMES);
    handoff.push(&starved_tone);
    let mut starved = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(handoff.fill(&mut starved), STARVED_FRAMES);
    let starved_mono = mono(&starved);
    let reference = mono(&starved_tone);

    let fade_start = STARVED_FRAMES - DECLICK_FADE_FRAMES;
    assert_eq!(&starved_mono[..fade_start], &reference[..fade_start]);
    assert_eq!(
        starved_mono[STARVED_FRAMES - 1],
        0.0,
        "the fade must reach silence at the seam"
    );
    assert!(starved_mono[STARVED_FRAMES..]
        .iter()
        .all(|sample| *sample == 0.0));
    let faded = changed_frames(&starved_mono, &reference);
    assert!(
        faded <= DECLICK_FADE_FRAMES,
        "the fade window must not exceed {DECLICK_FADE_FRAMES} frames, got {faded}"
    );
    assert!(
        max_step(&starved) <= MAX_SEAM_STEP,
        "seam step {} over the bound",
        max_step(&starved)
    );
    assert!(starved.iter().all(|sample| (-1.0..=1.0).contains(sample)));

    // The i16 device samples inherit the ramp through the conversion.
    let converted: Vec<i16> = starved_mono
        .iter()
        .map(|sample| i16::from_sample(*sample))
        .collect();
    let i16_step = converted
        .windows(2)
        .map(|pair| ((i32::from(pair[1]) - i32::from(pair[0])).abs() as f32) / 32_768.0)
        .fold(0.0f32, f32::max);
    assert!(
        i16_step <= MAX_SEAM_STEP,
        "i16 seam step {i16_step} over the bound"
    );

    // The capture holds what the device callback actually delivered.
    let captured = capture.mono_samples();
    assert_eq!(captured.len(), BUFFER_FRAMES + STARVED_FRAMES);
    assert_eq!(
        captured[captured.len() - 1],
        0.0,
        "the captured device output must end at silence"
    );

    // The recovery ramps the resumed audio back up.
    let recover_start = BUFFER_FRAMES + STARVED_FRAMES;
    let recovered_tone = tone_block(BUFFER_FRAMES, recover_start);
    handoff.push(&recovered_tone);
    let mut recovered = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(handoff.fill(&mut recovered), BUFFER_FRAMES);
    let recovered_mono = mono(&recovered);
    let recovered_reference = mono(&recovered_tone);
    let ramped = changed_frames(&recovered_mono, &recovered_reference);
    assert!(ramped > 0, "the recovery must ramp up from silence");
    assert!(
        ramped <= DECLICK_FADE_FRAMES,
        "the ramp window must not exceed {DECLICK_FADE_FRAMES} frames, got {ramped}"
    );
    assert!(
        max_step(&recovered) <= MAX_SEAM_STEP,
        "recovery step {} over the bound",
        max_step(&recovered)
    );
    assert!(recovered.iter().all(|sample| (-1.0..=1.0).contains(sample)));

    // The seam spans the two delivered blocks.
    let mut seam = starved.clone();
    seam.extend_from_slice(&recovered);
    assert!(
        max_step(&seam) <= MAX_SEAM_STEP,
        "seam step {} over the bound",
        max_step(&seam)
    );

    // The starvation counters keep their meaning after the recovery.
    assert_eq!(
        handoff.underflow_frames(),
        (BUFFER_FRAMES - STARVED_FRAMES) as u64
    );
}

/// The shapes a starved callback can take: an empty pull, a pull shorter
/// than the declick window, repeated starvation, and a partial starvation.
#[test]
fn an_empty_pull_ramps_down_instead_of_hard_zeroing() {
    let ring = SampleRing::new(4096);

    let healthy = tone_block(BUFFER_FRAMES, 0);
    ring.push(&healthy);
    let mut played = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(ring.fill(&mut played), BUFFER_FRAMES);
    let last = played[played.len() - OUTPUT_CHANNELS];
    assert!(
        last.abs() > 0.1,
        "the tone must be live at the seam, got {last}"
    );

    // The ring is dry: the pull gets no audio at all.
    let mut starved = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(ring.fill(&mut starved), 0);
    assert_eq!(
        starved[0], last,
        "the starved pull must ramp down from the value the callback emitted last"
    );

    // The ramp reaches silence inside the declick window.
    let ramp = mono(&starved);
    let silent_at = ramp
        .iter()
        .position(|sample| *sample == 0.0)
        .unwrap_or(ramp.len());
    assert!(
        silent_at <= DECLICK_FADE_FRAMES,
        "the ramp must reach silence within {DECLICK_FADE_FRAMES} frames, got {silent_at}"
    );

    let mut seam = played.clone();
    seam.extend_from_slice(&starved);
    assert!(
        max_step(&seam) <= MAX_SEAM_STEP,
        "seam step {} over the bound",
        max_step(&seam)
    );
    assert!(
        max_i16_step(&seam) <= MAX_SEAM_STEP,
        "i16 seam step {} over the bound",
        max_i16_step(&seam)
    );
    assert!(starved.iter().all(|sample| (-1.0..=1.0).contains(sample)));

    assert_eq!(ring.silent_frames(), BUFFER_FRAMES as u64);
    assert_eq!(ring.underflow_frames(), 1);
}

#[test]
fn a_short_callback_is_shaped_instead_of_left_verbatim() {
    const SHORT: usize = 32;
    let ring = SampleRing::new(4096);

    ring.push(&tone_block(SHORT, 0));
    let mut played = vec![0.0f32; SHORT * OUTPUT_CHANNELS];
    assert_eq!(ring.fill(&mut played), SHORT);

    // The ring is dry and the callback buffer cannot carry a full declick
    // window: the shortfall still ramps instead of hard-zeroing.
    let mut starved = vec![0.0f32; SHORT * OUTPUT_CHANNELS];
    assert_eq!(ring.fill(&mut starved), 0);
    let last = played[played.len() - OUTPUT_CHANNELS];
    assert_eq!(
        starved[0], last,
        "a short starved callback must ramp down from the seam value"
    );
    assert!(
        starved[0].abs() > 0.1,
        "the short starved callback must not hard-zero, got {}",
        starved[0]
    );

    let mut seam = played.clone();
    seam.extend_from_slice(&starved);
    assert!(
        max_step(&seam) <= MAX_SEAM_STEP,
        "seam step {} over the bound",
        max_step(&seam)
    );
    assert_eq!(ring.underflow_frames(), 1);
}

#[test]
fn repeated_starvation_keeps_the_seam_inside_the_bound() {
    let ring = SampleRing::new(4096);

    ring.push(&tone_block(BUFFER_FRAMES, 0));
    let mut played = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(ring.fill(&mut played), BUFFER_FRAMES);

    let mut first = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(ring.fill(&mut first), 0);
    let mut second = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(ring.fill(&mut second), 0);

    let mut seam = played.clone();
    seam.extend_from_slice(&first);
    seam.extend_from_slice(&second);
    assert!(
        max_step(&seam) <= MAX_SEAM_STEP,
        "seam step {} over the bound",
        max_step(&seam)
    );
    assert!(
        max_i16_step(&seam) <= MAX_SEAM_STEP,
        "i16 seam step {} over the bound",
        max_i16_step(&seam)
    );
    assert!(first.iter().all(|sample| (-1.0..=1.0).contains(sample)));
    assert!(second.iter().all(|sample| (-1.0..=1.0).contains(sample)));
    assert_eq!(ring.underflow_frames(), 2);
    assert_eq!(ring.silent_frames(), 2 * BUFFER_FRAMES as u64);
}

#[test]
fn a_partial_starvation_ramps_the_shortfall_down() {
    const PARTIAL: usize = 30;
    let ring = SampleRing::new(4096);

    let partial = tone_block(PARTIAL, 0);
    ring.push(&partial);
    let mut out = vec![0.0f32; BUFFER_FRAMES * OUTPUT_CHANNELS];
    assert_eq!(ring.fill(&mut out), PARTIAL);

    // The delivered audio is verbatim: too little of it to fade without a
    // tear, so the shortfall carries the ramp instead.
    assert_eq!(&out[..PARTIAL * OUTPUT_CHANNELS], &partial[..]);
    let seam = out[PARTIAL * OUTPUT_CHANNELS];
    assert_eq!(
        seam,
        out[(PARTIAL - 1) * OUTPUT_CHANNELS],
        "the shortfall must start at the last delivered value"
    );
    assert!(
        max_step(&out) <= MAX_SEAM_STEP,
        "seam step {} over the bound",
        max_step(&out)
    );
    assert!(
        max_i16_step(&out) <= MAX_SEAM_STEP,
        "i16 seam step {} over the bound",
        max_i16_step(&out)
    );
    assert!(out.iter().all(|sample| (-1.0..=1.0).contains(sample)));
    assert_eq!(
        ring.silent_frames(),
        (BUFFER_FRAMES - PARTIAL) as u64,
        "the counters must count the shortfall exactly"
    );
    assert_eq!(ring.underflow_frames(), 1);
}
