use std::collections::HashMap;

use crate::meta::GuidIndex;
use crate::unity_yaml::{self, Node, Stream};

use super::{
    node_int, node_vector2, parse_tilemap, resolve_tiles, TileAsset, TilemapCell, TilemapError,
};

pub const TILEMAP_CLASS: u32 = 1839735485;
const GAME_OBJECT_CLASS: u32 = 1;
const DEFAULT_TILE_ANCHOR: [f32; 2] = [0.5, 0.5];

#[derive(Debug, Clone, PartialEq)]
pub struct SceneTilemap {
    pub game_object_file_id: i64,
    pub ordinal: u64,
    pub sorting_layer: i32,
    pub sorting_order: i32,
    pub tile_anchor: [f32; 2],
    pub tiles: Vec<TileAsset>,
    pub cells: Vec<TilemapCell>,
}

pub fn parse_scene_tilemaps(
    text: &str,
    index: Option<&GuidIndex>,
) -> Result<Vec<SceneTilemap>, TilemapError> {
    let stream = unity_yaml::parse(text)?;
    let ordinals = game_object_ordinals(&stream);
    let mut maps = Vec::new();
    for document in &stream.documents {
        if document.class_id != TILEMAP_CLASS || document.stripped {
            continue;
        }
        let Some(body) = document.root.get("Tilemap") else {
            continue;
        };
        let settings = parse_tilemap(body);
        let owner = game_object_file_id(body);
        maps.push(SceneTilemap {
            game_object_file_id: owner,
            ordinal: ordinals.get(&owner).copied().unwrap_or(0),
            sorting_layer: node_int(body, "m_SortingLayer").unwrap_or(0) as i32,
            sorting_order: node_int(body, "m_SortingOrder").unwrap_or(0) as i32,
            tile_anchor: node_vector2(body, "m_TileAnchor").unwrap_or(DEFAULT_TILE_ANCHOR),
            tiles: resolve_tiles(&settings.tile_assets, index),
            cells: settings.cells,
        });
    }
    Ok(maps)
}

pub fn cells_for_resolved_tiles(cells: &[TilemapCell], tile_count: usize) -> Vec<TilemapCell> {
    cells
        .iter()
        .copied()
        .filter(|cell| cell.tile_index < 0 || (cell.tile_index as usize) < tile_count)
        .collect()
}

fn game_object_file_id(body: &Node) -> i64 {
    body.get("m_GameObject")
        .and_then(|node| node.get("fileID"))
        .and_then(Node::as_i64)
        .unwrap_or(0)
}

fn game_object_ordinals(stream: &Stream) -> HashMap<i64, u64> {
    let mut ordinals = HashMap::new();
    let mut next = 0u64;
    for document in &stream.documents {
        if document.class_id == GAME_OBJECT_CLASS && !document.stripped {
            ordinals.insert(document.file_id, next);
            next += 1;
        }
    }
    ordinals
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_tile_asset_array_keeps_cells_naming_tile_zero_until_cook(
    ) -> Result<(), Box<dyn std::error::Error>> {
        const SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &600
GameObject:
  m_Name: InlineTilemapObj
--- !u!1839735485 &602
Tilemap:
  m_GameObject: {fileID: 600}
  m_Tiles:
  - m_X: 0
    m_Y: 0
    m_Z: 0
    m_TileIndex: 0
  m_TileAssetArray: []
";
        let maps = parse_scene_tilemaps(SCENE, None)?;
        assert_eq!(maps.len(), 1);
        assert!(maps[0].tiles.is_empty());
        assert_eq!(maps[0].cells.len(), 1);
        assert_eq!(maps[0].cells[0].tile_index, 0);
        assert_eq!(maps[0].cells[0].position, [0, 0, 0]);
        assert!(
            cells_for_resolved_tiles(&maps[0].cells, maps[0].tiles.len()).is_empty(),
            "cook filter must drop out-of-range cell 0 when no tiles resolved"
        );
        Ok(())
    }

    #[test]
    fn cells_for_resolved_tiles_keeps_in_range_and_empty_slots() {
        let cells = [
            TilemapCell {
                position: [0, 0, 0],
                tile_index: 0,
            },
            TilemapCell {
                position: [1, 0, 0],
                tile_index: -1,
            },
            TilemapCell {
                position: [2, 0, 0],
                tile_index: 1,
            },
        ];
        let kept = cells_for_resolved_tiles(&cells, 1);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].tile_index, 0);
        assert_eq!(kept[1].tile_index, -1);
    }
}
