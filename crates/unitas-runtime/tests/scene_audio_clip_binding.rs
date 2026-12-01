//! The scene's serialized `m_audioClip` reference has to reach the audio world
//! as the clip the asset importer produced, because the managed `AudioSource`
//! binds the native clip id the runtime reports for that source.

use std::error::Error;
use std::path::{Path, PathBuf};

use unitas_asset::audio_import::{COOKED_AUDIO_FORMAT_VERSION, CookedAudio};
use unitas_asset::cooked_scene::{COOKED_SCENE_MAGIC, COOKED_SCENE_VERSION, checksum_of};
use unitas_runtime::{
    Runtime, test_read_path_buffer, test_write_path_buffer, unitas_runtime_audio_mix,
    unitas_runtime_audio_play, unitas_runtime_audio_set_listener,
    unitas_runtime_audio_set_position, unitas_runtime_audio_source_config, unitas_runtime_destroy,
    unitas_runtime_load_cooked_scene_file, unitas_runtime_new, unitas_runtime_path_buffer,
};

fn scene_audio_clip_guid(scene_path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let scene_text = std::fs::read_to_string(scene_path)?;
    let guid = scene_text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("m_audioClip: "))
        .find_map(|value| {
            value.split_once("guid: ").map(|(_, guid)| {
                guid.split(',')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_string()
            })
        })
        .ok_or("scene audio clip reference not found")?;
    Ok(guid)
}

#[test]
fn marble_rush_collect_chime_binds_the_imported_clip() -> Result<(), Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new()?;
    let scene_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/marble-rush/Assets/Scenes/MarbleRush.unity");
    let expected_guid = scene_audio_clip_guid(&scene_path)?;
    runtime.load_cooked_scene_file(&scene_path)?;

    let scene = runtime.scene(0).ok_or("scene not loaded")?;
    let (entity, config) = scene
        .audio_sources()
        .iter()
        .find(|(_, config)| config.clip_guid.as_deref() == Some(expected_guid.as_str()))
        .ok_or("scene audio source with the serialized clip guid not found")?;
    let entity = *entity;
    assert!(config.clip_diagnostic.is_none(), "clip diagnostic present");

    let source = runtime
        .audio()
        .source(entity)
        .ok_or("audio source missing")?;
    let clip_id = source.clip.ok_or("audio source clip unresolved")?;
    let clip = runtime.audio().clip(clip_id).ok_or("clip not loaded")?;

    // CollectChime.wav is 8000 Hz mono with 2000 frames; a stand-in clip would
    // carry the default 44100 Hz rate and no frames of the asset.
    assert_eq!(clip.sample_rate, 8000);
    assert_eq!(clip.channels, 1);
    assert_eq!(clip.samples.len(), 2000);
    assert!(clip.duration > 0.24 && clip.duration < 0.26);
    Ok(())
}

/// The PhysicsLab scene's `PositionalChime` source is fully spatial
/// (`m_SpatialBlend: 1`). Through the headless mix ABI its stereo image must
/// pan toward the ear on its side and its level must fall with distance.
#[test]
fn physics_lab_positional_source_pans_and_attenuates_through_the_mix_abi()
-> Result<(), Box<dyn std::error::Error>> {
    const FRAMES: usize = 512;

    let handle = unitas_runtime_new();
    assert_ne!(handle, 0, "runtime handle creation failed");

    let scene_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/marble-rush/Assets/Scenes/PhysicsLab.unity");
    let scene_bytes = scene_path.to_string_lossy().into_owned().into_bytes();
    let address = unitas_runtime_path_buffer(handle, scene_bytes.len() as u64);
    assert_ne!(address, 0);
    test_write_path_buffer(handle, &scene_bytes)?;
    assert_eq!(
        unitas_runtime_load_cooked_scene_file(handle, address, scene_bytes.len() as u64),
        0
    );

    // The native scene keys an AudioSource by its GameObject entity, which is
    // not known on the ABI, so discover the positional source by its unique
    // full spatial blend.
    let config_addr = u64::try_from(unitas_runtime_path_buffer(handle, 44))?;
    assert_ne!(config_addr, 0);
    let mut entity = 0u64;
    for candidate in 1..=1024u64 {
        if unitas_runtime_audio_source_config(handle, candidate, config_addr as u64) != 0 {
            continue;
        }
        let mut bytes = [0u8; 44];
        test_read_path_buffer(handle, &mut bytes)?;
        let spatial_blend = f32::from_le_bytes(bytes[8..12].try_into()?);
        let max_distance = f32::from_le_bytes(bytes[16..20].try_into()?);
        if spatial_blend == 1.0 && max_distance == 60.0 {
            entity = candidate;
            break;
        }
    }
    assert_ne!(entity, 0, "positional scene audio source not found");

    assert_eq!(
        unitas_runtime_audio_set_listener(handle, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0),
        0
    );
    assert_eq!(unitas_runtime_audio_play(handle, entity, 0), 0);

    let mix_addr = u64::try_from(unitas_runtime_path_buffer(handle, (FRAMES * 8) as u64))?;
    assert_ne!(mix_addr, 0);
    let channel_energy = |handle: u64| -> Result<(f64, f64), Box<dyn std::error::Error>> {
        assert_eq!(
            unitas_runtime_audio_mix(handle, FRAMES as u64, mix_addr as u64),
            FRAMES as u64
        );
        let mut bytes = vec![0u8; FRAMES * 8];
        test_read_path_buffer(handle, &mut bytes)?;
        let mut left = 0.0f64;
        let mut right = 0.0f64;
        for frame in 0..FRAMES {
            let l = f32::from_le_bytes(bytes[frame * 8..frame * 8 + 4].try_into()?);
            let r = f32::from_le_bytes(bytes[frame * 8 + 4..frame * 8 + 8].try_into()?);
            left += l as f64 * l as f64;
            right += r as f64 * r as f64;
        }
        Ok((left, right))
    };

    // Scene places the source at (4, 0, 2), right of a +Z-facing listener:
    // the right ear must dominate.
    let (near_left, near_right) = channel_energy(handle)?;
    assert!(
        near_right > near_left * 8.0,
        "expected a right-side pan, left={near_left} right={near_right}"
    );

    // Moving the source away (still inside maxDistance=60) must attenuate it.
    assert_eq!(
        unitas_runtime_audio_set_position(handle, entity, 4.0, 0.0, 40.0),
        0
    );
    let (far_left, far_right) = channel_energy(handle)?;
    assert!(
        far_left + far_right < (near_left + near_right) / 16.0,
        "expected distance attenuation, near={} far={}",
        near_left + near_right,
        far_left + far_right
    );

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

const STREAMED_SAMPLE_RATE: u32 = 44100;
const ARTIFACT_NAME: &str = "0123456789abcdef0123456789abcdef.uaud";
const ARTIFACT_RELATIVE_PATH: &str = "Cooked/0123456789abcdef0123456789abcdef.uaud";

fn mono_artifact(frames: usize) -> CookedAudio {
    let samples = (0..frames)
        .map(|index| {
            let value = (index as i32 * 256) % 32768 - 16384;
            i16::try_from(value).unwrap_or(0)
        })
        .collect();
    CookedAudio {
        format_version: COOKED_AUDIO_FORMAT_VERSION,
        channels: 1,
        sample_rate: STREAMED_SAMPLE_RATE,
        samples,
    }
}

fn stereo_artifact(frames: usize) -> CookedAudio {
    let samples = (0..frames * 2)
        .map(|index| {
            let value = (index as i32 * 64) % 32768 - 16384;
            i16::try_from(value).unwrap_or(0)
        })
        .collect();
    CookedAudio {
        format_version: COOKED_AUDIO_FORMAT_VERSION,
        channels: 2,
        sample_rate: STREAMED_SAMPLE_RATE,
        samples,
    }
}

/// The cooked payload of a scene with one streamed source and one baked
/// source, written the way the cooker writes it.
fn cooked_scene_bytes(artifact_path: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let node = |id: u64, name: &str| {
        serde_json::json!({
            "id": id,
            "name": name,
            "translation": [0.0, 0.0, 0.0],
            "rotation": [0.0, 0.0, 0.0, 1.0],
            "scale": [1.0, 1.0, 1.0],
            "parent": null
        })
    };
    let source = |entity: u64, clip: serde_json::Value, clip_guid: &str, looping: bool| {
        serde_json::json!({
            "entity": entity,
            "enabled": true,
            "clip": clip,
            "clip_guid": clip_guid,
            "clip_diagnostic": null,
            "volume": 1.0,
            "pitch": 1.0,
            "looping": looping,
            "play_on_awake": true,
            "priority": 128,
            "spatial_blend": 0.0,
            "min_distance": 1.0,
            "max_distance": 500.0,
            "mute": false,
            "filters": []
        })
    };
    let payload = serde_json::to_vec(&serde_json::json!({
        "scene_name": "streamed-audio",
        "digest": 0,
        "nodes": [node(1, "StreamedSource"), node(2, "BakedSource")],
        "scripts": [],
        "bodies": [],
        "colliders_2d": [],
        "effectors_2d": [],
        "audio": [
            source(
                1,
                serde_json::json!({"Streamed": {"artifact_path": artifact_path}}),
                "streamed-clip",
                true
            ),
            source(
                2,
                serde_json::json!({"Baked": {"channels": 1, "sample_rate": 8000, "samples": [0, 1000, -1000]}}),
                "baked-clip",
                false
            )
        ],
        "cameras": [],
        "mesh_renderers": [],
        "lights": [],
        "sprites": [],
        "particles": [],
        "trails": [],
        "animators": [],
        "nav_agents": [],
        "nav_obstacles": [],
        "nav_links": [],
        "nav_surfaces": [],
        "terrains": [],
        "canvases": [],
        "rect_transforms": [],
        "ui_elements": [],
        "layout_groups": [],
        "content_size_fitters": [],
        "tilemaps": [],
        "project_settings": {
            "fixed_timestep": 0.02,
            "gravity": [0.0, -9.81, 0.0],
            "axes": [],
            "identity": {
                "company_name": null,
                "product_name": null,
                "bundle_version": null,
                "active_color_space": 0
            },
            "physics": null,
            "physics_2d": null,
            "quality": {"current_quality": 0, "levels": [], "per_platform_default_quality": []},
            "graphics": null,
            "pipeline_assets": []
        }
    }))?;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&COOKED_SCENE_MAGIC);
    bytes.extend_from_slice(&COOKED_SCENE_VERSION.to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    let mut digest = [0u8; 32];
    digest[..8].copy_from_slice(&checksum_of(&payload).to_le_bytes());
    bytes.extend_from_slice(&digest);
    bytes.extend_from_slice(&payload);
    Ok(bytes)
}

/// A staged bundle directory holding the cooked audio artifact beside the
/// cooked scene that names it.
fn staged_scene(label: &str, artifact_bytes: &[u8]) -> Result<(PathBuf, PathBuf), Box<dyn Error>> {
    let temp_dir = std::env::temp_dir().join(format!(
        "unitas_runtime_streamed_audio_{label}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(temp_dir.join("Cooked"))?;
    std::fs::write(temp_dir.join("Cooked").join(ARTIFACT_NAME), artifact_bytes)?;
    let scene_path = temp_dir.join("streamed_audio.unity.bin");
    std::fs::write(&scene_path, cooked_scene_bytes(ARTIFACT_RELATIVE_PATH)?)?;
    Ok((temp_dir, scene_path))
}

fn source_entities(runtime: &Runtime) -> Result<(u64, u64), Box<dyn Error>> {
    let scene = runtime.scene(0).ok_or("scene not loaded")?;
    let streamed = scene
        .audio_sources()
        .iter()
        .find(|(_, config)| config.clip_guid.as_deref() == Some("streamed-clip"))
        .ok_or("streamed audio source not found")?;
    let baked = scene
        .audio_sources()
        .iter()
        .find(|(_, config)| config.clip_guid.as_deref() == Some("baked-clip"))
        .ok_or("baked audio source not found")?;
    assert!(
        streamed.1.clip_path.is_none(),
        "a streamed clip names no resident clip path"
    );
    assert!(
        streamed.1.clip_diagnostic.is_none(),
        "a streamed clip carries no diagnostic"
    );
    Ok((streamed.0.as_u64(), baked.0.as_u64()))
}

#[test]
fn streamed_cooked_clip_binds_the_music_stream_and_keeps_the_baked_clip()
-> Result<(), Box<dyn Error>> {
    let artifact = stereo_artifact(176_400);
    let artifact_bytes = artifact.encode();
    let (temp_dir, scene_path) = staged_scene("binding", &artifact_bytes)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let (streamed_entity, baked_entity) = source_entities(&runtime)?;

    let source = runtime
        .audio()
        .source(unitas_core::EntityId::new(streamed_entity))
        .ok_or("streamed audio source missing")?;
    let stream_id = source
        .music
        .ok_or("the streamed clip bound no music stream")?;
    assert!(
        source.clip.is_none(),
        "the streamed clip materialized a resident clip"
    );
    let retained = runtime
        .audio()
        .music_stream(stream_id)
        .ok_or("music stream missing")?
        .retained_bytes();
    assert!(
        retained < artifact_bytes.len(),
        "the streamed track is resident: {retained} of {} bytes",
        artifact_bytes.len()
    );

    let baked_source = runtime
        .audio()
        .source(unitas_core::EntityId::new(baked_entity))
        .ok_or("baked audio source missing")?;
    let baked_clip_id = baked_source.clip.ok_or("the baked clip bound no clip")?;
    assert!(
        baked_source.music.is_none(),
        "the baked clip bound a music stream"
    );
    let baked_clip = runtime
        .audio()
        .clip(baked_clip_id)
        .ok_or("baked clip missing")?;
    assert_eq!(baked_clip.sample_rate, 8000);
    assert_eq!(baked_clip.samples.len(), 3);

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

#[test]
fn streamed_cooked_clip_mix_matches_the_artifact_across_the_loop_seam() -> Result<(), Box<dyn Error>>
{
    const FRAMES: usize = 64;
    let artifact = mono_artifact(FRAMES);
    let (temp_dir, scene_path) = staged_scene("mix", &artifact.encode())?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let (streamed_entity, _) = source_entities(&runtime)?;
    let entity = unitas_core::EntityId::new(streamed_entity);
    runtime
        .audio_mut()
        .set_listener([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    runtime.audio_mut().play(entity, false);

    let mut expected_index = 0usize;
    for buffer in [1usize, 7, 13, 64, 100] {
        let mixed = runtime.audio_mut().mix(buffer);
        for frame in 0..buffer {
            let expected = f32::from(artifact.samples[expected_index % FRAMES]) / 32768.0;
            assert!(
                (mixed[frame * 2] - expected).abs() < 1e-6,
                "left channel differs at frame {expected_index}"
            );
            assert!(
                (mixed[frame * 2 + 1] - expected).abs() < 1e-6,
                "right channel differs at frame {expected_index}"
            );
            expected_index += 1;
        }
    }

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}

#[test]
fn a_missing_streamed_artifact_is_reported_as_an_unsupported_clip() -> Result<(), Box<dyn Error>> {
    let temp_dir = std::env::temp_dir().join(format!(
        "unitas_runtime_streamed_audio_missing_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir)?;
    let scene_path = temp_dir.join("streamed_audio.unity.bin");
    std::fs::write(
        &scene_path,
        cooked_scene_bytes("Cooked/missing_0123456789abcdef.uaud")?,
    )?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let (streamed_entity, _) = source_entities(&runtime)?;

    let source = runtime
        .audio()
        .source(unitas_core::EntityId::new(streamed_entity))
        .ok_or("streamed audio source missing")?;
    assert!(
        source.unsupported_clip,
        "a missing artifact must mark the source unsupported"
    );
    assert!(source.music.is_none(), "a missing artifact bound a stream");

    let entity = unitas_core::EntityId::new(streamed_entity);
    let reported = runtime
        .diagnostics()
        .into_iter()
        .find(|(id, _)| *id == entity)
        .ok_or("the missing artifact was not reported")?;
    assert!(
        reported.1.contains("streamed audio artifact"),
        "unexpected diagnostic: {}",
        reported.1
    );

    let _ = std::fs::remove_dir_all(&temp_dir);
    Ok(())
}
