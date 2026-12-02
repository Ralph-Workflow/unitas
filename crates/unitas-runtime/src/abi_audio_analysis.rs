//! The audio analysis ABI: the post-mix output tap, its spectrum and the
//! device configuration version.
//!
//! The exports only use the types the binding generator understands, so the
//! managed side never sees a Rust type. The sample buffers cross the
//! boundary as addresses, the way every other buffer of the runtime does.

use unitas_audio::tap::{self, SPECTRUM_BINS};

// Copies the newest frames of one channel of the post-mix tap. The channel is
// clamped to the channels the tap holds. The call writes `count` samples into
// the buffer at the given address and returns the number of samples written,
// or a negative value when the arguments are not usable.
ffi_export! {
pub extern "C" fn unitas_runtime_audio_analysis_output(
    channel: u32,
    out_samples: u64,
    count: u32,
) -> i32 {
    if out_samples == 0 {
        return -2;
    }
    let count = count as usize;
    if count == 0 {
        return 0;
    }
    let mut samples = vec![0.0f32; count];
    let written = tap::output_tap().read_channel(channel as usize, &mut samples);
    for sample in &mut samples[written..] {
        *sample = 0.0;
    }
    // SAFETY: the caller passed a buffer address that holds one f32 per
    // sample of the slice.
    unsafe { copy_f32_into(out_samples, &samples) };
    written as i32
}
}

// Writes the samples into the buffer at the given address. The caller
// guarantees that the buffer holds at least as many samples as the slice
// carries.
unsafe fn copy_f32_into(target: u64, samples: &[f32]) {
    // SAFETY: the caller passed a buffer address that holds one f32 per
    // sample of the slice.
    let destination = unsafe { std::slice::from_raw_parts_mut(target as *mut f32, samples.len()) };
    destination.copy_from_slice(samples);
}

// Writes the magnitude of a forward FFT over the given samples. The window is
// applied by the caller on a copy of the samples, so the samples this call
// reads are never modified. The call returns the number of bins written, or a
// negative value when the arguments are not usable.
ffi_export! {
pub extern "C" fn unitas_runtime_audio_analysis_spectrum(
    samples: u64,
    sample_count: u32,
    out_bins: u64,
    bin_count: u32,
) -> i32 {
    if samples == 0 || out_bins == 0 {
        return -2;
    }
    let sample_count = sample_count as usize;
    let bin_count = bin_count as usize;
    if sample_count == 0 || bin_count == 0 {
        return 0;
    }
    // SAFETY: the caller passed a sample buffer address that holds one f32
    // per counted sample.
    let input = unsafe {
        std::slice::from_raw_parts(samples as *const f32, sample_count)
    };
    let mut bins = vec![0.0f32; bin_count];
    let written = tap::spectrum_magnitudes(input, &mut bins);
    // SAFETY: the caller passed a bin buffer address that holds one f32 per
    // magnitude bin.
    unsafe { copy_f32_into(out_bins, &bins) };
    written as i32
}
}

// The version of the device configuration. The version changes when the
// device stream is rebuilt, so the managed side observes a device or
// configuration change once per version bump.
ffi_export! {
pub extern "C" fn unitas_runtime_audio_analysis_config_version() -> u64 {
    tap::device_config_version()
}
}

// The number of magnitude bins one spectrum analysis produces.
ffi_export! {
pub extern "C" fn unitas_runtime_audio_analysis_spectrum_bins() -> u32 {
    SPECTRUM_BINS as u32
}
}
