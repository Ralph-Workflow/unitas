use std::error::Error;

use unitas_runtime::abi_audio_analysis::{
    unitas_runtime_audio_analysis_config_version, unitas_runtime_audio_analysis_output,
    unitas_runtime_audio_analysis_spectrum, unitas_runtime_audio_analysis_spectrum_bins,
};

const SAMPLE_RATE: f32 = 48_000.0;
const TONE_HZ: f32 = 3_000.0;

fn build_tone(frequency: f32, samples: usize) -> Vec<f32> {
    (0..samples)
        .map(|index| {
            let phase = std::f32::consts::TAU * frequency * index as f32 / SAMPLE_RATE;
            phase.sin()
        })
        .collect()
}

#[test]
fn the_output_call_rejects_a_missing_buffer() -> Result<(), Box<dyn Error>> {
    let code = unitas_runtime_audio_analysis_output(0, 0, 16);
    assert_eq!(code, -2);
    Ok(())
}

#[test]
fn the_output_call_fills_the_buffer_with_silence_without_frames() -> Result<(), Box<dyn Error>> {
    let mut samples = vec![9.0f32; 16];
    let written = unitas_runtime_audio_analysis_output(0, samples.as_mut_ptr() as u64, 16);
    assert!(written >= 0);
    assert!(samples.iter().all(|sample| *sample == 0.0));
    Ok(())
}

#[test]
fn the_spectrum_call_reports_the_tone_it_reads() -> Result<(), Box<dyn Error>> {
    let samples = build_tone(TONE_HZ, 512);
    let bins = unitas_runtime_audio_analysis_spectrum_bins() as usize;
    assert_eq!(bins, 256);
    let mut magnitudes = vec![0.0f32; bins];
    let written = unitas_runtime_audio_analysis_spectrum(
        samples.as_ptr() as u64,
        samples.len() as u32,
        magnitudes.as_mut_ptr() as u64,
        bins as u32,
    );
    assert_eq!(written as usize, bins);
    let expected = (TONE_HZ * 512.0 / SAMPLE_RATE).round() as usize;
    let peak = magnitudes
        .iter()
        .enumerate()
        .max_by(|left, right| {
            left.1
                .partial_cmp(right.1)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(index, _)| index)
        .unwrap_or(0);
    assert!(
        peak.abs_diff(expected) <= 1,
        "the peak bin {peak} is not the tone bin {expected}"
    );
    Ok(())
}

#[test]
fn the_spectrum_call_rejects_a_missing_buffer() -> Result<(), Box<dyn Error>> {
    let samples = build_tone(TONE_HZ, 512);
    let mut magnitudes = vec![0.0f32; 8];
    let code =
        unitas_runtime_audio_analysis_spectrum(samples.as_ptr() as u64, samples.len() as u32, 0, 8);
    assert_eq!(code, -2);
    let code = unitas_runtime_audio_analysis_spectrum(
        0,
        samples.len() as u32,
        magnitudes.as_mut_ptr() as u64,
        8,
    );
    assert_eq!(code, -2);
    Ok(())
}

#[test]
fn the_configuration_version_is_stable_between_changes() -> Result<(), Box<dyn Error>> {
    let first = unitas_runtime_audio_analysis_config_version();
    let second = unitas_runtime_audio_analysis_config_version();
    assert_eq!(first, second);
    Ok(())
}
