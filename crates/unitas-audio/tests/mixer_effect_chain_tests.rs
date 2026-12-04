use std::error::Error;

use unitas_asset::mixer_import::{parse_mixer, MixerAsset};
use unitas_audio::mixer::{MixEffectChain, MixEffectKind, MixGraph, MixGraphDesc, MixGroupDesc};
use unitas_audio::{AudioClip, AudioWorld};
use unitas_core::EntityId;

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

fn graph_from_asset(asset: &MixerAsset) -> Result<MixGraph, Box<dyn Error>> {
    let desc = MixGraphDesc {
        groups: asset
            .groups
            .iter()
            .map(|group| MixGroupDesc {
                name: group.name.clone(),
                parent: group.parent.clone(),
                volume: group.volume,
                pitch: group.pitch,
                lowpass_cutoff_hz: group.lowpass_cutoff_hz,
                effects: MixEffectChain::from_asset(&group.effects),
            })
            .collect(),
        snapshots: vec![],
        exposed: vec![],
    };
    Ok(MixGraph::from_desc(desc)?)
}

fn mixed_left(graph: &MixGraph, group: &str) -> Result<Vec<f32>, Box<dyn Error>> {
    let mut world = AudioWorld::new();
    world.set_device_sample_rate(SAMPLE_RATE);
    world.set_mixer(graph.clone());
    let clip = world.register_clip(AudioClip {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        samples: vec![DRY_LEVEL; CLIP_FRAMES],
        duration: 1.0,
    });
    let entity = EntityId::new(21);
    world.ensure_source(entity);
    world.set_source_clip(entity, Some(clip));
    world.play(entity, false);
    world.route_source(entity, group)?;
    Ok(world.mix(MIX_FRAMES)).map(|mixed| mixed.iter().step_by(2).copied().collect())
}

#[test]
fn a_cooked_mixer_group_chain_reaches_the_mixed_output() -> Result<(), Box<dyn Error>> {
    let asset = parse_mixer(COOKED_MIXER)?;
    let cooked = asset
        .groups
        .iter()
        .find(|group| group.name == "Sfx")
        .ok_or("the cooked mixer binds no Sfx group")?;
    assert_eq!(
        cooked.effects.len(),
        1,
        "the importer must bind the cooked group chain"
    );

    let graph = graph_from_asset(&asset)?;
    let group = graph
        .group("Sfx")
        .ok_or("the graph built from the cooked mixer has no Sfx group")?;
    assert_eq!(group.effects().len(), 1, "the chain must reach the graph");
    assert_eq!(group.effects()[0].kind(), MixEffectKind::Distortion);

    let effected = mixed_left(&graph, "Sfx")?;
    let dry = mixed_left(&graph, "Master")?;
    assert!(
        dry.iter().all(|sample| (*sample - DRY_LEVEL).abs() < 1e-6),
        "the chain-less group bus must pass the clip through, got {dry:?}"
    );
    assert!(
        effected.iter().all(|sample| (*sample - dry[0]).abs() > 0.2),
        "the group chain left the mixed output untouched, got {effected:?}"
    );
    assert!(
        effected.iter().all(|sample| *sample > dry[0]),
        "the distortion must raise the mixed level, got {effected:?}"
    );
    Ok(())
}

#[test]
fn a_cooked_mixer_group_chain_without_effects_keeps_the_bus_dry() -> Result<(), Box<dyn Error>> {
    let asset = parse_mixer(COOKED_MIXER)?;
    let graph = graph_from_asset(&asset)?;
    let master = graph
        .group("Master")
        .ok_or("the graph built from the cooked mixer has no Master group")?;
    assert!(master.effects().is_empty());

    let dry = mixed_left(&graph, "Master")?;
    assert!(
        dry.iter().all(|sample| (*sample - DRY_LEVEL).abs() < 1e-6),
        "a group without a chain must pass the clip through, got {dry:?}"
    );
    Ok(())
}
