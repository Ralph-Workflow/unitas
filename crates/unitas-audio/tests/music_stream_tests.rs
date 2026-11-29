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

fn cooked_track_at(sample_rate: u32, frames: usize) -> CookedAudio {
    let mut samples = Vec::with_capacity(frames * 2);
    for frame in 0..frames {
        samples.push(sample_at(frame, 0));
        samples.push(sample_at(frame, 1));
    }
    CookedAudio {
        format_version: unitas_asset::audio_import::COOKED_AUDIO_FORMAT_VERSION,
        channels: 2,
        sample_rate,
        samples,
    }
}

fn long_cooked_track(frames: usize) -> CookedAudio {
    cooked_track_at(SAMPLE_RATE, frames)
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

fn world_stream(
    world: &AudioWorld,
    stream_id: u64,
) -> Result<&unitas_audio::stream::MusicStream, unitas_audio::AudioError> {
    world
        .music_stream(stream_id)
        .ok_or_else(|| unitas_audio::AudioError::UnsupportedFormat("stream missing".into()))
}

/// Straightforward linear-interpolation resampler reference: output frame
/// `output_frame` reads the source at `output_frame * source_rate / target_rate`.
fn reference_resample(
    cooked: &CookedAudio,
    target_rate: u32,
    output_frame: usize,
    channel: usize,
) -> f32 {
    let stride = usize::from(cooked.channels);
    let source_frames = cooked.samples.len() / stride;
    let ratio = f64::from(target_rate) / f64::from(cooked.sample_rate);
    let position = output_frame as f64 / ratio;
    let base = (position % source_frames as f64).floor() as usize;
    let fraction = (position - position.floor()) as f32;
    let sample = |frame: usize| expected_f32(cooked.samples[frame * stride + channel]);
    let current = sample(base);
    let next = if base + 1 < source_frames {
        sample(base + 1)
    } else {
        current
    };
    current + (next - current) * fraction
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

#[test]
fn a_converted_track_matches_a_reference_resampler_in_both_directions(
) -> Result<(), unitas_audio::AudioError> {
    // Two full seconds so the bounded window refills many times over.
    let frames = SAMPLE_RATE as usize * 2;
    for (source_rate, target_rate) in [(44_100u32, 22_050u32), (22_050u32, 44_100u32)] {
        let cooked = cooked_track_at(source_rate, frames);
        let mut world = AudioWorld::new();
        world.set_device_sample_rate(target_rate);
        let (stream_id, entity) = play_track(&mut world, &cooked, false)?;

        assert_eq!(world_stream(&world, stream_id)?.source_rate(), source_rate);
        let ratio = f64::from(target_rate) / f64::from(source_rate);
        let expected_outputs = (frames as f64 * ratio).round() as usize;
        let tolerance = 1.0 / 32768.0 + 1e-6;

        let mut mixed_total = 0usize;
        while mixed_total < expected_outputs {
            let chunk = (expected_outputs - mixed_total).min(997);
            let mixed = world.mix(chunk);
            for frame in 0..chunk {
                for channel in 0..2 {
                    let want =
                        reference_resample(&cooked, target_rate, mixed_total + frame, channel);
                    let got = mixed[frame * 2 + channel];
                    assert!(
                        (got - want).abs() <= tolerance,
                        "{source_rate}->{target_rate} ch{channel} frame {}: {got} vs {want}",
                        mixed_total + frame
                    );
                }
            }
            mixed_total += chunk;
        }

        let stream = world_stream(&world, stream_id)?;
        assert_eq!(stream.expected_output_frames(), expected_outputs);
        assert_eq!(stream.delivered_frames(), expected_outputs);
        // source_position_frames wraps modulo the track: at completion the
        // source timeline is fully consumed, so the wrapped position is 0.
        let wrapped = stream.source_position_frames();
        assert!(
            wrapped.abs() < 1e-6 || (wrapped - frames as f64).abs() < 1e-6,
            "source timeline must be fully consumed, got {wrapped}"
        );
        let tail = world.mix(64);
        assert!(tail.iter().all(|sample| *sample == 0.0));
        assert_eq!(world.source_state(entity), AudioSourceState::Completed);
    }
    Ok(())
}

#[test]
fn the_conversion_window_is_independent_of_track_duration() -> Result<(), unitas_audio::AudioError>
{
    let mut windows = Vec::new();
    let mut footprints = Vec::new();
    for frames in [SAMPLE_RATE as usize * 5, SAMPLE_RATE as usize * 30] {
        let cooked = long_cooked_track(frames);
        let mut world = AudioWorld::new();
        world.set_device_sample_rate(22_050);
        let (stream_id, _entity) = play_track(&mut world, &cooked, false)?;
        world.mix(64);
        let stream = world_stream(&world, stream_id)?;
        windows.push(stream.conversion_window_frames());
        // Bounded converter state: the generated-but-unplayed backlog may
        // not exceed one conversion window, and the ring backlog may not
        // exceed the fixed ring cap — neither may scale with track length.
        let lookahead = stream.converted_frames() - stream.delivered_frames() as u64;
        assert!(
            lookahead <= stream.conversion_window_frames() as u64,
            "converter lookahead {lookahead} exceeded one window"
        );
        footprints.push(std::mem::size_of_val(world_stream(&world, stream_id)?));
    }
    assert_eq!(windows[0], windows[1], "window must not depend on duration");
    assert_eq!(
        footprints[0], footprints[1],
        "stream footprint must be fixed"
    );
    Ok(())
}

#[test]
fn stereo_stays_distinct_through_conversion() -> Result<(), unitas_audio::AudioError> {
    let frames = 5000usize;
    let cooked = long_cooked_track(frames);
    let mut world = AudioWorld::new();
    world.set_device_sample_rate(22050);
    let (stream_id, _entity) = play_track(&mut world, &cooked, false)?;

    let expected_outputs = (frames as f64 * 0.5).round() as usize;
    let tolerance = 1.0 / 32768.0 + 1e-6;
    let mut absolute = 0usize;
    while absolute < expected_outputs {
        let chunk = (expected_outputs - absolute).min(1024);
        let mixed = world.mix(chunk);
        for frame in 0..chunk {
            for channel in 0..2 {
                let want = reference_resample(&cooked, 22050, absolute + frame, channel);
                let got = mixed[frame * 2 + channel];
                assert!(
                    (got - want).abs() <= tolerance,
                    "ch{channel} frame {}: {got} vs {want}",
                    absolute + frame
                );
            }
            // The fixture writes different pseudo-random values into L and R
            // (channel bit mixes into the hash); equality here means bleed.
            assert_ne!(
                mixed[frame * 2],
                mixed[frame * 2 + 1],
                "channels collapsed at frame {}",
                absolute + frame
            );
            assert!(mixed[frame * 2].abs() <= 1.0);
            assert!(mixed[frame * 2 + 1].abs() <= 1.0);
        }
        absolute += chunk;
    }
    let stream = world_stream(&world, stream_id)?;
    assert_eq!(stream.delivered_frames(), expected_outputs);
    Ok(())
}

#[test]
fn a_converted_non_looping_track_completes_with_the_expected_output_count(
) -> Result<(), unitas_audio::AudioError> {
    let frames = SAMPLE_RATE as usize * 3;
    let cooked = long_cooked_track(frames);
    let mut world = AudioWorld::new();
    world.set_device_sample_rate(48000);
    let (stream_id, entity) = play_track(&mut world, &cooked, false)?;

    let expected = world_stream(&world, stream_id)?.expected_output_frames();
    assert_eq!(
        expected,
        ((frames as f64) * 48000.0 / 44100.0).round() as usize
    );

    let mut delivered = 0usize;
    while delivered < expected {
        let chunk = (expected - delivered).min(2048);
        let mixed = world.mix(chunk);
        assert_eq!(mixed.len(), chunk * 2);
        delivered += chunk;
    }
    assert!(world.mix(256).iter().all(|sample| *sample == 0.0));
    let stream = world_stream(&world, stream_id)?;
    assert_eq!(stream.delivered_frames(), expected);
    let wrapped = stream.source_position_frames();
    assert!(
        wrapped.abs() < 1e-6 || (wrapped - frames as f64).abs() < 1e-6,
        "source timeline must be fully consumed, got {wrapped}"
    );
    assert_eq!(world.source_state(entity), AudioSourceState::Completed);
    Ok(())
}

#[test]
fn a_converted_looping_track_wraps_seamlessly_at_the_loop_point(
) -> Result<(), unitas_audio::AudioError> {
    // Short track so the wrap happens early and is crossed repeatedly.
    let frames = 3000usize;
    let cooked = long_cooked_track(frames);
    let mut world = AudioWorld::new();
    world.set_device_sample_rate(22050);
    let (stream_id, entity) = play_track(&mut world, &cooked, true)?;

    let expected_pass = (frames as f64 * 0.5).round() as usize;
    let total = expected_pass * 3 + 17; // cross the seam three times
    let tolerance = 1.0 / 32768.0 + 1e-6;
    let mut absolute = 0usize;
    while absolute < total {
        let chunk = (total - absolute).min(511);
        let mixed = world.mix(chunk);
        for frame in 0..chunk {
            for channel in 0..2 {
                // The reference wraps modulo the track length, exactly like
                // a looping playback should; sample continuity across the
                // seam is asserted frame by frame.
                let want = reference_resample(&cooked, 22050, absolute + frame, channel);
                let got = mixed[frame * 2 + channel];
                assert!(
                    (got - want).abs() <= tolerance,
                    "ch{channel} absolute {}: {got} vs {want}",
                    absolute + frame
                );
            }
        }
        absolute += chunk;
    }

    let stream = world_stream(&world, stream_id)?;
    // source position = output frames / (22050/44100), wrapped mod track.
    let expect_position = (total as f64 * 2.0) % frames as f64;
    assert!(
        (stream.source_position_frames() - expect_position).abs() < 1e-9,
        "position {} must wrap modulo the track (expected {expect_position})",
        stream.source_position_frames()
    );
    assert_eq!(world.source_state(entity), AudioSourceState::Playing);
    Ok(())
}

#[test]
fn a_mid_playback_rate_change_retains_the_logical_position() -> Result<(), unitas_audio::AudioError>
{
    let frames = SAMPLE_RATE as usize * 2;
    let cooked = long_cooked_track(frames);
    let mut world = AudioWorld::new();
    world.set_device_sample_rate(22050);
    let (stream_id, entity) = play_track(&mut world, &cooked, false)?;

    let first_pass = (frames as f64 * 0.5).round() as usize / 2;
    let mut mixed = 0usize;
    while mixed < first_pass {
        mixed += world.mix(513).len() / 2;
    }
    let stream = world_stream(&world, stream_id)?;
    let source_before = stream.source_position_frames();
    assert_eq!(stream.delivered_frames(), mixed);

    // Mid-playback switch 22050 -> 48000: logical position must survive.
    world.set_device_sample_rate(48000);
    let stream = world_stream(&world, stream_id)?;
    let source_after = stream.source_position_frames();
    assert!(
        (source_before - source_after).abs() < 1e-9,
        "source position must survive the switch: {source_before} vs {source_after}"
    );
    assert!(stream.delivered_frames() > 0, "must not restart");

    // Continue to the end and verify no duplicated audio around the switch:
    // after the change the source position keeps advancing monotonically.
    let expected_total = stream.expected_output_frames();
    assert_eq!(
        expected_total,
        ((frames as f64) * 48000.0 / 44100.0).round() as usize
    );
    let mut last_position = source_after;
    // Drive until the stream has actually delivered the full expected
    // output: `mixed` misses the frames carried across the switch, and once
    // the stream completes, `source_position_frames` wraps modulo the
    // track, so position assertions only hold before completion.
    loop {
        let chunk = 513;
        let out = world.mix(chunk);
        assert_eq!(out.len(), chunk * 2);
        let stream = world_stream(&world, stream_id)?;
        if stream.delivered_frames() >= expected_total {
            break;
        }
        let position = stream.source_position_frames();
        assert!(
            position >= last_position - 1e-9,
            "position regressed: {last_position} -> {position}"
        );
        last_position = position;
    }
    let _ = source_after;
    let stream = world_stream(&world, stream_id)?;
    // No restart, no duplicate: the switch carries the position forward and
    // the track still delivers exactly its full expected output count.
    assert_eq!(
        stream.delivered_frames(),
        expected_total,
        "must deliver the full expected output after the switch"
    );
    assert_eq!(world.source_state(entity), AudioSourceState::Completed);
    Ok(())
}

#[test]
fn equal_rate_conversion_is_a_no_op_against_the_raw_fixture() -> Result<(), unitas_audio::AudioError>
{
    let frames = SAMPLE_RATE as usize;
    let cooked = long_cooked_track(frames);
    let mut world = AudioWorld::new();
    world.set_device_sample_rate(SAMPLE_RATE);
    let (stream_id, _entity) = play_track(&mut world, &cooked, false)?;

    let mut absolute = 0usize;
    while absolute < frames {
        let chunk = (frames - absolute).min(1024);
        let mixed = world.mix(chunk);
        for frame in 0..chunk {
            assert_eq!(
                mixed[frame * 2],
                expected_f32(sample_at(absolute + frame, 0)),
                "left at frame {}",
                absolute + frame
            );
            assert_eq!(
                mixed[frame * 2 + 1],
                expected_f32(sample_at(absolute + frame, 1)),
                "right at frame {}",
                absolute + frame
            );
        }
        absolute += chunk;
    }
    let stream = world_stream(&world, stream_id)?;
    assert_eq!(stream.converted_frames(), 0);
    assert_eq!(stream.expected_output_frames(), frames);
    let wrapped = stream.source_position_frames();
    assert!(
        wrapped.abs() < 1e-6 || (wrapped - frames as f64).abs() < 1e-6,
        "source timeline must be fully consumed, got {wrapped}"
    );
    Ok(())
}
