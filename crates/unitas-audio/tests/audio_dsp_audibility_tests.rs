use unitas_audio::dsp::ChorusParams;
use unitas_audio::mixer::{MixEffect, MixEffectChain, MixGraph, MixerError};
use unitas_audio::{AudioClip, AudioWorld};
use unitas_core::EntityId;

const SAMPLE_RATE: u32 = 44100;
const TONE_HZ: f32 = 440.0;
const TONE_AMPLITUDE: f32 = 0.5;
const TONE_FRAMES: usize = SAMPLE_RATE as usize * 2;
const WINDOW_FRAMES: usize = SAMPLE_RATE as usize;
const ENTITY: u64 = 41;
const DISTORTION_LEVEL: f32 = 0.85;
const THIRD_HARMONIC_HZ: f32 = 3.0 * TONE_HZ;
const SIDEBAND_BINS: [i32; 6] = [422, 423, 424, 456, 457, 458];

fn tone_world() -> AudioWorld {
    let frames: Vec<f32> = (0..TONE_FRAMES)
        .map(|index| {
            TONE_AMPLITUDE
                * (std::f32::consts::TAU * TONE_HZ * index as f32 / SAMPLE_RATE as f32).sin()
        })
        .collect();
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip::new(1, SAMPLE_RATE, frames));
    let entity = EntityId::new(ENTITY);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.play(entity, false);
    world
}

fn left_window(mixed: &[f32]) -> Vec<f32> {
    let left: Vec<f32> = mixed.iter().step_by(2).copied().collect();
    left[left.len() - WINDOW_FRAMES..].to_vec()
}

fn bin_magnitude(samples: &[f32], hz: f32) -> f64 {
    let count = samples.len() as f64;
    let omega = std::f64::consts::TAU * f64::from(hz) / f64::from(SAMPLE_RATE);
    let coefficient = 2.0 * omega.cos();
    let mut previous = 0.0f64;
    let mut before_previous = 0.0f64;
    for sample in samples {
        let current = f64::from(*sample) + coefficient * previous - before_previous;
        before_previous = previous;
        previous = current;
    }
    let power = previous * previous
        + before_previous * before_previous
        - coefficient * previous * before_previous;
    power.max(0.0).sqrt() * 2.0 / count
}

fn band_energy(samples: &[f32], bins: &[i32]) -> f64 {
    bins.iter()
        .map(|bin| {
            let magnitude = bin_magnitude(samples, *bin as f32);
            magnitude * magnitude
        })
        .sum()
}

fn total_spectral_energy(samples: &[f32]) -> f64 {
    let count = samples.len() as f64;
    let energy: f64 = samples
        .iter()
        .map(|sample| {
            let value = f64::from(*sample);
            value * value
        })
        .sum();
    count * energy
}

#[test]
fn a_distortion_filter_raises_the_spectral_energy_of_the_tone() {
    let mut dry_world = tone_world();
    let dry = left_window(&dry_world.mix(TONE_FRAMES));

    let mut wet_world = tone_world();
    assert!(wet_world.set_distortion_filter(EntityId::new(ENTITY), DISTORTION_LEVEL));
    let wet = left_window(&wet_world.mix(TONE_FRAMES));

    let dry_carrier = bin_magnitude(&dry, TONE_HZ);
    let wet_carrier = bin_magnitude(&wet, TONE_HZ);
    let dry_third = bin_magnitude(&dry, THIRD_HARMONIC_HZ);
    let wet_third = bin_magnitude(&wet, THIRD_HARMONIC_HZ);
    let dry_total = total_spectral_energy(&dry);
    let wet_total = total_spectral_energy(&wet);

    assert!(
        dry_third < 0.01 * dry_carrier,
        "the dry tone carries no third harmonic, got {dry_third} against a carrier of {dry_carrier}"
    );
    assert!(
        wet_third > 0.1 * wet_carrier,
        "the distorted tone carries no third harmonic, got {wet_third} against a carrier of {wet_carrier}"
    );
    assert!(
        wet_total > 2.0 * dry_total,
        "the distorted mix carries {wet_total} of spectral energy against the dry {dry_total}"
    );
}

#[test]
fn a_chorus_filter_moves_the_spectral_peak_of_the_tone_into_the_sidebands() {
    let mut dry_world = tone_world();
    let dry = left_window(&dry_world.mix(TONE_FRAMES));

    let mut wet_world = tone_world();
    assert!(wet_world.set_chorus_filter(
        EntityId::new(ENTITY),
        ChorusParams {
            delay_ms: 20.0,
            depth: 0.5,
            rate_hz: 0.6,
            feedback: 0.1,
            dry_level: 0.5,
            wet_level: 0.5,
        }
    ));
    let wet = left_window(&wet_world.mix(TONE_FRAMES));

    let dry_carrier = bin_magnitude(&dry, TONE_HZ);
    let wet_carrier = bin_magnitude(&wet, TONE_HZ);
    let dry_sidebands = band_energy(&dry, &SIDEBAND_BINS);
    let wet_sidebands = band_energy(&wet, &SIDEBAND_BINS);

    assert!(
        dry_sidebands < 1e-6 * dry_carrier * dry_carrier,
        "the dry tone carries no sideband energy, got {dry_sidebands}"
    );
    assert!(
        wet_sidebands > 0.01 * wet_carrier * wet_carrier,
        "the chorused tone carries no sideband energy, got {wet_sidebands} against a carrier of {wet_carrier}"
    );
    assert!(
        wet_carrier < 0.8 * dry_carrier,
        "the chorused carrier stayed at {wet_carrier} against the dry {dry_carrier}"
    );
}

#[test]
fn the_mixer_group_effect_chain_rides_the_group_bus() -> Result<(), MixerError> {
    let mut chained_graph = MixGraph::default_graph();
    chained_graph.set_group_effects(
        "Sfx",
        MixEffectChain::new(vec![MixEffect::Distortion {
            level: DISTORTION_LEVEL,
        }]),
    )?;
    let plain_graph = MixGraph::default_graph();

    let mut chained_world = tone_world();
    chained_world.set_mixer(chained_graph);
    chained_world.route_source(EntityId::new(ENTITY), "Sfx")?;
    let chained = left_window(&chained_world.mix(TONE_FRAMES));

    let mut plain_world = tone_world();
    plain_world.set_mixer(plain_graph);
    plain_world.route_source(EntityId::new(ENTITY), "Sfx")?;
    let plain = left_window(&plain_world.mix(TONE_FRAMES));

    let plain_third = bin_magnitude(&plain, THIRD_HARMONIC_HZ);
    let chained_third = bin_magnitude(&chained, THIRD_HARMONIC_HZ);
    let plain_carrier = bin_magnitude(&plain, TONE_HZ);

    assert!(
        plain_third < 0.01 * plain_carrier,
        "the chain-less group bus carries no third harmonic, got {plain_third}"
    );
    assert!(
        chained_third > 0.1 * bin_magnitude(&chained, TONE_HZ),
        "the group bus dropped the chain, its third harmonic is {chained_third}"
    );
    assert!(
        total_spectral_energy(&chained) > 2.0 * total_spectral_energy(&plain),
        "the chained group bus carries {} of spectral energy against the plain {}",
        total_spectral_energy(&chained),
        total_spectral_energy(&plain)
    );
    Ok(())
}
