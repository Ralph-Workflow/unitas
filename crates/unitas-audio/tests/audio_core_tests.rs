use unitas_audio::mixer::{MixEffectChain, MixGraph, MixGraphDesc, MixGroupDesc};
use unitas_audio::{AudioClip, AudioError, AudioMixerGroup, AudioWorld};
use unitas_core::EntityId;

const OGG_FIXTURE: &[u8] = include_bytes!("fixtures/sine_mono.ogg");

fn reference_ogg_samples() -> Result<Vec<i16>, AudioError> {
    let clip = unitas_asset::audio_import::decode_ogg_vorbis(OGG_FIXTURE)
        .map_err(|err| AudioError::UnsupportedFormat(err.to_string()))?;
    Ok(clip.samples)
}

#[test]
fn the_music_loop_repeats_without_a_gap_at_the_seam() -> Result<(), AudioError> {
    let reference = reference_ogg_samples()?;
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
        assert_eq!(
            mixed[frame * 2],
            expected,
            "left sample at frame {frame} carries a loop seam"
        );
        assert_eq!(
            mixed[frame * 2 + 1],
            expected,
            "right sample at frame {frame} carries a loop seam"
        );
    }
    Ok(())
}

#[test]
fn a_clip_loaded_after_the_device_rate_is_resampled_to_it() -> Result<(), AudioError> {
    let mut world = AudioWorld::new();
    world.set_device_sample_rate(44100);
    let clip_id = world.register_clip(AudioClip::new(
        1,
        22050,
        (0..22050)
            .map(|index| (index % 100) as f32 / 100.0)
            .collect(),
    ));
    let clip = world
        .clip(clip_id)
        .ok_or_else(|| AudioError::Io("clip not registered".to_string()))?;
    assert_eq!(clip.sample_rate, 44100);
    assert_eq!(clip.frame_count(), 44100);
    assert!((clip.duration - 1.0).abs() < 1e-6);
    Ok(())
}

#[test]
fn a_clip_loaded_before_the_device_rate_is_resampled_when_the_rate_lands() -> Result<(), AudioError>
{
    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(AudioClip::new(1, 22050, vec![0.5; 22050]));
    assert_eq!(
        world.clip(clip_id).map(|clip| clip.sample_rate),
        Some(22050)
    );
    world.set_device_sample_rate(44100);
    let clip = world
        .clip(clip_id)
        .ok_or_else(|| AudioError::Io("clip not registered".to_string()))?;
    assert_eq!(clip.sample_rate, 44100);
    assert_eq!(clip.frame_count(), 44100);
    assert!((clip.duration - 1.0).abs() < 1e-6);
    Ok(())
}

#[test]
fn a_delayed_source_starts_after_the_delay_in_mixer_frames() {
    let mut world = AudioWorld::new();
    world.set_device_sample_rate(8);
    let clip_id = world.register_clip(AudioClip::new(1, 8, vec![1.0; 8]));
    let entity = EntityId::new(2);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));

    world.mix(2);
    world.play_delayed(entity, false, 0.5);

    let mixed = world.mix(6);
    for frame in 0..4 {
        assert_eq!(
            mixed[frame * 2],
            0.0,
            "frame {frame} played before the delay"
        );
    }
    for frame in 4..6 {
        assert_eq!(mixed[frame * 2], 1.0, "frame {frame} stayed silent");
    }
}

#[test]
fn the_dsp_clock_follows_the_mixer_sample_counter() {
    let mut world = AudioWorld::new();
    world.set_device_sample_rate(8);
    assert_eq!(world.dsp_time(), 0.0);
    world.mix(16);
    assert_eq!(world.mixer_sample(), 16);
    assert!((world.dsp_time() - 2.0).abs() < 1e-9);
}

fn sfx_lowpass_graph() -> MixGraph {
    MixGraph::from_desc(MixGraphDesc {
        groups: vec![
            MixGroupDesc {
                name: "Master".to_string(),
                parent: None,
                volume: 1.0,
                pitch: 1.0,
                lowpass_cutoff_hz: None,
                effects: MixEffectChain::default(),
            },
            MixGroupDesc {
                name: "Sfx".to_string(),
                parent: Some("Master".to_string()),
                volume: 1.0,
                pitch: 1.0,
                lowpass_cutoff_hz: Some(800.0),
                effects: MixEffectChain::default(),
            },
            MixGroupDesc {
                name: "Music".to_string(),
                parent: Some("Master".to_string()),
                volume: 1.0,
                pitch: 1.0,
                lowpass_cutoff_hz: None,
                effects: MixEffectChain::default(),
            },
            MixGroupDesc {
                name: "Menu".to_string(),
                parent: Some("Master".to_string()),
                volume: 1.0,
                pitch: 1.0,
                lowpass_cutoff_hz: None,
                effects: MixEffectChain::default(),
            },
        ],
        snapshots: vec![],
        exposed: vec![],
    })
    .unwrap_or_else(|_| MixGraph::default_graph())
}

fn world_with_sfx_lowpass_tone() -> (AudioWorld, EntityId) {
    let mut world = AudioWorld::new();
    world.set_device_sample_rate(8);
    world.set_mixer(sfx_lowpass_graph());
    let clip_id = world.register_clip(AudioClip::new(
        1,
        8,
        vec![0.25, 0.5, 0.75, 1.0, 0.25, 0.5, 0.75, 1.0],
    ));
    let entity = EntityId::new(3);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.set_source_group(entity, AudioMixerGroup::Sfx);
    world.play(entity, false);
    (world, entity)
}

#[test]
fn mixing_into_a_caller_buffer_matches_the_allocating_mix() {
    let mut allocating = AudioWorld::new();
    let clip_id = allocating.register_clip(AudioClip::new(1, 4, vec![0.25, 0.5, 0.75, 1.0]));
    let entity = EntityId::new(3);
    allocating.ensure_source(entity);
    allocating.set_source_clip(entity, Some(clip_id));
    allocating.play(entity, false);
    let expected = allocating.mix(8);

    let mut buffer = vec![9.0f32; 16];
    let mut writing = AudioWorld::new();
    let clip_id = writing.register_clip(AudioClip::new(1, 4, vec![0.25, 0.5, 0.75, 1.0]));
    let entity = EntityId::new(3);
    writing.ensure_source(entity);
    writing.set_source_clip(entity, Some(clip_id));
    writing.play(entity, false);
    writing.mix_into(&mut buffer);

    assert_eq!(buffer, expected);

    let (mut allocating, _) = world_with_sfx_lowpass_tone();
    let expected = allocating.mix(8);

    let mut buffer = vec![9.0f32; 16];
    let (mut writing, _) = world_with_sfx_lowpass_tone();
    writing.mix_into(&mut buffer);
    assert_eq!(buffer, expected);
}

#[test]
fn the_reused_scratch_mix_matches_the_reference_mix_sample_for_sample() {
    let (mut reference, _) = world_with_sfx_lowpass_tone();
    let (mut writing, _) = world_with_sfx_lowpass_tone();

    let mut buffer = vec![0.0f32; 16];
    writing.mix_into(&mut buffer);
    assert_eq!(buffer, reference.mix(8));

    writing.mix_into(&mut buffer);
    assert_eq!(buffer, reference.mix(8));

    let mut short = vec![9.0f32; 8];
    writing.mix_into(&mut short);
    assert_eq!(short, reference.mix(4));
}

#[test]
fn transport_mix_reuses_its_output_buffer() {
    let (mut world, _) = world_with_sfx_lowpass_tone();
    world.mix_transport(8);
    let first = world.transport_scratch_address();
    assert_ne!(first, 0);

    world.mix_transport(8);

    assert_eq!(world.transport_scratch_address(), first);
}

#[test]
fn the_first_lowpass_mix_allocates_bus_scratch() {
    let (mut world, _) = world_with_sfx_lowpass_tone();
    let mut buffer = vec![0.0f32; 16];
    world.mix_into(&mut buffer);
    assert!(
        world.bus_scratch_allocations() > 0,
        "the first filtered mix must allocate bus scratch"
    );
}

#[test]
fn a_warmed_equal_lowpass_mix_into_allocates_no_bus_scratch() {
    let (mut world, _) = world_with_sfx_lowpass_tone();
    let mut buffer = vec![0.0f32; 16];
    world.mix_into(&mut buffer);
    assert!(
        !world.lowpass_bus_scratch_addresses().is_empty(),
        "the warmed mix must run the lowpass bus path"
    );
    assert!(
        buffer.iter().any(|sample| *sample != 0.0),
        "the warmed mix must emit audio"
    );
    let allocations = world.bus_scratch_allocations();
    world.mix_into(&mut buffer);
    assert_eq!(
        world.bus_scratch_allocations(),
        allocations,
        "a warmed equal lowpass mix_into must not allocate bus scratch"
    );
}

#[test]
fn a_warmed_short_lowpass_mix_into_allocates_no_bus_scratch() {
    let (mut continuous, _) = world_with_sfx_lowpass_tone();
    let expected = continuous.mix(12);

    let (mut world, _) = world_with_sfx_lowpass_tone();
    let mut long = vec![0.0f32; 16];
    world.mix_into(&mut long);
    assert!(
        !world.lowpass_bus_scratch_addresses().is_empty(),
        "the warmed mix must run the lowpass bus path"
    );

    let mut short = vec![9.0f32; 8];
    let allocations = world.bus_scratch_allocations();
    world.mix_into(&mut short);
    assert_eq!(short, expected[16..]);
    assert_eq!(
        world.bus_scratch_allocations(),
        allocations,
        "a warmed short lowpass mix_into must not allocate bus scratch"
    );
}

fn tone_energy(samples: &[f32], sample_rate: u32, frequency_hz: f32) -> f32 {
    if samples.is_empty() || sample_rate == 0 {
        return 0.0;
    }
    let omega = 2.0 * std::f32::consts::PI * frequency_hz / sample_rate as f32;
    let coefficient = 2.0 * omega.cos();
    let mut s1 = 0.0f32;
    let mut s2 = 0.0f32;
    for sample in samples {
        let next = sample + coefficient * s1 - s2;
        s2 = s1;
        s1 = next;
    }
    let power = s2 * s2 + s1 * s1 - coefficient * s1 * s2;
    power.max(0.0).sqrt() / samples.len() as f32
}

fn strongest_tone(samples: &[f32], sample_rate: u32, range: std::ops::Range<u32>) -> (u32, f32) {
    let mut best = (range.start, 0.0f32);
    for frequency in range {
        let energy = tone_energy(samples, sample_rate, frequency as f32);
        if energy > best.1 {
            best = (frequency, energy);
        }
    }
    best
}

#[test]
fn diagnostic_chime_tone_after_the_device_rate_arrives() -> Result<(), AudioError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/marble-rush/Assets/Audio/CollectChime.wav");
    let bytes = std::fs::read(&path).map_err(|err| AudioError::Io(err.to_string()))?;
    let clip = AudioClip::parse_wav(&bytes)?;
    eprintln!(
        "clip rate {} frames {}",
        clip.sample_rate,
        clip.frame_count()
    );

    let mut world = AudioWorld::new();
    let clip_id = world.register_clip(clip);
    let entity = EntityId::new(4242);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip_id));
    world.set_device_sample_rate(48_000);
    let stored = world
        .clip(clip_id)
        .ok_or_else(|| AudioError::Device(format!("missing clip {clip_id}")))?;
    eprintln!(
        "stored clip rate {} frames {}",
        stored.sample_rate,
        stored.frame_count()
    );
    world.play(entity, true);
    let mut mixed = Vec::new();
    for _ in 0..30 {
        world.tick(1.0 / 60.0, 1.0);
        let chunk = world.mix(800);
        mixed.extend(chunk.chunks(2).map(|pair| (pair[0] + pair[1]) * 0.5));
    }
    let window = &mixed[..2400.min(mixed.len())];
    let (frequency, energy) = strongest_tone(window, 48_000, 60..3000);
    eprintln!("ticked: strongest tone {frequency} Hz energy {energy:.5}");
    let (nf, ne) = strongest_tone(window, 48_000, 60..3000);
    eprintln!("second pass {nf} {ne:.5}");
    Ok(())
}
