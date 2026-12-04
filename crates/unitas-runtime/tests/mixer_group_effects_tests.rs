use std::error::Error;
use std::path::{Path, PathBuf};

use unitas_audio::AudioClip;
use unitas_audio::mixer::MixEffectKind;
use unitas_runtime::Runtime;

const SAMPLE_RATE: u32 = 44100;
const CLIP_FRAMES: usize = 512;
const MIX_FRAMES: usize = 128;
const DRY_LEVEL: f32 = 0.5;

const COOKED_MIXER: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!241 &24100000
AudioMixerController:
  m_Name: CookedMixer
  m_OutputGroup: {fileID: 24300000}
  m_MasterGroup: {fileID: 24300000}
  m_Snapshots: []
  m_ExposedParameters: []
--- !u!243 &24300000
AudioMixerGroupController:
  m_Name: Master
  m_ParentGroup: {fileID: 0}
  m_Volume: 1
  m_Pitch: 1
  m_Effects: []
--- !u!243 &24300001
AudioMixerGroupController:
  m_Name: Sfx
  m_ParentGroup: {fileID: 24300000}
  m_Volume: 1
  m_Pitch: 1
  m_Effects:
  - {fileID: 24600000}
--- !u!246 &24600000
AudioMixerEffectController:
  m_Name: CookedDistortion
  m_EffectType: Distortion
  m_DistortionLevel: 0.85
  m_Enabled: 1
";

fn cooked_mixer_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "unitas_mixer_group_effects_{}.mixer",
        std::process::id()
    ))
}

fn probe_mixer_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("samples")
        .join("presentation-probe")
        .join("Assets")
        .join("Audio")
        .join("ProbeMixer.mixer")
}

fn runtime_with_mixer(path: &Path) -> Result<Runtime, Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.audio_mut().set_device_sample_rate(SAMPLE_RATE);
    runtime.load_mixer_asset(path)?;
    Ok(runtime)
}

fn mixed_left(
    runtime: &mut Runtime,
    entity: unitas_core::EntityId,
    group: &str,
) -> Result<Vec<f32>, Box<dyn Error>> {
    let clip = runtime.audio_mut().register_clip(AudioClip {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        samples: vec![DRY_LEVEL; CLIP_FRAMES],
        duration: 1.0,
    });
    runtime.audio_mut().ensure_source(entity);
    runtime.audio_mut().set_source_clip(entity, Some(clip));
    runtime.audio_mut().play(entity, false);
    runtime.audio_mut().route_source(entity, group)?;
    Ok(runtime.audio_mut().mix(MIX_FRAMES)).map(|mixed| mixed.iter().step_by(2).copied().collect())
}

#[test]
fn a_cooked_mixer_asset_processes_its_group_effects() -> Result<(), Box<dyn Error>> {
    let path = cooked_mixer_path();
    std::fs::write(&path, COOKED_MIXER)?;

    let mut runtime = runtime_with_mixer(&path)?;

    let group = runtime
        .audio()
        .mixer()
        .group("Sfx")
        .ok_or("the loaded mixer has no Sfx group")?;
    assert_eq!(
        group.effects().len(),
        1,
        "the cooked group chain must reach the running graph"
    );
    assert_eq!(group.effects()[0].kind(), MixEffectKind::Distortion);

    let effected = mixed_left(&mut runtime, unitas_core::EntityId::new(31), "Sfx")?;
    let mut dry_runtime = runtime_with_mixer(&path)?;
    let dry = mixed_left(&mut dry_runtime, unitas_core::EntityId::new(31), "Master")?;
    assert!(
        dry.iter().all(|sample| (*sample - DRY_LEVEL).abs() < 1e-6),
        "the chain-less group bus must pass the clip through, got {dry:?}"
    );
    assert!(
        effected.iter().all(|sample| (*sample - dry[0]).abs() > 0.2),
        "the cooked group chain left the mixed output untouched, got {effected:?}"
    );
    assert!(
        effected.iter().all(|sample| *sample > dry[0]),
        "the distortion must raise the mixed level, got {effected:?}"
    );

    let _ = std::fs::remove_file(&path);
    Ok(())
}

#[test]
fn the_probe_asset_group_chain_is_live_in_the_running_graph() -> Result<(), Box<dyn Error>> {
    let path = probe_mixer_path();
    let mut runtime = runtime_with_mixer(&path)?;

    let chain = runtime
        .audio()
        .mixer()
        .group("Sfx")
        .ok_or("the probe mixer has no Sfx group")?
        .effects()
        .len();
    assert!(
        chain > 0,
        "the probe asset's group chain must reach the running graph"
    );

    let effected = mixed_left(&mut runtime, unitas_core::EntityId::new(41), "Sfx")?;
    let mut dry_runtime = runtime_with_mixer(&path)?;
    let dry = mixed_left(&mut dry_runtime, unitas_core::EntityId::new(41), "Master")?;
    let difference = effected
        .iter()
        .zip(dry.iter())
        .map(|(effected, dry)| (effected - dry).abs())
        .fold(0.0f32, f32::max);
    assert!(
        difference > 0.05,
        "the probe asset's group chain left the mixed output untouched: {difference}"
    );
    Ok(())
}
