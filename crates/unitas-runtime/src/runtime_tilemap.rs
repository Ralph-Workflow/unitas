use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use unitas_asset::cooked_scene::CookedTilemap;
use unitas_asset::database::tilemap::scene::{SceneTilemap, parse_scene_tilemaps};
use unitas_asset::meta::GuidIndex;
use unitas_asset::scene::SpriteDrawMode;
use unitas_core::EntityId;
use unitas_render::image::Image;

use super::Runtime;
use super::runtime_render::{RenderSprite, load_texture_image};
use crate::physics::TilemapDeltaKind;

const TILE_CELL_SIZE: [f32; 2] = [1.0, 1.0];
const SCENE_TILE_ID_BASE: u64 = 1 << 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TilemapSortMode {
    Chunk,
    Individual,
}

impl TilemapSortMode {
    fn from_u32(value: u32) -> Option<Self> {
        match value {
            0 => Some(Self::Chunk),
            1 => Some(Self::Individual),
            _ => None,
        }
    }

    fn to_u32(self) -> u32 {
        match self {
            Self::Chunk => 0,
            Self::Individual => 1,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TilemapTile {
    pub id: u64,
    pub texture: Arc<Image>,
    pub color: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct TilemapPaletteEntry {
    pub id: u64,
    pub sprite_guid: Option<String>,
    pub tile: Option<TilemapTile>,
}

#[derive(Clone, Copy, Debug)]
pub struct TilemapCell {
    pub palette: usize,
    pub sprite: usize,
    pub ordinal: u32,
}

#[derive(Clone, Debug)]
pub struct RenderTilemap {
    pub entity: Option<EntityId>,
    pub palette: Vec<TilemapPaletteEntry>,
    pub cells: BTreeMap<[i32; 3], TilemapCell>,
    pub sorting_layer: i32,
    pub sorting_order: i32,
    pub mode: TilemapSortMode,
    pub tile_anchor: [f32; 2],
    pub next_ordinal: u32,
}

impl RenderTilemap {
    fn bounds(&self) -> Option<([i32; 3], [i32; 3])> {
        let mut min = [i32::MAX; 3];
        let mut max = [i32::MIN; 3];
        for position in self.cells.keys() {
            for axis in 0..3 {
                min[axis] = min[axis].min(position[axis]);
                max[axis] = max[axis].max(position[axis]);
            }
        }
        if self.cells.is_empty() {
            return None;
        }
        Some((min, max))
    }
}

impl Runtime {
    pub(crate) fn populate_scene_tilemaps(
        &mut self,
        scene_path: &Path,
        entity_base: u64,
    ) -> Vec<(EntityId, String)> {
        let mut diagnostics = Vec::new();
        let Ok(text) = std::fs::read_to_string(scene_path) else {
            return diagnostics;
        };
        self.register_sprite_asset_root(scene_path);
        let index = assets_index(scene_path);
        let Ok(maps) = parse_scene_tilemaps(&text, index.as_ref()) else {
            return diagnostics;
        };
        for map in &maps {
            diagnostics.extend(self.populate_tilemap_sprites(map, entity_base));
        }
        diagnostics
    }

    /// Register the tilemaps a cooked payload carries: the tile sprites are
    /// baked pixels, so no source texture file is resolved.
    pub(crate) fn populate_cooked_tilemaps(
        &mut self,
        tilemaps: &[CookedTilemap],
        entity_base: u64,
    ) -> Vec<(EntityId, String)> {
        let mut diagnostics = Vec::new();
        for map in tilemaps {
            if map.cells.is_empty() {
                continue;
            }
            let entity = EntityId::new(entity_base + map.ordinal);
            let mut palette = Vec::with_capacity(map.tiles.len());
            for (index, tile) in map.tiles.iter().enumerate() {
                let id = SCENE_TILE_ID_BASE + index as u64;
                let texture = tile
                    .sprite
                    .as_ref()
                    .and_then(crate::runtime_cooked::image_from_blob)
                    .map(Arc::new);
                palette.push(TilemapPaletteEntry {
                    id,
                    sprite_guid: None,
                    tile: texture.map(|texture| TilemapTile {
                        id,
                        texture,
                        color: tile.color,
                    }),
                });
            }
            let handle = self.install_render_tilemap(
                Some(entity),
                palette,
                map.sorting_layer,
                map.sorting_order,
                map.tile_anchor,
            );
            for cell in &map.cells {
                let position = [cell.position[0], cell.position[1], cell.position[2]];
                if let Some(diagnostic) =
                    self.add_tilemap_cell(handle, position, cell.tile_index as usize)
                {
                    diagnostics.push((entity, diagnostic));
                }
            }
        }
        diagnostics
    }

    fn populate_tilemap_sprites(
        &mut self,
        map: &SceneTilemap,
        entity_base: u64,
    ) -> Vec<(EntityId, String)> {
        let mut diagnostics = Vec::new();
        if map.cells.is_empty() {
            return diagnostics;
        }
        let entity = EntityId::new(entity_base + map.ordinal);
        let mut palette = Vec::new();
        for (index, tile) in map.tiles.iter().enumerate() {
            let guid = tile.sprite.as_ref().map(|sprite| sprite.guid.clone());
            let texture = guid
                .as_deref()
                .and_then(|guid| self.tile_sprite_texture(guid));
            let id = SCENE_TILE_ID_BASE + index as u64;
            palette.push(TilemapPaletteEntry {
                id,
                sprite_guid: guid,
                tile: texture.map(|texture| TilemapTile {
                    id,
                    texture,
                    color: tile.color,
                }),
            });
        }
        let handle = self.install_render_tilemap(
            Some(entity),
            palette,
            map.sorting_layer,
            map.sorting_order,
            map.tile_anchor,
        );
        for cell in &map.cells {
            let position = [cell.position[0], cell.position[1], cell.position[2]];
            if let Some(diagnostic) =
                self.add_tilemap_cell(handle, position, cell.tile_index as usize)
            {
                diagnostics.push((entity, diagnostic));
            }
        }
        diagnostics
    }

    fn tile_sprite_texture(&self, guid: &str) -> Option<Arc<Image>> {
        let path = self
            .render
            .sprite_asset_paths
            .get(&guid.to_ascii_lowercase())?;
        self.load_cached_sprite_texture(Some(path))
    }

    fn install_render_tilemap(
        &mut self,
        entity: Option<EntityId>,
        palette: Vec<TilemapPaletteEntry>,
        sorting_layer: i32,
        sorting_order: i32,
        tile_anchor: [f32; 2],
    ) -> u64 {
        if let Some(entity) = entity
            && let Some((handle, _)) = self
                .render
                .tilemaps
                .iter()
                .find(|(_, tilemap)| tilemap.entity == Some(entity))
        {
            return *handle;
        }
        let handle = self.render.allocate();
        self.render.tilemaps.insert(
            handle,
            RenderTilemap {
                entity,
                palette,
                cells: BTreeMap::new(),
                sorting_layer,
                sorting_order,
                mode: TilemapSortMode::Chunk,
                tile_anchor,
                next_ordinal: 0,
            },
        );
        handle
    }

    fn add_tilemap_cell(
        &mut self,
        handle: u64,
        position: [i32; 3],
        palette_index: usize,
    ) -> Option<String> {
        let (entity, tile, sorting_layer, sorting_order, mode, anchor, ordinal) = {
            let tilemap = self.render.tilemaps.get_mut(&handle)?;
            let entity = tilemap.entity.unwrap_or(EntityId::new(0));
            let Some(entry) = tilemap.palette.get(palette_index) else {
                return Some(format!(
                    "Tilemap on entity {} references tile index {} that could not be resolved",
                    entity.as_u64(),
                    palette_index
                ));
            };
            let Some(tile) = entry.tile.clone() else {
                return Some(format!(
                    "Tilemap on entity {} references tile sprite guid {} that could not be imported",
                    entity.as_u64(),
                    entry.sprite_guid.as_deref().unwrap_or("none")
                ));
            };
            let ordinal = tilemap.next_ordinal;
            tilemap.next_ordinal += 1;
            (
                entity,
                tile,
                tilemap.sorting_layer,
                tilemap.sorting_order,
                tilemap.mode,
                tilemap.tile_anchor,
                ordinal,
            )
        };
        let order = match mode {
            TilemapSortMode::Chunk => sorting_order,
            TilemapSortMode::Individual => sorting_order + ordinal as i32,
        };
        let offset = [
            (position[0] as f32 + anchor[0]) * TILE_CELL_SIZE[0],
            (position[1] as f32 + anchor[1]) * TILE_CELL_SIZE[1],
        ];
        let sprite = RenderSprite {
            entity,
            texture: Some(Arc::clone(&tile.texture)),
            color: tile.color,
            sorting_layer,
            sorting_order: order,
            size: TILE_CELL_SIZE,
            flip_x: false,
            flip_y: false,
            enabled: true,
            draw_mode: SpriteDrawMode::Simple,
            border: [0.0; 4],
            local_offset: offset,
            world_size: Some(TILE_CELL_SIZE),
            slices: std::cell::RefCell::new(None),
        };
        let index = self.render.sprites.len();
        self.render.sprites.push(sprite);
        if let Some(tilemap) = self.render.tilemaps.get_mut(&handle) {
            tilemap.cells.insert(
                position,
                TilemapCell {
                    palette: palette_index,
                    sprite: index,
                    ordinal,
                },
            );
        }
        None
    }

    fn update_tilemap_cell(&mut self, handle: u64, position: [i32; 3], palette_index: usize) {
        let (sprite_index, tile, sorting_layer, order) = {
            let Some(tilemap) = self.render.tilemaps.get_mut(&handle) else {
                return;
            };
            let Some(cell) = tilemap.cells.get(&position) else {
                return;
            };
            let Some(entry) = tilemap.palette.get(palette_index) else {
                return;
            };
            let Some(tile) = entry.tile.clone() else {
                return;
            };
            let order = match tilemap.mode {
                TilemapSortMode::Chunk => tilemap.sorting_order,
                TilemapSortMode::Individual => tilemap.sorting_order + cell.ordinal as i32,
            };
            (cell.sprite, tile, tilemap.sorting_layer, order)
        };
        if let Some(sprite) = self.render.sprites.get_mut(sprite_index) {
            sprite.texture = Some(Arc::clone(&tile.texture));
            sprite.color = tile.color;
            sprite.sorting_layer = sorting_layer;
            sprite.sorting_order = order;
        }
    }

    fn remove_render_sprite_at(&mut self, index: usize) {
        if index >= self.render.sprites.len() {
            return;
        }
        self.render.sprites.remove(index);
        for tilemap in self.render.tilemaps.values_mut() {
            for cell in tilemap.cells.values_mut() {
                if cell.sprite > index {
                    cell.sprite -= 1;
                }
            }
        }
    }

    pub fn create_render_tilemap(&mut self, entity: Option<EntityId>) -> u64 {
        if let Some(entity) = entity
            && let Some((handle, _)) = self
                .render
                .tilemaps
                .iter()
                .find(|(_, tilemap)| tilemap.entity == Some(entity))
        {
            return *handle;
        }
        self.install_render_tilemap(entity, Vec::new(), 0, 0, [0.5, 0.5])
    }

    pub fn destroy_render_tilemap(&mut self, handle: u64) -> bool {
        let Some(tilemap) = self.render.tilemaps.remove(&handle) else {
            return false;
        };
        let mut indices: Vec<usize> = tilemap.cells.values().map(|cell| cell.sprite).collect();
        indices.sort_unstable();
        indices.reverse();
        for index in indices {
            self.remove_render_sprite_at(index);
        }
        true
    }

    pub fn render_tilemap_handles(&self) -> Vec<u64> {
        self.render.tilemaps.keys().copied().collect()
    }

    pub fn render_tilemap_entity(&self, handle: u64) -> u64 {
        self.render
            .tilemaps
            .get(&handle)
            .and_then(|tilemap| tilemap.entity)
            .map_or(0, |entity| entity.as_u64())
    }

    pub fn render_tilemap_cell_count(&self, handle: u64) -> usize {
        self.render
            .tilemaps
            .get(&handle)
            .map_or(0, |tilemap| tilemap.cells.len())
    }

    pub fn render_tilemap_tile(&self, handle: u64, position: [i32; 3]) -> Option<u64> {
        let tilemap = self.render.tilemaps.get(&handle)?;
        let cell = tilemap.cells.get(&position)?;
        let entry = tilemap.palette.get(cell.palette)?;
        entry.tile.as_ref().map(|tile| tile.id)
    }

    pub fn render_tilemap_bounds(&self, handle: u64) -> Option<([i32; 3], [i32; 3])> {
        self.render.tilemaps.get(&handle)?.bounds()
    }

    pub fn render_tilemap_mode(&self, handle: u64) -> Option<u32> {
        self.render
            .tilemaps
            .get(&handle)
            .map(|tilemap| tilemap.mode.to_u32())
    }

    pub fn render_tilemap_sorting(&self, handle: u64) -> Option<(i32, i32)> {
        self.render
            .tilemaps
            .get(&handle)
            .map(|tilemap| (tilemap.sorting_layer, tilemap.sorting_order))
    }

    pub fn set_render_tilemap_mode(&mut self, handle: u64, mode: u32) -> bool {
        let Some(parsed) = TilemapSortMode::from_u32(mode) else {
            return false;
        };
        let (sorting_order, cells) = {
            let Some(tilemap) = self.render.tilemaps.get_mut(&handle) else {
                return false;
            };
            tilemap.mode = parsed;
            let sorting_order = tilemap.sorting_order;
            let cells: Vec<(usize, u32)> = tilemap
                .cells
                .values()
                .map(|cell| (cell.sprite, cell.ordinal))
                .collect();
            (sorting_order, cells)
        };
        for (sprite, ordinal) in cells {
            let order = match parsed {
                TilemapSortMode::Chunk => sorting_order,
                TilemapSortMode::Individual => sorting_order + ordinal as i32,
            };
            if let Some(sprite) = self.render.sprites.get_mut(sprite) {
                sprite.sorting_order = order;
            }
        }
        true
    }

    pub fn set_render_tilemap_sorting_layer(&mut self, handle: u64, layer: i32) -> bool {
        let Some(tilemap) = self.render.tilemaps.get_mut(&handle) else {
            return false;
        };
        tilemap.sorting_layer = layer;
        let cells: Vec<usize> = tilemap.cells.values().map(|cell| cell.sprite).collect();
        for sprite in cells {
            if let Some(sprite) = self.render.sprites.get_mut(sprite) {
                sprite.sorting_layer = layer;
            }
        }
        true
    }

    pub fn set_render_tilemap_sorting_order(&mut self, handle: u64, order: i32) -> bool {
        let (mode, cells) = {
            let Some(tilemap) = self.render.tilemaps.get_mut(&handle) else {
                return false;
            };
            tilemap.sorting_order = order;
            let mode = tilemap.mode;
            let cells: Vec<(usize, u32)> = tilemap
                .cells
                .values()
                .map(|cell| (cell.sprite, cell.ordinal))
                .collect();
            (mode, cells)
        };
        for (sprite, ordinal) in cells {
            let order = match mode {
                TilemapSortMode::Chunk => order,
                TilemapSortMode::Individual => order + ordinal as i32,
            };
            if let Some(sprite) = self.render.sprites.get_mut(sprite) {
                sprite.sorting_order = order;
            }
        }
        true
    }

    pub fn set_render_tilemap_tile(
        &mut self,
        handle: u64,
        position: [i32; 3],
        tile: u64,
        sprite_path: &Path,
    ) -> bool {
        let Some(image) = load_texture_image(Some(sprite_path)) else {
            return false;
        };
        let texture = Arc::new(image);
        let palette_index = {
            let Some(tilemap) = self.render.tilemaps.get_mut(&handle) else {
                return false;
            };
            match tilemap.palette.iter().position(|entry| entry.id == tile) {
                Some(index) => {
                    if let Some(entry) = tilemap.palette.get_mut(index) {
                        entry.tile = Some(TilemapTile {
                            id: tile,
                            texture: Arc::clone(&texture),
                            color: [1.0; 4],
                        });
                    }
                    index
                }
                None => {
                    tilemap.palette.push(TilemapPaletteEntry {
                        id: tile,
                        sprite_guid: None,
                        tile: Some(TilemapTile {
                            id: tile,
                            texture: Arc::clone(&texture),
                            color: [1.0; 4],
                        }),
                    });
                    tilemap.palette.len() - 1
                }
            }
        };
        let occupied = self
            .render
            .tilemaps
            .get(&handle)
            .is_some_and(|tilemap| tilemap.cells.contains_key(&position));
        if occupied {
            self.update_tilemap_cell(handle, position, palette_index);
            self.queue_tilemap_delta(handle, position, TilemapDeltaKind::Add);
            return true;
        }
        let added = self
            .add_tilemap_cell(handle, position, palette_index)
            .is_none();
        if added {
            self.queue_tilemap_delta(handle, position, TilemapDeltaKind::Add);
        }
        added
    }

    pub fn remove_render_tilemap_tile(&mut self, handle: u64, position: [i32; 3]) -> bool {
        let index = {
            let Some(tilemap) = self.render.tilemaps.get_mut(&handle) else {
                return false;
            };
            let Some(cell) = tilemap.cells.remove(&position) else {
                return true;
            };
            cell.sprite
        };
        self.remove_render_sprite_at(index);
        self.queue_tilemap_delta(handle, position, TilemapDeltaKind::Remove);
        true
    }

    pub fn clear_render_tilemap_tiles(&mut self, handle: u64) -> bool {
        let (indices, cells) = {
            let Some(tilemap) = self.render.tilemaps.get_mut(&handle) else {
                return false;
            };
            let mut indices: Vec<usize> = tilemap.cells.values().map(|cell| cell.sprite).collect();
            indices.sort_unstable();
            indices.reverse();
            let cells: Vec<[i32; 2]> = tilemap
                .cells
                .keys()
                .map(|position| [position[0], position[1]])
                .collect();
            tilemap.cells.clear();
            (indices, cells)
        };
        for index in indices {
            self.remove_render_sprite_at(index);
        }
        self.queue_tilemap_delta(handle, [0, 0, 0], TilemapDeltaKind::Clear(cells));
        true
    }

    fn queue_tilemap_delta(&mut self, handle: u64, position: [i32; 3], kind: TilemapDeltaKind) {
        let Some(entity) = self
            .render
            .tilemaps
            .get(&handle)
            .and_then(|tilemap| tilemap.entity)
        else {
            return;
        };
        self.physics
            .queue_tilemap_delta(entity, [position[0], position[1]], kind);
    }
}

fn assets_index(scene_path: &Path) -> Option<GuidIndex> {
    for ancestor in scene_path.parent()?.ancestors() {
        if ancestor.file_name().and_then(|name| name.to_str()) == Some("Assets") {
            return GuidIndex::build(ancestor).ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_render_tilemap_tile_linearises_the_sprite_colour()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!(
            "unitas_runtime_tilemap_tile_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let texture_path = dir.join("Tile.tga");
        let mut tga = vec![0u8; 21];
        tga[2] = 2;
        tga[12..14].copy_from_slice(&1u16.to_le_bytes());
        tga[14..16].copy_from_slice(&1u16.to_le_bytes());
        tga[16] = 24;
        tga[17] = 0x20;
        tga[18..21].copy_from_slice(&[200, 90, 40]);
        std::fs::write(&texture_path, tga)?;
        std::fs::write(
            dir.join("Tile.tga.meta"),
            "fileFormatVersion: 2\nguid: dddddddddddddddddddddddddddddddd\nTextureImporter:\n  sRGBTexture: 1\n",
        )?;

        let mut runtime = Runtime::new()?;
        let handle = runtime.create_render_tilemap(None);
        assert!(
            runtime.set_render_tilemap_tile(handle, [0, 0, 0], 1, &texture_path),
            "the runtime tile must accept the sprite"
        );
        let texture = runtime
            .render
            .tilemaps
            .get(&handle)
            .and_then(|tilemap| tilemap.palette.first())
            .and_then(|entry| entry.tile.as_ref())
            .map(|tile| Arc::clone(&tile.texture))
            .ok_or_else(|| std::io::Error::other("the runtime tile must own a texture"))?;
        assert_eq!(texture.pixels[0], [5, 26, 147]);

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
