use std::path::Path;

use unitas_render::Light2DKind;
use unitas_runtime::{
    Runtime, test_read_path_buffer, unitas_runtime_destroy, unitas_runtime_new,
    unitas_runtime_object_create, unitas_runtime_object_set_transform, unitas_runtime_path_buffer,
    unitas_runtime_render_light2d_create, unitas_runtime_render_light2d_destroy,
    unitas_runtime_render_light2d_get_kind, unitas_runtime_render_light2d_get_state,
    unitas_runtime_render_light2d_set_angles, unitas_runtime_render_light2d_set_color,
    unitas_runtime_render_light2d_set_direction, unitas_runtime_render_light2d_set_enabled,
    unitas_runtime_render_light2d_set_intensity, unitas_runtime_render_light2d_set_kind,
    unitas_runtime_render_light2d_set_position, unitas_runtime_render_light2d_set_radii,
};

const SCENE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: Main Camera
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 0, y: 0, z: -2}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!20 &102
Camera:
  m_GameObject: {fileID: 100}
  orthographic: 1
  orthographic size: 2
  field of view: 60
  near clip plane: 0.1
  far clip plane: 100
  m_BackGroundColor: {r: 0, g: 0, b: 0, a: 1}
--- !u!1 &1
GameObject:
  m_Name: CenterSprite
  m_Layer: 0
--- !u!4 &2
Transform:
  m_GameObject: {fileID: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!212 &3
SpriteRenderer:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 0.4, g: 0.6, b: 0.8, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 0
  m_SortingOrder: 0
";

fn write_test_tga(path: &Path, width: u16, height: u16, rgb: [u8; 3]) -> std::io::Result<()> {
    let mut bytes = vec![0u8; 18 + width as usize * height as usize * 3];
    bytes[2] = 2;
    bytes[12..14].copy_from_slice(&width.to_le_bytes());
    bytes[14..16].copy_from_slice(&height.to_le_bytes());
    bytes[16] = 24;
    bytes[17] = 0x20;
    for chunk in bytes[18..].chunks_exact_mut(3) {
        chunk[0] = rgb[2];
        chunk[1] = rgb[1];
        chunk[2] = rgb[0];
    }
    std::fs::write(path, bytes)
}

fn read_f32_le(bytes: &[u8], index: usize) -> f32 {
    let start = index * 4;
    let mut chunk = [0u8; 4];
    chunk.copy_from_slice(&bytes[start..start + 4]);
    f32::from_le_bytes(chunk)
}

fn assert_light_2d_abi_state(handle: u64, light: u64) -> Result<(), Box<dyn std::error::Error>> {
    let buffer = unitas_runtime_path_buffer(handle, 128);
    assert_ne!(buffer, 0);
    assert_eq!(
        unitas_runtime_render_light2d_get_state(handle, light, buffer as *mut f32),
        0
    );

    let mut raw = [0u8; 56];
    test_read_path_buffer(handle, &mut raw)?;
    for (idx, expected) in [
        (0, 2.0),
        (1, 0.25),
        (2, 0.5),
        (3, 0.75),
        (4, 2.5),
        (5, 4.0),
        (6, -5.0),
        (7, 0.6),
        (8, 0.8),
        (9, 0.5),
        (10, 3.5),
        (11, 15.0),
        (12, 45.0),
        (13, 0.0),
    ] {
        assert!((read_f32_le(&raw, idx) - expected).abs() < 1e-6);
    }
    Ok(())
}

#[test]
fn light_2d_abi_roundtrip_and_invalid_argument_handling() -> Result<(), Box<dyn std::error::Error>>
{
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    let entity = unitas_runtime_object_create(handle, 0, 0);
    assert_ne!(entity, 0);
    assert_eq!(
        unitas_runtime_object_set_transform(
            handle, entity, 1.5, -2.5, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0,
        ),
        0
    );

    let light = unitas_runtime_render_light2d_create(handle, entity);
    assert_ne!(light, 0);
    assert_eq!(unitas_runtime_render_light2d_get_kind(handle, light), 1);

    assert_eq!(unitas_runtime_render_light2d_set_kind(handle, light, 2), 0);
    assert_eq!(unitas_runtime_render_light2d_get_kind(handle, light), 2);
    assert_eq!(
        unitas_runtime_render_light2d_set_color(handle, light, 0.25, 0.5, 0.75),
        0
    );
    assert_eq!(
        unitas_runtime_render_light2d_set_intensity(handle, light, 2.5),
        0
    );
    assert_eq!(
        unitas_runtime_render_light2d_set_radii(handle, light, 0.5, 3.5),
        0
    );
    assert_eq!(
        unitas_runtime_render_light2d_set_angles(handle, light, 15.0, 45.0),
        0
    );
    assert_eq!(
        unitas_runtime_render_light2d_set_position(handle, light, 4.0, -5.0),
        0
    );
    assert_eq!(
        unitas_runtime_render_light2d_set_direction(handle, light, 0.6, 0.8),
        0
    );
    assert_eq!(
        unitas_runtime_render_light2d_set_enabled(handle, light, 0),
        0
    );

    assert_light_2d_abi_state(handle, light)?;

    assert_eq!(unitas_runtime_render_light2d_set_kind(handle, light, 9), -2);
    assert_eq!(
        unitas_runtime_render_light2d_set_kind(handle, 999999, 0),
        -1
    );
    assert_eq!(unitas_runtime_render_light2d_destroy(handle, light), 0);
    assert_eq!(unitas_runtime_render_light2d_destroy(handle, light), -1);
    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

fn load_light_2d_capture_runtime(dir: &Path) -> Result<Runtime, Box<dyn std::error::Error>> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir)?;
    let texture = dir.join("sprite.tga");
    write_test_tga(&texture, 100, 100, [255, 255, 255])?;
    std::fs::write(
        texture.with_extension("tga.meta"),
        "fileFormatVersion: 2\nguid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nTextureImporter:\n  sRGBTexture: 0\n",
    )?;
    let scene_path = dir.join("Light2DScene.unity");
    std::fs::write(&scene_path, SCENE_YAML)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    Ok(runtime)
}

#[test]
fn light_2d_extraction_uses_entity_world_transform_and_brightens_captured_sprite()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!(
        "unitas_runtime_light_2d_capture_{}",
        std::process::id()
    ));
    let mut runtime = load_light_2d_capture_runtime(&dir)?;

    let unlit_frame = runtime.capture_scene_frame(64, 64)?;
    let unlit_center = unlit_frame.image.get_pixel(32, 32);

    let light_entity = runtime.create_runtime_object("PointLight2D")?;
    runtime.set_runtime_object_transform(
        light_entity,
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
    )?;
    let light_handle = runtime.create_render_light_2d(Some(light_entity));
    assert!(runtime.set_render_light_2d_kind(light_handle, Light2DKind::Point));
    assert!(runtime.set_render_light_2d_color(light_handle, [1.0, 0.5, 0.0]));
    assert!(runtime.set_render_light_2d_intensity(light_handle, 1.0));
    assert!(runtime.set_render_light_2d_radii(light_handle, 0.2, 1.5));

    let extracted = runtime.lights_2d();
    assert_eq!(extracted.len(), 1);
    assert_eq!(extracted[0].kind, Light2DKind::Point);
    assert_eq!(extracted[0].position, [0.0, 0.0]);
    assert_eq!(extracted[0].direction, [0.0, 1.0]);

    let lit_frame = runtime.capture_scene_frame(64, 64)?;
    let lit_center = lit_frame.image.get_pixel(32, 32);

    assert!(
        lit_center[0] > unlit_center[0] && lit_center[1] > unlit_center[1],
        "expected point Light2D to brighten the sprite at center: unlit={unlit_center:?}, lit={lit_center:?}"
    );
    assert_eq!(
        lit_center[2], unlit_center[2],
        "expected zero blue light channel to leave sprite blue unchanged: unlit={unlit_center:?}, lit={lit_center:?}"
    );

    assert!(runtime.set_render_light_2d_enabled(light_handle, false));
    assert!(runtime.lights_2d().is_empty());
    let disabled_frame = runtime.capture_scene_frame(64, 64)?;
    assert_eq!(disabled_frame.image.get_pixel(32, 32), unlit_center);

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

const SCENE_LIGHT_PREFIX: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: Main Camera
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 0, y: 0, z: -2}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!20 &102
Camera:
  m_GameObject: {fileID: 100}
  orthographic: 1
  orthographic size: 2
  field of view: 60
  near clip plane: 0.1
  far clip plane: 100
  m_BackGroundColor: {r: 0, g: 0, b: 0, a: 1}
--- !u!1 &1
GameObject:
  m_Name: CenterSprite
  m_Layer: 0
--- !u!4 &2
Transform:
  m_GameObject: {fileID: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!212 &3
SpriteRenderer:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 0.4, g: 0.6, b: 0.8, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 0
  m_SortingOrder: 0
";

const SCENE_LIGHT_OBJECT: &str = "--- !u!1 &200
GameObject:
  m_Name: Lantern
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &201
Transform:
  m_GameObject: {fileID: 200}
  m_LocalPosition: {x: 0.5, y: 0.25, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!114 &202
MonoBehaviour:
  m_GameObject: {fileID: 200}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 073797afb82c5a1438f328866b10b3f0, type: 3}
  m_LightType: 1
  m_Color: {r: 1, g: 0.5, b: 0, a: 1}
  m_Intensity: 1
  m_PointLightInnerRadius: 0.2
  m_PointLightOuterRadius: 1.5
  m_PointLightInnerAngle: 90
  m_PointLightOuterAngle: 120
";

const SCENE_MALFORMED_LIGHT_OBJECT: &str = "--- !u!1 &200
GameObject:
  m_Name: Lantern
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &201
Transform:
  m_GameObject: {fileID: 200}
  m_LocalPosition: {x: 0.5, y: 0.25, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!114 &202
MonoBehaviour:
  m_GameObject: {fileID: 200}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 073797afb82c5a1438f328866b10b3f0, type: 3}
  m_LightType: 7
";

fn load_scene_light_runtime(
    dir: &Path,
    scene: &str,
) -> Result<Runtime, Box<dyn std::error::Error>> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir)?;
    let texture = dir.join("sprite.tga");
    write_test_tga(&texture, 100, 100, [255, 255, 255])?;
    std::fs::write(
        texture.with_extension("tga.meta"),
        "fileFormatVersion: 2\nguid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nTextureImporter:\n  sRGBTexture: 0\n",
    )?;
    let scene_path = dir.join("Light2DScene.unity");
    std::fs::write(&scene_path, scene)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    Ok(runtime)
}

fn scene_light_dir(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("unitas_runtime_scene_light_2d_{tag}"))
}

#[test]
fn a_scene_light_2d_materializes_into_a_runtime_2d_light() -> Result<(), Box<dyn std::error::Error>>
{
    let lit_dir = scene_light_dir("lit");
    let mut runtime = load_scene_light_runtime(
        &lit_dir,
        &format!("{SCENE_LIGHT_PREFIX}{SCENE_LIGHT_OBJECT}"),
    )?;

    let lights = runtime.lights_2d();
    assert_eq!(
        lights.len(),
        1,
        "the authored Light2D becomes one runtime light"
    );
    let light = &lights[0];
    assert_eq!(light.kind, Light2DKind::Point);
    assert_eq!(light.color, [1.0, 0.5, 0.0]);
    assert_eq!(light.intensity, 1.0);
    assert_eq!(light.inner_radius, 0.2);
    assert_eq!(light.outer_radius, 1.5);
    assert_eq!(
        light.inner_angle_deg, 45.0,
        "Unity's full inner angle becomes the runtime cone half-angle"
    );
    assert_eq!(light.outer_angle_deg, 60.0);
    assert_eq!(
        light.position,
        [0.5, 0.25],
        "the light takes the world position of its GameObject"
    );
    assert_eq!(light.direction, [0.0, 1.0]);

    let unlit_dir = scene_light_dir("unlit");
    let mut unlit = load_scene_light_runtime(&unlit_dir, SCENE_LIGHT_PREFIX)?;
    assert!(
        unlit.lights_2d().is_empty(),
        "a scene without a Light2D has no runtime light"
    );
    let unlit_frame = unlit.capture_scene_frame(64, 64)?;
    let lit_frame = runtime.capture_scene_frame(64, 64)?;
    let unlit_center = unlit_frame.image.get_pixel(32, 32);
    let lit_center = lit_frame.image.get_pixel(32, 32);
    assert!(
        lit_center[0] > unlit_center[0] && lit_center[1] > unlit_center[1],
        "the authored light brightens the sprite: unlit={unlit_center:?}, lit={lit_center:?}"
    );
    assert_eq!(
        lit_center[2], unlit_center[2],
        "the zero blue channel leaves the blue unchanged: unlit={unlit_center:?}, lit={lit_center:?}"
    );

    let _ = std::fs::remove_dir_all(&lit_dir);
    let _ = std::fs::remove_dir_all(&unlit_dir);
    Ok(())
}

#[test]
fn a_scene_without_a_light_2d_captures_the_same_bytes_as_a_scene_whose_light_is_malformed()
-> Result<(), Box<dyn std::error::Error>> {
    let plain_dir = scene_light_dir("plain");
    let mut plain = load_scene_light_runtime(&plain_dir, SCENE_LIGHT_PREFIX)?;
    let malformed_dir = scene_light_dir("malformed");
    let mut malformed = load_scene_light_runtime(
        &malformed_dir,
        &format!("{SCENE_LIGHT_PREFIX}{SCENE_MALFORMED_LIGHT_OBJECT}"),
    )?;

    assert!(
        plain.lights_2d().is_empty(),
        "a scene without a Light2D has no runtime light"
    );
    assert!(
        malformed.lights_2d().is_empty(),
        "a malformed Light2D contributes no light state"
    );
    let plain_frame = plain.capture_scene_frame(64, 64)?;
    let malformed_frame = malformed.capture_scene_frame(64, 64)?;
    assert_eq!(
        plain_frame.image.pixels, malformed_frame.image.pixels,
        "a scene without a 2D light captures the same bytes as a scene whose light is malformed"
    );

    let _ = std::fs::remove_dir_all(&plain_dir);
    let _ = std::fs::remove_dir_all(&malformed_dir);
    Ok(())
}
