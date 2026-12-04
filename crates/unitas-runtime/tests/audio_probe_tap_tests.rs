//! The scripted lane's audio proof: a headless tick publishes the mixed
//! signal to the post-mix tap, and a muted source publishes silence.

use std::sync::Mutex;

use unitas_audio::tap::{SPECTRUM_BINS, channel_spectrum};
use unitas_audio::{AudioClip, output_tap};
use unitas_core::EntityId;
use unitas_runtime::Runtime;

/// The post-mix tap is process wide, so the tests that read it run one after
/// the other.
static TAP_LOCK: Mutex<()> = Mutex::new(());

const SAMPLE_RATE: u32 = 44100;
const TONE_HZ: f32 = 440.0;
const ENTITY: u64 = 4242;
const WINDOW: usize = 512;

fn tone_clip() -> AudioClip {
    let samples = (0..SAMPLE_RATE)
        .map(|index| {
            0.5 * (std::f32::consts::TAU * TONE_HZ * index as f32 / SAMPLE_RATE as f32).sin()
        })
        .collect::<Vec<f32>>();
    AudioClip::new(1, SAMPLE_RATE, samples)
}

fn runtime_with_tone(muted: bool) -> Result<Runtime, Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new()?;
    let clip = runtime.audio_mut().register_clip(tone_clip());
    let entity = EntityId::new(ENTITY);
    runtime.audio_mut().ensure_source(entity);
    runtime.audio_mut().set_source_clip(entity, Some(clip));
    runtime
        .audio_mut()
        .set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    runtime.audio_mut().set_mute(entity, muted);
    runtime.audio_mut().play(entity, false);
    Ok(runtime)
}

/// Advances one frame budget through the runtime.
///
/// The runtime's first tick creates the script instances and initializes them,
/// so it does not advance a frame; the headless proof ticks once more to
/// render the frame budget the UpdateAudio phase mixes and publishes.
fn advance_one_frame(runtime: &mut Runtime) -> Result<(), Box<dyn std::error::Error>> {
    runtime.tick(1.0 / 60.0)?;
    runtime.tick(1.0 / 60.0)?;
    Ok(())
}

fn window_rms() -> (usize, f32) {
    let mut samples = vec![0.0f32; WINDOW];
    let written = output_tap().read_channel(0, &mut samples);
    let sum = samples
        .iter()
        .take(written)
        .map(|sample| f64::from(*sample) * f64::from(*sample))
        .sum::<f64>();
    let rms = if written == 0 {
        0.0
    } else {
        (sum / written as f64).sqrt() as f32
    };
    (written, rms)
}

#[test]
fn a_headless_tick_publishes_the_mixed_signal_to_the_post_mix_tap()
-> Result<(), Box<dyn std::error::Error>> {
    let _guard = TAP_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut runtime = runtime_with_tone(false)?;
    advance_one_frame(&mut runtime)?;

    let (written, rms) = window_rms();
    assert!(
        written > 0,
        "the tick must publish frames to the post-mix tap"
    );
    assert!(
        rms > 0.01,
        "the published mix must carry the tone, got an rms of {rms}"
    );

    let mut bins = vec![0.0f32; SPECTRUM_BINS];
    let written = channel_spectrum(output_tap(), 0, &mut bins);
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
    let expected = (TONE_HZ * WINDOW as f32 / SAMPLE_RATE as f32).round() as usize;
    assert!(
        peak.abs_diff(expected) <= 1,
        "the published spectrum peaks at bin {peak}, not at the tone bin {expected}"
    );
    Ok(())
}

#[test]
fn a_muted_source_publishes_silence_to_the_post_mix_tap() -> Result<(), Box<dyn std::error::Error>>
{
    let _guard = TAP_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut runtime = runtime_with_tone(true)?;
    advance_one_frame(&mut runtime)?;

    let (written, rms) = window_rms();
    assert!(
        written > 0,
        "the tick must publish frames to the post-mix tap"
    );
    assert!(
        rms < 1e-6,
        "a muted source must publish silence, got an rms of {rms}"
    );
    Ok(())
}
