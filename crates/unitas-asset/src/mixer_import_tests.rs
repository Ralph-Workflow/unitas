use super::*;
use std::error::Error;

const MIXER_FIXTURE: &[u8] = include_bytes!("../tests/fixtures/Main.mixer");

const MIXER_WITH_UNKNOWN_PARTS: &str = "%YAML 1.1
--- !u!241 &1
AudioMixerController:
  m_Name: Main
  m_UnknownFutureField: 12
  m_ExposedParameters:
  - name: MusicVolume
    group: Music
    m_Volume: 0.5
--- !u!999 &2
SomeFutureController:
  m_Name: Ignored
--- !u!243 &3
AudioMixerGroupController:
  m_Name: Master
  m_ParentGroup: {fileID: 0}
--- !u!243 &4
AudioMixerGroupController:
  m_Name: Music
  m_ParentGroup: Master
";

const MIXER_WITH_FLAT_SNAPSHOT: &str = "%YAML 1.1
--- !u!241 &1
AudioMixerController:
  m_Name: Main
  m_ExposedParameters:
  - name: MusicVolume
    group: Music
    parameter: Volume
    value: 0.8
--- !u!244 &2
AudioMixerSnapshotController:
  m_Name: Paused
  m_Transition: 0.3
  m_SnapshotFloatValues:
    MusicVolume: 0.25
    UI: 0.5
";

fn fixture() -> Result<MixerAsset, Box<dyn Error>> {
    let text = String::from_utf8(MIXER_FIXTURE.to_vec())?;
    Ok(parse_mixer(&text)?)
}

#[test]
fn parses_the_canonical_mixer_fixture() -> Result<(), Box<dyn Error>> {
    let asset = fixture()?;
    assert_eq!(asset.groups.len(), 4);
    let master = asset.groups.first().ok_or("the mixer has no group")?;
    assert_eq!(master.name, "Master");
    assert_eq!(master.parent, None);
    assert_eq!(master.volume, 1.0);
    assert_eq!(master.pitch, 1.0);
    assert_eq!(master.lowpass_cutoff_hz, None);
    let music = asset
        .groups
        .iter()
        .find(|group| group.name == "Music")
        .ok_or("the mixer has no Music group")?;
    assert_eq!(music.parent.as_deref(), Some("Master"));
    assert_eq!(music.volume, 0.9);
    assert_eq!(music.lowpass_cutoff_hz, Some(22000.0));
    Ok(())
}

#[test]
fn parses_snapshots_with_transitions_and_group_overrides() -> Result<(), Box<dyn Error>> {
    let asset = fixture()?;
    let play = asset
        .snapshots
        .iter()
        .find(|snapshot| snapshot.name == "Play")
        .ok_or("the mixer has no Play snapshot")?;
    assert_eq!(play.transition_seconds, 0.0);
    let paused = asset
        .snapshots
        .iter()
        .find(|snapshot| snapshot.name == "Paused")
        .ok_or("the mixer has no Paused snapshot")?;
    assert_eq!(paused.transition_seconds, 0.3);
    let music = paused
        .entries
        .iter()
        .find(|entry| entry.group == "Music")
        .ok_or("the Paused snapshot has no Music entry")?;
    assert_eq!(music.volume, Some(0.4));
    assert_eq!(music.lowpass_cutoff_hz, Some(800.0));
    Ok(())
}

#[test]
fn parses_exposed_parameters() -> Result<(), Box<dyn Error>> {
    let asset = fixture()?;
    assert_eq!(asset.exposed.len(), 3);
    assert_eq!(
        asset.exposed.first(),
        Some(&MixerExposedParamAsset {
            name: "MusicVolume".to_string(),
            group: "Music".to_string(),
            parameter: MixerExposedParameterAsset::Volume,
        })
    );
    assert_eq!(
        asset.exposed.last().map(|parameter| parameter.parameter),
        Some(MixerExposedParameterAsset::LowpassCutoff)
    );
    Ok(())
}

#[test]
fn tolerates_unknown_documents_and_fields() -> Result<(), Box<dyn Error>> {
    let asset = parse_mixer(MIXER_WITH_UNKNOWN_PARTS)?;
    assert_eq!(asset.groups.len(), 2);
    assert_eq!(asset.groups[1].parent.as_deref(), Some("Master"));
    assert_eq!(asset.exposed.len(), 1);
    assert_eq!(
        asset.exposed[0].parameter,
        MixerExposedParameterAsset::Volume
    );
    Ok(())
}

#[test]
fn reads_flat_snapshot_float_values() -> Result<(), Box<dyn Error>> {
    let asset = parse_mixer(MIXER_WITH_FLAT_SNAPSHOT)?;
    let snapshot = asset.snapshots.first().ok_or("the mixer has no snapshot")?;
    assert_eq!(snapshot.transition_seconds, 0.3);
    let music = snapshot
        .entries
        .iter()
        .find(|entry| entry.group == "Music")
        .ok_or("the snapshot has no Music entry")?;
    assert_eq!(music.volume, Some(0.25));
    let ui = snapshot
        .entries
        .iter()
        .find(|entry| entry.group == "UI")
        .ok_or("the snapshot has no UI entry")?;
    assert_eq!(ui.volume, Some(0.5));
    Ok(())
}

#[test]
fn reports_invalid_numbers() -> Result<(), Box<dyn Error>> {
    let text = "%YAML 1.1
--- !u!243 &1
AudioMixerGroupController:
  m_Name: Master
  m_Volume: loud
";
    let error = match parse_mixer(text) {
        Ok(_) => return Err("the mixer import accepted an invalid volume".into()),
        Err(error) => error,
    };
    assert!(error.to_string().contains("m_Volume"));
    assert!(matches!(&error, MixerImportError::InvalidNumber { .. }));
    Ok(())
}
