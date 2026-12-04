use std::path::Path;

use unitas_asset::cooked_scene::cook_scene_from_stream;
use unitas_asset::scene::{assemble_scene_bundle, LIGHT2D_SCRIPT_GUID};
use unitas_asset::unity_yaml;
use unitas_core::EntityId;

const LIGHT2D_GUID: &str = "073797afb82c5a1438f328866b10b3f0"; // pragma: allowlist secret // pragma: allowlist secret

const LIGHT2D_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: Lantern
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 1, y: 2, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!114 &102
MonoBehaviour:
  m_GameObject: {fileID: 100}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 073797afb82c5a1438f328866b10b3f0, type: 3}
  m_LightType: 2
  m_Color: {r: 1, g: 0.5, b: 0.25, a: 1}
  m_Intensity: 2
  m_PointLightInnerRadius: 0.25
  m_PointLightOuterRadius: 3.5
  m_PointLightInnerAngle: 90
  m_PointLightOuterAngle: 120
";

const LIGHT2D_WITHOUT_FIELDS_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: BareLantern
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!114 &102
MonoBehaviour:
  m_GameObject: {fileID: 100}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 073797afb82c5a1438f328866b10b3f0, type: 3}
";

const MALFORMED_LIGHT2D_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: BrokenLantern
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!114 &102
MonoBehaviour:
  m_GameObject: {fileID: 100}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 073797afb82c5a1438f328866b10b3f0, type: 3}
  m_LightType: 7
";

const NO_LIGHT_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: Plain
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
";

fn cook(yaml: &str) -> Result<unitas_asset::cooked_scene::CookedScene, Box<dyn std::error::Error>> {
    let stream = unity_yaml::parse(yaml)?;
    let assembled = assemble_scene_bundle(&stream)?;
    let scene_path = Path::new("Light2DProbe.unity");
    Ok(cook_scene_from_stream(
        "Light2DProbe",
        &stream,
        &assembled,
        scene_path,
        None,
    )?)
}

#[test]
fn the_light_2d_script_guid_is_the_urp_package_guid() {
    assert_eq!(
        LIGHT2D_SCRIPT_GUID, LIGHT2D_GUID,
        "the Light2D script guid is the URP package metadata guid read from Unity-Technologies/Graphics master, Packages/com.unity.render-pipelines.universal/Runtime/2D/Lights/Light2D.cs.meta, on 2026-12-04"
    );
}

#[test]
fn a_scene_light_2d_cooks_into_a_cooked_light_2d_record() -> Result<(), Box<dyn std::error::Error>>
{
    let cooked = cook(LIGHT2D_SCENE)?;
    assert_eq!(cooked.lights_2d.len(), 1, "one Light2D cooks");
    let light = &cooked.lights_2d[0];
    assert_eq!(light.entity, 0);
    assert_eq!(light.kind, 2, "a spot light keeps the bridge kind code");
    assert_eq!(light.color, [1.0, 0.5, 0.25]);
    assert_eq!(light.intensity, 2.0);
    assert_eq!(light.inner_radius, 0.25);
    assert_eq!(light.outer_radius, 3.5);
    assert_eq!(light.inner_angle_deg, 90.0);
    assert_eq!(light.outer_angle_deg, 120.0);
    assert!(light.enabled);
    Ok(())
}

#[test]
fn a_light_2d_without_fields_takes_the_unity_defaults() -> Result<(), Box<dyn std::error::Error>> {
    let cooked = cook(LIGHT2D_WITHOUT_FIELDS_SCENE)?;
    assert_eq!(cooked.lights_2d.len(), 1, "one Light2D cooks");
    let light = &cooked.lights_2d[0];
    assert_eq!(light.kind, 1, "a light without a kind is a point light");
    assert_eq!(light.color, [1.0, 1.0, 1.0]);
    assert_eq!(light.intensity, 1.0);
    assert_eq!(light.inner_radius, 0.0);
    assert_eq!(light.outer_radius, 1.0);
    assert_eq!(light.inner_angle_deg, 360.0);
    assert_eq!(light.outer_angle_deg, 360.0);
    assert!(light.enabled);
    Ok(())
}

#[test]
fn a_malformed_light_2d_names_its_object_and_contributes_no_light_state(
) -> Result<(), Box<dyn std::error::Error>> {
    let stream = unity_yaml::parse(MALFORMED_LIGHT2D_SCENE)?;
    let assembled = assemble_scene_bundle(&stream)?;
    assert!(
        assembled.lights_2d.is_empty(),
        "a malformed light contributes no state"
    );
    assert_eq!(
        assembled.diagnostics.len(),
        1,
        "the malformed light is reported"
    );
    let (entity, message) = &assembled.diagnostics[0];
    assert_eq!(*entity, EntityId::new(0));
    assert!(
        message.contains("BrokenLantern"),
        "the diagnostic names the offending object: {message}"
    );
    assert!(
        message.contains("unknown light type 7"),
        "the diagnostic names the offending value: {message}"
    );
    let cooked = cook_scene_from_stream(
        "Light2DProbe",
        &stream,
        &assembled,
        Path::new("Light2DProbe.unity"),
        None,
    )?;
    assert!(
        cooked.lights_2d.is_empty(),
        "a malformed light cooks into no light state"
    );
    Ok(())
}

#[test]
fn a_scene_without_a_light_2d_cooks_to_a_payload_without_a_light_section(
) -> Result<(), Box<dyn std::error::Error>> {
    let cooked = cook(NO_LIGHT_SCENE)?;
    assert!(cooked.lights_2d.is_empty());
    let payload = cooked.encode()?;
    assert!(
        !payload
            .windows(b"lights_2d".len())
            .any(|window| window == b"lights_2d"),
        "a scene without a 2D light keeps the payload bytes it had before the section existed"
    );
    Ok(())
}
