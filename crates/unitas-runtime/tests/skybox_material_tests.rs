//! The four Unity skybox material families resolve into the cubemap the sky
//! samples: `Skybox/6 Sided` assembles its six faces, `Skybox/Panoramic`
//! bakes its equirectangular texture, `Skybox/Procedural` synthesizes the
//! gradient sky, and `Skybox/Cubemap` keeps its texture.
//!
//! A material that names none of those keeps the clear colour and says why.
//!
//! The family is read from the properties a material saves, not from the
//! shader it names, so the fixtures reference the built-in shader the way the
//! repository's other skybox fixtures do.

use std::error::Error;
use std::path::{Path, PathBuf};

use unitas_runtime::Runtime;

type TestResult = Result<(), Box<dyn Error>>;

const MATERIAL_GUID: &str = "11111111111111111111111111111111";

/// The scene names a skybox material and keeps the ambient colours the
/// procedural sky is drawn from.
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

/// The face colours of a six-sided sky, in the cube order `+X, -X, +Y, -Y,
/// +Z, -Z`.
const FACE_COLORS: [[u8; 3]; 6] = [
    [255, 0, 0],   // +X right
    [0, 255, 0],   // -X left
    [0, 0, 255],   // +Y up
    [255, 255, 0], // -Y down
    [0, 255, 255], // +Z front
    [255, 0, 255], // -Z back
];

fn meta(guid: &str) -> String {
    format!("fileFormatVersion: 2\nguid: {guid}\n")
}

/// Writes an uncompressed 24-bit TGA whose every pixel is `color`.
fn write_flat_tga(path: &Path, size: u16, color: [u8; 3]) -> Result<(), Box<dyn Error>> {
    let mut tga = vec![0u8; 18 + (size as usize) * (size as usize) * 3];
    tga[2] = 2;
    tga[12..14].copy_from_slice(&size.to_le_bytes());
    tga[14..16].copy_from_slice(&size.to_le_bytes());
    tga[16] = 24;
    tga[17] = 0x20;
    for pixel in tga[18..].chunks_exact_mut(3) {
        pixel[0] = color[2];
        pixel[1] = color[1];
        pixel[2] = color[0];
    }
    std::fs::write(path, tga)?;
    Ok(())
}

/// Writes an uncompressed 24-bit TGA whose pixels come from `color`.
fn write_tga(
    path: &Path,
    width: u16,
    height: u16,
    color: impl Fn(u16, u16) -> [u8; 3],
) -> Result<(), Box<dyn Error>> {
    let mut tga = vec![0u8; 18 + (width as usize) * (height as usize) * 3];
    tga[2] = 2;
    tga[12..14].copy_from_slice(&width.to_le_bytes());
    tga[14..16].copy_from_slice(&height.to_le_bytes());
    tga[16] = 24;
    tga[17] = 0x20;
    for y in 0..height {
        for x in 0..width {
            let pixel = (y as usize) * (width as usize) + (x as usize);
            let offset = 18 + pixel * 3;
            let color = color(x, y);
            tga[offset] = color[2];
            tga[offset + 1] = color[1];
            tga[offset + 2] = color[0];
        }
    }
    std::fs::write(path, tga)?;
    Ok(())
}

fn material_yaml(body: &str) -> String {
    format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!21 &2100000\nMaterial:\n  m_Name: Skybox\n  m_Shader: {{fileID: 103, guid: 0000000000000000f000000000000000, type: 0}}\n  m_SavedProperties:\n    serializedVersion: 2\n{body}"
    )
}

fn project_root(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "unitas_skybox_material_{}_{name}",
        std::process::id()
    ))
}

/// Writes the assets of a project and returns the path of its scene.
fn write_project(root: &Path, name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let assets = root.join("Assets");
    let scenes = assets.join("Scenes");
    std::fs::create_dir_all(&scenes)?;
    std::fs::write(assets.join("Sky.mat"), name)?;
    std::fs::write(assets.join("Sky.mat.meta"), meta(MATERIAL_GUID))?;
    let scene_path = scenes.join("Sky.unity");
    std::fs::write(&scene_path, SCENE)?;
    Ok(scene_path)
}

/// The colour of the middle pixel of a cube face.
fn face_pixel(cubemap: &unitas_render::SkyboxCubemap, face: usize) -> [u8; 4] {
    let size = cubemap.size as usize;
    let bytes = &cubemap.faces[face];
    let start = (size / 2) * size * 4 + (size / 2) * 4;
    [
        bytes[start],
        bytes[start + 1],
        bytes[start + 2],
        bytes[start + 3],
    ]
}

/// Asserts that a pixel is within `tolerance` of the wanted colour.
fn assert_close(actual: [u8; 4], wanted: [u8; 3], what: &str) {
    let close = (0..3).all(|channel| (actual[channel] as i32 - wanted[channel] as i32).abs() <= 3);
    assert!(close, "{what} must be {wanted:?}, got {actual:?}");
}

#[test]
fn a_six_sided_skybox_material_assembles_its_faces_into_the_cube() -> TestResult {
    let root = project_root("six_sided");
    let _ = std::fs::remove_dir_all(&root);
    let assets = root.join("Assets");
    std::fs::create_dir_all(&assets)?;

    let names = ["Right", "Left", "Up", "Down", "Front", "Back"];
    let mut tex_envs = String::new();
    for (index, name) in names.iter().enumerate() {
        let guid = format!("{:032x}", index + 1);
        write_flat_tga(&assets.join(format!("{name}.tga")), 4, FACE_COLORS[index])?;
        std::fs::write(assets.join(format!("{name}.tga.meta")), meta(&guid))?;
        tex_envs.push_str(&format!(
            "    - _{name}Tex:\n        m_Texture: {{fileID: 2800000, guid: {guid}, type: 3}}\n        m_Scale: {{x: 1, y: 1}}\n        m_Offset: {{x: 0, y: 0}}\n"
        ));
    }
    let material = material_yaml(&format!("    m_TexEnvs:\n{tex_envs}"));
    let scene_path = write_project(&root, &material)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;

    let environment = runtime.environment_settings();
    assert!(
        environment.skybox.enabled,
        "a resolved six-sided skybox enables the sky"
    );
    let cubemap = environment
        .skybox
        .cubemap
        .as_ref()
        .ok_or("the six-sided skybox resolves into a cubemap")?;
    for (index, color) in FACE_COLORS.iter().enumerate() {
        assert_close(face_pixel(cubemap, index), *color, "the cube face");
    }
    Ok(())
}

#[test]
fn a_panoramic_skybox_material_bakes_its_texture_into_the_cube() -> TestResult {
    let root = project_root("panoramic");
    let _ = std::fs::remove_dir_all(&root);
    let assets = root.join("Assets");
    std::fs::create_dir_all(&assets)?;

    // A 2:1 equirectangular image: the top row is the zenith, the third row
    // the horizon, and the last row the nadir. The horizon row is green on
    // its left half and yellow on its right half.
    write_tga(&assets.join("Panorama.tga"), 8, 4, |x, y| match y {
        0 => [0, 0, 255],
        3 => [255, 0, 0],
        _ => {
            if x < 4 {
                [0, 255, 0]
            } else {
                [255, 255, 0]
            }
        }
    })?;
    let texture_guid = "22222222222222222222222222222222";
    std::fs::write(assets.join("Panorama.tga.meta"), meta(texture_guid))?;
    let material = material_yaml(&format!(
        "    m_TexEnvs:\n    - _MainTex:\n        m_Texture: {{fileID: 2800000, guid: {texture_guid}, type: 3}}\n        m_Scale: {{x: 1, y: 1}}\n        m_Offset: {{x: 0, y: 0}}\n    m_Floats:\n    - _Layout: 0\n    - _Exposure: 1\n    m_Colors:\n    - _Tint: {{r: 1, g: 1, b: 1, a: 1}}\n"
    ));
    let scene_path = write_project(&root, &material)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;

    let environment = runtime.environment_settings();
    assert!(
        environment.skybox.enabled,
        "a resolved panoramic skybox enables the sky"
    );
    let cubemap = environment
        .skybox
        .cubemap
        .as_ref()
        .ok_or("the panoramic skybox resolves into a cubemap")?;
    // +Y looks at the zenith, +Z at the horizon ahead, -Y at the nadir.
    assert_close(face_pixel(cubemap, 2), [0, 0, 255], "the up face");
    assert_close(face_pixel(cubemap, 4), [255, 255, 0], "the front face");
    assert_close(face_pixel(cubemap, 3), [255, 0, 0], "the down face");
    // The right face looks east, which is the yellow half of the horizon
    // row; the left face looks west, which is the green half.
    assert_close(face_pixel(cubemap, 0), [255, 255, 0], "the right face");
    assert_close(face_pixel(cubemap, 1), [0, 255, 0], "the left face");
    Ok(())
}

#[test]
fn a_procedural_skybox_material_synthesizes_the_gradient_sky() -> TestResult {
    let root = project_root("procedural");
    let _ = std::fs::remove_dir_all(&root);
    let material = material_yaml(
        "    m_Floats:\n    - _SunSize: 0.04\n    - _SunSizeConvergence: 5\n    - _AtmosphereThickness: 1\n    - _Exposure: 1.3\n    m_Colors:\n    - _SkyTint: {r: 0.5, g: 0.5, b: 0.5, a: 1}\n    - _GroundColor: {r: 0.369, g: 0.349, b: 0.341, a: 1}\n",
    );
    let scene_path = write_project(&root, &material)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;

    let environment = runtime.environment_settings();
    assert!(
        environment.skybox.enabled,
        "a resolved procedural skybox enables the sky"
    );
    let cubemap = environment
        .skybox
        .cubemap
        .as_ref()
        .ok_or("the procedural skybox resolves into a cubemap")?;
    // The gradient runs from the scene's ambient horizon colour up to its
    // ambient sky colour, and the ground below the horizon is the darker
    // half of the horizon colour.
    assert_close(face_pixel(cubemap, 4), [25, 51, 76], "the horizon");
    assert_close(face_pixel(cubemap, 2), [51, 102, 229], "the zenith");
    assert_close(face_pixel(cubemap, 3), [12, 25, 38], "the ground");
    Ok(())
}

#[test]
fn a_cubemap_skybox_material_keeps_its_cubemap_texture() -> TestResult {
    let root = project_root("cubemap");
    let _ = std::fs::remove_dir_all(&root);
    let assets = root.join("Assets");
    std::fs::create_dir_all(&assets)?;

    // A cross-horizontal cubemap: four faces in the middle row, one above
    // and one below the second column.
    let face_size = 2u16;
    let width = face_size * 4;
    let height = face_size * 3;
    let grid = [(2, 1), (0, 1), (1, 0), (1, 2), (1, 1), (3, 1)];
    let mut tga = vec![0u8; 18 + (width as usize) * (height as usize) * 3];
    tga[2] = 2;
    tga[12..14].copy_from_slice(&width.to_le_bytes());
    tga[14..16].copy_from_slice(&height.to_le_bytes());
    tga[16] = 24;
    tga[17] = 0x20;
    for (color, (column, row)) in FACE_COLORS.iter().zip(grid) {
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
    let texture_guid = "33333333333333333333333333333333";
    std::fs::write(assets.join("Sky.cubemap.meta"), meta(texture_guid))?;
    let material = material_yaml(&format!(
        "    m_TexEnvs:\n    - _MainTex:\n        m_Texture: {{fileID: 8900000, guid: {texture_guid}, type: 3}}\n        m_Scale: {{x: 1, y: 1}}\n        m_Offset: {{x: 0, y: 0}}\n"
    ));
    let scene_path = write_project(&root, &material)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;

    let environment = runtime.environment_settings();
    let cubemap = environment
        .skybox
        .cubemap
        .as_ref()
        .ok_or("the cubemap skybox resolves into a cubemap")?;
    for (index, color) in FACE_COLORS.iter().enumerate() {
        assert_close(face_pixel(cubemap, index), *color, "the cube face");
    }
    Ok(())
}

#[test]
fn a_skybox_material_that_names_nothing_keeps_the_clear_colour_and_says_why() -> TestResult {
    let root = project_root("unsupported");
    let _ = std::fs::remove_dir_all(&root);
    let material = material_yaml("    m_Colors:\n    - _Color: {r: 1, g: 1, b: 1, a: 1}\n");
    let scene_path = write_project(&root, &material)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;

    assert!(
        !runtime.environment_settings().skybox.enabled,
        "an unrenderable skybox keeps the clear colour"
    );
    let diagnostic = runtime
        .diagnostics()
        .into_iter()
        .map(|(_, message)| message)
        .find(|message| message.contains("skybox material"))
        .ok_or("the unrenderable skybox material is reported")?;
    assert!(
        diagnostic.contains("clear colour"),
        "the diagnostic names the fallback: {diagnostic}"
    );
    Ok(())
}
