use unitas_asset::audio_import::CookedAudio;
use unitas_audio::stream::MUSIC_RING_CAPACITY_FRAMES;
use unitas_audio::{AudioMixerGroup, AudioSourceState, AudioWorld};
use unitas_core::EntityId;

const SAMPLE_RATE: u32 = 44100;

fn sample_at(frame: usize, channel: usize) -> i16 {
    let value = ((frame * 2654435761usize) >> 8) as u16;
    let value = value ^ ((channel as u16) << 7);
    (((value % 60000) as i32) - 30000) as i16
}

fn expected_f32(sample: i16) -> f32 {
    (f32::from(sample) / 32768.0).clamp(-1.0, 1.0)
}

fn long_cooked_track(frames: usize) -> CookedAudio {
    let mut samples = Vec::with_capacity(frames * 2);
    for frame in 0..frames {
        samples.push(sample_at(frame, 0));
        samples.push(sample_at(frame, 1));
    }
    CookedAudio {
        format_version: unitas_asset::audio_import::COOKED_AUDIO_FORMAT_VERSION,
        channels: 2,
        sample_rate: SAMPLE_RATE,
        samples,
    }
}

fn play_track(
    world: &mut AudioWorld,
    cooked: &CookedAudio,
    looping: bool,
) -> Result<(u64, EntityId), unitas_audio::AudioError> {
    let stream_id = world.load_music_cooked(cooked)?;
    let entity = EntityId::new(42);
    world.ensure_source(entity);
    world.set_source_music(entity, Some(stream_id));
    world.set_source_group(entity, AudioMixerGroup::Music);
    world.set_looping(entity, looping);
    world.play(entity, false);
    Ok((stream_id, entity))
}

fn buffered_frames(world: &AudioWorld, stream_id: u64) -> Result<usize, unitas_audio::AudioError> {
    world
        .music_stream(stream_id)
        .map(|stream| stream.buffered_frames())
        .ok_or_else(|| unitas_audio::AudioError::UnsupportedFormat("stream missing".into()))
}

#[test]
fn a_long_track_plays_to_completion_with_the_buffered_frames_under_the_ring_cap(
) -> Result<(), unitas_audio::AudioError> {
    let frames = SAMPLE_RATE as usize * 5;
    let cooked = long_cooked_track(frames);
    let mut world = AudioWorld::new();
    let (stream_id, entity) = play_track(&mut world, &cooked, false)?;

    let mut absolute = 0usize;
    while absolute < frames {
        let chunk = (frames - absolute).min(1024);
        let mixed = world.mix(chunk);
        for frame in 0..chunk {
            let expected_l = expected_f32(sample_at(absolute + frame, 0));
            let expected_r = expected_f32(sample_at(absolute + frame, 1));
            assert_eq!(
                mixed[frame * 2],
                expected_l,
                "left at frame {}",
                absolute + frame
            );
            assert_eq!(
                mixed[frame * 2 + 1],
                expected_r,
                "right at frame {}",
                absolute + frame
            );
        }
        absolute += chunk;
        let buffered = buffered_frames(&world, stream_id)?;
        assert!(
            buffered <= MUSIC_RING_CAPACITY_FRAMES,
            "buffered {buffered} frames exceeded the ring cap {MUSIC_RING_CAPACITY_FRAMES}"
        );
    }

    let tail = world.mix(64);
    assert!(tail.iter().all(|sample| *sample == 0.0));
    assert_eq!(world.source_state(entity), AudioSourceState::Completed);
    Ok(())
}

#[test]
fn a_long_looping_track_wraps_seamlessly_with_the_buffered_frames_under_the_ring_cap(
) -> Result<(), unitas_audio::AudioError> {
    let frames = MUSIC_RING_CAPACITY_FRAMES * 3 + 12345;
    let cooked = long_cooked_track(frames);
    let mut world = AudioWorld::new();
    let (stream_id, entity) = play_track(&mut world, &cooked, true)?;

    let total = frames + MUSIC_RING_CAPACITY_FRAMES + 7;
    let mut absolute = 0usize;
    while absolute < total {
        let chunk = (total - absolute).min(4096);
        let mixed = world.mix(chunk);
        for frame in 0..chunk {
            let track_frame = (absolute + frame) % frames;
            let expected_l = expected_f32(sample_at(track_frame, 0));
            let expected_r = expected_f32(sample_at(track_frame, 1));
            assert_eq!(
                mixed[frame * 2],
                expected_l,
                "left at frame {}",
                absolute + frame
            );
            assert_eq!(
                mixed[frame * 2 + 1],
                expected_r,
                "right at frame {}",
                absolute + frame
            );
        }
        absolute += chunk;
        let buffered = buffered_frames(&world, stream_id)?;
        assert!(
            buffered <= MUSIC_RING_CAPACITY_FRAMES,
            "buffered {buffered} frames exceeded the ring cap {MUSIC_RING_CAPACITY_FRAMES}"
        );
    }

    assert_eq!(world.source_state(entity), AudioSourceState::Playing);
    // The music render path does not wrap `source_time` on loop (unlike
    // clips), so after more than one pass the time exceeds one duration.
    assert!(world.source_time(entity) > frames as f64 / f64::from(SAMPLE_RATE));
    Ok(())
}
