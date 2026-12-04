//! Post-processing volume import: a hand-authored `VolumeProfile` asset parses
//! to typed overrides, an unknown override schema produces a diagnostic that
//! names both the profile and the override, the scene and camera components
//! parse their documented fields, and the cooked artifact keeps the volumes
//! through the cooked-scene cache round-trip.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use unitas_asset::cooked_scene::{cook_scene_file, CookedScene};
use unitas_asset::cooked_scene_cache::CookedSceneCache;
use unitas_asset::meta::GuidIndex;
use unitas_asset::scene::assemble_scene_bundle;
use unitas_asset::unity_yaml;
use unitas_asset::volume_import::{
    collect_scene_volumes, parse_volume_profile_stream, CookedVolumeProfile, VolumeComponentKind,
    VolumeOverride,
};

const PROFILE_GUID: &str = "00000000000000000000000000000001";
const ROOM_PROFILE_GUID: &str = "aaaabbbbccccddddeeeeffff00001111";
const SCENE_GUID: &str = "00000000000000000000000000000002";
const BLOOM_GUID: &str = "bbbbbbbbccccccccddddeeeeffff00002222";

/// A profile that lists its overrides as separate assets, the way Unity
/// serializes a `VolumeProfile` sub-asset.
const PROFILE_WITH_ASSETS_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!114 &11400000
MonoBehaviour:
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 3301d0ee9c284a44e9014c7c0ac51b0d, type: 3}
  m_Name: GlobalProfile
  m_Assets:
  - {fileID: 11400000, guid: bbbbbbbbccccccccddddeeeeffff00002222, type: 2}
";

/// The override asset the profile above lists.
const BLOOM_OVERRIDE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!114 &11400000
MonoBehaviour:
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 22222222222222222222222222222223, type: 3}
  m_Name: Bloom
  intensity: 2
  threshold: 0.5
";

/// A `VolumeProfile` asset with one override per supported effect plus one
/// override whose schema the importer does not know.
const PROFILE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!114 &11400000
MonoBehaviour:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 0}
  m_Enabled: 1
  m_EditorHideFlags: 0
  m_Script: {fileID: 11500000, guid: 3301d0ee9c284a44e9014c7c0ac51b0d, type: 3}
  m_Name: GlobalProfile
  m_Assets: []
  m_ScriptableObjectData:
  - first: {fileID: 11400000, guid: 11111111111111111111111111111111, type: 2}
    second:
      m_ObjectHideFlags: 0
      m_Enabled: 1
      m_Name: Tonemapping
      m_Script: {fileID: 11500000, guid: 22222222222222222222222222222222, type: 3}
      mode: 2
  - first: {fileID: 11400000, guid: 11111111111111111111111111111112, type: 2}
    second:
      m_ObjectHideFlags: 0
      m_Enabled: 1
      m_Name: Bloom
      m_Script: {fileID: 11500000, guid: 22222222222222222222222222222223, type: 3}
      intensity: 1.5
      threshold: 0.8
  - first: {fileID: 11400000, guid: 11111111111111111111111111111113, type: 2}
    second:
      m_ObjectHideFlags: 0
      m_Enabled: 1
      m_Name: ColorAdjustments
      m_Script: {fileID: 11500000, guid: 22222222222222222222222222222224, type: 3}
      postExposure: 0.25
      contrast: 12
      colorFilter: {r: 1, g: 0.9, b: 0.8, a: 0.5}
      colorTemperature: 15
      colorTint: -5
      lift: {x: 0.1, y: 0.2, z: 0.3}
      gamma: {x: 0.4, y: 0.5, z: 0.6}
      gain: {x: 0.7, y: 0.8, z: 0.9}
  - first: {fileID: 11400000, guid: 11111111111111111111111111111114, type: 2}
    second:
      m_ObjectHideFlags: 0
      m_Enabled: 1
      m_Name: Vignette
      m_Script: {fileID: 11500000, guid: 22222222222222222222222222222225, type: 3}
      intensity: 0.4
      smoothness: 0.75
  - first: {fileID: 11400000, guid: 11111111111111111111111111111115, type: 2}
    second:
      m_ObjectHideFlags: 0
      m_Enabled: 1
      m_Name: DepthOfField
      m_Script: {fileID: 11500000, guid: 22222222222222222222222222222226, type: 3}
      aperture: 5.6
      focalLength: 50
";

/// The same profile with the `shadows`/`midtones`/`highlights` spelling of
/// lift, gamma and gain.
const PROFILE_ALIAS_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!114 &11400000
MonoBehaviour:
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 3301d0ee9c284a44e9014c7c0ac51b0d, type: 3}
  m_Name: AliasProfile
  m_ScriptableObjectData:
  - first: {fileID: 11400000, guid: 11111111111111111111111111111113, type: 2}
    second:
      m_Name: ColorAdjustments
      postExposure: 1
      shadows: {x: 0.1, y: 0.2, z: 0.3}
      midtones: {x: 0.4, y: 0.5, z: 0.6}
      highlights: {x: 0.7, y: 0.8, z: 0.9}
";

/// A profile that lists its overrides as sibling documents in the same asset
/// file, the way Unity serializes a `VolumeProfile` with sub-assets: every
/// entry of `m_Components` points at the anchor of the document that carries
/// the override.
const PROFILE_WITH_SUB_ASSETS_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!114 &11400000
MonoBehaviour:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 0}
  m_Enabled: 1
  m_EditorHideFlags: 0
  m_Name: PostVolumeProfile
  m_EditorClassIdentifier:
  m_Script: {fileID: 11500000, guid: 7e1a0000000000000000000000000013, type: 3}
  m_Components:
  - component: {fileID: 11400001}
  - component: {fileID: 11400002}
  - component: {fileID: 11400003}
  - component: {fileID: 11400004}
--- !u!114 &11400001
MonoBehaviour:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 0}
  m_Enabled: 1
  m_EditorHideFlags: 0
  m_Name: PostVolumeProfile (Tonemapping)
  m_EditorClassIdentifier:
  m_Script: {fileID: 11500000, guid: 7e1a0000000000000000000000000014, type: 3}
  m_Active: 1
  mode: 2
--- !u!114 &11400002
MonoBehaviour:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 0}
  m_Enabled: 1
  m_EditorHideFlags: 0
  m_Name: PostVolumeProfile (Bloom)
  m_EditorClassIdentifier:
  m_Script: {fileID: 11500000, guid: 7e1a0000000000000000000000000015, type: 3}
  m_Active: 1
  intensity: 1.2
  threshold: 0.85
--- !u!114 &11400003
MonoBehaviour:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 0}
  m_Enabled: 1
  m_EditorHideFlags: 0
  m_Name: PostVolumeProfile (ColorAdjustments)
  m_EditorClassIdentifier:
  m_Script: {fileID: 11500000, guid: 7e1a0000000000000000000000000016, type: 3}
  m_Active: 1
  postExposure: 0.25
  contrast: 12
  colorFilter: {r: 1, g: 0.95, b: 0.88, a: 1}
  colorTemperature: 6500
  colorTint: 0
  lift: {r: 0, g: 0, b: 0}
  gamma: {r: 1, g: 1, b: 1}
  gain: {r: 1, g: 1, b: 1}
--- !u!114 &11400004
MonoBehaviour:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 0}
  m_Enabled: 1
  m_EditorHideFlags: 0
  m_Name: PostVolumeProfile (Vignette)
  m_EditorClassIdentifier:
  m_Script: {fileID: 11500000, guid: 7e1a0000000000000000000000000017, type: 3}
  m_Active: 1
  intensity: 0.35
  smoothness: 0.4
";

/// A profile whose component list names one override this importer does not
/// know and one override no sibling document carries.
const PROFILE_WITH_UNRESOLVED_COMPONENT_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!114 &11400000
MonoBehaviour:
  m_Enabled: 1
  m_Name: PostVolumeProfile
  m_Script: {fileID: 11500000, guid: 7e1a0000000000000000000000000013, type: 3}
  m_Components:
  - component: {fileID: 11400001}
  - component: {fileID: 11400009}
--- !u!114 &11400001
MonoBehaviour:
  m_Enabled: 1
  m_Name: PostVolumeProfile (DepthOfField)
  m_Script: {fileID: 11500000, guid: 7e1a0000000000000000000000000026, type: 3}
  m_Active: 1
  aperture: 5.6
  focalLength: 50
";

/// A scene with a post-processing v2 `PostProcessVolume`, a Unity `Volume`,
/// and a `PostProcessLayer` camera component.
const SCENE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1000
GameObject:
  m_Name: Global Volume
  m_Layer: 0
--- !u!4 &1001
Transform:
  m_GameObject: {fileID: 1000}
  m_Father: {fileID: 0}
  m_LocalPosition: {x: 1, y: 2, z: 3}
--- !u!114 &1002
MonoBehaviour:
  m_GameObject: {fileID: 1000}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 8dc7b0d3c1e4c4f8a9b0c1d2e3f4a5b6, type: 3}
  m_Name:
  m_IsGlobal: 1
  m_Priority: 10
  weight: 0.75
  blendDistance: 4.5
  m_Profile: {fileID: 11400000, guid: 00000000000000000000000000000001, type: 2}
--- !u!1 &1003
GameObject:
  m_Name: Room Volume
  m_Layer: 0
--- !u!4 &1004
Transform:
  m_GameObject: {fileID: 1003}
  m_Father: {fileID: 0}
--- !u!114 &1005
MonoBehaviour:
  m_GameObject: {fileID: 1003}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 9dc7b0d3c1e4c4f8a9b0c1d2e3f4a5b6, type: 3}
  m_Name:
  m_IsGlobal: 0
  m_Priority: 5
  m_Weight: 0.5
  m_BlendDistance: 2.5
  m_ShareProfile: 1
  m_Profile: {fileID: 11400000, guid: aaaabbbbccccddddeeeeffff00001111, type: 2}
--- !u!1 &1006
GameObject:
  m_Name: Main Camera
  m_Layer: 0
--- !u!4 &1007
Transform:
  m_GameObject: {fileID: 1006}
  m_Father: {fileID: 0}
--- !u!20 &1008
Camera:
  m_GameObject: {fileID: 1006}
  m_ClearFlags: 1
  m_BackGroundColor: {r: 0, g: 0, b: 0, a: 1}
  m_FarClipPlane: 1000
--- !u!114 &1009
MonoBehaviour:
  m_GameObject: {fileID: 1006}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 7dc7b0d3c1e4c4f8a9b0c1d2e3f4a5b6, type: 3}
  m_Name:
  weight: 0.5
  priority: 3
  m_Antialiasing: 2
  m_RenderingLayerMask: 4294967295
  m_Profile: {fileID: 11400000, guid: 00000000000000000000000000000001, type: 2}
";

fn unique_temp_dir(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let root = std::env::temp_dir().join(format!(
        "unitas_volume_import_{name}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root)?;
    Ok(root)
}

fn write_meta(path: &Path, guid: &str) -> Result<(), Box<dyn Error>> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("the asset has a file name")?;
    fs::write(
        path.with_file_name(format!("{name}.meta")),
        format!("fileFormatVersion: 2\nguid: {guid}\n"),
    )?;
    Ok(())
}

fn parent_of(path: &Path) -> Result<&Path, Box<dyn Error>> {
    path.parent().ok_or_else(|| "the path has a parent".into())
}

fn find_override(
    profile: &CookedVolumeProfile,
    wanted: fn(&VolumeOverride) -> bool,
) -> Result<&VolumeOverride, Box<dyn Error>> {
    profile
        .overrides
        .iter()
        .find(|override_| wanted(override_))
        .ok_or_else(|| "the profile carries no such override".into())
}

#[test]
fn volume_import_parses_a_profile_to_typed_overrides() -> Result<(), Box<dyn Error>> {
    let stream = unity_yaml::parse(PROFILE_YAML)?;
    let profile = parse_volume_profile_stream(PROFILE_GUID, &stream, None);

    assert_eq!(profile.guid, PROFILE_GUID);
    assert_eq!(
        *find_override(&profile, |override_| {
            matches!(override_, VolumeOverride::Tonemapping { .. })
        })?,
        VolumeOverride::Tonemapping { mode: 2 },
        "the tonemapping mode parses to the authored code"
    );
    assert_eq!(
        *find_override(&profile, |override_| {
            matches!(override_, VolumeOverride::Bloom { .. })
        })?,
        VolumeOverride::Bloom {
            intensity: 1.5,
            threshold: 0.8
        }
    );
    assert_eq!(
        *find_override(&profile, |override_| {
            matches!(override_, VolumeOverride::ColorAdjustments { .. })
        })?,
        VolumeOverride::ColorAdjustments {
            post_exposure: 0.25,
            contrast: 12.0,
            color_filter: [1.0, 0.9, 0.8, 0.5],
            color_temperature: 15.0,
            color_tint: -5.0,
            lift: [0.1, 0.2, 0.3],
            gamma: [0.4, 0.5, 0.6],
            gain: [0.7, 0.8, 0.9],
        }
    );
    assert_eq!(
        *find_override(&profile, |override_| {
            matches!(override_, VolumeOverride::Vignette { .. })
        })?,
        VolumeOverride::Vignette {
            intensity: 0.4,
            smoothness: 0.75
        }
    );
    Ok(())
}

#[test]
fn volume_import_reports_an_unknown_override_schema_naming_profile_and_override(
) -> Result<(), Box<dyn Error>> {
    let stream = unity_yaml::parse(PROFILE_YAML)?;
    let profile = parse_volume_profile_stream(PROFILE_GUID, &stream, None);

    let unknown = find_override(&profile, |override_| {
        matches!(override_, VolumeOverride::Unknown { .. })
    })?;
    let VolumeOverride::Unknown { name, fields } = unknown else {
        return Err("the override is unknown".into());
    };
    assert_eq!(name, "DepthOfField");
    assert_eq!(fields, &["aperture", "focalLength"]);

    assert_eq!(profile.diagnostics.len(), 1);
    let diagnostic = &profile.diagnostics[0];
    assert_eq!(diagnostic.profile_guid, PROFILE_GUID);
    assert_eq!(diagnostic.override_name, "DepthOfField");
    assert!(
        diagnostic.message.contains(PROFILE_GUID) && diagnostic.message.contains("DepthOfField"),
        "the diagnostic names the profile and the override: {}",
        diagnostic.message
    );
    Ok(())
}

#[test]
fn volume_import_accepts_the_shadows_midtones_highlights_spelling() -> Result<(), Box<dyn Error>> {
    let stream = unity_yaml::parse(PROFILE_ALIAS_YAML)?;
    let profile = parse_volume_profile_stream(PROFILE_GUID, &stream, None);
    assert_eq!(
        profile.overrides,
        vec![VolumeOverride::ColorAdjustments {
            post_exposure: 1.0,
            contrast: 0.0,
            color_filter: [1.0, 1.0, 1.0, 1.0],
            color_temperature: 0.0,
            color_tint: 0.0,
            lift: [0.1, 0.2, 0.3],
            gamma: [0.4, 0.5, 0.6],
            gain: [0.7, 0.8, 0.9],
        }]
    );
    assert!(profile.diagnostics.is_empty());
    Ok(())
}

#[test]
fn volume_import_resolves_the_overrides_a_profile_lists_as_sibling_documents(
) -> Result<(), Box<dyn Error>> {
    let stream = unity_yaml::parse(PROFILE_WITH_SUB_ASSETS_YAML)?;
    let profile = parse_volume_profile_stream(PROFILE_GUID, &stream, None);

    assert_eq!(
        *find_override(&profile, |override_| {
            matches!(override_, VolumeOverride::Tonemapping { .. })
        })?,
        VolumeOverride::Tonemapping { mode: 2 },
        "the sibling document that carries a mode parses as a tonemapping override"
    );
    assert_eq!(
        *find_override(&profile, |override_| {
            matches!(override_, VolumeOverride::Bloom { .. })
        })?,
        VolumeOverride::Bloom {
            intensity: 1.2,
            threshold: 0.85
        }
    );
    assert_eq!(
        *find_override(&profile, |override_| {
            matches!(override_, VolumeOverride::ColorAdjustments { .. })
        })?,
        VolumeOverride::ColorAdjustments {
            post_exposure: 0.25,
            contrast: 12.0,
            color_filter: [1.0, 0.95, 0.88, 1.0],
            color_temperature: 6500.0,
            color_tint: 0.0,
            lift: [0.0, 0.0, 0.0],
            gamma: [1.0, 1.0, 1.0],
            gain: [1.0, 1.0, 1.0],
        }
    );
    assert_eq!(
        *find_override(&profile, |override_| {
            matches!(override_, VolumeOverride::Vignette { .. })
        })?,
        VolumeOverride::Vignette {
            intensity: 0.35,
            smoothness: 0.4
        }
    );
    assert!(
        profile
            .overrides
            .iter()
            .all(|override_| !matches!(override_, VolumeOverride::Unknown { .. })),
        "every authored override is typed: {:?}",
        profile.overrides
    );
    assert!(profile.diagnostics.is_empty());
    Ok(())
}

#[test]
fn volume_import_reports_an_unresolvable_component_as_a_named_unknown_override(
) -> Result<(), Box<dyn Error>> {
    let stream = unity_yaml::parse(PROFILE_WITH_UNRESOLVED_COMPONENT_YAML)?;
    let profile = parse_volume_profile_stream(PROFILE_GUID, &stream, None);

    let unknown = profile
        .overrides
        .iter()
        .filter(|override_| matches!(override_, VolumeOverride::Unknown { .. }))
        .collect::<Vec<_>>();
    assert_eq!(
        unknown.len(),
        2,
        "both components are kept: {:?}",
        profile.overrides
    );
    assert_eq!(
        unknown[0],
        &VolumeOverride::Unknown {
            name: "PostVolumeProfile (DepthOfField)".to_string(),
            fields: vec!["aperture".to_string(), "focalLength".to_string()],
        }
    );
    assert_eq!(
        unknown[1],
        &VolumeOverride::Unknown {
            name: "override".to_string(),
            fields: vec!["component".to_string()],
        },
        "a component no sibling document carries is kept and named"
    );

    assert_eq!(profile.diagnostics.len(), 2);
    for diagnostic in &profile.diagnostics {
        assert_eq!(diagnostic.profile_guid, PROFILE_GUID);
        assert!(
            diagnostic.message.contains(PROFILE_GUID) && !diagnostic.override_name.is_empty(),
            "the diagnostic names the profile and the override: {}",
            diagnostic.message
        );
    }
    Ok(())
}

#[test]
fn volume_import_parses_the_scene_volume_and_camera_components() -> Result<(), Box<dyn Error>> {
    let stream = unity_yaml::parse(SCENE_YAML)?;
    let assembled = assemble_scene_bundle(&stream)?;
    let volumes = collect_scene_volumes(&stream, &assembled.graph, &assembled.entity_layers);

    assert_eq!(volumes.len(), 3);
    let volume = volumes
        .iter()
        .find(|volume| volume.kind == VolumeComponentKind::PostProcessVolume)
        .ok_or("the scene carries a post processing v2 volume")?;
    assert_eq!(volume.profile_guid.as_deref(), Some(PROFILE_GUID));
    assert!(volume.is_global);
    assert_eq!(volume.weight, 0.75);
    assert_eq!(volume.priority, 10.0);
    assert_eq!(volume.blend_distance, 4.5);
    assert_eq!(volume.entity, 0);

    let unity_volume = volumes
        .iter()
        .find(|volume| volume.kind == VolumeComponentKind::Volume)
        .ok_or("the scene carries a unity volume")?;
    assert_eq!(
        unity_volume.profile_guid.as_deref(),
        Some(ROOM_PROFILE_GUID)
    );
    assert!(!unity_volume.is_global);
    assert_eq!(unity_volume.weight, 0.5);
    assert_eq!(unity_volume.priority, 5.0);
    assert_eq!(unity_volume.blend_distance, 2.5);
    assert_eq!(unity_volume.entity, 1);

    let layer = volumes
        .iter()
        .find(|volume| volume.kind == VolumeComponentKind::PostProcessLayer)
        .ok_or("the scene carries a post process layer component")?;
    assert_eq!(layer.profile_guid.as_deref(), Some(PROFILE_GUID));
    assert_eq!(layer.weight, 0.5);
    assert_eq!(layer.priority, 3.0);
    assert_eq!(layer.antialiasing, Some(2));
    assert_eq!(layer.rendering_layer_mask, Some(u32::MAX));
    assert_eq!(layer.entity, 2);
    Ok(())
}

#[test]
fn volume_import_reads_the_overrides_a_profile_lists_by_guid() -> Result<(), Box<dyn Error>> {
    let root = unique_temp_dir("assets")?;
    let profile_path = root.join("Assets/Profiles/GlobalProfile.asset");
    fs::create_dir_all(parent_of(&profile_path)?)?;
    fs::write(&profile_path, PROFILE_WITH_ASSETS_YAML)?;
    write_meta(&profile_path, PROFILE_GUID)?;
    let bloom_path = root.join("Assets/Profiles/Bloom.asset");
    fs::write(&bloom_path, BLOOM_OVERRIDE_YAML)?;
    write_meta(&bloom_path, BLOOM_GUID)?;

    let index = GuidIndex::build(&root)?;
    let stream = unity_yaml::parse_file(&profile_path)?;
    let profile = parse_volume_profile_stream(PROFILE_GUID, &stream, Some(&index));
    assert_eq!(
        profile.overrides,
        vec![VolumeOverride::Bloom {
            intensity: 2.0,
            threshold: 0.5
        }]
    );
    assert!(profile.diagnostics.is_empty());
    Ok(())
}

/// A project with the authored scene and the authored profile asset.
fn authored_project(name: &str) -> Result<(PathBuf, PathBuf), Box<dyn Error>> {
    let root = unique_temp_dir(name)?;
    let scene_path = root.join("Assets/Scenes/Volumes.unity");
    fs::create_dir_all(parent_of(&scene_path)?)?;
    fs::write(&scene_path, SCENE_YAML)?;
    write_meta(&scene_path, SCENE_GUID)?;
    let profile_path = root.join("Assets/Profiles/GlobalProfile.asset");
    fs::create_dir_all(parent_of(&profile_path)?)?;
    fs::write(&profile_path, PROFILE_YAML)?;
    write_meta(&profile_path, PROFILE_GUID)?;
    Ok((root, scene_path))
}

#[test]
fn volume_import_cooks_the_volumes_and_the_profiles_into_the_scene() -> Result<(), Box<dyn Error>> {
    let (root, scene_path) = authored_project("cooked")?;
    let index = GuidIndex::build(&root)?;
    let cooked = cook_scene_file(&scene_path, Some(&index))?;

    assert_eq!(cooked.volumes.len(), 3);
    let volume = cooked
        .volumes
        .iter()
        .find(|volume| volume.kind == VolumeComponentKind::PostProcessVolume)
        .ok_or("the cooked scene carries the volume component")?;
    assert_eq!(volume.profile_guid.as_deref(), Some(PROFILE_GUID));
    assert!(volume.is_global);
    assert_eq!(volume.weight, 0.75);
    assert_eq!(volume.priority, 10.0);
    assert_eq!(volume.blend_distance, 4.5);

    assert_eq!(cooked.volume_profiles.len(), 2);
    let profile = cooked
        .volume_profiles
        .iter()
        .find(|profile| profile.guid == PROFILE_GUID)
        .ok_or("the cooked scene carries the typed profile")?;
    assert_eq!(profile.overrides.len(), 5);
    assert_eq!(profile.diagnostics.len(), 1);
    assert_eq!(profile.diagnostics[0].override_name, "DepthOfField");

    let missing = cooked
        .volume_profiles
        .iter()
        .find(|profile| profile.guid == ROOM_PROFILE_GUID)
        .ok_or("a profile without an asset is still reported")?;
    assert!(missing.overrides.is_empty());
    assert_eq!(missing.diagnostics.len(), 1);
    assert!(missing.diagnostics[0].message.contains(ROOM_PROFILE_GUID));

    let encoded = cooked.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded.volumes, cooked.volumes);
    assert_eq!(decoded.volume_profiles, cooked.volume_profiles);
    Ok(())
}

#[test]
fn volume_import_keeps_the_volumes_through_the_cooked_scene_cache() -> Result<(), Box<dyn Error>> {
    let (root, scene_path) = authored_project("cache")?;
    let index = GuidIndex::build(&root)?;
    let cooked = cook_scene_file(&scene_path, Some(&index))?;

    let cache_root = root.join("Library/unitas/cache/scene");
    fs::create_dir_all(&cache_root)?;
    let mut cache = CookedSceneCache::open(&cache_root);
    cache.store(&cooked)?;
    cache.save()?;

    let reopened = CookedSceneCache::open(&cache_root);
    let digest = cooked.digest;
    let loaded = reopened.load_payload(digest)?;
    assert_eq!(loaded.volumes, cooked.volumes);
    assert_eq!(loaded.volume_profiles, cooked.volume_profiles);
    Ok(())
}
