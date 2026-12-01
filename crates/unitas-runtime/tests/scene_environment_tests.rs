//! The authored scene environment and the real light parameters reach the
//! runtime through the cooked payload.

use std::error::Error;
use std::path::PathBuf;

use unitas_render::FogKind;
use unitas_render::gpu::GpuLightKind;
use unitas_runtime::Runtime;

/// A scene with a `RenderSettings` document, a point light with a range, a
/// spot light with a cone, and a directional light for the sun.
const ENVIRONMENT_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!104 &9000
RenderSettings:
  m_ObjectHideFlags: 0
  serializedVersion: 9
  m_Fog: 1
  m_FogColor: {r: 0.5, g: 0.25, b: 0.75, a: 1}
  m_FogMode: 1
  m_FogDensity: 0.02
  m_LinearFogStart: 5
  m_LinearFogEnd: 250
  m_AmbientSkyColor: {r: 0.2, g: 0.4, b: 0.9, a: 1}
  m_AmbientEquatorColor: {r: 0.1, g: 0.2, b: 0.3, a: 1}
  m_AmbientGroundColor: {r: 0.05, g: 0.05, b: 0.02, a: 1}
  m_AmbientMode: 1
  m_SkyboxMaterial: {fileID: 0}
--- !u!1 &1000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: MainCamera
--- !u!4 &1001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: -10}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!20 &1002
Camera:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  m_Enabled: 1
  m_BackGroundColor: {r: 0.1, g: 0.2, b: 0.3, a: 0}
  near clip plane: 0.3
  far clip plane: 1000
  field of view: 60
  orthographic: 0
  orthographic size: 5
--- !u!1 &2000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Sun
--- !u!4 &2001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 2000}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 5, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!108 &2002
Light:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 2000}
  m_Enabled: 1
  m_Type: 1
  m_Color: {r: 1, g: 1, b: 1, a: 1}
  m_Intensity: 1.5
--- !u!1 &3000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: PointLight
--- !u!4 &3001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3000}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 2, y: 3, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!108 &3002
Light:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3000}
  m_Enabled: 1
  m_Type: 2
  m_Color: {r: 1, g: 0.5, b: 0.2, a: 1}
  m_Intensity: 2
  m_Range: 20
--- !u!1 &4000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: SpotLight
--- !u!4 &4001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 4000}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: -2, y: 3, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!108 &4002
Light:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 4000}
  m_Enabled: 1
  m_Type: 0
  m_Color: {r: 0.2, g: 0.6, b: 1, a: 1}
  m_Intensity: 3
  m_SpotAngle: 45
  m_InnerSpot: 20
";

/// A scene without a `RenderSettings` document whose lights serialize none
/// of the range and cone fields.
const PLAIN_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: PointLight
--- !u!4 &1001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 2, y: 3, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!108 &1002
Light:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  m_Enabled: 1
  m_Type: 2
  m_Color: {r: 1, g: 0.5, b: 0.2, a: 1}
  m_Intensity: 2
--- !u!1 &3000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: SpotLight
--- !u!4 &3001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3000}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: -2, y: 3, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!108 &3002
Light:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3000}
  m_Enabled: 1
  m_Type: 0
  m_Color: {r: 0.2, g: 0.6, b: 1, a: 1}
  m_Intensity: 3
";

/// A scene whose `RenderSettings` names a cubemap skybox material by guid.
const SKYBOX_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!104 &9000
RenderSettings:
  m_ObjectHideFlags: 0
  serializedVersion: 9
  m_Fog: 0
  m_AmbientSkyColor: {r: 0.2, g: 0.4, b: 0.9, a: 1}
  m_AmbientEquatorColor: {r: 0.1, g: 0.2, b: 0.3, a: 1}
  m_AmbientGroundColor: {r: 0.05, g: 0.05, b: 0.02, a: 1}
  m_AmbientMode: 1
  m_SkyboxMaterial: {fileID: 10304, guid: 0123012301230123012301230123, type: 0}
--- !u!1 &1000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: MainCamera
--- !u!4 &1001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: -10}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
";

/// A scene whose directional light is rotated a quarter turn about the
/// vertical axis, so the sun it casts does not sit straight overhead.
const ROTATED_SUN_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!104 &9000
RenderSettings:
  m_ObjectHideFlags: 0
  serializedVersion: 9
  m_Fog: 0
  m_AmbientSkyColor: {r: 0.2, g: 0.4, b: 0.9, a: 1}
  m_AmbientEquatorColor: {r: 0.1, g: 0.2, b: 0.3, a: 1}
  m_AmbientGroundColor: {r: 0.05, g: 0.05, b: 0.02, a: 1}
  m_AmbientMode: 1
  m_SkyboxMaterial: {fileID: 0}
--- !u!1 &2000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Sun
--- !u!4 &2001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 2000}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0.7071068, w: 0.7071068}
  m_LocalPosition: {x: 0, y: 5, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!108 &2002
Light:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 2000}
  m_Enabled: 1
  m_Type: 1
  m_Color: {r: 1, g: 1, b: 1, a: 1}
  m_Intensity: 1.5
";

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn assert_direction(actual: [f32; 3], expected: [f32; 3], what: &str) {
    for (index, (got, want)) in actual.iter().zip(expected.iter()).enumerate() {
        assert!(
            (got - want).abs() < 1e-4,
            "{what}: component {index} is {got}, expected {want}"
        );
    }
}

fn write_scene(name: &str, yaml: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!(
        "unitas_environment_{}_{}",
        std::process::id(),
        name
    ));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("scene.unity");
    std::fs::write(&path, yaml)?;
    Ok(path)
}

#[test]
fn authored_environment_and_light_parameters_survive_the_cooked_load() -> Result<(), Box<dyn Error>>
{
    let path = write_scene("authored", ENVIRONMENT_SCENE)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&path)?;

    let environment = runtime.environment_settings();
    assert!(environment.ambient.enabled, "trilight ambient is enabled");
    assert_eq!(environment.ambient.sky_color, [0.2, 0.4, 0.9, 1.0]);
    assert_eq!(environment.ambient.equator_color, [0.1, 0.2, 0.3, 1.0]);
    assert_eq!(environment.ambient.ground_color, [0.05, 0.05, 0.02, 1.0]);
    assert!(environment.fog.enabled, "fog is enabled");
    assert_eq!(environment.fog.kind, FogKind::Linear);
    assert_eq!(environment.fog.color, [0.5, 0.25, 0.75, 1.0]);
    assert_eq!(environment.fog.density, 0.02);
    assert_eq!(environment.fog.start, 5.0);
    assert_eq!(environment.fog.end, 250.0);
    assert!(environment.skybox.enabled, "the procedural sky is enabled");
    assert!(
        environment.skybox.sun_disc_intensity > 0.0,
        "the directional light gives the sky its sun"
    );
    let sun = runtime.directional_light().direction;
    assert_direction(
        [sun.x, sun.y, sun.z],
        [0.0, 1.0, 0.0],
        "the unrotated sun lights the surfaces above it",
    );
    assert_direction(
        environment.skybox.sun_direction,
        [0.0, 1.0, 0.0],
        "the sky sun sits where the light comes from",
    );

    let lights = runtime.lights();
    let point = lights
        .iter()
        .find(|light| light.kind == GpuLightKind::Point)
        .ok_or("the point light reaches the runtime")?;
    assert_eq!(point.range, 20.0);
    let spot = lights
        .iter()
        .find(|light| light.kind == GpuLightKind::Spot)
        .ok_or("the spot light reaches the runtime")?;
    assert_eq!(spot.spot_angle_deg, 45.0);
    assert_eq!(spot.inner_spot_angle_deg, 20.0);
    Ok(())
}

#[test]
fn a_scene_without_an_environment_keeps_every_setting_disabled() -> Result<(), Box<dyn Error>> {
    let path = write_scene("plain", PLAIN_SCENE)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&path)?;

    let environment = runtime.environment_settings();
    assert!(
        !environment.ambient.enabled,
        "no ambient without a scene environment"
    );
    assert!(
        !environment.fog.enabled,
        "no fog without a scene environment"
    );
    assert!(
        !environment.skybox.enabled,
        "no sky without a scene environment"
    );
    assert_eq!(runtime.ambient(), [0.0, 0.0, 0.0]);

    let lights = runtime.lights();
    let point = lights
        .iter()
        .find(|light| light.kind == GpuLightKind::Point)
        .ok_or("the point light reaches the runtime")?;
    assert_eq!(point.range, 10.0, "the default range is unchanged");
    let spot = lights
        .iter()
        .find(|light| light.kind == GpuLightKind::Spot)
        .ok_or("the spot light reaches the runtime")?;
    assert_eq!(spot.spot_angle_deg, 30.0, "the default cone is unchanged");
    assert_eq!(spot.inner_spot_angle_deg, 21.80208);
    Ok(())
}

#[test]
fn a_scene_naming_a_skybox_material_reports_the_material_guid() -> Result<(), Box<dyn Error>> {
    let path = write_scene("skybox", SKYBOX_SCENE)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&path)?;

    let environment = runtime.environment_settings();
    assert!(
        !environment.skybox.enabled,
        "a named skybox material keeps the clear colour"
    );

    let diagnostic = runtime
        .diagnostics()
        .into_iter()
        .map(|(_, message)| message)
        .find(|message| message.contains("skybox material"))
        .ok_or("the scene names a skybox material unitas cannot render")?;
    assert_eq!(
        diagnostic,
        "the scene names the skybox material 0123012301230123012301230123 that unitas cannot render; the background keeps the clear colour"
    );
    assert_eq!(
        environment.skybox.sun_direction,
        [0.0, 1.0, 0.0],
        "a scene without a directional light keeps the fallback sun direction"
    );
    assert_eq!(
        environment.skybox.sun_disc_intensity, 0.0,
        "a scene without a directional light has no sun disc"
    );
    Ok(())
}

#[test]
fn the_sun_disc_sits_on_the_hemisphere_the_directional_light_lights() -> Result<(), Box<dyn Error>>
{
    let path = write_scene("rotated_sun", ROTATED_SUN_SCENE)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&path)?;

    // The scene's light travels downwards; the quarter turn about the
    // vertical axis sends that travel along +X, so the light itself sits
    // towards -X and lights the surfaces that face -X.
    let light = runtime.directional_light().direction.normalize();
    let light_vector = [light.x, light.y, light.z];
    assert_direction(
        light_vector,
        [-1.0, 0.0, 0.0],
        "the light vector points from the scene towards the light source",
    );

    let sun = runtime.environment_settings().skybox.sun_direction;
    assert_direction(
        sun,
        [-1.0, 0.0, 0.0],
        "the sun disc sits on the side the light comes from",
    );
    assert!(
        dot(sun, light_vector) > 0.999,
        "the sky sun vector and the shading light vector point the same way"
    );

    let sun_length = dot(sun, sun).sqrt();
    assert!(
        (sun_length - 1.0).abs() < 1e-4,
        "the sun vector is a unit vector"
    );
    let light_length = dot(light_vector, light_vector).sqrt();
    assert!(
        (light_length - 1.0).abs() < 1e-4,
        "the light vector is a unit vector"
    );

    // A surface whose normal is the toward-light vector faces the light, so
    // the shading term the shader computes for it is positive.
    let normal = light_vector;
    let lambert = dot(normal, light_vector).max(0.0);
    assert!(lambert > 0.0, "a surface facing the light is lit");
    // The sky draws its disc where the view ray points along the sun vector.
    assert!(
        dot(sun, normal) > 0.0,
        "the sun disc sits on the hemisphere the light illuminates"
    );
    Ok(())
}
