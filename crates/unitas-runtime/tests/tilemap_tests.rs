use std::path::{Path, PathBuf};

use unitas_asset::database::tilemap::{TilemapKind, import_tilemap_file};
use unitas_runtime::{
    Runtime, test_read_path_buffer, test_write_path_buffer, unitas_runtime_destroy,
    unitas_runtime_new, unitas_runtime_path_buffer, unitas_runtime_render_tilemap_create,
    unitas_runtime_render_tilemap_destroy, unitas_runtime_render_tilemap_get_tile,
    unitas_runtime_render_tilemap_remove_tile, unitas_runtime_render_tilemap_set_tile,
};

const RUNTIME_TILE_ID: u64 = 0x5EED;

const TILEMAP_SCENE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: Main Camera
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 2, y: 0.5, z: -10}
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
--- !u!1 &300
GameObject:
  m_Name: Probe
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &301
Transform:
  m_GameObject: {fileID: 300}
  m_LocalPosition: {x: 0, y: -5, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!212 &302
SpriteRenderer:
  m_GameObject: {fileID: 300}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: cccccccccccccccccccccccccccccccc, type: 3}
  m_Color: {r: 1, g: 1, b: 1, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 0
  m_SortingOrder: 5
--- !u!1 &200
GameObject:
  m_Name: Ground
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &201
Transform:
  m_GameObject: {fileID: 200}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!1839735485 &202
Tilemap:
  m_GameObject: {fileID: 200}
  m_TileAssetArray:
  - m_RefCount: 3
    m_TileAsset: {fileID: 11400000, guid: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, type: 2}
  m_TileAnchor: {x: 0.5, y: 0.5}
  m_SortingLayer: 0
  m_SortingOrder: 4
  m_Tiles:
  - m_X: 0
    m_Y: 0
    m_Z: 0
    m_TileIndex: 0
  - m_X: 1
    m_Y: 0
    m_Z: 0
    m_TileIndex: 0
  - m_X: 2
    m_Y: 0
    m_Z: 0
    m_TileIndex: 0
";

const TILE_ASSET_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!114 &11400000
MonoBehaviour:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 0}
  m_Script: {fileID: 11500000, guid: dddddddddddddddddddddddddddddddd, type: 3}
  m_Name: ground_tile
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 1.0, g: 1.0, b: 1.0, a: 1.0}
  m_ColliderType: 2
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

fn sprite_meta(guid: &str) -> String {
    format!(
        "fileFormatVersion: 2\nguid: {guid}\nTextureImporter:\n  textureType: 8\n  sRGBTexture: 1\n  maxTextureSize: 2048\n  mipmapEnabled: 0\n  spriteMode: 1\n  alphaIsTransparency: 0\n  wrapMode: 0\n  filterMode: 1\n"
    )
}

struct TilemapProject {
    root: PathBuf,
    scene: PathBuf,
    ground_sprite: PathBuf,
}

fn write_tilemap_project(name: &str) -> Result<TilemapProject, Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!(
        "unitas_runtime_tilemap_tests_{}_{}",
        std::process::id(),
        name
    ));
    let _ = std::fs::remove_dir_all(&root);
    let assets = root.join("Assets");
    let scenes = assets.join("Scenes");
    let tiles = assets.join("Tiles");
    let sprites = assets.join("Sprites");
    // Scene sprite guid resolution walks ancestors for a ProjectSettings dir
    // (unitas_asset::prefab::project_root); without it only Assets-adjacent
    // metas resolve and the probe SpriteRenderer never becomes a draw sprite.
    std::fs::create_dir_all(root.join("ProjectSettings"))?;
    std::fs::create_dir_all(&scenes)?;
    std::fs::create_dir_all(&tiles)?;
    std::fs::create_dir_all(&sprites)?;

    let ground_sprite = sprites.join("ground.tga");
    write_test_tga(&ground_sprite, 16, 16, [40, 90, 200])?;
    std::fs::write(
        ground_sprite.with_extension("tga.meta"),
        sprite_meta("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
    )?;

    let probe_sprite = sprites.join("probe.tga");
    write_test_tga(&probe_sprite, 100, 100, [255, 255, 255])?;
    std::fs::write(
        probe_sprite.with_extension("tga.meta"),
        sprite_meta("cccccccccccccccccccccccccccccccc"),
    )?;

    std::fs::write(tiles.join("ground_tile.asset"), TILE_ASSET_YAML)?;
    std::fs::write(
        tiles.join("ground_tile.asset.meta"),
        "fileFormatVersion: 2\nguid: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\n",
    )?;

    let scene = scenes.join("TilemapScene.unity");
    std::fs::write(&scene, TILEMAP_SCENE_YAML)?;
    Ok(TilemapProject {
        root,
        scene,
        ground_sprite,
    })
}

fn load_tilemap_runtime(
    name: &str,
) -> Result<(TilemapProject, Runtime, u64), Box<dyn std::error::Error>> {
    let project = write_tilemap_project(name)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&project.scene)?;
    let handles = runtime.render_tilemap_handles();
    assert_eq!(handles.len(), 1, "the scene must load exactly one tilemap");
    let tilemap = handles[0];
    Ok((project, runtime, tilemap))
}

#[test]
fn tilemap_ffi_create_destroy_and_cell_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!(
        "unitas_runtime_tilemap_tests_{}_ffi",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)?;

    let tile_asset = root.join("ground_tile.asset");
    std::fs::write(&tile_asset, TILE_ASSET_YAML)?;
    let artifact = import_tilemap_file(&tile_asset)?;
    assert_eq!(artifact.identity.kind, TilemapKind::Tile);
    assert_eq!(artifact.tiles.len(), 1);
    let tile_id = artifact.identity.content_hash;
    assert_ne!(tile_id, 0, "the fixture artifact must carry a content id");

    let ground_sprite = root.join("ground.tga");
    write_test_tga(&ground_sprite, 16, 16, [40, 90, 200])?;

    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    let tilemap = unitas_runtime_render_tilemap_create(handle, 0);
    assert_ne!(tilemap, 0);

    let path_text = ground_sprite.to_string_lossy().into_owned();
    let missing_text = root.join("missing.tga").to_string_lossy().into_owned();
    let capacity = path_text.len().max(missing_text.len()).max(64) as u64;
    let buffer = u64::try_from(unitas_runtime_path_buffer(handle, capacity))?;
    assert_ne!(buffer, 0);

    test_write_path_buffer(handle, missing_text.as_bytes())?;
    assert_eq!(
        unitas_runtime_render_tilemap_set_tile(
            handle,
            tilemap,
            1,
            2,
            0,
            tile_id,
            buffer as u64,
            missing_text.len() as u64,
        ),
        -3,
        "an unimportable sprite path must report -3 not found"
    );

    test_write_path_buffer(handle, path_text.as_bytes())?;
    assert_eq!(
        unitas_runtime_render_tilemap_set_tile(
            handle,
            tilemap,
            1,
            2,
            0,
            tile_id,
            buffer as u64,
            path_text.len() as u64,
        ),
        0
    );

    assert_eq!(
        unitas_runtime_render_tilemap_get_tile(handle, tilemap, 1, 2, 0, std::ptr::null_mut()),
        -2,
        "a null output buffer must report -2 invalid argument"
    );
    assert_eq!(
        unitas_runtime_render_tilemap_get_tile(handle, tilemap + 999, 1, 2, 0, buffer as *mut u64),
        -1,
        "an unknown tilemap handle must report -1"
    );

    assert_eq!(
        unitas_runtime_render_tilemap_get_tile(handle, tilemap, 1, 2, 0, buffer as *mut u64),
        0
    );
    let mut raw = [0u8; 8];
    test_read_path_buffer(handle, &mut raw)?;
    assert_eq!(
        u64::from_le_bytes(raw),
        tile_id,
        "the cell must roundtrip the tile id set through the FFI"
    );

    assert_eq!(
        unitas_runtime_render_tilemap_remove_tile(handle, tilemap, 1, 2, 0),
        0
    );
    assert_eq!(
        unitas_runtime_render_tilemap_get_tile(handle, tilemap, 1, 2, 0, buffer as *mut u64),
        0
    );
    test_read_path_buffer(handle, &mut raw)?;
    assert_eq!(
        u64::from_le_bytes(raw),
        0,
        "a removed cell must read back as no tile"
    );

    assert_eq!(unitas_runtime_render_tilemap_destroy(handle, tilemap), 0);
    assert_eq!(
        unitas_runtime_render_tilemap_destroy(handle, tilemap),
        -1,
        "destroying a destroyed tilemap must report -1"
    );
    assert_eq!(unitas_runtime_destroy(handle), 0);

    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn tilemap_set_tile_adds_render_sprite_and_remove_restores()
-> Result<(), Box<dyn std::error::Error>> {
    let (project, mut runtime, tilemap) = load_tilemap_runtime("sprites")?;

    let baseline = runtime.sprite_instances();
    assert_eq!(
        baseline.len(),
        4,
        "three tile cells and one probe sprite must draw, got {}",
        baseline.len()
    );
    assert!(
        baseline.iter().any(|sprite| sprite.texture.width == 100),
        "the probe sprite must be part of the runtime sprite list"
    );

    let ground = project.ground_sprite.clone();
    assert!(runtime.set_render_tilemap_tile(tilemap, [3, 0, 0], RUNTIME_TILE_ID, &ground));
    let after_set = runtime.sprite_instances();
    assert_eq!(
        after_set.len(),
        baseline.len() + 1,
        "setting a cell must add exactly one render sprite"
    );

    assert!(runtime.remove_render_tilemap_tile(tilemap, [3, 0, 0]));
    assert_eq!(
        runtime.sprite_instances().len(),
        baseline.len(),
        "removing the cell must restore the exact prior sprite count"
    );

    let _ = std::fs::remove_dir_all(&project.root);
    Ok(())
}

fn tile_and_probe_indices(
    sprites: &[unitas_render::Sprite],
) -> Result<(Vec<usize>, usize), Box<dyn std::error::Error>> {
    let tiles: Vec<usize> = sprites
        .iter()
        .enumerate()
        .filter(|(_, sprite)| sprite.texture.width == 16)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(tiles.len(), 3, "the three tile cells must draw");
    let probe = sprites
        .iter()
        .position(|sprite| sprite.texture.width == 100)
        .ok_or("the probe sprite must draw")?;
    Ok((tiles, probe))
}

#[test]
fn tilemap_chunk_mode_sorts_as_one_unit_and_individual_mode_does_not()
-> Result<(), Box<dyn std::error::Error>> {
    let (project, mut runtime, tilemap) = load_tilemap_runtime("sort")?;
    assert_eq!(
        runtime.render_tilemap_mode(tilemap),
        Some(0),
        "a scene tilemap must default to Chunk sort mode"
    );

    let sprites = runtime.sprite_instances();
    let (tiles, probe) = tile_and_probe_indices(&sprites)?;
    for &index in &tiles {
        assert_eq!(
            sprites[index].sorting_order, 4,
            "chunk mode must draw every cell at the tilemap sorting order"
        );
    }
    let max_tile = tiles.iter().copied().max().ok_or("three tile cells")?;
    assert!(
        probe > max_tile,
        "chunk mode must keep the tilemap as one sorting unit: probe at {probe}, tiles at {tiles:?}"
    );

    assert!(runtime.set_render_tilemap_mode(tilemap, 1));
    let sprites = runtime.sprite_instances();
    let (tiles, probe) = tile_and_probe_indices(&sprites)?;
    let mut orders: Vec<i32> = tiles
        .iter()
        .map(|&index| sprites[index].sorting_order)
        .collect();
    orders.sort_unstable();
    assert_eq!(
        orders,
        [4, 5, 6],
        "individual mode must sort each cell by its own ordinal"
    );
    let min_tile = tiles.iter().copied().min().ok_or("three tile cells")?;
    let max_tile = tiles.iter().copied().max().ok_or("three tile cells")?;
    assert!(
        probe > min_tile && probe < max_tile,
        "individual mode must let the probe interleave between cells: probe at {probe}, tiles at {tiles:?}"
    );

    let _ = std::fs::remove_dir_all(&project.root);
    Ok(())
}

#[test]
fn tilemap_mutation_is_reflected_in_captured_frame() -> Result<(), Box<dyn std::error::Error>> {
    let (project, mut runtime, tilemap) = load_tilemap_runtime("capture")?;

    let frame_one = match runtime.capture_scene_frame(64, 64) {
        Ok(frame) => frame,
        Err(error) => {
            eprintln!("skipping tilemap capture test, no GPU adapter available: {error}");
            return Ok(());
        }
    };
    let background = frame_one.image.get_pixel(60, 4);
    let first_cell = frame_one.image.get_pixel(8, 32);
    assert_ne!(
        first_cell, background,
        "the scene tile cell must draw into the captured frame"
    );
    assert_eq!(
        frame_one.image.get_pixel(56, 32),
        background,
        "the empty cell must show the camera background before the mutation"
    );

    let ground = project.ground_sprite.clone();
    assert!(runtime.set_render_tilemap_tile(tilemap, [3, 0, 0], RUNTIME_TILE_ID, &ground));
    let frame_two = runtime.capture_scene_frame(64, 64)?;
    assert_ne!(
        frame_two.image, frame_one.image,
        "setting a cell must change the captured frame"
    );
    assert_eq!(
        frame_two.image.get_pixel(56, 32),
        first_cell,
        "the new cell must draw the same tile pixels as the scene cell"
    );
    assert_eq!(
        frame_two.image.get_pixel(8, 32),
        first_cell,
        "the untouched cell must keep its pixels"
    );

    assert!(runtime.remove_render_tilemap_tile(tilemap, [3, 0, 0]));
    let frame_three = runtime.capture_scene_frame(64, 64)?;
    assert_eq!(
        frame_three.image, frame_one.image,
        "removing the cell must restore the captured frame byte for byte"
    );

    let _ = std::fs::remove_dir_all(&project.root);
    Ok(())
}
