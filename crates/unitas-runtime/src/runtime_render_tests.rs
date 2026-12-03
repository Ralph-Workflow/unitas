use super::*;

fn write_test_tga(path: &Path, width: u16, height: u16, rgb: [u8; 3]) -> std::io::Result<()> {
    let mut bytes = vec![0u8; 18 + (width as usize) * (height as usize) * 3];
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

fn write_sprite_extraction_scene(
    dir: &Path,
) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir)?;
    let tex_path = dir.join("sprite.tga");
    write_test_tga(&tex_path, 100, 50, [255, 0, 0])?;
    std::fs::write(
        dir.join("sprite.tga.meta"),
        "fileFormatVersion: 2\nguid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n",
    )?;
    let scene_path = dir.join("SpriteScene.unity");
    let scene_yaml = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &1\nGameObject:\n  m_Name: FrontSprite\n  m_Layer: 0\n--- !u!4 &2\nTransform:\n  m_GameObject: {fileID: 1}\n  m_LocalPosition: {x: 1, y: 2, z: 0}\n  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n  m_LocalScale: {x: 2, y: 3, z: 1}\n  m_Children: []\n  m_Father: {fileID: 0}\n--- !u!212 &3\nSpriteRenderer:\n  m_GameObject: {fileID: 1}\n  m_Enabled: 1\n  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}\n  m_Color: {r: 0.25, g: 0.5, b: 0.75, a: 1}\n  m_FlipX: 1\n  m_FlipY: 0\n  m_DrawMode: 0\n  m_SortingLayerID: 2\n  m_SortingOrder: 1\n--- !u!1 &4\nGameObject:\n  m_Name: BackSprite\n  m_Layer: 0\n--- !u!4 &5\nTransform:\n  m_GameObject: {fileID: 4}\n  m_LocalPosition: {x: -1, y: 0, z: 0}\n  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n  m_LocalScale: {x: 1, y: 1, z: 1}\n  m_Children: []\n  m_Father: {fileID: 0}\n--- !u!212 &6\nSpriteRenderer:\n  m_GameObject: {fileID: 4}\n  m_Enabled: 1\n  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}\n  m_Color: {r: 1, g: 1, b: 1, a: 0.5}\n  m_FlipX: 0\n  m_FlipY: 1\n  m_DrawMode: 0\n  m_SortingLayerID: 1\n  m_SortingOrder: 5\n--- !u!1 &7\nGameObject:\n  m_Name: DisabledSprite\n  m_Layer: 0\n--- !u!4 &8\nTransform:\n  m_GameObject: {fileID: 7}\n  m_LocalPosition: {x: 0, y: 0, z: 0}\n  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n  m_LocalScale: {x: 1, y: 1, z: 1}\n  m_Children: []\n  m_Father: {fileID: 0}\n--- !u!212 &9\nSpriteRenderer:\n  m_GameObject: {fileID: 7}\n  m_Enabled: 0\n  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}\n  m_Color: {r: 1, g: 0, b: 0, a: 1}\n  m_SortingLayerID: 0\n  m_SortingOrder: 0\n";
    std::fs::write(&scene_path, scene_yaml)?;
    Ok(scene_path)
}

#[test]
fn sprite_renderer_scene_extracts_sorted_sprite_instances() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = std::env::temp_dir().join(format!(
        "unitas_runtime_sprite_extract_{}",
        std::process::id()
    ));
    let scene_path = write_sprite_extraction_scene(&dir)?;

    let mut runtime = Runtime::new()?;
    let payload = unitas_asset::cooked_scene::cook_scene_payload(&scene_path)?;
    runtime.load_cooked_scene_bytes(&payload)?;
    let _ = std::fs::remove_dir_all(&dir);

    let sprites = runtime.sprite_instances();
    assert_eq!(sprites.len(), 2);
    assert_eq!(sprites[0].sorting_layer, 1);
    assert_eq!(sprites[0].sorting_order, 5);
    assert_eq!(sprites[0].color, [1.0, 1.0, 1.0, 0.5]);
    assert_eq!(sprites[0].texture.width, 100);
    assert_eq!(sprites[0].texture.height, 50);
    assert!((sprites[0].model.get(0, 0) - 1.0).abs() < 1e-6);
    assert!((sprites[0].model.get(1, 1) - (-0.5)).abs() < 1e-6);

    assert_eq!(sprites[1].sorting_layer, 2);
    assert_eq!(sprites[1].sorting_order, 1);
    assert_eq!(sprites[1].color, [0.25, 0.5, 0.75, 1.0]);
    assert!((sprites[1].model.get(0, 0) - (-2.0)).abs() < 1e-6);
    assert!((sprites[1].model.get(1, 1) - 1.5).abs() < 1e-6);
    Ok(())
}

#[test]
fn load_texture_image_reads_from_bundle_cooked_manifest_without_raw_source_file()
-> Result<(), Box<dyn std::error::Error>> {
    use unitas_asset::texture::COOKED_DIR_NAME;
    use unitas_asset::texture::cook_project_textures;

    let dir = std::env::temp_dir().join(format!(
        "unitas_runtime_cooked_bundle_tex_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let project_dir = dir.join("project");
    let bundle_dir = dir.join("bundle");
    let cache_dir = dir.join("cache");
    std::fs::create_dir_all(project_dir.join("Assets/Textures"))?;
    std::fs::create_dir_all(bundle_dir.join("Assets/Textures"))?;

    let src_tex = project_dir.join("Assets/Textures/Tile.tga");
    write_test_tga(&src_tex, 4, 4, [255, 0, 0])?;
    let meta = "fileFormatVersion: 2\nguid: cccccccccccccccccccccccccccccccc\nTextureImporter:\n  sRGBTexture: 0\n  textureType: 0\n";
    std::fs::write(project_dir.join("Assets/Textures/Tile.tga.meta"), meta)?;
    std::fs::write(bundle_dir.join("Assets/Textures/Tile.tga.meta"), meta)?;
    std::fs::write(bundle_dir.join("bundle.manifest"), "format_version=1\n")?;

    let (manifest, report) =
        cook_project_textures(&project_dir, &cache_dir, &bundle_dir.join(COOKED_DIR_NAME))?;
    assert_eq!(report.imported, 1);
    assert_eq!(manifest.entries.len(), 1);

    let staged_virtual_tex_path = bundle_dir.join("Assets/Textures/Tile.tga");
    assert!(!staged_virtual_tex_path.exists());

    let image = load_texture_image(Some(&staged_virtual_tex_path))
        .ok_or("expected cooked texture to load from bundle Cooked/ manifest")?;
    assert_eq!(image.width, 4);
    assert_eq!(image.height, 4);
    assert_eq!(image.pixels[0], [255, 0, 0]);

    let unindexed_bundle_tex = bundle_dir.join("Assets/Textures/Missing.tga");
    assert!(load_texture_image(Some(&unindexed_bundle_tex)).is_none());

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn import_scene_mesh_reads_from_bundle_cooked_manifest_without_raw_source_file()
-> Result<(), Box<dyn std::error::Error>> {
    use unitas_asset::model::{COOKED_MESH_DIR_NAME, cook_project_meshes};

    let dir = std::env::temp_dir().join(format!(
        "unitas_runtime_cooked_bundle_mesh_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let project_dir = dir.join("project");
    let bundle_dir = dir.join("bundle");
    let cache_dir = dir.join("cache");
    std::fs::create_dir_all(project_dir.join("Assets/Models"))?;
    std::fs::create_dir_all(bundle_dir.join("Assets/Models"))?;
    std::fs::create_dir_all(bundle_dir.join("ProjectSettings"))?;

    let obj = "o Hero\nv 0.0 0.0 0.0\nv 1.0 0.0 0.0\nv 0.0 1.0 0.0\nvn 0.0 0.0 1.0\nvt 0.0 0.0\nvt 1.0 0.0\nvt 0.0 1.0\nf 1/1/1 2/2/1 3/3/1\n";
    std::fs::write(project_dir.join("Assets/Models/Hero.obj"), obj)?;
    let meta = "fileFormatVersion: 2\nguid: dddddddddddddddddddddddddddddddd\n";
    std::fs::write(project_dir.join("Assets/Models/Hero.obj.meta"), meta)?;
    std::fs::write(bundle_dir.join("Assets/Models/Hero.obj.meta"), meta)?;
    std::fs::write(bundle_dir.join("bundle.manifest"), "format_version=1\n")?;

    let (manifest, report) = cook_project_meshes(
        &project_dir,
        &cache_dir,
        &bundle_dir.join(COOKED_MESH_DIR_NAME),
    )?;
    assert_eq!(report.imported, 1);
    assert_eq!(manifest.entries.len(), 1);

    let staged_virtual_mesh_path = bundle_dir.join("Assets/Models/Hero.obj");
    assert!(!staged_virtual_mesh_path.exists());

    let scene_path = bundle_dir.join("Assets/MeshScene.unity");
    let scene_yaml = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &10\nGameObject:\n  m_Name: HeroMesh\n  m_Layer: 0\n--- !u!4 &11\nTransform:\n  m_GameObject: {fileID: 10}\n  m_LocalPosition: {x: 0, y: 0, z: 0}\n  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n  m_LocalScale: {x: 1, y: 1, z: 1}\n  m_Children: []\n  m_Father: {fileID: 0}\n--- !u!33 &12\nMeshFilter:\n  m_GameObject: {fileID: 10}\n  m_Mesh: {fileID: 4300000, guid: dddddddddddddddddddddddddddddddd, type: 3}\n--- !u!23 &13\nMeshRenderer:\n  m_GameObject: {fileID: 10}\n  m_Enabled: 1\n  m_Materials: []\n";
    std::fs::write(&scene_path, scene_yaml)?;

    let mut runtime = Runtime::new()?;
    let payload = unitas_asset::cooked_scene::cook_scene_payload(&scene_path)?;
    runtime.load_cooked_scene_bytes(&payload)?;
    assert!(runtime.diagnostics().is_empty());
    let renderables = runtime.scene_renderables();
    assert_eq!(renderables.len(), 1);
    assert_eq!(renderables[0].mesh.positions.len(), 3);
    assert_eq!(renderables[0].mesh.indices.len(), 3);

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

fn write_multilight_scene(dir: &Path) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir)?;
    let scene_path = dir.join("MultiLightScene.unity");
    let scene_yaml = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &10\nGameObject:\n  m_Name: Sun\n  m_Layer: 0\n--- !u!4 &11\nTransform:\n  m_GameObject: {fileID: 10}\n  m_LocalPosition: {x: 0, y: 10, z: 0}\n  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n  m_LocalScale: {x: 1, y: 1, z: 1}\n  m_Children: []\n  m_Father: {fileID: 0}\n--- !u!108 &12\nLight:\n  m_GameObject: {fileID: 10}\n  m_Enabled: 1\n  m_Type: 1\n  m_Color: {r: 1, g: 0.9, b: 0.8, a: 1}\n  m_Intensity: 0.8\n--- !u!1 &20\nGameObject:\n  m_Name: PointLamp\n  m_Layer: 0\n--- !u!4 &21\nTransform:\n  m_GameObject: {fileID: 20}\n  m_LocalPosition: {x: 1, y: 2, z: 3}\n  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n  m_LocalScale: {x: 1, y: 1, z: 1}\n  m_Children: []\n  m_Father: {fileID: 0}\n--- !u!108 &22\nLight:\n  m_GameObject: {fileID: 20}\n  m_Enabled: 1\n  m_Type: 2\n  m_Color: {r: 1, g: 0, b: 0, a: 1}\n  m_Intensity: 2.5\n--- !u!1 &30\nGameObject:\n  m_Name: SpotLamp\n  m_Layer: 0\n--- !u!4 &31\nTransform:\n  m_GameObject: {fileID: 30}\n  m_LocalPosition: {x: 4, y: 5, z: 6}\n  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n  m_LocalScale: {x: 1, y: 1, z: 1}\n  m_Children: []\n  m_Father: {fileID: 0}\n--- !u!108 &32\nLight:\n  m_GameObject: {fileID: 30}\n  m_Enabled: 1\n  m_Type: 0\n  m_Color: {r: 0, g: 1, b: 0, a: 1}\n  m_Intensity: 3.0\n";
    std::fs::write(&scene_path, scene_yaml)?;
    Ok(scene_path)
}

#[test]
fn point_and_spot_lights_are_collected_without_runtime_unsupported_diagnostics()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!(
        "unitas_runtime_multilight_extract_{}",
        std::process::id()
    ));
    let scene_path = write_multilight_scene(&dir)?;

    let mut runtime = Runtime::new()?;
    let payload = unitas_asset::cooked_scene::cook_scene_payload(&scene_path)?;
    runtime.load_cooked_scene_bytes(&payload)?;
    let _ = std::fs::remove_dir_all(&dir);

    assert!(runtime.diagnostics().is_empty());
    assert_eq!(runtime.ambient(), [0.0, 0.0, 0.0]);
    runtime.set_ambient_light([0.1, 0.2, 0.3]);
    assert_eq!(runtime.ambient(), [0.1, 0.2, 0.3]);

    let dir_light = runtime.directional_light();
    assert!((dir_light.intensity - 0.8).abs() < 1e-6);
    assert_eq!(dir_light.color, [1.0, 0.9, 0.8]);

    let lights = runtime.lights();
    assert_eq!(lights.len(), 2);
    assert_eq!(lights[0].kind, GpuLightKind::Point);
    assert_eq!(lights[0].position, Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(lights[0].color, [1.0, 0.0, 0.0]);
    assert!((lights[0].intensity - 2.5).abs() < 1e-6);

    assert_eq!(lights[1].kind, GpuLightKind::Spot);
    assert_eq!(lights[1].position, Vec3::new(4.0, 5.0, 6.0));
    assert_eq!(lights[1].color, [0.0, 1.0, 0.0]);
    assert!((lights[1].intensity - 3.0).abs() < 1e-6);
    Ok(())
}

fn write_urp_lit_material_assets(
    dir: &Path,
) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let _ = std::fs::remove_dir_all(dir);
    let assets_dir = dir.join("Assets");
    std::fs::create_dir_all(&assets_dir)?;
    std::fs::create_dir_all(dir.join("ProjectSettings"))?;
    for (name, guid, rgb, tex_type) in [
        (
            "Base.tga",
            "11111111111111111111111111111111",
            [255, 0, 255],
            0,
        ),
        (
            "Normal.tga",
            "22222222222222222222222222222222",
            [0, 0, 255],
            1,
        ),
        (
            "Emissive.tga",
            "33333333333333333333333333333333",
            [255, 255, 0],
            0,
        ),
    ] {
        write_test_tga(&assets_dir.join(name), 4, 4, rgb)?;
        std::fs::write(
            assets_dir.join(format!("{name}.meta")),
            format!(
                "fileFormatVersion: 2\nguid: {guid}\nTextureImporter:\n  sRGBTexture: 0\n  textureType: {tex_type}\n"
            ),
        )?;
    }
    let mat_yaml = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!21 &2100000\nMaterial:\n  m_Name: UrpLitMat\n  m_Shader: {fileID: 4800000, guid: 933532a4fcc9baf4fa0491de14d08ed7, type: 3}\n  m_SavedProperties:\n    serializedVersion: 3\n    m_TexEnvs:\n    - _BaseMap:\n        m_Texture: {fileID: 2800000, guid: 11111111111111111111111111111111, type: 3}\n        m_Scale: {x: 1, y: 1}\n        m_Offset: {x: 0, y: 0}\n    - _MainTex:\n        m_Texture: {fileID: 0}\n        m_Scale: {x: 1, y: 1}\n        m_Offset: {x: 0, y: 0}\n    - _BumpMap:\n        m_Texture: {fileID: 2800000, guid: 22222222222222222222222222222222, type: 3}\n        m_Scale: {x: 1, y: 1}\n        m_Offset: {x: 0, y: 0}\n    - _EmissionMap:\n        m_Texture: {fileID: 2800000, guid: 33333333333333333333333333333333, type: 3}\n        m_Scale: {x: 1, y: 1}\n        m_Offset: {x: 0, y: 0}\n    m_Floats:\n    - _Smoothness: 0.7\n    - _Metallic: 0.35\n    m_Colors:\n    - _BaseColor: {r: 0.25, g: 0.5, b: 0.75, a: 0.8}\n    - _EmissionColor: {r: 0.4, g: 0.2, b: 0.1, a: 1}\n";
    std::fs::write(assets_dir.join("UrpLitMat.mat"), mat_yaml)?;
    std::fs::write(
        assets_dir.join("UrpLitMat.mat.meta"),
        "fileFormatVersion: 2\nguid: 44444444444444444444444444444444\n",
    )?;
    let scene_path = assets_dir.join("UrpScene.unity");
    let scene_yaml = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &10\nGameObject:\n  m_Name: UrpCube\n  m_Layer: 0\n--- !u!4 &11\nTransform:\n  m_GameObject: {fileID: 10}\n  m_LocalPosition: {x: 0, y: 0, z: 0}\n  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n  m_LocalScale: {x: 1, y: 1, z: 1}\n  m_Children: []\n  m_Father: {fileID: 0}\n--- !u!33 &12\nMeshFilter:\n  m_GameObject: {fileID: 10}\n  m_Mesh: {fileID: 10202, guid: 0000000000000000e000000000000000, type: 0}\n--- !u!23 &13\nMeshRenderer:\n  m_GameObject: {fileID: 10}\n  m_Enabled: 1\n  m_Materials:\n  - {fileID: 2100000, guid: 44444444444444444444444444444444, type: 2}\n";
    std::fs::write(&scene_path, scene_yaml)?;
    Ok(scene_path)
}

#[test]
fn urp_lit_material_in_scene_binds_base_map_base_color_normal_emission_and_pbr_into_render_material()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!(
        "unitas_runtime_urp_material_bind_{}",
        std::process::id()
    ));
    let scene_path = write_urp_lit_material_assets(&dir)?;

    let mut runtime = Runtime::new()?;
    // Cook-from-project: base-color RGBA travels in the cooked material.
    runtime.load_cooked_scene_file(&scene_path)?;
    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        runtime.diagnostics().is_empty(),
        "expected no material diagnostics for valid project URP material, got {:?}",
        runtime.diagnostics()
    );
    let renderables = runtime.scene_renderables();
    assert_eq!(renderables.len(), 1);
    let renderable = &renderables[0];
    assert_eq!(renderable.color, [0.25, 0.5, 0.75]);
    assert_eq!(renderable.material.color, [0.25, 0.5, 0.75, 0.8]);
    assert!((renderable.material.metallic - 0.35).abs() < 1e-6);
    assert!((renderable.material.smoothness - 0.7).abs() < 1e-6);
    assert_eq!(
        renderable.material.emission_color,
        Some([0.4, 0.2, 0.1, 1.0])
    );
    let albedo = renderable
        .material
        .albedo
        .as_ref()
        .ok_or("expected URP _BaseMap albedo texture")?;
    assert_eq!((albedo.width, albedo.height), (4, 4));
    assert_eq!(albedo.pixels[0], [255, 0, 255]);
    let normal = renderable
        .material
        .normal
        .as_ref()
        .ok_or("expected URP _BumpMap normal texture")?;
    assert_eq!(normal.pixels[0], [0, 0, 255]);
    let emissive = renderable
        .material
        .emissive
        .as_ref()
        .ok_or("expected URP _EmissionMap emissive texture")?;
    assert_eq!(emissive.pixels[0], [255, 255, 0]);
    Ok(())
}

fn write_sprite_swap_scene(
    dir: &Path,
    guid_a: &str,
    guid_b: Option<&str>,
) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let _ = std::fs::remove_dir_all(dir);
    let assets_dir = dir.join("Assets");
    std::fs::create_dir_all(&assets_dir)?;
    std::fs::create_dir_all(dir.join("ProjectSettings"))?;
    write_test_tga(&assets_dir.join("SpriteA.tga"), 100, 50, [255, 0, 0])?;
    std::fs::write(
        assets_dir.join("SpriteA.tga.meta"),
        format!("fileFormatVersion: 2\nguid: {guid_a}\nTextureImporter:\n  sRGBTexture: 0\n"),
    )?;
    if let Some(gb) = guid_b {
        write_test_tga(&assets_dir.join("SpriteB.tga"), 200, 80, [0, 255, 0])?;
        std::fs::write(
            assets_dir.join("SpriteB.tga.meta"),
            format!("fileFormatVersion: 2\nguid: {gb}\nTextureImporter:\n  sRGBTexture: 0\n"),
        )?;
    }
    let scene_path = assets_dir.join("SpriteSwapScene.unity");
    let scene_yaml = format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &1\nGameObject:\n  m_Name: HeroSprite\n  m_Layer: 0\n--- !u!4 &2\nTransform:\n  m_GameObject: {{fileID: 1}}\n  m_LocalPosition: {{x: 0, y: 0, z: 0}}\n  m_LocalRotation: {{x: 0, y: 0, z: 0, w: 1}}\n  m_LocalScale: {{x: 1, y: 1, z: 1}}\n  m_Children: []\n  m_Father: {{fileID: 0}}\n--- !u!212 &3\nSpriteRenderer:\n  m_GameObject: {{fileID: 1}}\n  m_Enabled: 1\n  m_Sprite: {{fileID: 21300000, guid: {guid_a}, type: 3}}\n  m_Color: {{r: 1, g: 1, b: 1, a: 1}}\n  m_SortingLayerID: 0\n  m_SortingOrder: 0\n"
    );
    std::fs::write(&scene_path, scene_yaml)?;
    Ok(scene_path)
}

fn build_sprite_swap_controller(
    guid_a: &str,
    guid_b: &str,
    file_id_b: i64,
    wrap: unitas_animation::WrapMode,
) -> Result<unitas_animation::AnimatorController, Box<dyn std::error::Error>> {
    use unitas_animation::curve::{AssetReference, ObjectReferenceCurve, ObjectReferenceKey};
    use unitas_animation::{
        AnimationClip, AnimatorController, AnimatorState, CurveBinding, CurveBindingTarget,
        PropertyCurve, StateMotion,
    };
    let ref_a = AssetReference::from_hex(guid_a, 21300000).ok_or("invalid guid_a")?;
    let ref_b = AssetReference::from_hex(guid_b, file_id_b).ok_or("invalid guid_b")?;
    let clip = AnimationClip::new(
        "SwapSprites",
        2.0,
        60.0,
        wrap,
        vec![CurveBinding::new(
            CurveBindingTarget::new("", "SpriteRenderer", "m_Sprite"),
            PropertyCurve::ObjectReference(ObjectReferenceCurve::new(vec![
                ObjectReferenceKey::new(0.0, ref_a),
                ObjectReferenceKey::new(1.0, ref_b),
            ])),
        )],
        Vec::new(),
    );
    Ok(AnimatorController::new(
        "HeroController",
        Vec::new(),
        vec![AnimatorState::new("SwapSprites", StateMotion::Clip(clip))],
        0,
        Vec::new(),
    ))
}

#[test]
fn ani_001_object_reference_curve_swaps_sprite_renderer_sprite_at_keyed_time()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!(
        "unitas_runtime_sprite_swap_anim_{}",
        std::process::id()
    ));
    let guid_a = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let guid_b = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let scene_path = write_sprite_swap_scene(&dir, guid_a, Some(guid_b))?;
    let controller =
        build_sprite_swap_controller(guid_a, guid_b, 21300000, unitas_animation::WrapMode::Loop)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let entity = EntityId::new(1);
    runtime.ensure_animator(entity.as_u64());
    let handle = runtime.animation_mut().register_controller(controller);
    runtime.set_animator_controller(entity, handle)?;

    let initial_sprites = runtime.sprite_instances();
    assert_eq!(initial_sprites.len(), 1);
    assert_eq!(initial_sprites[0].texture.width, 100);
    assert_eq!(initial_sprites[0].texture.height, 50);
    assert_eq!(initial_sprites[0].texture.pixels[0], [255, 0, 0]);

    runtime.tick(0.0)?;
    runtime.tick(1.0)?;

    let swapped_sprites = runtime.sprite_instances();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(swapped_sprites.len(), 1);
    assert_eq!(swapped_sprites[0].texture.width, 200);
    assert_eq!(swapped_sprites[0].texture.height, 80);
    assert_eq!(swapped_sprites[0].texture.pixels[0], [0, 255, 0]);
    assert!(
        runtime.diagnostics().is_empty(),
        "expected no diagnostics on valid sprite swap, got {:?}",
        runtime.diagnostics()
    );
    Ok(())
}

#[test]
fn ani_001_unresolvable_sprite_reference_produces_diagnostic_naming_asset_and_member_without_crash()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!(
        "unitas_runtime_sprite_swap_missing_{}",
        std::process::id()
    ));
    let guid_a = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let missing_guid = "deadbeefdeadbeefdeadbeefdeadbeef";
    let scene_path = write_sprite_swap_scene(&dir, guid_a, None)?;
    let controller = build_sprite_swap_controller(
        guid_a,
        missing_guid,
        21300099,
        unitas_animation::WrapMode::Once,
    )?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path)?;
    let entity = EntityId::new(1);
    runtime.ensure_animator(entity.as_u64());
    let handle = runtime.animation_mut().register_controller(controller);
    runtime.set_animator_controller(entity, handle)?;
    assert!(runtime.diagnostics().is_empty());

    runtime.tick(0.0)?;
    runtime.tick(1.0)?;
    let _ = std::fs::remove_dir_all(&dir);

    let diags = runtime.entity_diagnostics(entity);
    assert!(
        diags.iter().any(|msg| msg.contains(missing_guid)
            && msg.contains("SpriteRenderer")
            && msg.contains("m_Sprite")),
        "expected diagnostic naming asset guid and SpriteRenderer.m_Sprite, got {diags:?}"
    );
    Ok(())
}

fn write_temp_visibility_scene(
    name: &str,
    visible_x: f32,
) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let yaml = format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n\
        --- !u!1 &1000\nGameObject:\n  m_ObjectHideFlags: 0\n  m_Name: MainCamera\n\
        --- !u!4 &1001\nTransform:\n  m_ObjectHideFlags: 0\n  m_GameObject: {{fileID: 1000}}\n  serializedVersion: 2\n  m_LocalRotation: {{x: 0, y: 0, z: 0, w: 1}}\n  m_LocalPosition: {{x: 0, y: 0, z: -10}}\n  m_LocalScale: {{x: 1, y: 1, z: 1}}\n  m_Children: []\n  m_Father: {{fileID: 0}}\n\
        --- !u!1 &1500\nGameObject:\n  m_ObjectHideFlags: 0\n  m_Name: OtherCamera\n\
        --- !u!4 &1501\nTransform:\n  m_ObjectHideFlags: 0\n  m_GameObject: {{fileID: 1500}}\n  serializedVersion: 2\n  m_LocalRotation: {{x: 0, y: 0, z: 0, w: 1}}\n  m_LocalPosition: {{x: 0, y: 0, z: 100}}\n  m_LocalScale: {{x: 1, y: 1, z: 1}}\n  m_Children: []\n  m_Father: {{fileID: 0}}\n\
        --- !u!1 &2000\nGameObject:\n  m_ObjectHideFlags: 0\n  m_Name: Visible\n\
        --- !u!4 &2001\nTransform:\n  m_ObjectHideFlags: 0\n  m_GameObject: {{fileID: 2000}}\n  serializedVersion: 2\n  m_LocalRotation: {{x: 0, y: 0, z: 0, w: 1}}\n  m_LocalPosition: {{x: {visible_x}, y: 0, z: 0}}\n  m_LocalScale: {{x: 1, y: 1, z: 1}}\n  m_Children: []\n  m_Father: {{fileID: 0}}\n"
    );
    let dir = std::env::temp_dir().join(format!("unitas_rt_{name}_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("Assets").join("Scenes"))?;
    let path = dir.join("Assets").join("Scenes").join("Vis.unity");
    std::fs::write(&path, yaml)?;
    Ok(path)
}

/// The pixels the ID map covers with a drawn mesh.
fn id_map_hits(bytes: &[u8]) -> usize {
    bytes
        .chunks_exact(4)
        .filter(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) != 0)
        .count()
}

#[test]
fn the_requested_camera_draws_the_mesh_it_sees() -> Result<(), Box<dyn std::error::Error>> {
    let scene = write_temp_visibility_scene("requested", 0.0)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene)?;
    let main_cam_entity = runtime
        .find_entity_by_name("MainCamera")
        .ok_or("MainCamera missing")?;
    let other_cam_entity = runtime
        .find_entity_by_name("OtherCamera")
        .ok_or("OtherCamera missing")?;
    let visible_entity = runtime
        .find_entity_by_name("Visible")
        .ok_or("Visible missing")?;

    let mesh = unitas_render::cube(1.0);
    let mesh_handle = runtime.register_render_mesh(mesh.positions, mesh.normals, mesh.indices);
    runtime.register_render_renderer(Some(visible_entity), Some(mesh_handle), None);

    let main_cam = runtime.register_render_camera(Some(main_cam_entity));
    let other_cam = runtime.register_render_camera(Some(other_cam_entity));
    assert!(
        other_cam > main_cam,
        "the other camera holds the higher handle"
    );

    let id_bytes = runtime.render_id_map(main_cam, 64, 64)?;
    assert!(
        id_map_hits(&id_bytes) > 0,
        "the requested camera draws the mesh it sees"
    );
    let other_bytes = runtime.render_id_map(other_cam, 64, 64)?;
    assert_eq!(
        id_map_hits(&other_bytes),
        0,
        "the camera that looks away draws no mesh"
    );
    if let Some(dir) = scene
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
    {
        let _ = std::fs::remove_dir_all(dir);
    }
    Ok(())
}

#[test]
fn a_first_wide_frame_draws_the_mesh_the_wide_frustum_sees()
-> Result<(), Box<dyn std::error::Error>> {
    let scene = write_temp_visibility_scene("wide", 14.0)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene)?;
    let main_cam_entity = runtime
        .find_entity_by_name("MainCamera")
        .ok_or("MainCamera missing")?;
    let visible_entity = runtime
        .find_entity_by_name("Visible")
        .ok_or("Visible missing")?;

    let mesh = unitas_render::cube(1.0);
    let mesh_handle = runtime.register_render_mesh(mesh.positions, mesh.normals, mesh.indices);
    runtime.register_render_renderer(Some(visible_entity), Some(mesh_handle), None);
    let main_cam = runtime.register_render_camera(Some(main_cam_entity));

    let id_bytes = runtime.render_id_map(main_cam, 1920, 400)?;
    assert!(
        id_map_hits(&id_bytes) > 0,
        "the first wide frame draws the mesh the wide frustum sees"
    );
    let narrow_bytes = runtime.render_id_map(main_cam, 640, 480)?;
    assert_eq!(
        id_map_hits(&narrow_bytes),
        0,
        "the narrow frustum leaves the wide edge mesh out"
    );
    if let Some(dir) = scene
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
    {
        let _ = std::fs::remove_dir_all(dir);
    }
    Ok(())
}

#[test]
fn render_camera_defaults_match_unity() {
    let defaults = RenderCameraParams::default();
    assert_eq!(defaults.depth, 0.0, "a default camera draws at depth zero");
    assert_eq!(
        defaults.viewport_rect,
        [0.0, 0.0, 1.0, 1.0],
        "a default camera draws into the whole frame"
    );
    assert_eq!(
        defaults.clear_flags,
        CameraClearFlags::Skybox,
        "a default camera clears with the skybox"
    );
    assert_eq!(
        defaults.culling_mask,
        u32::MAX,
        "a default camera renders every layer"
    );
}

#[test]
fn the_scene_draws_with_the_lowest_depth_camera_and_the_last_registered_one()
-> Result<(), Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new()?;
    let first = runtime.register_render_camera(Some(EntityId::new(1)));
    let second = runtime.register_render_camera(Some(EntityId::new(2)));
    assert_eq!(
        runtime.scene_camera_handle(),
        Some(second),
        "the camera registered last draws the scene"
    );
    let params = RenderCameraParams {
        depth: -1.0,
        ..Default::default()
    };
    assert!(runtime.set_render_camera_params(first, params));
    assert_eq!(
        runtime.scene_camera_handle(),
        Some(first),
        "the camera with the lower depth draws the scene"
    );
    Ok(())
}
