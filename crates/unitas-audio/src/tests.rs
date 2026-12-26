use super::*;
use unitas_asset::audio_import::{CookedAudio, COOKED_AUDIO_FORMAT_VERSION};
use unitas_core::EntityId;

fn build_wav(
    audio_format: u16,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    pcm_samples: &[i16],
    extra_chunk: Option<(&[u8; 4], &[u8])>,
) -> Vec<u8> {
    let byte_rate = sample_rate * u32::from(channels) * (u32::from(bits_per_sample) / 8);
    let block_align = channels * (bits_per_sample / 8);
    let data_size = (pcm_samples.len() * 2) as u32;
    let extra_len = extra_chunk
        .map(|(_, data)| 8 + data.len() as u32 + (data.len() as u32 % 2))
        .unwrap_or(0);
    let riff_size = 4 + (8 + 16) + extra_len + (8 + data_size);

    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&riff_size.to_le_bytes());
    bytes.extend_from_slice(b"WAVE");

    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&audio_format.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&byte_rate.to_le_bytes());
    bytes.extend_from_slice(&block_align.to_le_bytes());
    bytes.extend_from_slice(&bits_per_sample.to_le_bytes());

    if let Some((tag, chunk_data)) = extra_chunk {
        bytes.extend_from_slice(tag);
        bytes.extend_from_slice(&(chunk_data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(chunk_data);
        if chunk_data.len() % 2 == 1 {
            bytes.push(0);
        }
    }

    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_size.to_le_bytes());
    for sample in pcm_samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

#[test]
fn parse_wav_parses_16bit_mono_and_stereo_with_extra_chunks() -> Result<(), AudioError> {
    let mono_bytes = build_wav(
        1,
        1,
        44100,
        16,
        &[0, 16384, -16384, -32768],
        Some((b"JUNK", &[1, 2, 3])),
    );
    let mono = parse_wav(&mono_bytes)?;
    assert_eq!(mono.channels, 1);
    assert_eq!(mono.sample_rate, 44100);
    assert_eq!(mono.frame_count(), 4);
    assert!((mono.duration - (4.0 / 44100.0)).abs() < 1e-9);
    assert!((mono.samples[0] - 0.0).abs() < 1e-6);
    assert!((mono.samples[1] - 0.5).abs() < 1e-6);
    assert!((mono.samples[2] - (-0.5)).abs() < 1e-6);
    assert!((mono.samples[3] - (-1.0)).abs() < 1e-6);

    let stereo_bytes = build_wav(1, 2, 48000, 16, &[16384, -16384, 8192, -8192], None);
    let stereo = parse_wav(&stereo_bytes)?;
    assert_eq!(stereo.channels, 2);
    assert_eq!(stereo.sample_rate, 48000);
    assert_eq!(stereo.frame_count(), 2);
    assert!((stereo.duration - (2.0 / 48000.0)).abs() < 1e-9);
    assert_eq!(stereo.samples.len(), 4);
    Ok(())
}

#[test]
fn parse_wav_rejects_ogg_mp3_and_non_pcm_wav_with_named_unsupported_format() {
    let ogg_res = parse_wav(b"OggS\x00\x02\x00\x00\x00\x00\x00\x00");
    assert!(matches!(ogg_res, Err(AudioError::UnsupportedFormat(ref msg)) if msg.contains("OGG")));

    let mp3_id3_res = parse_wav(b"ID3\x04\x00\x00\x00\x00\x00\x00");
    assert!(
        matches!(mp3_id3_res, Err(AudioError::UnsupportedFormat(ref msg)) if msg.contains("MP3"))
    );

    let mp3_sync_res = parse_wav(&[0xFF, 0xFB, 0x90, 0x64, 0x00]);
    assert!(
        matches!(mp3_sync_res, Err(AudioError::UnsupportedFormat(ref msg)) if msg.contains("MP3"))
    );

    let float_wav = build_wav(3, 1, 44100, 16, &[0, 0], None);
    let float_res = parse_wav(&float_wav);
    assert!(matches!(float_res, Err(AudioError::UnsupportedFormat(ref msg)) if msg.contains('3')));

    let bit24_wav = build_wav(1, 1, 44100, 24, &[0, 0, 0], None);
    let bit24_res = parse_wav(&bit24_wav);
    assert!(matches!(bit24_res, Err(AudioError::UnsupportedFormat(_))));

    let ch4_wav = build_wav(1, 4, 44100, 16, &[0, 0, 0, 0], None);
    let ch4_res = parse_wav(&ch4_wav);
    assert!(matches!(ch4_res, Err(AudioError::UnsupportedFormat(_))));
}

#[test]
fn loop_wraps_with_no_sample_loss_and_pause_resume_and_pitch_work() {
    let mut world = AudioWorld::new();
    let clip = AudioClip {
        channels: 1,
        sample_rate: 4,
        samples: vec![0.25, 0.5, 0.75, 1.0],
        duration: 1.0,
    };
    let clip_id = world.register_clip(clip);
    let entity = EntityId::new(1);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.set_looping(entity, true);
    world.play(entity, false);

    let mixed = world.mix(8);
    assert_eq!(mixed.len(), 16);
    let expected_frames = [0.25, 0.5, 0.75, 1.0, 0.25, 0.5, 0.75, 1.0];
    for (frame_idx, expected) in expected_frames.iter().enumerate() {
        let left = mixed[frame_idx * 2];
        let right = mixed[frame_idx * 2 + 1];
        assert!((left - expected).abs() < 1e-6);
        assert!((right - expected).abs() < 1e-6);
    }

    world.stop(entity);
    assert_eq!(world.source_state(entity), AudioSourceState::Stopped);
    world.set_looping(entity, false);
    world.play(entity, false);
    // One output frame per mix at the clip's 4 Hz rate: the sample clock,
    // not a frame delta, moves the cursor.
    world.mix(1);
    assert!((world.source_time(entity) - 0.25).abs() < 1e-9);

    world.pause(entity);
    assert_eq!(world.source_state(entity), AudioSourceState::Paused);
    world.mix(2);
    assert!((world.source_time(entity) - 0.25).abs() < 1e-9);

    world.unpause(entity);
    assert_eq!(world.source_state(entity), AudioSourceState::Playing);
    world.set_pitch(entity, 2.0);
    world.mix(1);
    assert!((world.source_time(entity) - 0.75).abs() < 1e-9);

    world.mix(1);
    assert_eq!(world.source_state(entity), AudioSourceState::Completed);
    assert!((world.source_time(entity) - 1.0).abs() < 1e-9);
}

#[test]
fn time_scale_zero_freezes_transport_through_gameplay_pause() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.5; 200],
        duration: 2.0,
    });

    let scaled = EntityId::new(10);
    let menu = EntityId::new(11);
    world.ensure_source(scaled);
    world.set_source_clip(scaled, Some(clip_id));
    world.play(scaled, false);

    world.ensure_source(menu);
    world.set_source_clip(menu, Some(clip_id));
    world.set_source_group(menu, AudioMixerGroup::Menu);
    world.play(menu, false);

    // A zero time scale pauses gameplay through the runtime, freezing every
    // non-exempt voice while pause-exempt (menu) voices keep rendering the
    // sample budget.
    world.set_gameplay_paused(true);
    world.tick(0.5, 0.0);
    world.mix(50);
    assert!((world.source_time(scaled) - 0.0).abs() < 1e-9);
    assert!((world.source_time(menu) - 0.5).abs() < 1e-9);

    // The single clock: frame ticks themselves never move a cursor, with or
    // without a pause.
    world.tick(0.5, 1.0);
    assert!((world.source_time(scaled) - 0.0).abs() < 1e-9);
    assert!((world.source_time(menu) - 0.5).abs() < 1e-9);

    world.set_application_paused(true);
    world.mix(50);
    assert!((world.source_time(scaled) - 0.0).abs() < 1e-9);
    assert!((world.source_time(menu) - 0.5).abs() < 1e-9);
}

#[test]
fn spatial_gain_and_pan_move_monotonically_and_2d_ignores_distance() {
    let mut world = AudioWorld::new();
    world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

    let src_3d = EntityId::new(20);
    world.ensure_source(src_3d);
    world.set_spatial_blend(src_3d, 1.0);
    world.set_min_distance(src_3d, 1.0);
    world.set_max_distance(src_3d, 11.0);
    world.play(src_3d, false);

    assert_gain_falls_with_distance(&mut world, src_3d);
    assert_pan_follows_azimuth(&mut world, src_3d);
    assert_2d_source_ignores_distance(&mut world);
}

fn assert_gain_falls_with_distance(world: &mut AudioWorld, entity: EntityId) {
    let distances = [0.0f32, 1.0, 3.5, 6.0, 8.5, 11.0];
    let mut prev_total = f32::MAX;
    for d in distances {
        world.set_source_position(entity, [0.0, 0.0, d]);
        let (left, right) = world.source_gains(entity).unwrap_or((0.0, 0.0));
        let total = left + right;
        assert!(total <= prev_total + 1e-6);
        prev_total = total;
    }
    assert!(prev_total.abs() < 1e-6);
    assert_eq!(
        world.inaudible_reason(entity),
        Some(SilenceReason::OutOfRange)
    );
}

fn assert_pan_follows_azimuth(world: &mut AudioWorld, entity: EntityId) {
    let azimuth_x = [-5.0f32, -2.0, 0.0, 2.0, 5.0];
    let mut prev_pan_ratio = -1.0f32;
    for x in azimuth_x {
        world.set_source_position(entity, [x, 0.0, 5.0]);
        let (left, right) = world.source_gains(entity).unwrap_or((0.0, 0.0));
        let total = left + right;
        assert!(total > 0.0);
        let pan_ratio = right / total;
        assert!(pan_ratio > prev_pan_ratio);
        prev_pan_ratio = pan_ratio;
    }
    world.set_source_position(entity, [-5.0, 0.0, 0.0]);
    let (full_l_left, full_l_right) = world.source_gains(entity).unwrap_or((0.0, 0.0));
    assert!(full_l_left > 0.0);
    assert!(full_l_right.abs() < 1e-6);
    world.set_source_position(entity, [5.0, 0.0, 0.0]);
    let (full_r_left, full_r_right) = world.source_gains(entity).unwrap_or((0.0, 0.0));
    assert!(full_r_left.abs() < 1e-6);
    assert!(full_r_right > 0.0);
}

fn assert_2d_source_ignores_distance(world: &mut AudioWorld) {
    let src_2d = EntityId::new(21);
    world.ensure_source(src_2d);
    world.set_spatial_blend(src_2d, 0.0);
    world.set_min_distance(src_2d, 1.0);
    world.set_max_distance(src_2d, 10.0);
    world.set_source_position(src_2d, [1000.0, 0.0, 1000.0]);
    world.play(src_2d, false);
    let (l2d, r2d) = world.source_gains(src_2d).unwrap_or((0.0, 0.0));
    assert!((l2d - 1.0).abs() < 1e-6);
    assert!((r2d - 1.0).abs() < 1e-6);
    assert_eq!(world.inaudible_reason(src_2d), None);
}

#[test]
fn voice_limit_virtualizes_lowest_priority_and_promotes_when_freed() {
    let mut world = AudioWorld::new();
    world.set_max_real_voices(2);

    let high = EntityId::new(1);
    let mid = EntityId::new(2);
    let low = EntityId::new(3);

    for (entity, prio) in [(high, 10u8), (mid, 128u8), (low, 200u8)] {
        world.ensure_source(entity);
        world.set_priority(entity, prio);
        world.play(entity, false);
    }

    assert_eq!(world.source_state(high), AudioSourceState::Playing);
    assert_eq!(world.source_state(mid), AudioSourceState::Playing);
    assert_eq!(world.source_state(low), AudioSourceState::Virtualized);
    assert_eq!(
        world.inaudible_reason(low),
        Some(SilenceReason::Virtualized)
    );

    world.stop(high);
    assert_eq!(world.source_state(mid), AudioSourceState::Playing);
    assert_eq!(world.source_state(low), AudioSourceState::Playing);
    assert_eq!(world.inaudible_reason(low), None);
}

#[test]
fn silence_reasons_cover_all_distinct_variants() {
    let mut world = AudioWorld::new();
    let e = EntityId::new(100);
    world.ensure_source(e);

    assert_eq!(world.inaudible_reason(e), Some(SilenceReason::Stopped));

    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 10,
        samples: vec![1.0; 10],
        duration: 1.0,
    });
    world.set_source_clip(e, Some(clip_id));
    world.play(e, false);
    assert_eq!(world.inaudible_reason(e), None);

    world.pause(e);
    assert_eq!(world.inaudible_reason(e), Some(SilenceReason::Paused));
    world.unpause(e);

    world.set_mute(e, true);
    assert_eq!(world.inaudible_reason(e), Some(SilenceReason::Muted));
    world.set_mute(e, false);

    world.set_volume(e, 0.0);
    assert_eq!(world.inaudible_reason(e), Some(SilenceReason::ZeroVolume));
    world.set_volume(e, 1.0);

    world.set_spatial_blend(e, 1.0);
    world.set_max_distance(e, 5.0);
    world.set_source_position(e, [0.0, 0.0, 10.0]);
    assert_eq!(world.inaudible_reason(e), Some(SilenceReason::OutOfRange));
    world.set_source_position(e, [0.0, 0.0, 0.0]);

    world.clear_listener();
    assert_eq!(world.inaudible_reason(e), Some(SilenceReason::NoListener));
    world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

    world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

    // The one-shot completes once the mix path has emitted its full sample
    // budget; a frame tick alone never completes it.
    world.tick(1.5, 1.0);
    assert_eq!(world.inaudible_reason(e), None);
    world.mix(11);
    assert_eq!(world.inaudible_reason(e), Some(SilenceReason::Completed));

    world.mark_source_unsupported_clip(e);
    assert_eq!(world.source_state(e), AudioSourceState::Failed);
    assert_eq!(
        world.inaudible_reason(e),
        Some(SilenceReason::UnsupportedClip)
    );
}

// The ogg decoder does not exist on the wasm target, so the tests that
// compare against decoded ogg samples cannot run there.
#[cfg(not(target_arch = "wasm32"))]
const OGG_FIXTURE: &[u8] = include_bytes!("../tests/fixtures/sine_mono.ogg");

#[cfg(not(target_arch = "wasm32"))]
fn reference_ogg_samples() -> Result<(u16, Vec<i16>), AudioError> {
    let clip = unitas_asset::audio_import::decode_ogg_vorbis(OGG_FIXTURE)
        .map_err(|err| AudioError::UnsupportedFormat(err.to_string()))?;
    Ok((clip.channels, clip.samples))
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn streamed_ogg_loop_repeats_with_no_gap_or_overrun_at_the_seam() -> Result<(), AudioError> {
    let (channels, reference) = reference_ogg_samples()?;
    assert_eq!(channels, 1);
    let total_frames = reference.len();
    assert!(total_frames > 0);

    let mut world = AudioWorld::new();
    let stream_id = world.load_music_bytes(OGG_FIXTURE)?;
    let entity = EntityId::new(1);
    world.ensure_source(entity);
    world.set_source_music(entity, Some(stream_id));
    world.set_source_group(entity, AudioMixerGroup::Music);
    world.set_looping(entity, true);
    world.play(entity, false);

    let mixed = world.mix(total_frames * 2);
    assert_eq!(mixed.len(), total_frames * 4);
    for frame in 0..total_frames * 2 {
        let expected = (f32::from(reference[frame % total_frames]) / 32768.0).clamp(-1.0, 1.0);
        assert_eq!(mixed[frame * 2], expected, "left sample at frame {frame}");
        assert_eq!(
            mixed[frame * 2 + 1],
            expected,
            "right sample at frame {frame}"
        );
    }
    assert_eq!(world.source_state(entity), AudioSourceState::Playing);

    world.set_gameplay_paused(true);
    let silenced = world.mix(total_frames);
    assert!(silenced.iter().all(|sample| *sample == 0.0));
    world.set_gameplay_paused(false);
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn streamed_ogg_without_loop_completes_pads_silence_and_replays_from_start(
) -> Result<(), AudioError> {
    let (channels, reference) = reference_ogg_samples()?;
    let total_frames = reference.len() / usize::from(channels);

    let mut world = AudioWorld::new();
    let stream_id = world.load_music_bytes(OGG_FIXTURE)?;
    let entity = EntityId::new(2);
    world.ensure_source(entity);
    world.set_source_music(entity, Some(stream_id));
    world.set_source_group(entity, AudioMixerGroup::Music);
    world.play(entity, false);

    let mixed = world.mix(total_frames + 8);
    assert_eq!(mixed.len(), (total_frames + 8) * 2);
    for tail in 0..8 {
        let index = (total_frames + tail) * 2;
        assert_eq!(mixed[index], 0.0);
        assert_eq!(mixed[index + 1], 0.0);
    }
    assert_eq!(world.source_state(entity), AudioSourceState::Completed);

    world.play(entity, false);
    assert_eq!(world.source_state(entity), AudioSourceState::Playing);
    let remixed = world.mix(4);
    for frame in 0..4.min(total_frames) {
        let expected = f32::from(reference[frame]) / 32768.0;
        assert_eq!(remixed[frame * 2], expected);
    }
    Ok(())
}

fn setup_group_gains_world() -> (AudioWorld, EntityId, EntityId) {
    let mut world = AudioWorld::new();
    assert_eq!(world.master_volume(), 1.0);
    assert_eq!(world.group_volume(AudioMixerGroup::Sfx), 1.0);

    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.5; 400],
        duration: 4.0,
    });
    let sfx = EntityId::new(10);
    let menu = EntityId::new(11);
    for entity in [sfx, menu] {
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
        world.play(entity, false);
    }
    world.set_source_group(menu, AudioMixerGroup::Menu);
    assert_eq!(world.source_group(menu), AudioMixerGroup::Menu);
    assert_eq!(world.source_group(sfx), AudioMixerGroup::Sfx);
    (world, sfx, menu)
}

#[test]
fn group_gains_apply_only_to_their_own_bus() {
    let (mut world, _sfx, _menu) = setup_group_gains_world();
    let baseline = world.mix(4);

    world.set_group_volume(AudioMixerGroup::Music, 0.1);
    world.set_group_volume(AudioMixerGroup::Menu, 0.5);
    let after_menu = world.mix(4);
    for frame in 0..4 {
        assert!((after_menu[frame * 2] - 0.75).abs() < 1e-6);
        assert!((after_menu[frame * 2 + 1] - 0.75).abs() < 1e-6);
    }

    world.set_group_volume(AudioMixerGroup::Sfx, 0.25);
    let after_sfx = world.mix(4);
    for frame in 0..4 {
        assert!((after_sfx[frame * 2] - (0.125 + 0.25)).abs() < 1e-6);
    }

    world.set_master_volume(0.5);
    let after_master = world.mix(4);
    for frame in 0..4 {
        assert!((after_master[frame * 2] - (0.0625 + 0.125)).abs() < 1e-6);
    }

    world.set_group_volume(AudioMixerGroup::Sfx, 1.0);
    world.set_group_volume(AudioMixerGroup::Menu, 1.0);
    world.set_master_volume(1.0);
    let restored = world.mix(4);
    for frame in 0..4 {
        assert!((restored[frame * 2] - baseline[frame * 2]).abs() < 1e-6);
    }
}

fn setup_gameplay_pause_world() -> (AudioWorld, EntityId, EntityId, EntityId) {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.1, 0.2, 0.3, 0.4, 0.0, 0.0, 0.0, 0.0],
        duration: 0.08,
    });
    let music_entity = EntityId::new(20);
    let sfx_entity = EntityId::new(21);
    let menu_entity = EntityId::new(22);
    for entity in [music_entity, sfx_entity, menu_entity] {
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
    }
    world.set_source_group(music_entity, AudioMixerGroup::Music);
    world.set_source_group(menu_entity, AudioMixerGroup::Menu);
    for entity in [music_entity, sfx_entity, menu_entity] {
        world.play(entity, false);
    }
    (world, music_entity, sfx_entity, menu_entity)
}

#[test]
fn a_frozen_time_scale_pauses_the_mix_like_a_paused_listener() {
    let (mut world, music_entity, sfx_entity, menu_entity) = setup_gameplay_pause_world();

    world.set_time_scale_paused(true);
    assert!(world.is_gameplay_paused());
    assert_eq!(
        world.inaudible_reason(music_entity),
        Some(SilenceReason::GameplayPaused)
    );
    assert_eq!(
        world.inaudible_reason(sfx_entity),
        Some(SilenceReason::GameplayPaused)
    );
    assert_eq!(world.inaudible_reason(menu_entity), None);

    // The frozen-game input and the listener input are independent: clearing
    // one leaves the other paused, and clearing both restores the mix.
    world.set_gameplay_paused(true);
    world.set_time_scale_paused(false);
    assert!(world.is_gameplay_paused());
    world.set_gameplay_paused(false);
    assert!(!world.is_gameplay_paused());
    assert_eq!(world.inaudible_reason(music_entity), None);
    assert_eq!(world.inaudible_reason(sfx_entity), None);
}

#[test]
fn gameplay_pause_silences_music_and_sfx_keeps_menu_and_freezes_gameplay() {
    let (mut world, music_entity, sfx_entity, menu_entity) = setup_gameplay_pause_world();

    let active = world.mix(2);
    for frame in 0..2 {
        let expected = 3.0 * [0.1f32, 0.2][frame];
        assert!((active[frame * 2] - expected).abs() < 1e-6);
    }

    world.set_gameplay_paused(true);
    assert!(world.is_gameplay_paused());
    assert_eq!(
        world.inaudible_reason(music_entity),
        Some(SilenceReason::GameplayPaused)
    );
    assert_eq!(
        world.inaudible_reason(sfx_entity),
        Some(SilenceReason::GameplayPaused)
    );
    assert_eq!(world.inaudible_reason(menu_entity), None);
    let paused = world.mix(2);
    for frame in 0..2 {
        let menu_expected = [0.3f32, 0.4][frame];
        assert!((paused[frame * 2] - menu_expected).abs() < 1e-6);
        assert!((paused[frame * 2 + 1] - menu_expected).abs() < 1e-6);
    }

    world.set_gameplay_paused(false);
    assert!(!world.is_gameplay_paused());
    assert_eq!(world.inaudible_reason(music_entity), None);
    assert_eq!(world.inaudible_reason(sfx_entity), None);
    let resumed = world.mix(2);
    for frame in 0..2 {
        let expected = 2.0 * [0.3f32, 0.4][frame];
        assert!((resumed[frame * 2] - expected).abs() < 1e-6);
    }
}

#[test]
fn gameplay_pause_mix_freezes_sfx_and_music_while_advancing_menu() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.25; 10],
        duration: 0.10,
    });
    let sfx_entity = EntityId::new(30);
    let music_entity = EntityId::new(31);
    let menu_entity = EntityId::new(32);
    for entity in [sfx_entity, music_entity, menu_entity] {
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
    }
    world.set_source_group(music_entity, AudioMixerGroup::Music);
    world.set_source_group(menu_entity, AudioMixerGroup::Menu);
    for entity in [sfx_entity, music_entity, menu_entity] {
        world.play(entity, false);
    }

    world.set_gameplay_paused(true);
    // The 0.05 s sample budget renders through the mix path: paused SFX and
    // music hold their cursors, the pause-exempt menu voice advances.
    world.tick(0.05, 0.0);
    world.mix(5);
    assert_eq!(world.source(sfx_entity).map(|s| s.time), Some(0.0));
    assert_eq!(world.source(music_entity).map(|s| s.time), Some(0.0));
    assert_eq!(world.source(menu_entity).map(|s| s.time), Some(0.05));

    world.tick(0.05, 1.0);
    world.mix(5);
    assert_eq!(world.source(sfx_entity).map(|s| s.time), Some(0.0));
    assert_eq!(world.source(music_entity).map(|s| s.time), Some(0.0));
    assert_eq!(
        world.source(menu_entity).map(|s| s.state),
        Some(AudioSourceState::Completed)
    );
}

#[test]
fn doppler_raises_pitch_for_an_approaching_source_and_lowers_it_for_a_receding_one() {
    let mut world = AudioWorld::new();
    world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let entity = EntityId::new(50);
    world.ensure_source(entity);
    world.set_source_position(entity, [0.0, 0.0, -20.0]);

    world.set_source_velocity(entity, [0.0, 0.0, 100.0]);
    let approaching = world.doppler_multiplier(entity);
    assert!(approaching > 1.0);
    assert!((world.effective_pitch(entity) - approaching).abs() < 1e-6);
    assert!((world.effective_pitch(entity) - world.pitch(entity) * approaching).abs() < 1e-6);

    world.set_source_velocity(entity, [0.0, 0.0, -100.0]);
    let receding = world.doppler_multiplier(entity);
    assert!(receding < 1.0);
    assert!(receding > 0.0);
    assert!((world.effective_pitch(entity) - receding).abs() < 1e-6);

    world.set_source_velocity(entity, [0.0, 0.0, 0.0]);
    assert!((world.doppler_multiplier(entity) - 1.0).abs() < 1e-6);

    world.set_listener_with_velocity([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 100.0]);
    let listener_receding = world.doppler_multiplier(entity);
    assert!(listener_receding < 1.0);
    assert!((listener_receding - receding).abs() < 1e-6);
}

#[test]
fn doppler_pitch_shift_changes_the_mixed_playback_rate() {
    let mut world = AudioWorld::new();
    world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.5; 1000],
        duration: 10.0,
    });
    let entity = EntityId::new(51);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.set_source_position(entity, [0.0, 0.0, -20.0]);
    world.set_source_velocity(entity, [0.0, 0.0, 343.0]);
    world.play(entity, false);

    let multiplier = world.doppler_multiplier(entity);
    assert!((multiplier - 2.0).abs() < 1e-6);

    world.mix(10);
    let expected_time = 10.0 * f64::from(multiplier) / 100.0;
    assert!((world.source_time(entity) - expected_time).abs() < 1e-6);
}

#[test]
fn scheduled_playback_starts_at_the_scheduled_mixer_sample() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 8,
        samples: vec![1.0; 8],
        duration: 1.0,
    });
    let entity = EntityId::new(52);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));

    world.mix(2);
    assert_eq!(world.mixer_sample(), 2);
    let scheduled_at = world.mixer_sample() + 3;
    world.play_scheduled(entity, false, scheduled_at);
    assert_eq!(world.source_state(entity), AudioSourceState::Scheduled);
    assert_eq!(world.inaudible_reason(entity), Some(SilenceReason::Stopped));

    let mixed = world.mix(6);
    assert_eq!(mixed.len(), 12);
    for frame in 0..3 {
        assert_eq!(mixed[frame * 2], 0.0);
        assert_eq!(mixed[frame * 2 + 1], 0.0);
    }
    for frame in 3..6 {
        assert_eq!(mixed[frame * 2], 1.0);
        assert_eq!(mixed[frame * 2 + 1], 1.0);
    }
    assert_eq!(world.source_state(entity), AudioSourceState::Playing);
    assert_eq!(world.mixer_sample(), 8);
}

#[test]
fn scheduled_playback_promotes_when_the_block_reaches_the_scheduled_sample() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 8,
        samples: vec![1.0; 8],
        duration: 1.0,
    });
    let entity = EntityId::new(56);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));

    // Bridge maps dspTime=1.0 to sample 8 at this transport rate. Mix ranges
    // are half-open [start, end): a block ending on the scheduled sample still
    // leaves the voice Scheduled; the block that contains sample 8 promotes
    // and renders it (same contract as AudioSchedulingTests).
    world.play_scheduled(entity, false, 8);
    assert_eq!(world.source_state(entity), AudioSourceState::Scheduled);
    let first = world.mix(8);
    assert_eq!(world.source_state(entity), AudioSourceState::Scheduled);
    assert!(first[6 * 2] == 0.0, "stays silent through sample 6");
    assert!(first[7 * 2] == 0.0, "stays silent through sample 7");
    let second = world.mix(1);
    assert_eq!(
        world.source_state(entity),
        AudioSourceState::Playing,
        "promotion happens in the block that contains sample 8"
    );
    assert_eq!(
        second[0], 1.0,
        "sample 8 renders in the promoting block's first frame"
    );
}

#[test]
fn sources_scheduled_at_adjacent_samples_render_without_gap_or_overlap() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 8,
        samples: vec![0.25; 8],
        duration: 1.0,
    });
    let first = EntityId::new(53);
    let second = EntityId::new(54);
    for entity in [first, second] {
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
    }

    world.play_scheduled(first, false, world.mixer_sample());
    world.play_scheduled(second, false, world.mixer_sample() + 1);

    let mixed = world.mix(4);
    assert_eq!(mixed[0], 0.25);
    assert!((mixed[2] - 0.5).abs() < 1e-6);
    assert!((mixed[4] - 0.5).abs() < 1e-6);
    assert!((mixed[6] - 0.5).abs() < 1e-6);
}

#[test]
fn muted_mixer_group_reports_the_muted_inaudible_reason() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 10,
        samples: vec![0.5; 10],
        duration: 1.0,
    });
    let entity = EntityId::new(55);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.set_source_group(entity, AudioMixerGroup::Music);
    world.play(entity, false);
    assert_eq!(world.inaudible_reason(entity), None);

    world.set_group_volume(AudioMixerGroup::Music, 0.0);
    assert_eq!(world.inaudible_reason(entity), Some(SilenceReason::Muted));
    assert!(world.mix(4).iter().all(|sample| *sample == 0.0));

    world.set_group_volume(AudioMixerGroup::Music, 1.0);
    assert_eq!(world.inaudible_reason(entity), None);
    world.set_master_volume(0.0);
    assert_eq!(world.inaudible_reason(entity), Some(SilenceReason::Muted));
}

fn chime_bus_world() -> (AudioWorld, EntityId, EntityId) {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 8,
        samples: vec![0.5, 0.25, 0.125, 0.0625],
        duration: 0.5,
    });
    let sfx = EntityId::new(60);
    let menu = EntityId::new(61);
    for entity in [sfx, menu] {
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
        world.play(entity, true);
    }
    world.set_source_group(sfx, AudioMixerGroup::Sfx);
    world.set_source_group(menu, AudioMixerGroup::Menu);
    (world, sfx, menu)
}

#[test]
fn chime_mixes_through_the_sfx_bus_with_group_volume_and_gameplay_pause() {
    let (mut world, _sfx, _menu) = chime_bus_world();
    let mixed = world.mix(4);
    assert!((mixed[0] - 1.0).abs() < 1e-6);
    assert!((mixed[2] - 0.5).abs() < 1e-6);

    let (mut world, _sfx, _menu) = chime_bus_world();
    world.set_group_volume(AudioMixerGroup::Sfx, 0.25);
    let mixed = world.mix(4);
    assert!((mixed[0] - 0.625).abs() < 1e-6);
    assert!((mixed[2] - 0.3125).abs() < 1e-6);

    let (mut world, sfx, _menu) = chime_bus_world();
    world.set_group_volume(AudioMixerGroup::Sfx, 0.0);
    assert_eq!(world.inaudible_reason(sfx), Some(SilenceReason::Muted));
    let mixed = world.mix(4);
    assert!((mixed[0] - 0.5).abs() < 1e-6);
    assert!((mixed[2] - 0.25).abs() < 1e-6);

    let (mut world, sfx, menu) = chime_bus_world();
    world.set_gameplay_paused(true);
    assert_eq!(
        world.inaudible_reason(sfx),
        Some(SilenceReason::GameplayPaused)
    );
    assert_eq!(world.inaudible_reason(menu), None);
    let mixed = world.mix(4);
    assert!((mixed[0] - 0.5).abs() < 1e-6);
    assert!((mixed[2] - 0.25).abs() < 1e-6);
}

#[test]
fn shipped_collect_chime_asset_decodes_and_mixes_audible_samples() -> Result<(), AudioError> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/marble-rush/Assets/Audio/PickupChime.wav");
    let bytes = std::fs::read(&path).map_err(|err| AudioError::Io(err.to_string()))?;
    let clip = parse_wav(&bytes)?;
    assert!(clip.frame_count() > 0);
    assert!(clip.samples.iter().any(|sample| sample.abs() > 0.1));

    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(clip);
    let entity = EntityId::new(70);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.play(entity, true);
    assert_eq!(world.inaudible_reason(entity), None);

    let mixed = world.mix(1024);
    assert!(mixed.iter().any(|sample| sample.abs() > 0.01));
    Ok(())
}

#[test]
fn shipped_music_loop_decodes_seamless_and_loops_sample_accurately_across_mix_buffer_sizes(
) -> Result<(), AudioError> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/marble-rush/Assets/Audio/MusicLoop.wav");
    let bytes = std::fs::read(&path).map_err(|err| AudioError::Io(err.to_string()))?;
    let clip = parse_wav(&bytes)?;
    assert_eq!(clip.channels, 2);
    assert_eq!(clip.sample_rate, 44100);
    assert_eq!(clip.frame_count(), 88200);
    let frame_count = clip.frame_count();
    let expected = clip.samples.clone();
    let seam = (expected[(frame_count - 1) * 2] - expected[0])
        .abs()
        .max((expected[(frame_count - 1) * 2 + 1] - expected[1]).abs());
    assert!(seam < 1e-3, "shipped loop seam discontinuity {seam}");
    assert!(expected.iter().any(|sample| sample.abs() > 0.1));

    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(clip);
    let entity = EntityId::new(71);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.set_source_group(entity, AudioMixerGroup::Music);
    world.set_looping(entity, true);
    world.play(entity, false);

    let mut bus = 1.0f32;
    let mut absolute = 0usize;
    let chunk_sizes = [7usize, 512, 44100, 333, 1024, 88200];
    for (index, chunk) in chunk_sizes.iter().enumerate() {
        if index == chunk_sizes.len() - 1 {
            world.set_group_volume(AudioMixerGroup::Music, 0.25);
            bus = 0.25;
        }
        let mixed = world.mix(*chunk);
        for frame in 0..*chunk {
            let expected_frame = (absolute + frame) % frame_count;
            for channel in 0..2 {
                let actual = mixed[frame * OUTPUT_CHANNELS + channel];
                let wanted = expected[expected_frame * 2 + channel] * bus;
                assert!(
                    (actual - wanted).abs() < 1e-6,
                    "frame {} channel {channel}: actual {actual} wanted {wanted}",
                    absolute + frame
                );
            }
        }
        absolute += *chunk;
    }
    assert!(absolute > frame_count, "the mix must span the loop seam");
    assert_eq!(world.source_state(entity), AudioSourceState::Playing);
    let duration = frame_count as f64 / 44100.0;
    assert!(world.source_time(entity) < duration);
    Ok(())
}

/// Builds a cooked-audio artifact with a deterministic waveform.
fn storage_music_artifact(frames: usize, channels: u16, sample_rate: u32) -> Vec<u8> {
    let mut samples = Vec::with_capacity(frames * usize::from(channels));
    for frame in 0..frames {
        for channel in 0..usize::from(channels) {
            let value = (frame as i64 * 37 + channel as i64 * 911) % 4096 - 2048;
            samples.push(value as i16);
        }
    }
    CookedAudio {
        format_version: COOKED_AUDIO_FORMAT_VERSION,
        channels,
        sample_rate,
        samples,
    }
    .encode()
}

/// Writes a cooked artifact to a unique temp directory.
fn write_storage_artifact(name: &str, bytes: &[u8]) -> Result<std::path::PathBuf, AudioError> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let stamp = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "unitas_audio_storage_{}_{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).map_err(|err| AudioError::Io(err.to_string()))?;
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|err| AudioError::Io(err.to_string()))?;
    Ok(path)
}

fn open_storage_artifact(path: &std::path::Path) -> Result<std::fs::File, AudioError> {
    std::fs::File::open(path).map_err(|err| AudioError::Io(err.to_string()))
}

fn drain_music_frames(stream: &mut MusicStream, frames: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(frames * OUTPUT_CHANNELS);
    for _ in 0..frames {
        let Some((left, right)) = stream.next_frame(false) else {
            break;
        };
        out.push(left);
        out.push(right);
    }
    out
}

/// A reader whose seeks always fail: the storage constructor must reject
/// it with a format error instead of panicking.
struct UnseekableReader {
    bytes: Vec<u8>,
    position: usize,
}

impl std::io::Read for UnseekableReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let available = self.bytes.len().saturating_sub(self.position);
        let take = available.min(buf.len());
        buf[..take].copy_from_slice(&self.bytes[self.position..self.position + take]);
        self.position += take;
        Ok(take)
    }
}

impl std::io::Seek for UnseekableReader {
    fn seek(&mut self, _position: std::io::SeekFrom) -> std::io::Result<u64> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "not seekable",
        ))
    }
}

#[test]
fn storage_backed_music_matches_the_in_memory_stream_across_the_loop_seam() -> Result<(), AudioError>
{
    let frames = 40_000usize;
    let bytes = storage_music_artifact(frames, 2, 44_100);
    let path = write_storage_artifact("seam.uaud", &bytes)?;

    let mut storage_world = AudioWorld::new();
    let storage_stream =
        storage_world.load_music_storage(Box::new(open_storage_artifact(&path)?))?;
    let storage_entity = EntityId::new(81);
    storage_world.ensure_source(storage_entity);
    storage_world.set_source_music(storage_entity, Some(storage_stream));
    storage_world.set_source_group(storage_entity, AudioMixerGroup::Music);
    storage_world.set_looping(storage_entity, true);
    storage_world.play(storage_entity, false);

    let mut memory_world = AudioWorld::new();
    let memory_stream = memory_world.load_music_bytes(&bytes)?;
    let memory_entity = EntityId::new(82);
    memory_world.ensure_source(memory_entity);
    memory_world.set_source_music(memory_entity, Some(memory_stream));
    memory_world.set_source_group(memory_entity, AudioMixerGroup::Music);
    memory_world.set_looping(memory_entity, true);
    memory_world.play(memory_entity, false);

    let mut absolute = 0usize;
    for chunk in [7usize, 512, 4096, 33_333, 20_000] {
        let storage_mix = storage_world.mix(chunk);
        let memory_mix = memory_world.mix(chunk);
        assert_eq!(
            storage_mix, memory_mix,
            "storage and in-memory music must match at chunk {chunk}"
        );
        assert!(
            storage_mix.iter().any(|sample| sample.abs() > 0.01),
            "the storage mix must carry audio at chunk {chunk}"
        );
        let storage_buffered = storage_world
            .music_stream(storage_stream)
            .map_or(0, MusicStream::buffered_frames);
        let memory_buffered = memory_world
            .music_stream(memory_stream)
            .map_or(0, MusicStream::buffered_frames);
        assert_eq!(
            storage_buffered, memory_buffered,
            "the storage stream must buffer exactly like the in-memory stream"
        );
        absolute += chunk;
    }
    assert!(absolute > frames, "the mix must span the loop seam");
    Ok(())
}

#[test]
fn storage_backed_music_matches_the_in_memory_stream_after_a_device_rate_change(
) -> Result<(), AudioError> {
    let frames = 20_000usize;
    let bytes = storage_music_artifact(frames, 2, 44_100);
    let path = write_storage_artifact("resample.uaud", &bytes)?;

    let mut storage_world = AudioWorld::new();
    storage_world.set_device_sample_rate(48_000);
    let storage_stream =
        storage_world.load_music_storage(Box::new(open_storage_artifact(&path)?))?;
    let storage_entity = EntityId::new(83);
    storage_world.ensure_source(storage_entity);
    storage_world.set_source_music(storage_entity, Some(storage_stream));
    storage_world.set_source_group(storage_entity, AudioMixerGroup::Music);
    storage_world.set_looping(storage_entity, true);
    storage_world.play(storage_entity, false);

    let mut memory_world = AudioWorld::new();
    memory_world.set_device_sample_rate(48_000);
    let memory_stream = memory_world.load_music_bytes(&bytes)?;
    let memory_entity = EntityId::new(84);
    memory_world.ensure_source(memory_entity);
    memory_world.set_source_music(memory_entity, Some(memory_stream));
    memory_world.set_source_group(memory_entity, AudioMixerGroup::Music);
    memory_world.set_looping(memory_entity, true);
    memory_world.play(memory_entity, false);

    for chunk in [64usize, 1024, 9000] {
        let storage_mix = storage_world.mix(chunk);
        let memory_mix = memory_world.mix(chunk);
        assert_eq!(
            storage_mix, memory_mix,
            "resampled storage and in-memory music must match at chunk {chunk}"
        );
        assert!(
            storage_mix.iter().any(|sample| sample.abs() > 0.01),
            "the resampled storage mix must carry audio at chunk {chunk}"
        );
    }
    Ok(())
}

#[test]
fn storage_music_retains_bounded_memory_independent_of_track_length() -> Result<(), AudioError> {
    let small = storage_music_artifact(1_000, 2, 44_100);
    let large = storage_music_artifact(200_000, 2, 44_100);
    let small_path = write_storage_artifact("small.uaud", &small)?;
    let large_path = write_storage_artifact("large.uaud", &large)?;

    let small_stream = MusicStream::from_storage(Box::new(open_storage_artifact(&small_path)?))?;
    let mut large_stream =
        MusicStream::from_storage(Box::new(open_storage_artifact(&large_path)?))?;
    let retained = large_stream.retained_bytes();
    assert_eq!(
        small_stream.retained_bytes(),
        retained,
        "residency must not depend on the track length"
    );
    assert!(
        retained * 4 < large.len(),
        "retained {} must stay far below the artifact {}",
        retained,
        large.len()
    );

    let drained = drain_music_frames(&mut large_stream, 150_000);
    assert_eq!(drained.len(), 150_000 * OUTPUT_CHANNELS);
    assert_eq!(
        large_stream.retained_bytes(),
        retained,
        "draining the track must not grow the residency"
    );
    Ok(())
}

#[test]
fn storage_music_restart_replays_the_first_pass() -> Result<(), AudioError> {
    let bytes = storage_music_artifact(5_000, 2, 44_100);
    let path = write_storage_artifact("restart.uaud", &bytes)?;
    let mut stream = MusicStream::from_storage(Box::new(open_storage_artifact(&path)?))?;
    let first = drain_music_frames(&mut stream, 3_000);
    assert_eq!(first.len(), 3_000 * OUTPUT_CHANNELS);
    stream.restart();
    let second = drain_music_frames(&mut stream, 3_000);
    assert_eq!(first, second, "a restart must replay the same samples");
    Ok(())
}

#[test]
fn streaming_top_up_feeds_the_ring_ahead_instead_of_one_frame_at_a_time() -> Result<(), AudioError>
{
    use crate::stream::MUSIC_RING_CAPACITY_FRAMES;

    let bytes = storage_music_artifact(MUSIC_RING_CAPACITY_FRAMES * 4, 2, 44_100);
    let path = write_storage_artifact("feed_ahead.uaud", &bytes)?;
    let mut stream = MusicStream::from_storage(Box::new(open_storage_artifact(&path)?))?;
    assert_eq!(stream.buffered_frames(), 0);

    assert!(stream.next_frame(true).is_some());
    let after_prime = stream.buffered_frames();
    assert!(
        after_prime >= MUSIC_RING_CAPACITY_FRAMES / 2,
        "first pull must feed the ring ahead, buffered {after_prime}"
    );
    assert!(
        after_prime < MUSIC_RING_CAPACITY_FRAMES,
        "one consumed frame leaves room under capacity, buffered {after_prime}"
    );

    // Drain until pending sits on the low-water mark. The next pull dips
    // below it without refilling (top_up runs before the read); the pull
    // after that must feed the ring back toward capacity in bulk.
    let low_water = MUSIC_RING_CAPACITY_FRAMES / 2;
    while stream.buffered_frames() > low_water {
        assert!(stream.next_frame(true).is_some());
    }
    assert_eq!(
        stream.buffered_frames(),
        low_water,
        "pending should sit on the low-water edge"
    );
    assert!(stream.next_frame(true).is_some());
    assert_eq!(
        stream.buffered_frames(),
        low_water - 1,
        "the crossing pull reads one frame before the next top_up"
    );
    assert!(stream.next_frame(true).is_some());
    let after_refill = stream.buffered_frames();
    assert!(
        after_refill >= MUSIC_RING_CAPACITY_FRAMES / 2,
        "crossing the low-water mark must refill in bulk, buffered {after_refill}"
    );
    assert!(
        after_refill > low_water,
        "bulk refill must raise pending above the low-water mark, buffered {after_refill}"
    );
    Ok(())
}

fn goertzel_875_peak(samples: &[f32], sample_rate: f32) -> f32 {
    let omega = 2.0 * std::f32::consts::PI * 875.0 / sample_rate;
    let coefficient = 2.0 * omega.cos();
    let window = 2_400usize;
    let mut peak = 0.0f32;
    let mut at = 0usize;
    while at + window <= samples.len() {
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for sample in &samples[at..at + window] {
            let next = sample + coefficient * s1 - s2;
            s2 = s1;
            s1 = next;
        }
        let power = s2 * s2 + s1 * s1 - coefficient * s1 * s2;
        let energy = power.max(0.0).sqrt() / window as f32;
        if energy > peak {
            peak = energy;
        }
        at += 48;
    }
    peak
}

fn streaming_music_and_chime_world(label: &str) -> Result<(AudioWorld, EntityId), AudioError> {
    use crate::stream::MUSIC_RING_CAPACITY_FRAMES;

    let music_bytes = storage_music_artifact(MUSIC_RING_CAPACITY_FRAMES * 8, 2, 48_000);
    let path = write_storage_artifact(&format!("{label}_chime_bed.uaud"), &music_bytes)?;

    let chime_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/marble-rush/Assets/Audio/PickupChime.wav");
    let chime_bytes = std::fs::read(&chime_path).map_err(|err| AudioError::Io(err.to_string()))?;
    let chime = parse_wav(&chime_bytes)?;

    let mut world = AudioWorld::new();
    world.set_device_sample_rate(48_000);
    world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

    let music_stream = world.load_music_storage(Box::new(open_storage_artifact(&path)?))?;
    let music = EntityId::new(201);
    world.ensure_source(music);
    world.set_source_music(music, Some(music_stream));
    world.set_source_group(music, AudioMixerGroup::Music);
    world.set_looping(music, true);
    world.set_volume(music, 0.5);
    world.play(music, false);

    let chime_id = world.register_clip(chime);
    let sfx = EntityId::new(202);
    world.ensure_source(sfx);
    world.set_source_clip(sfx, Some(chime_id));
    world.set_source_group(sfx, AudioMixerGroup::Sfx);
    world.set_volume(sfx, 0.8);
    world.set_spatial_blend(sfx, 0.0);
    Ok((world, sfx))
}

#[test]
fn one_shot_chime_stays_audible_against_streaming_music_under_ring_pressure(
) -> Result<(), AudioError> {
    use crate::producer::device_producer_frames;
    use crate::ring::SampleRing;

    let (mut world, sfx) = streaming_music_and_chime_world("ring_pressure")?;

    let capacity = 4_096usize;
    let handoff = SampleRing::new(capacity);
    // Prime the handoff near-full so every mix runs under free-space pressure.
    handoff.push(&vec![0.01f32; (capacity - 256) * OUTPUT_CHANNELS]);

    let sample_rate = 48_000u32;
    let fixed_dt = 1.0 / 60.0;
    let mut pushed = 0u64;
    let mut wall = 0.0f64;
    let mut dropped = 0u64;
    let mut delivered = Vec::new();
    let mut scratch = vec![0.0f32; 512 * OUTPUT_CHANNELS];
    for frame in 0..120usize {
        wall += 1.0 / 56.7;
        if frame == 30 {
            world.play(sfx, true);
        }
        let pending = handoff.pending_frames();
        let block = device_producer_frames(sample_rate, fixed_dt, wall, pushed, pending, capacity);
        if block == 0 {
            // Device callback drains a quantum so the next producer turn has room.
            handoff.fill(&mut scratch[..256 * OUTPUT_CHANNELS]);
            continue;
        }
        let mixed = world.mix(block);
        let report = handoff.push(&mixed);
        assert_eq!(
            report.dropped_frames, 0,
            "free-space-capped producer must not overflow the handoff"
        );
        dropped += report.dropped_frames;
        let accepted = report.accepted_frames as usize;
        for index in 0..accepted {
            let left = mixed[index * OUTPUT_CHANNELS];
            let right = mixed[index * OUTPUT_CHANNELS + 1];
            delivered.push((left + right) * 0.5);
        }
        pushed += report.accepted_frames;
        // Drain about one device callback quantum per video frame.
        handoff.fill(&mut scratch[..512 * OUTPUT_CHANNELS]);
    }

    let peak = goertzel_875_peak(&delivered, sample_rate as f32);
    assert!(
        peak > 0.004,
        "one-shot chime against a streaming music bed under ring pressure must clear the device-lane floor: peak {peak}"
    );
    assert_eq!(
        dropped, 0,
        "producer must not drop frames under free-space pressure"
    );
    Ok(())
}

#[test]
fn oversized_uncapped_mix_truncation_drops_the_collect_chime_tone() -> Result<(), AudioError> {
    use crate::ring::SampleRing;

    let (mut world, sfx) = streaming_music_and_chime_world("truncation_repro")?;
    let capacity = 1_024usize;
    let handoff = SampleRing::new(capacity);
    handoff.push(&vec![0.01f32; (capacity - 64) * OUTPUT_CHANNELS]);
    let free = capacity
        .saturating_sub(handoff.pending_frames())
        .saturating_sub(1);
    assert!(
        free < 800,
        "fixture must leave less free space than one game-frame mix"
    );

    // Schedule the one-shot past the free-space window so a truncated push
    // keeps only music lead-in and discards the chime — the device-lane miss.
    let start = world.mixer_sample() + free as u64 + 64;
    world.play_scheduled(sfx, true, start);
    let oversized = 8_000usize;
    let mixed = world.mix(oversized);
    let push_samples = free * OUTPUT_CHANNELS;
    let report = handoff.push(&mixed[..push_samples]);
    assert_eq!(report.accepted_frames, free as u64);

    let mut captured = Vec::new();
    let mut out = vec![0.0f32; 256 * OUTPUT_CHANNELS];
    while handoff.pending_frames() > 0 {
        let frames = handoff.fill(&mut out);
        for index in 0..frames {
            let left = out[index * OUTPUT_CHANNELS];
            let right = out[index * OUTPUT_CHANNELS + 1];
            captured.push((left + right) * 0.5);
        }
    }
    let peak = goertzel_875_peak(&captured, 48_000.0);
    assert!(
        peak <= 0.004,
        "truncating an oversized mix must drop the authored chime tone (repro of the device-lane miss): peak {peak}"
    );
    Ok(())
}

#[test]
fn storage_music_rejects_unseekable_and_truncated_artifacts() -> Result<(), AudioError> {
    let bytes = storage_music_artifact(1_000, 2, 44_100);

    let truncated = write_storage_artifact("truncated.uaud", &bytes[..bytes.len() - 64])?;
    let truncated_result = MusicStream::from_storage(Box::new(open_storage_artifact(&truncated)?));
    assert!(
        matches!(truncated_result, Err(AudioError::UnsupportedFormat(_))),
        "a truncated artifact must be rejected"
    );

    let header_only = write_storage_artifact("header_only.uaud", &bytes[..8])?;
    let header_result = MusicStream::from_storage(Box::new(open_storage_artifact(&header_only)?));
    assert!(
        matches!(header_result, Err(AudioError::UnsupportedFormat(_))),
        "a truncated header must be rejected"
    );

    let unseekable_result = MusicStream::from_storage(Box::new(UnseekableReader {
        bytes: bytes.clone(),
        position: 0,
    }));
    assert!(
        matches!(unseekable_result, Err(AudioError::UnsupportedFormat(_))),
        "a reader that cannot seek must be rejected"
    );

    let mut corrupt = bytes.clone();
    corrupt[0] = b'X';
    let corrupt_result = MusicStream::from_storage(Box::new(std::io::Cursor::new(corrupt)));
    assert!(
        matches!(corrupt_result, Err(AudioError::UnsupportedFormat(_))),
        "a corrupt artifact must be rejected"
    );
    Ok(())
}

/// A reader that serves the artifact up to a byte budget and fails every
/// read past it: the storage stream must stop instead of spinning.
struct BudgetedReader {
    bytes: Vec<u8>,
    position: usize,
    limit: usize,
}

impl std::io::Read for BudgetedReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.position >= self.limit {
            return Err(std::io::Error::other("storage read failed"));
        }
        let available = (self.limit - self.position)
            .min(self.bytes.len().saturating_sub(self.position))
            .min(buf.len());
        buf[..available].copy_from_slice(&self.bytes[self.position..self.position + available]);
        self.position += available;
        Ok(available)
    }
}

impl std::io::Seek for BudgetedReader {
    fn seek(&mut self, position: std::io::SeekFrom) -> std::io::Result<u64> {
        let target = match position {
            std::io::SeekFrom::Start(offset) => i64::try_from(offset).unwrap_or(i64::MAX),
            std::io::SeekFrom::End(offset) => self.bytes.len() as i64 + offset,
            std::io::SeekFrom::Current(offset) => self.position as i64 + offset,
        };
        if target < 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "negative seek",
            ));
        }
        self.position = target as usize;
        Ok(self.position as u64)
    }
}

/// Drains a stream on a worker thread: a stream that spins on a failed
/// read fails the test through the timeout instead of hanging the suite.
fn drain_until_end(stream: MusicStream, limit: usize) -> (usize, Option<AudioError>) {
    let mut stream = stream;
    let mut frames = 0usize;
    while frames < limit {
        if stream.next_frame(false).is_none() {
            break;
        }
        frames += 1;
    }
    (frames, stream.failure())
}

#[test]
fn a_storage_read_failure_after_the_header_stops_the_stream() -> Result<(), AudioError> {
    let bytes = storage_music_artifact(8_192, 2, 44_100);
    let stream = MusicStream::from_storage(Box::new(BudgetedReader {
        bytes,
        position: 0,
        // The header is all the reader serves: the first payload read fails.
        limit: 20,
    }))?;
    let (sender, receiver) = std::sync::mpsc::channel();
    let _worker = std::thread::spawn(move || {
        let _ = sender.send(drain_until_end(stream, 100_000));
    });
    let Ok((frames, failure)) = receiver.recv_timeout(std::time::Duration::from_secs(10)) else {
        return Err(AudioError::Io(
            "the stream must stop instead of spinning on a failed read".into(),
        ));
    };
    assert_eq!(frames, 0, "a failed read must deliver no frames");
    assert!(
        matches!(failure, Some(AudioError::Io(_))),
        "the read failure must surface as an io error"
    );
    Ok(())
}

#[test]
fn a_storage_read_failure_after_one_window_stops_the_stream() -> Result<(), AudioError> {
    let bytes = storage_music_artifact(8_192, 2, 44_100);
    // The header plus one refill window of stereo frames is served; the
    // read after it fails.
    let window_bytes = crate::stream::MUSIC_RING_CAPACITY_FRAMES / 2 * 2 * 2;
    let stream = MusicStream::from_storage(Box::new(BudgetedReader {
        bytes: bytes.clone(),
        position: 0,
        limit: 20 + window_bytes,
    }))?;
    let retained = stream.retained_bytes();
    let healthy = MusicStream::from_storage(Box::new(std::io::Cursor::new(bytes)))?;
    assert_eq!(
        retained,
        healthy.retained_bytes(),
        "a failed read must not change the residency"
    );
    let (sender, receiver) = std::sync::mpsc::channel();
    let _worker = std::thread::spawn(move || {
        let _ = sender.send(drain_until_end(stream, 100_000));
    });
    let Ok((frames, failure)) = receiver.recv_timeout(std::time::Duration::from_secs(10)) else {
        return Err(AudioError::Io(
            "the stream must stop instead of spinning on a failed read".into(),
        ));
    };
    assert_eq!(
        frames,
        crate::stream::MUSIC_RING_CAPACITY_FRAMES / 2,
        "the window read before the failure must be delivered"
    );
    assert!(
        matches!(failure, Some(AudioError::Io(_))),
        "the read failure must surface as an io error"
    );
    Ok(())
}

#[test]
fn music_pitch_scales_the_delivered_frames() -> Result<(), AudioError> {
    let frames = 64usize;
    let bytes = storage_music_artifact(frames, 2, 44_100);
    let path = write_storage_artifact("pitch.uaud", &bytes)?;
    for (pitch, expected) in [(0.5f32, frames * 2), (1.0, frames), (2.0, frames / 2)] {
        for storage in [false, true] {
            let mut world = AudioWorld::new();
            world.set_device_sample_rate(44_100);
            let stream_id = if storage {
                world.load_music_storage(Box::new(open_storage_artifact(&path)?))?
            } else {
                world.load_music_bytes(&bytes)?
            };
            let entity = EntityId::new(91);
            world.ensure_source(entity);
            world.set_source_music(entity, Some(stream_id));
            world.set_source_group(entity, AudioMixerGroup::Music);
            world.set_pitch(entity, pitch);
            world.play(entity, false);
            world.mix(expected + 32);
            let delivered = world
                .music_stream(stream_id)
                .map_or(0, MusicStream::delivered_frames);
            assert_eq!(
                delivered, expected,
                "delivered frames at pitch {pitch} (storage: {storage})"
            );
            assert_eq!(
                world.source_state(entity),
                AudioSourceState::Completed,
                "the music source must finish at pitch {pitch}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_mid_playback_pitch_change_keeps_the_source_position() -> Result<(), AudioError> {
    let frames = 64usize;
    let bytes = storage_music_artifact(frames, 2, 44_100);
    let mut world = AudioWorld::new();
    world.set_device_sample_rate(44_100);
    let stream_id = world.load_music_bytes(&bytes)?;
    let entity = EntityId::new(93);
    world.ensure_source(entity);
    world.set_source_music(entity, Some(stream_id));
    world.set_source_group(entity, AudioMixerGroup::Music);
    world.play(entity, false);
    world.mix(16);
    let before = world
        .music_stream(stream_id)
        .map_or(0.0, MusicStream::source_position_frames);
    world.set_pitch(entity, 2.0);
    world.mix(1);
    let after = world
        .music_stream(stream_id)
        .map_or(0.0, MusicStream::source_position_frames);
    assert!(
        (after - before - 2.0).abs() < 1e-6,
        "the doubled pitch must advance two source frames: {after} vs {before}"
    );
    Ok(())
}

#[test]
fn music_pitch_keeps_the_loop_seam_sample_accurate() -> Result<(), AudioError> {
    let frames = 64usize;
    let bytes = storage_music_artifact(frames, 2, 44_100);
    let render = |pitch: f32| -> Result<Vec<f32>, AudioError> {
        let mut world = AudioWorld::new();
        world.set_device_sample_rate(44_100);
        let stream_id = world.load_music_bytes(&bytes)?;
        let entity = EntityId::new(92);
        world.ensure_source(entity);
        world.set_source_music(entity, Some(stream_id));
        world.set_source_group(entity, AudioMixerGroup::Music);
        world.set_pitch(entity, pitch);
        world.set_looping(entity, true);
        world.play(entity, false);
        Ok(world.mix(frames * 3))
    };
    let plain = render(1.0)?;
    let fast = render(2.0)?;
    let slow = render(0.5)?;
    // The doubled pitch reads every second source frame.
    for frame in 0..fast.len() / OUTPUT_CHANNELS / 2 {
        let want = plain[frame * 2 * OUTPUT_CHANNELS];
        let got = fast[frame * OUTPUT_CHANNELS];
        assert!(
            (got - want).abs() < 1e-6,
            "doubled frame {frame}: {got} vs {want}"
        );
    }
    // The halved pitch reads each source frame twice and interpolates
    // between the neighbours, except at the seam: the last source frame
    // is delivered as it is, never blended into the next pass.
    for frame in 0..slow.len() / OUTPUT_CHANNELS / 2 {
        let first = plain[frame * OUTPUT_CHANNELS];
        let second = plain[(frame + 1) * OUTPUT_CHANNELS];
        let got = slow[frame * 2 * OUTPUT_CHANNELS];
        let mid = slow[(frame * 2 + 1) * OUTPUT_CHANNELS];
        assert!(
            (got - first).abs() < 1e-6,
            "halved frame {frame}: {got} vs {first}"
        );
        if frame + 1 == frames {
            assert!(
                (mid - first).abs() < 1e-6,
                "the seam must not interpolate: {mid} vs {first}"
            );
        } else {
            let expected_mid = (first + second) / 2.0;
            assert!(
                (mid - expected_mid).abs() < 1e-6,
                "halved frame {frame} mid: {mid} vs {expected_mid}"
            );
        }
    }
    Ok(())
}

#[cfg(feature = "device")]
#[test]
fn looping_music_reaches_the_device_capture_without_a_seam_gap() -> Result<(), AudioError> {
    use crate::output::{arm_capture, FrameHandoff};
    // Serializes with the DeviceOutput-start test: both touch the global
    // ARMED_CAPTURE slot, which races under parallel test threads.
    let _capture_guard = crate::output::CAPTURE_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/marble-rush/Assets/Audio/MusicLoop.wav");
    let bytes = std::fs::read(&path).map_err(|err| AudioError::Io(err.to_string()))?;
    let clip = parse_wav(&bytes)?;
    let frame_count = clip.frame_count();
    let expected = clip.samples.clone();

    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(clip);
    let entity = EntityId::new(72);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.set_source_group(entity, AudioMixerGroup::Music);
    world.set_looping(entity, true);
    world.play(entity, false);

    let handoff = FrameHandoff::new(1 << 20);
    let capture = arm_capture(3);
    handoff.enable_capture(capture.clone(), 44100);
    let mut total = 0usize;
    for chunk in [44100usize, 512, 44100] {
        let mut mixed = vec![0.0f32; chunk * OUTPUT_CHANNELS];
        world.mix_into(&mut mixed);
        let report = handoff.push(&mixed);
        assert_eq!(report.dropped_frames, 0);
        let mut drained = vec![0.0f32; chunk * OUTPUT_CHANNELS];
        assert_eq!(handoff.fill(&mut drained), chunk);
        total += chunk;
    }
    assert!(total > frame_count && total < frame_count * 2);
    assert_eq!(capture.sample_rate(), 44100);

    let captured = capture.mono_samples();
    assert_eq!(captured.len(), total);
    for (frame, actual) in captured.iter().enumerate() {
        let expected_frame = frame % frame_count;
        let wanted = (expected[expected_frame * 2] + expected[expected_frame * 2 + 1]) * 0.5;
        assert!(
            (actual - wanted).abs() < 1e-6,
            "captured frame {frame}: actual {actual} wanted {wanted}"
        );
    }
    assert!(captured.iter().any(|sample| sample.abs() > 0.1));
    assert_eq!(world.source_state(entity), AudioSourceState::Playing);
    Ok(())
}

#[test]
fn a_clip_registered_before_the_device_rate_resamples_when_the_device_arrives() {
    // A one-shot SFX clip loaded at scene load (8 kHz), before the output
    // device exists (48 kHz). The world must re-render the stored clip at the
    // device rate once the caller reports it, so the one-shot spans its true
    // duration instead of playing 6x fast.
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 8,
        samples: vec![0.5, 0.25, 0.125, 0.0625],
        duration: 0.5,
    });
    let entity = EntityId::new(80);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.set_source_group(entity, AudioMixerGroup::Sfx);
    world.play(entity, true);

    world.set_device_sample_rate(48);

    let stored = world.clip(clip_id);
    assert_eq!(
        stored.map(|clip| clip.sample_rate),
        Some(48),
        "the stored clip follows the device rate"
    );

    let mixed = world.mix(8);
    assert!((mixed[0] - 0.5).abs() < 1e-6, "first sample {}", mixed[0]);
    // Output frame 1 (interleaved pair) holds resampled clip frame 1 = 0.4583;
    // the 6x-fast un-resampled sequence would already be at 0.25 here.
    assert!(
        (mixed[2] - 0.458_333).abs() < 1e-3,
        "frame 1 {} must follow the resampled ramp",
        mixed[2]
    );
    for _ in 0..3 {
        world.mix(8);
        if world.source_state(entity) == AudioSourceState::Completed {
            break;
        }
    }
    assert_eq!(
        world.source_state(entity),
        AudioSourceState::Completed,
        "the resampled one-shot completes after its true 24 output frames"
    );
}

#[test]
fn a_clip_keeps_the_rate_of_its_asset_when_the_device_rate_resamples_it() {
    // The world renders every clip at the output rate, so a clip imported at
    // another rate is re-rendered once the device declares its rate. The
    // clip itself still belongs to its asset and reports the imported rate.
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 8,
        samples: vec![0.5, 0.25],
        duration: 0.25,
    });
    assert_eq!(world.clip_asset_rate(clip_id), Some(8));

    world.set_device_sample_rate(48);
    assert_eq!(
        world.clip(clip_id).map(|clip| clip.sample_rate),
        Some(48),
        "the stored clip follows the device rate"
    );
    assert_eq!(
        world.clip_asset_rate(clip_id),
        Some(8),
        "the clip keeps the rate of its asset"
    );
}

// Single-clock contract (U-1): the rendering path that advances `mixer_sample`
// is the only transport clock. `dsp_time` follows emitted samples; a source's
// audible progress must be identical whether the same total output budget
// arrives in one mix call or many, regardless of `timeScale` or the caller's
// frame partition.
#[test]
fn mix_is_the_only_transport_clock_across_frame_partitions_and_time_scales() {
    let mut reference = AudioWorld::new();
    let reference_clip = reference.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: (0..100)
            .map(|index| ((index % 37) as f32 + 1.0) / 64.0)
            .collect(),
        duration: 1.0,
    });
    let reference_source = EntityId::new(1);
    reference.ensure_source(reference_source);
    reference.set_source_clip(reference_source, Some(reference_clip));
    reference.play(reference_source, false);
    let mut emitted = reference.mix(400);
    assert_eq!(
        reference.source_state(reference_source),
        AudioSourceState::Completed,
        "the reference run completes inside its sample budget"
    );

    for (label, block, ticks, scale, applied) in [
        ("whole-run single mix", 400usize, 0usize, 4.0, 0.0),
        ("per-frame blocks", 25, 16, 4.0, 0.0),
        ("odd blocks", 61, 1, 3.0, 0.0),
        ("per-frame time-scaled", 25, 16, 0.0, 1.0),
        ("odd blocks time-scaled", 61, 1, 0.0, 1.0),
    ] {
        let mut world = AudioWorld::new();
        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: 100,
            samples: (0..100)
                .map(|index| ((index % 37) as f32 + 1.0) / 64.0)
                .collect(),
            duration: 1.0,
        });
        let entity = EntityId::new(7);
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
        world.play(entity, false);
        let mut actual = Vec::new();
        let mut remaining = 400;
        let mut tick = 0usize;
        while remaining > 0 {
            let take = block.min(remaining);
            if tick < ticks {
                world.tick(0.016, scale);
            }
            if applied > 0.0 {
                world.tick(take as f64 / 100.0, scale);
            }
            actual.extend(world.mix(take));
            remaining -= take;
            tick += 1;
        }
        assert_eq!(
            actual, emitted,
            "{label}: emitted samples must be float-exact across partitions"
        );
        assert_eq!(
            world.source_state(entity),
            AudioSourceState::Completed,
            "{label}: completion happens only through the mix path"
        );
        emitted = actual;
    }
}

#[test]
fn scheduled_playback_and_completion_track_the_output_sample_clock_only() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 50,
        samples: vec![0.75],
        duration: 0.02,
    });
    let entity = EntityId::new(3);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.set_device_sample_rate(50);
    world.play_delayed(entity, false, 0.0);
    for _ in 0..3 {
        world.tick(1.0, 1.0);
    }
    assert_eq!(
        world.source_state(entity),
        AudioSourceState::Scheduled,
        "frame ticks alone must not start or advance a scheduled source"
    );
    assert!((world.source_time(entity) - 0.0).abs() < 1e-9);
    let first = world.mix(1);
    assert_eq!(
        first,
        vec![0.75, 0.75],
        "the scheduled frame renders on time"
    );
    // A one-frame clip spends its only frame in that render; the completion
    // transition follows immediately, not a block later.
    assert_eq!(
        world.source_state(entity),
        AudioSourceState::Completed,
        "completion occurs right after the final emitted frame"
    );
    assert!((world.source_time(entity) - 0.02).abs() < 1e-9);
    let block = world.mix(1);
    assert_eq!(block, vec![0.0, 0.0], "the spent clip renders silence");
    assert!((world.dsp_time() - 0.04).abs() < 1e-9);
}

#[test]
fn tick_and_dsp_time_stay_independent_of_time_scale_and_frame_partition() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.25; 100],
        duration: 1.0,
    });
    let entity = EntityId::new(9);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.play(entity, false);
    world.set_device_sample_rate(100);

    let dsp_before = world.dsp_time();
    world.tick(0.5, 3.0);
    assert!(
        (world.dsp_time() - dsp_before).abs() < 1e-9,
        "tick must not move the output-sample clock"
    );
    assert!(
        (world.source_time(entity) - 0.0).abs() < 1e-9,
        "tick must not advance a playing source"
    );

    for _ in 0..4 {
        world.mix(25);
    }
    assert!((world.dsp_time() - 1.0).abs() < 1e-9);
    assert!(
        (world.source_time(entity) - 1.0).abs() < 1e-9,
        "the mix path advances the source to the end of its budget"
    );
    assert_eq!(world.source_state(entity), AudioSourceState::Completed);

    let mut partitioned = AudioWorld::new();
    let other_clip = partitioned.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.25; 100],
        duration: 1.0,
    });
    let other = EntityId::new(9);
    partitioned.ensure_source(other);
    partitioned.set_source_clip(other, Some(other_clip));
    partitioned.play(other, false);
    partitioned.set_device_sample_rate(100);
    partitioned.tick(7.0, 9.0);
    partitioned.mix(60);
    partitioned.tick(3.0, 0.0);
    partitioned.mix(15);
    partitioned.tick(2.0, 5.0);
    partitioned.mix(5);
    partitioned.mix(20);
    assert!(
        (partitioned.source_time(other) - 1.0).abs() < 1e-9,
        "dspTime follows emitted samples, not the tick partition"
    );
    assert_eq!(partitioned.source_state(other), AudioSourceState::Completed);
    assert!((partitioned.dsp_time() - 1.0).abs() < 1e-9);
}

#[test]
fn gameplay_pause_freezes_transport_and_pause_exempt_groups_render_in_mix() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.5; 100],
        duration: 1.0,
    });
    let sfx = EntityId::new(30);
    let menu = EntityId::new(32);
    for entity in [sfx, menu] {
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
    }
    world.set_source_group(menu, AudioMixerGroup::Menu);
    world.play(sfx, false);
    world.play(menu, false);
    world.set_gameplay_paused(true);

    world.tick(0.25, 1.0);
    assert!((world.source_time(sfx) - 0.0).abs() < 1e-9);
    assert!((world.source_time(menu) - 0.0).abs() < 1e-9);
    world.mix(25);
    assert!(
        (world.source_time(sfx) - 0.0).abs() < 1e-9,
        "paused gameplay must not advance the SFX cursor"
    );
    assert!(
        (world.source_time(menu) - 0.25).abs() < 1e-9,
        "pause-exempt groups keep rendering through the mix path"
    );
    assert_eq!(world.source_state(menu), AudioSourceState::Playing);
    world.set_gameplay_paused(false);
    world.mix(25);
    assert!((world.source_time(sfx) - 0.25).abs() < 1e-9);
}

#[test]
fn gameplay_paused_reports_reason_nine() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.5; 100],
        duration: 1.0,
    });
    let sfx = EntityId::new(40);
    world.ensure_source(sfx);
    world.set_source_clip(sfx, Some(clip_id));
    world.play(sfx, false);

    assert_eq!(
        world.inaudible_reason(sfx),
        None,
        "an audible source reports no silence reason"
    );
    world.set_gameplay_paused(true);
    assert_eq!(
        world.inaudible_reason(sfx),
        Some(SilenceReason::GameplayPaused),
        "a gameplay-paused source reports the GameplayPaused reason"
    );
    assert_eq!(
        world.inaudible_reason(sfx).map(|reason| reason.as_i32()),
        Some(9),
        "GameplayPaused is reason code 9 in the published table"
    );
}

#[test]
fn pause_exempt_group_stays_audible_while_gameplay_paused() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.5; 100],
        duration: 1.0,
    });
    let menu = EntityId::new(41);
    world.ensure_source(menu);
    world.set_source_clip(menu, Some(clip_id));
    world.set_source_group(menu, AudioMixerGroup::Menu);
    world.play(menu, false);

    assert!(
        world.mixer().is_pause_exempt(world.resolved_group(menu)),
        "the Menu group is the pause-exempt group"
    );
    world.set_gameplay_paused(true);
    assert_eq!(
        world.inaudible_reason(menu),
        None,
        "a pause-exempt group member stays audible while gameplay is paused"
    );
}

#[test]
fn unpausing_restores_reason_none() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.5; 100],
        duration: 1.0,
    });
    let sfx = EntityId::new(42);
    world.ensure_source(sfx);
    world.set_source_clip(sfx, Some(clip_id));
    world.play(sfx, false);

    world.set_gameplay_paused(true);
    assert_eq!(
        world.inaudible_reason(sfx),
        Some(SilenceReason::GameplayPaused)
    );
    world.set_gameplay_paused(false);
    assert_eq!(
        world.inaudible_reason(sfx),
        None,
        "clearing the gameplay pause restores the source to audible"
    );
}

#[test]
fn inaudible_playing_sources_still_track_the_output_sample_clock() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.5; 100],
        duration: 1.0,
    });
    let entity = EntityId::new(11);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.set_volume(entity, 0.0);
    world.play(entity, false);
    world.set_device_sample_rate(100);

    for _ in 0..10 {
        world.mix(10);
    }
    assert!(
        (world.source_time(entity) - 1.0).abs() < 1e-9,
        "silent-but-playing voices still advance on the sample clock"
    );
    assert_eq!(world.source_state(entity), AudioSourceState::Completed);
    assert!((world.dsp_time() - 1.0).abs() < 1e-9);
}

#[test]
fn application_pause_freezes_transport_until_resumed() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.5; 100],
        duration: 1.0,
    });
    let entity = EntityId::new(12);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.play(entity, false);
    world.set_device_sample_rate(100);

    world.set_application_paused(true);
    world.mix(25);
    assert!((world.source_time(entity) - 0.0).abs() < 1e-9);
    assert!((world.dsp_time() - 0.0).abs() < 1e-9);
    world.set_application_paused(false);
    world.mix(25);
    assert!((world.source_time(entity) - 0.25).abs() < 1e-9);
    assert!((world.dsp_time() - 0.25).abs() < 1e-9);
}

#[test]
fn virtualized_voices_advance_on_the_output_sample_clock_and_promote_in_place() {
    let mut world = AudioWorld::new();
    world.set_max_real_voices(1);
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 100,
        samples: vec![0.9; 100],
        duration: 1.0,
    });
    let heard = EntityId::new(21);
    let hidden = EntityId::new(22);
    for entity in [heard, hidden] {
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
    }
    world.set_priority(heard, 0);
    world.set_priority(hidden, 255);
    world.play(heard, false);
    world.play(hidden, false);
    assert_eq!(world.source_state(hidden), AudioSourceState::Virtualized);
    world.set_device_sample_rate(100);

    for _ in 0..5 {
        world.mix(10);
    }
    assert!(
        (world.source_time(heard) - 0.5).abs() < 1e-9,
        "the audible voice renders its budget"
    );
    assert!(
        (world.source_time(hidden) - 0.5).abs() < 1e-9,
        "the virtualized voice tracks the same output-sample clock without rendering PCM"
    );
    assert_eq!(world.source_state(hidden), AudioSourceState::Virtualized);
    assert_eq!(
        world.inaudible_reason(hidden),
        Some(SilenceReason::Virtualized)
    );

    world.stop(heard);
    assert_eq!(world.source_state(hidden), AudioSourceState::Playing);
    let resumed = world.mix(10);
    assert_eq!(
        resumed[0], 0.9,
        "promotion resumes from the sample-clock position, not from zero"
    );
}

#[test]
fn looping_sources_wrap_without_sample_loss_under_the_single_clock() {
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: 4,
        samples: vec![0.25, 0.5, 0.75, 1.0],
        duration: 1.0,
    });
    let entity = EntityId::new(13);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.set_looping(entity, true);
    world.play(entity, false);

    let mut wrapped = Vec::new();
    for _ in 0..4 {
        wrapped.extend(world.mix(4));
    }
    let expected: Vec<f32> = std::iter::repeat_n([0.25, 0.5, 0.75, 1.0], 4)
        .flatten()
        .collect();
    for (frame, want) in expected.iter().enumerate() {
        assert!(
            (wrapped[frame * 2] - want).abs() < 1e-6,
            "left frame {frame}"
        );
        assert!(
            (wrapped[frame * 2 + 1] - want).abs() < 1e-6,
            "right frame {frame}"
        );
    }
    assert!(
        (world.source_time(entity) - 0.0).abs() < 1e-9,
        "four exact wraps leave the cursor back at the loop point"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn streamed_music_tracks_the_output_sample_clock_across_partitions() -> Result<(), AudioError> {
    let (channels, reference) = reference_ogg_samples()?;
    assert_eq!(channels, 1);
    let total_frames = reference.len();

    let mut single = AudioWorld::new();
    let stream_a = single.load_music_bytes(OGG_FIXTURE)?;
    let source_a = EntityId::new(1);
    single.ensure_source(source_a);
    single.set_source_music(source_a, Some(stream_a));
    single.set_source_group(source_a, AudioMixerGroup::Music);
    single.play(source_a, false);
    let whole = single.mix(total_frames);

    let mut partitioned = AudioWorld::new();
    let stream_b = partitioned.load_music_bytes(OGG_FIXTURE)?;
    let source_b = EntityId::new(1);
    partitioned.ensure_source(source_b);
    partitioned.set_source_music(source_b, Some(stream_b));
    partitioned.set_source_group(source_b, AudioMixerGroup::Music);
    partitioned.play(source_b, false);
    let mut pieces = Vec::new();
    let mut done = 0usize;
    while done < total_frames {
        let take = 137.min(total_frames - done);
        partitioned.tick(0.007, 2.0);
        pieces.extend(partitioned.mix(take));
        done += take;
    }
    assert_eq!(pieces, whole, "streaming must be partition-exact");
    let stream_rate = partitioned
        .music_stream(stream_b)
        .map(|stream| stream.sample_rate())
        .unwrap_or(48_000);
    let stream_seconds = f64::from(total_frames as u32) / f64::from(stream_rate);
    assert!((partitioned.source_time(source_b) - stream_seconds).abs() < 1e-6);
    Ok(())
}

#[test]
fn play_clip_at_point_emits_energy_spatially_and_removes_temp_voice() {
    let mut world = AudioWorld::new();
    world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let frames = 32usize;
    let clip_id = world.register_clip(AudioClip::new(1, 44100, vec![1.0; frames]));

    let near = EntityId::new(501);
    assert!(world.play_clip_at_point(near, clip_id, [0.0, 0.0, 1.0], 1.0));
    assert!(world.source(near).is_some());
    let near_mix = world.mix(frames / 2);
    let near_peak = near_mix
        .iter()
        .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    assert!(
        near_peak > 0.1,
        "near PlayClipAtPoint must put energy in the mix, peak={near_peak}"
    );

    let mut far_world = AudioWorld::new();
    far_world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let far_clip = far_world.register_clip(AudioClip::new(1, 44100, vec![1.0; frames]));
    let far = EntityId::new(502);
    assert!(far_world.play_clip_at_point(far, far_clip, [0.0, 0.0, 40.0], 1.0));
    far_world.set_min_distance(far, 1.0);
    far_world.set_max_distance(far, 50.0);
    let far_mix = far_world.mix(frames / 2);
    let far_peak = far_mix
        .iter()
        .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    assert!(
        far_peak < near_peak * 0.5,
        "farther PlayClipAtPoint must attenuate vs near: near={near_peak} far={far_peak}"
    );

    let mut left_world = AudioWorld::new();
    left_world.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let left_clip = left_world.register_clip(AudioClip::new(1, 44100, vec![1.0; frames]));
    let left = EntityId::new(503);
    assert!(left_world.play_clip_at_point(left, left_clip, [-5.0, 0.0, 0.0], 1.0));
    let left_mix = left_world.mix(8);
    let left_l: f32 = left_mix.iter().step_by(2).map(|s| s.abs()).sum();
    let left_r: f32 = left_mix.iter().skip(1).step_by(2).map(|s| s.abs()).sum();
    assert!(
        left_l > left_r,
        "left PlayClipAtPoint must pan left: L={left_l} R={left_r}"
    );

    let mut done = AudioWorld::new();
    done.set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let done_clip = done.register_clip(AudioClip::new(1, 44100, vec![1.0; frames]));
    let temp = EntityId::new(504);
    assert!(done.play_clip_at_point(temp, done_clip, [0.0, 0.0, 1.0], 1.0));
    assert!(done.source(temp).is_some());
    done.mix(frames + 1);
    assert!(
        done.source(temp).is_none(),
        "temporary PlayClipAtPoint voice must be removed after the clip ends"
    );

    assert!(!done.play_clip_at_point(EntityId::new(505), 0, [0.0, 0.0, 0.0], 1.0));
    assert!(done.source(EntityId::new(505)).is_none());
}
