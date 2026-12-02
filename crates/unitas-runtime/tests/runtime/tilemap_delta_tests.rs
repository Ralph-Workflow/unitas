use std::path::{Path, PathBuf};

use unitas_runtime::{
    test_write_path_buffer, unitas_runtime_body2d_create, unitas_runtime_collider2d_create,
    unitas_runtime_destroy, unitas_runtime_new, unitas_runtime_overlap_point2d,
    unitas_runtime_path_buffer, unitas_runtime_query_buffer_2d, unitas_runtime_raycast2d,
    unitas_runtime_render_tilemap_create, unitas_runtime_render_tilemap_remove_tile,
    unitas_runtime_render_tilemap_set_tile, unitas_runtime_tick,
    unitas_runtime_tilemap_collider2d_build,
};

const TILEMAP_ENTITY: u64 = 200;
const FALLER_ENTITY: u64 = 201;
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

fn tick(handle: u64, steps: usize) {
    for _ in 0..steps {
        assert_eq!(unitas_runtime_tick(handle, 0.02), 0);
    }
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
