//! A scene that names a cubemap skybox material draws that cubemap: the
//! sky pixels come from the cubemap, not from the procedural sky and not
//! from the clear colour.

use std::error::Error;
use std::path::{Path, PathBuf};

use unitas_runtime::Runtime;

const MATERIAL_GUID: &str = "11111111111111111111111111111111";
const TEXTURE_GUID: &str = "22222222222222222222222222222222";

/// The face colours in the cube order `+X, -X, +Y, -Y, +Z, -Z`.
const FACE_COLORS: [[u8; 3]; 6] = [
    [255, 0, 0],   // +X red
    [0, 255, 0],   // -X green
    [0, 0, 255],   // +Y blue
    [255, 255, 0], // -Y yellow
    [0, 255, 255], // +Z cyan
    [255, 0, 255], // -Z magenta
];

/// Where each face sits in the cross-horizontal grid, in the cube order.
const FACE_GRID: [(u16, u16); 6] = [(2, 1), (0, 1), (1, 0), (1, 2), (1, 1), (3, 1)];

const FRAME_SIZE: u32 = 64;

/// A scene whose `RenderSettings` names a skybox material by guid.
const SCENE: &str = "%YAML 1.1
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
  m_SkyboxMaterial: {fileID: 10304, guid: 11111111111111111111111111111111, type: 2}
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
";

/// The same scene without a skybox material, so it keeps the procedural sky.
const SCENE_WITHOUT_SKYBOX: &str = "%YAML 1.1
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
";

/// A skybox material that names the cubemap texture.
const MATERIAL: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!21 &2100000
Material:
  m_Name: SkyboxCubemap
  m_Shader: {fileID: 103, guid: 0000000000000000f000000000000000, type: 0}
  m_SavedProperties:
    serializedVersion: 2
    m_TexEnvs:
    - _MainTex:
        m_Texture: {fileID: 8900000, guid: 22222222222222222222222222222222, type: 3}
        m_Scale: {x: 1, y: 1}
        m_Offset: {x: 0, y: 0}
";

fn meta(guid: &str) -> String {
    format!("fileFormatVersion: 2\nguid: {guid}\n")
}

/// Writes a project whose `Assets` hold a cross-horizontal cubemap and the
/// skybox material that names it.
fn write_project(root: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let assets = root.join("Assets");
    let scenes = assets.join("Scenes");
    std::fs::create_dir_all(&scenes)?;
    let face_size = 2u16;
    let width = face_size * 4;
    let height = face_size * 3;
    let mut tga = vec![0u8; 18 + (width as usize) * (height as usize) * 3];
    tga[2] = 2;
    tga[12..14].copy_from_slice(&width.to_le_bytes());
    tga[14..16].copy_from_slice(&height.to_le_bytes());
    tga[16] = 24;
    tga[17] = 0x20;
    for (color, (column, row)) in FACE_COLORS.iter().zip(FACE_GRID) {
        for y in 0..face_size {
            for x in 0..face_size {
                let pixel = (row * face_size + y) as usize * width as usize
                    + (column * face_size + x) as usize;
                let offset = 18 + pixel * 3;
                tga[offset] = color[2];
                tga[offset + 1] = color[1];
                tga[offset + 2] = color[0];
            }
        }
    }
    std::fs::write(assets.join("Sky.cubemap"), &tga)?;
    std::fs::write(assets.join("Sky.cubemap.meta"), meta(TEXTURE_GUID))?;
    std::fs::write(assets.join("Sky.mat"), MATERIAL)?;
    std::fs::write(assets.join("Sky.mat.meta"), meta(MATERIAL_GUID))?;
    let scene_path = scenes.join("Sky.unity");
    std::fs::write(&scene_path, SCENE)?;
    let plain_path = scenes.join("Plain.unity");
    std::fs::write(&plain_path, SCENE_WITHOUT_SKYBOX)?;
    Ok(scene_path)
}

fn project_root(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("unitas_skybox_{}_{name}", std::process::id()))
}

fn sky_pixel(runtime: &mut Runtime) -> Result<[u8; 4], Box<dyn Error>> {
    let frame = runtime.capture_scene_frame(FRAME_SIZE, FRAME_SIZE)?;
    Ok(frame.image.get_pixel(FRAME_SIZE / 2, FRAME_SIZE / 2))
}

#[test]
fn a_scene_naming_a_cubemap_skybox_material_draws_the_cubemap() -> Result<(), Box<dyn Error>> {
    let root = project_root("cubemap");
    let _ = std::fs::remove_dir_all(&root);
    let scene_path = write_project(&root)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;

    let environment = runtime.environment_settings();
    assert!(
        environment.skybox.enabled,
        "the resolved cubemap enables the sky"
    );
    let diagnostic = runtime
        .diagnostics()
        .into_iter()
        .find(|(_, message)| message.contains("skybox material"));
    assert!(
        diagnostic.is_none(),
        "a resolved skybox material reports no diagnostic: {diagnostic:?}"
    );

    let pixel = sky_pixel(&mut runtime)?;
    let expected = FACE_COLORS[4];
    assert!(
        pixel[0] <= 15 && pixel[1] >= 240 && pixel[2] >= 240,
        "the sky pixel must come from the +Z cyan cubemap face, got {pixel:?}"
    );
    assert_eq!(
        [pixel[0], pixel[1], pixel[2]],
        expected,
        "the sky pixel is the +Z face colour"
    );
    Ok(())
}

#[test]
fn the_cubemap_sky_differs_from_the_procedural_sky_of_a_scene_without_one()
-> Result<(), Box<dyn Error>> {
    let root = project_root("compare");
    let _ = std::fs::remove_dir_all(&root);
    let _ = write_project(&root)?;
    let plain_path = root.join("Assets").join("Scenes").join("Plain.unity");

    let mut cubemap_runtime = Runtime::new()?;
    cubemap_runtime.load_cooked_scene_file(&root.join("Assets/Scenes/Sky.unity"))?;
    let mut plain_runtime = Runtime::new()?;
    plain_runtime.load_cooked_scene_file(&plain_path)?;

    let cubemap_pixel = sky_pixel(&mut cubemap_runtime)?;
    let procedural_pixel = sky_pixel(&mut plain_runtime)?;
    assert_ne!(
        cubemap_pixel, procedural_pixel,
        "the cubemap sky must differ from the procedural sky"
    );
    assert!(
        procedural_pixel[2] as i32 - procedural_pixel[0] as i32 > 20,
        "the scene without a cubemap keeps the bluish procedural sky, got {procedural_pixel:?}"
    );
    Ok(())
}

#[test]
fn a_scene_naming_a_missing_skybox_material_keeps_the_clear_colour_and_says_why()
-> Result<(), Box<dyn Error>> {
    let root = project_root("missing");
    let _ = std::fs::remove_dir_all(&root);
    let assets = root.join("Assets");
    let scenes = assets.join("Scenes");
    std::fs::create_dir_all(&scenes)?;
    std::fs::write(assets.join("Sky.mat"), MATERIAL)?;
    std::fs::write(assets.join("Sky.mat.meta"), meta(MATERIAL_GUID))?;
    let scene_path = scenes.join("Sky.unity");
    std::fs::write(&scene_path, SCENE)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;

    assert!(
        !runtime.environment_settings().skybox.enabled,
        "a missing cubemap keeps the clear colour"
    );
    let diagnostic = runtime
        .diagnostics()
        .into_iter()
        .map(|(_, message)| message)
        .find(|message| message.contains("skybox material"))
        .ok_or("the missing skybox material is reported")?;
    assert!(
        diagnostic.contains(MATERIAL_GUID),
        "the diagnostic names the material: {diagnostic}"
    );
    assert!(
        diagnostic.contains("clear colour"),
        "the diagnostic names the fallback: {diagnostic}"
    );
    Ok(())
}
