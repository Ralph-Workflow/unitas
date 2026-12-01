use std::error::Error;
use std::fs::File;
use std::path::PathBuf;
use std::time::Instant;

use unitas_asset::audio_import::{CookedAudio, COOKED_AUDIO_FORMAT_VERSION};
use unitas_audio::{AudioMixerGroup, AudioWorld, MusicStream};
use unitas_core::EntityId;

type TestResult = Result<(), Box<dyn Error>>;

const SAMPLE_RATE: u32 = 44100;
const TRACK_FRAMES: usize = SAMPLE_RATE as usize * 5;
const WARMUP_FRAMES: usize = 4096;
const MIX_CHUNK_FRAMES: usize = 512;
const REFILL_CEILING_MS: f64 = 90.0;

fn sample_at(frame: usize, channel: usize) -> i16 {
    let value = ((frame.wrapping_mul(2654435761)) >> 8) as u16;
    let value = value ^ ((channel as u16) << 7);
    (((value % 60000) as i32) - 30000) as i16
}

fn cooked_track(frames: usize) -> CookedAudio {
    let mut samples = Vec::with_capacity(frames * 2);
    for frame in 0..frames {
        samples.push(sample_at(frame, 0));
        samples.push(sample_at(frame, 1));
    }
    CookedAudio {
        format_version: COOKED_AUDIO_FORMAT_VERSION,
        channels: 2,
        sample_rate: SAMPLE_RATE,
        samples,
    }
}

fn artifact_path() -> PathBuf {
    std::env::temp_dir().join(format!("unitas_audio_refill_{}.cooked", std::process::id()))
}

#[test]
#[ignore = "perf measurement runs in the make verify-perf lane"]
fn perf_audio_refill_streams_a_storage_backed_music_track_within_budget() -> TestResult {
    let path = artifact_path();
    let artifact = cooked_track(TRACK_FRAMES).encode();
    std::fs::write(&path, &artifact)?;

    let stream = MusicStream::from_storage(Box::new(File::open(&path)?))?;
    let retained = stream.retained_bytes();
    if retained.saturating_mul(4) >= artifact.len() {
        let _ = std::fs::remove_file(&path);
        return Err(format!(
            "the storage-backed stream kept {retained} bytes resident of a {} byte artifact",
            artifact.len()
        )
        .into());
    }

    let mut world = AudioWorld::new();
    let stream_id = world.load_music_storage(Box::new(File::open(&path)?))?;
    let entity = EntityId::new(1);
    world.ensure_source(entity);
    world.set_source_music(entity, Some(stream_id));
    world.set_source_group(entity, AudioMixerGroup::Music);
    world.set_looping(entity, false);
    world.play(entity, false);

    world.mix(WARMUP_FRAMES);
    let started = Instant::now();
    let mut mixed = WARMUP_FRAMES;
    while mixed < TRACK_FRAMES {
        let chunk = (TRACK_FRAMES - mixed).min(MIX_CHUNK_FRAMES);
        world.mix(chunk);
        mixed += chunk;
    }
    let value_ms = started.elapsed().as_secs_f64() * 1000.0;
    let _ = std::fs::remove_file(&path);
    println!("measurement=audio_refill value_ms={value_ms:.3} ceiling_ms={REFILL_CEILING_MS:.3}");
    if value_ms > REFILL_CEILING_MS {
        return Err(format!(
            "audio_refill measured {value_ms:.3}ms against the {REFILL_CEILING_MS:.3}ms ceiling"
        )
        .into());
    }
    Ok(())
}
