use std::path::{Path, PathBuf};

use unitas_runtime::{
    test_read_path_buffer, test_write_path_buffer, unitas_runtime_body2d_create,
    unitas_runtime_collider2d_create, unitas_runtime_destroy, unitas_runtime_new,
    unitas_runtime_overlap_point2d, unitas_runtime_path_buffer, unitas_runtime_query_buffer_2d,
    unitas_runtime_raycast2d, unitas_runtime_render_tilemap_clear_tiles,
    unitas_runtime_render_tilemap_create, unitas_runtime_render_tilemap_get_tile,
    unitas_runtime_render_tilemap_remove_tile, unitas_runtime_render_tilemap_set_tile,
    unitas_runtime_tick, unitas_runtime_tilemap_collider2d_build,
};

const TILEMAP_ENTITY: u64 = 200;
const FALLER_ENTITY: u64 = 201;
const OTHER_TILEMAP_ENTITY: u64 = 202;
const RENDER_ONLY_ENTITY: u64 = 203;
const TILE_MASK: u32 = 1 << 0;
const ALL_MASK: u32 = u32::MAX;
const TILE_GUID: &str = "11112222333344445555666677778888";

fn write_path(handle: u64, text: &str) -> usize {
    let bytes = text.as_bytes();
    let addr = unitas_runtime_path_buffer(handle, bytes.len() as u64);
    assert_ne!(addr, 0);
    assert!(test_write_path_buffer(handle, bytes).is_ok());
    addr
}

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

fn write_fixture(dir: &Path) -> std::io::Result<()> {
    let tile_yaml = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!114 &11400000\nTile:\n  m_Name: GroundTile\n  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}\n  m_ColliderType: 2\n";
    std::fs::write(dir.join("GroundTile.asset"), tile_yaml)?;
    std::fs::write(
        dir.join("GroundTile.asset.meta"),
        format!("fileFormatVersion: 2\nguid: {TILE_GUID}\n"),
    )?;
    let tilemap_yaml = format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1839735485 &1839735485\nTilemap:\n  m_Name: LevelTilemap\n  m_TileAssetArray:\n  - m_RefCount: 3\n    m_Data: {{fileID: 11400000, guid: {TILE_GUID}, type: 2}}\n    m_TileAsset: {{fileID: 11400000, guid: {TILE_GUID}, type: 2}}\n  m_Tiles:\n  - m_X: -1\n    m_Y: 0\n    m_Z: 0\n    m_TileIndex: 0\n  - m_X: 0\n    m_Y: 0\n    m_Z: 0\n    m_TileIndex: 0\n  - m_X: 1\n    m_Y: 0\n    m_Z: 0\n    m_TileIndex: 0\n"
    );
    std::fs::write(dir.join("LevelTilemap.asset"), tilemap_yaml)?;
    write_test_tga(&dir.join("Tile.tga"), 4, 4, [220, 90, 40])?;
    std::fs::write(
        dir.join("Tile.tga.meta"),
        "fileFormatVersion: 2\nguid: dddddddddddddddddddddddddddddddd\nTextureImporter:\n  sRGBTexture: 1\n",
    )?;
    Ok(())
}

fn write_other_tilemap_fixture(dir: &Path) -> std::io::Result<()> {
    let tilemap_yaml = format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1839735485 &1839735485\nTilemap:\n  m_Name: OtherTilemap\n  m_TileAssetArray:\n  - m_RefCount: 2\n    m_Data: {{fileID: 11400000, guid: {TILE_GUID}, type: 2}}\n    m_TileAsset: {{fileID: 11400000, guid: {TILE_GUID}, type: 2}}\n  m_Tiles:\n  - m_X: 0\n    m_Y: 5\n    m_Z: 0\n    m_TileIndex: 0\n  - m_X: 1\n    m_Y: 5\n    m_Z: 0\n    m_TileIndex: 0\n"
    );
    std::fs::write(dir.join("OtherTilemap.asset"), tilemap_yaml)
}

fn tick(handle: u64, steps: usize) {
    for _ in 0..steps {
        assert_eq!(unitas_runtime_tick(handle, 0.02), 0);
    }
}

/// Builds the native `TilemapCollider2D` for `entity` from an authored tilemap asset.
fn build_native_tilemap(handle: u64, entity: u64, asset: &Path) {
    let text = asset.to_string_lossy().into_owned();
    let ptr = write_path(handle, &text);
    assert_eq!(
        unitas_runtime_tilemap_collider2d_build(
            handle,
            entity,
            entity,
            ptr as *const u8,
            text.len() as u32,
        ),
        0,
        "the native tilemap collider for entity {entity} must build"
    );
}

fn set_render_tile(handle: u64, tilemap: u64, x: i32, y: i32, sprite: &str) {
    let ptr = write_path(handle, sprite);
    assert_eq!(
        unitas_runtime_render_tilemap_set_tile(
            handle,
            tilemap,
            x,
            y,
            0,
            1,
            ptr as u64,
            sprite.len() as u64,
        ),
        0,
        "the render tile at [{x}, {y}] must be set"
    );
}

fn read_tile_id(handle: u64, tilemap: u64, x: i32, y: i32) -> u64 {
    let buffer = unitas_runtime_path_buffer(handle, 8);
    assert_ne!(buffer, 0);
    assert_eq!(
        unitas_runtime_render_tilemap_get_tile(handle, tilemap, x, y, 0, buffer as *mut u64),
        0
    );
    let mut raw = [0u8; 8];
    assert!(
        test_read_path_buffer(handle, &mut raw).is_ok(),
        "the render tile id must read back"
    );
    u64::from_le_bytes(raw)
}

#[test]
fn removing_a_render_tile_updates_the_native_tilemap_before_the_next_physics_step()
-> Result<(), Box<dyn std::error::Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let dir: PathBuf =
        std::env::temp_dir().join(format!("unitas_u3_tilemap_delta_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    write_fixture(&dir)?;

    let tilemap_text = dir
        .join("LevelTilemap.asset")
        .to_string_lossy()
        .into_owned();
    let tilemap_ptr = write_path(handle, &tilemap_text);
    assert_eq!(
        unitas_runtime_tilemap_collider2d_build(
            handle,
            TILEMAP_ENTITY,
            TILEMAP_ENTITY,
            tilemap_ptr as *const u8,
            tilemap_text.len() as u32,
        ),
        0
    );
    let _ = unitas_runtime_query_buffer_2d(handle, 512);

    let tilemap = unitas_runtime_render_tilemap_create(handle, TILEMAP_ENTITY);
    assert_ne!(tilemap, 0);
    let sprite_text = dir.join("Tile.tga").to_string_lossy().into_owned();
    for x in [-1, 0, 1] {
        let sprite_ptr = write_path(handle, &sprite_text);
        assert_eq!(
            unitas_runtime_render_tilemap_set_tile(
                handle,
                tilemap,
                x,
                0,
                0,
                1,
                sprite_ptr as u64,
                sprite_text.len() as u64,
            ),
            0
        );
    }

    assert_eq!(
        unitas_runtime_body2d_create(
            handle,
            FALLER_ENTITY,
            0.5,
            1.5,
            0.0,
            1.0,
            1.0,
            0,
            0,
            1,
            0,
            0,
        ),
        0
    );
    assert_eq!(
        unitas_runtime_collider2d_create(
            handle,
            FALLER_ENTITY,
            FALLER_ENTITY,
            0,
            0.0,
            0.0,
            0.5,
            0.5,
            0.0,
            0,
            0,
        ),
        0
    );

    assert_eq!(unitas_runtime_tick(handle, 0.0), 0);
    tick(handle, 15);

    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.5, 0.5, TILE_MASK),
        1,
        "the merged composite tilemap must cover cell [0, 0] before the tile is removed"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 1.5, 0.5, TILE_MASK),
        1,
        "the merged composite tilemap must cover cell [1, 0] before the tile is removed"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.5, 1.25, ALL_MASK),
        1,
        "the dynamic box must rest on top of cell [0, 0]"
    );
    assert_eq!(
        unitas_runtime_raycast2d(handle, 0.5, -3.0, 0.0, 1.0, 3.5, TILE_MASK, 0),
        1,
        "the ray from below must hit cell [0, 0] before the tile is removed"
    );

    assert_eq!(
        unitas_runtime_render_tilemap_remove_tile(handle, tilemap, 0, 0, 0),
        0
    );
    tick(handle, 1);

    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.5, 0.5, TILE_MASK),
        0,
        "the removed tile must leave cell [0, 0] open after one physics step"
    );
    assert_eq!(
        unitas_runtime_raycast2d(handle, 0.5, -3.0, 0.0, 1.0, 3.5, TILE_MASK, 0),
        0,
        "the ray from below must no longer hit the removed cell"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 1.5, 0.5, TILE_MASK),
        1,
        "the neighbouring cell [1, 0] must keep its collider"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, -0.5, 0.5, TILE_MASK),
        1,
        "the neighbouring cell [-1, 0] must keep its collider"
    );

    tick(handle, 30);
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.5, 1.25, ALL_MASK),
        0,
        "the dynamic box must fall through the removed cell"
    );

    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn adding_a_render_tile_updates_the_native_tilemap_before_the_next_physics_step()
-> Result<(), Box<dyn std::error::Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let dir: PathBuf = std::env::temp_dir().join(format!(
        "unitas_u3_tilemap_delta_add_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    write_fixture(&dir)?;

    build_native_tilemap(handle, TILEMAP_ENTITY, &dir.join("LevelTilemap.asset"));
    let _ = unitas_runtime_query_buffer_2d(handle, 512);

    let tilemap = unitas_runtime_render_tilemap_create(handle, TILEMAP_ENTITY);
    assert_ne!(tilemap, 0);

    assert_eq!(unitas_runtime_tick(handle, 0.0), 0);
    tick(handle, 3);

    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.5, 0.5, TILE_MASK),
        1,
        "the merged composite tilemap must cover cell [0, 0]"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 2.5, 0.5, TILE_MASK),
        0,
        "cell [2, 0] must start empty"
    );
    assert_eq!(
        unitas_runtime_raycast2d(handle, 2.5, -3.0, 0.0, 1.0, 3.5, TILE_MASK, 0),
        0,
        "no tile may block the ray below cell [2, 0] before the tile is added"
    );

    let sprite_text = dir.join("Tile.tga").to_string_lossy().into_owned();
    set_render_tile(handle, tilemap, 2, 0, &sprite_text);

    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 2.5, 0.5, TILE_MASK),
        0,
        "the queued add delta must not reach the native tilemap before the next physics step"
    );

    tick(handle, 1);

    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 2.5, 0.5, TILE_MASK),
        1,
        "the added tile must produce collision geometry by the next physics step"
    );
    assert_eq!(
        unitas_runtime_raycast2d(handle, 2.5, -3.0, 0.0, 1.0, 3.5, TILE_MASK, 0),
        1,
        "the ray from below must hit the added cell [2, 0]"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 1.5, 0.5, TILE_MASK),
        1,
        "the neighbouring cell [1, 0] must keep its collider"
    );

    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn clearing_a_render_tilemap_removes_its_collision_and_leaves_another_tilemap_untouched()
-> Result<(), Box<dyn std::error::Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let dir: PathBuf = std::env::temp_dir().join(format!(
        "unitas_u3_tilemap_delta_clear_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    write_fixture(&dir)?;
    write_other_tilemap_fixture(&dir)?;

    build_native_tilemap(handle, TILEMAP_ENTITY, &dir.join("LevelTilemap.asset"));
    build_native_tilemap(
        handle,
        OTHER_TILEMAP_ENTITY,
        &dir.join("OtherTilemap.asset"),
    );
    let _ = unitas_runtime_query_buffer_2d(handle, 512);

    let tilemap = unitas_runtime_render_tilemap_create(handle, TILEMAP_ENTITY);
    assert_ne!(tilemap, 0);
    let other = unitas_runtime_render_tilemap_create(handle, OTHER_TILEMAP_ENTITY);
    assert_ne!(other, 0);

    let sprite_text = dir.join("Tile.tga").to_string_lossy().into_owned();
    for x in [-1, 0, 1] {
        set_render_tile(handle, tilemap, x, 0, &sprite_text);
    }
    for x in [0, 1] {
        set_render_tile(handle, other, x, 5, &sprite_text);
    }

    assert_eq!(unitas_runtime_tick(handle, 0.0), 0);
    tick(handle, 3);

    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.5, 0.5, TILE_MASK),
        1,
        "the cleared tilemap must cover cell [0, 0] before it is cleared"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.5, 5.5, TILE_MASK),
        1,
        "the other tilemap must cover cell [0, 5] before the clear"
    );

    assert_eq!(
        unitas_runtime_render_tilemap_clear_tiles(handle, tilemap),
        0
    );
    tick(handle, 1);

    assert_eq!(
        unitas_runtime_overlap_point2d(handle, -0.5, 0.5, TILE_MASK),
        0,
        "the cleared tilemap must lose the collision geometry of cell [-1, 0]"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.5, 0.5, TILE_MASK),
        0,
        "the cleared tilemap must lose the collision geometry of cell [0, 0]"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 1.5, 0.5, TILE_MASK),
        0,
        "the cleared tilemap must lose the collision geometry of cell [1, 0]"
    );
    assert_eq!(
        unitas_runtime_raycast2d(handle, 0.5, -3.0, 0.0, 1.0, 3.5, TILE_MASK, 0),
        0,
        "the ray from below must no longer hit the cleared tilemap"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 0.5, 5.5, TILE_MASK),
        1,
        "the other tilemap must keep the collider of cell [0, 5]"
    );
    assert_eq!(
        unitas_runtime_overlap_point2d(handle, 1.5, 5.5, TILE_MASK),
        1,
        "the other tilemap must keep the collider of cell [1, 5]"
    );

    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn a_render_only_tilemap_is_skipped_by_the_delta_queue() -> Result<(), Box<dyn std::error::Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let dir: PathBuf = std::env::temp_dir().join(format!(
        "unitas_u3_tilemap_delta_render_only_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    write_fixture(&dir)?;

    let tilemap = unitas_runtime_render_tilemap_create(handle, RENDER_ONLY_ENTITY);
    assert_ne!(tilemap, 0);

    let sprite_text = dir.join("Tile.tga").to_string_lossy().into_owned();
    set_render_tile(handle, tilemap, 0, 0, &sprite_text);
    assert_eq!(
        read_tile_id(handle, tilemap, 0, 0),
        1,
        "the render-only tilemap must own the tile that queues the delta"
    );

    assert_eq!(
        unitas_runtime_tick(handle, 0.02),
        0,
        "a tilemap without a native collider must be skipped instead of failing the step"
    );
    assert_eq!(
        read_tile_id(handle, tilemap, 0, 0),
        1,
        "the skipped delta must leave the render tile in place"
    );

    assert_eq!(
        unitas_runtime_render_tilemap_remove_tile(handle, tilemap, 0, 0, 0),
        0
    );
    assert_eq!(
        unitas_runtime_tick(handle, 0.02),
        0,
        "removing a tile from a render-only tilemap must be skipped instead of failing the step"
    );

    set_render_tile(handle, tilemap, 1, 0, &sprite_text);
    assert_eq!(
        unitas_runtime_render_tilemap_clear_tiles(handle, tilemap),
        0
    );
    assert_eq!(
        unitas_runtime_tick(handle, 0.02),
        0,
        "clearing a render-only tilemap must be skipped instead of failing the step"
    );

    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}
