use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use unitas_animation::CurveBindingTarget;
use unitas_animation::curve::AssetReference;
use unitas_asset::meta::GuidIndex;
use unitas_asset::scene::SpriteDrawMode;
use unitas_core::{EntityId, Transform};
use unitas_render::image::{Image, Rgba8};

use crate::animation::is_sprite_renderer_sprite_binding;

use super::{
    EffectiveSorting, RenderSortingGroup, RenderSprite, Runtime, SPRITE_PIXELS_PER_UNIT,
    SpritePlacement, SpriteSlices, load_texture_image, sprite_border_from_meta, sprite_model,
    sprite_part_model,
};

impl Runtime {
    pub fn sprite_instances(&self) -> Vec<unitas_render::Sprite> {
        self.render.sprite_rebuilds.fetch_add(1, Ordering::Relaxed);
        let mut draws: Vec<unitas_render::sprite::SpriteDraw> = Vec::new();
        let mut group_children: HashMap<u64, u32> = HashMap::new();
        for index in 0..self.render.sprites.len() {
            draws.extend(self.sprite_draws_of(index, &mut group_children));
        }
        unitas_render::sort_sprites(&mut draws);
        draws.into_iter().map(|draw| draw.sprite).collect()
    }

    /// The entities the sprite renderers draw, in the order the sprite
    /// instances are built.
    pub(crate) fn sprite_entities(&self) -> Vec<EntityId> {
        self.render
            .sprites
            .iter()
            .map(|sprite| sprite.entity)
            .collect()
    }

    /// The instances one source sprite draws.
    fn sprite_draws_of(
        &self,
        index: usize,
        group_children: &mut HashMap<u64, u32>,
    ) -> Vec<unitas_render::sprite::SpriteDraw> {
        let mut draws = Vec::new();
        let mut adjusted = self.render.sprites[index].clone();
        if !adjusted.enabled {
            return draws;
        }
        let sorting = self.effective_sprite_sorting(
            adjusted.entity,
            adjusted.sorting_layer,
            adjusted.sorting_order,
        );
        adjusted.sorting_layer = sorting.layer;
        adjusted.sorting_order = sorting.order;
        let placement = match sorting.group {
            Some(entity) => {
                let count = group_children.entry(entity.as_u64()).or_insert(0);
                let child = *count;
                *count += 1;
                SpritePlacement {
                    group: entity.as_u64(),
                    child,
                }
            }
            None => SpritePlacement { group: 0, child: 0 },
        };
        let Some(texture) = self.effective_sprite_texture(&adjusted) else {
            return draws;
        };
        let Some(transform) = self.presentation_transform(adjusted.entity) else {
            return draws;
        };
        if adjusted.world_size.is_none() {
            adjusted.size = [
                texture.width as f32 / SPRITE_PIXELS_PER_UNIT,
                texture.height as f32 / SPRITE_PIXELS_PER_UNIT,
            ];
        }
        if adjusted.draw_mode == SpriteDrawMode::Simple {
            draws.push(unitas_render::sprite::SpriteDraw {
                sprite: unitas_render::Sprite {
                    texture,
                    model: sprite_model(&transform, &adjusted),
                    color: adjusted.color,
                    sorting_layer: adjusted.sorting_layer,
                    sorting_order: adjusted.sorting_order,
                },
                group: placement.group,
                child: placement.child,
            });
            return draws;
        }
        self.append_sliced_sprite_instances(
            index, &texture, &transform, &adjusted, placement, &mut draws,
        );
        draws
    }

    fn append_sliced_sprite_instances(
        &self,
        index: usize,
        texture: &Arc<Image>,
        transform: &Transform,
        adjusted: &RenderSprite,
        placement: SpritePlacement,
        draws: &mut Vec<unitas_render::sprite::SpriteDraw>,
    ) {
        let source_size = [texture.width as f32, texture.height as f32];
        let target_size = [
            source_size[0] * transform.scale[0].abs(),
            source_size[1] * transform.scale[1].abs(),
        ];
        let parts = match adjusted.draw_mode {
            SpriteDrawMode::Tiled => unitas_render::sprite::tiled_parts(source_size, target_size),
            _ => unitas_render::sprite::nine_slice_parts(adjusted.border, source_size, target_size),
        };
        let textures = self.sprite_part_textures(index, texture, adjusted.draw_mode, &parts);
        for (part, part_texture) in parts.iter().zip(textures.iter()) {
            draws.push(unitas_render::sprite::SpriteDraw {
                sprite: unitas_render::Sprite {
                    texture: Arc::clone(part_texture),
                    model: sprite_part_model(transform, adjusted, target_size, part),
                    color: adjusted.color,
                    sorting_layer: adjusted.sorting_layer,
                    sorting_order: adjusted.sorting_order,
                },
                group: placement.group,
                child: placement.child,
            });
        }
    }

    fn sprite_part_textures(
        &self,
        index: usize,
        texture: &Arc<Image>,
        mode: SpriteDrawMode,
        parts: &[unitas_render::sprite::SpritePart],
    ) -> Vec<Arc<Image>> {
        if let Some(slices) = self.render.sprites[index].slices.borrow().as_ref()
            && slices.mode == mode
            && slices.parts.len() == parts.len()
            && Arc::ptr_eq(&slices.source, texture)
        {
            return slices.parts.clone();
        }
        let textures: Vec<Arc<Image>> = parts
            .iter()
            .map(|part| {
                if part.source == [0, 0, texture.width, texture.height] {
                    Arc::clone(texture)
                } else {
                    Arc::new(unitas_render::sprite::crop_texture(texture, part.source))
                }
            })
            .collect();
        *self.render.sprites[index].slices.borrow_mut() = Some(SpriteSlices {
            source: Arc::clone(texture),
            mode,
            parts: textures.clone(),
        });
        textures
    }

    fn runtime_sprite_index(&self, entity: EntityId) -> Option<usize> {
        self.render
            .sprites
            .iter()
            .position(|sprite| sprite.entity == entity)
    }

    pub fn create_runtime_sprite(&mut self, entity: EntityId, texture_path: Option<&Path>) -> bool {
        if entity.as_u64() == 0 {
            return false;
        }
        if let Some(path) = texture_path {
            self.register_sprite_asset_root(path);
        }
        let texture = self.load_cached_sprite_texture(texture_path);
        if let (Some(path), Some(tex)) = (texture_path, &texture) {
            self.render
                .sprite_texture_cache
                .insert(path.to_path_buf(), Arc::clone(tex));
        }
        if texture.is_none()
            && let Some(path) = texture_path
        {
            self.push_runtime_diagnostic(
                entity,
                format!(
                    "SpriteRenderer on entity {} references sprite {} that could not be imported",
                    entity.as_u64(),
                    path.display()
                ),
            );
        }
        let size = texture.as_ref().map_or([0.0, 0.0], |image| {
            [
                image.width as f32 / SPRITE_PIXELS_PER_UNIT,
                image.height as f32 / SPRITE_PIXELS_PER_UNIT,
            ]
        });
        let border = sprite_border_from_meta(texture_path);
        self.upsert_runtime_sprite_entry(entity, texture, size, border);
        true
    }

    /// Sets the sprite texture of an entity from raw RGBA pixels, the
    /// fallback a video frame draws with when no material target owns it.
    pub fn set_runtime_sprite_pixels(
        &mut self,
        entity: EntityId,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> bool {
        if entity.as_u64() == 0 || rgba.len() < (width as usize) * (height as usize) * 4 {
            return false;
        }
        let image = Image::from_rgba8(Rgba8 {
            width,
            height,
            pixels: rgba,
        });
        let size = [
            image.width as f32 / SPRITE_PIXELS_PER_UNIT,
            image.height as f32 / SPRITE_PIXELS_PER_UNIT,
        ];
        self.upsert_runtime_sprite_entry(entity, Some(Arc::new(image)), size, [0.0; 4]);
        true
    }

    fn upsert_runtime_sprite_entry(
        &mut self,
        entity: EntityId,
        texture: Option<Arc<Image>>,
        size: [f32; 2],
        border: [f32; 4],
    ) {
        match self.runtime_sprite_index(entity) {
            Some(index) => {
                let sprite = &mut self.render.sprites[index];
                sprite.texture = texture;
                sprite.size = size;
                sprite.border = border;
                *sprite.slices.borrow_mut() = None;
                self.render.bump_sprite_generation();
            }
            None => {
                self.render.sprites.push(RenderSprite {
                    entity,
                    texture,
                    color: [1.0, 1.0, 1.0, 1.0],
                    sorting_layer: 0,
                    sorting_order: 0,
                    size,
                    flip_x: false,
                    flip_y: false,
                    enabled: true,
                    draw_mode: SpriteDrawMode::Simple,
                    border,
                    local_offset: [0.0, 0.0],
                    world_size: None,
                    slices: RefCell::new(None),
                });
                self.render.bump_sprite_generation();
            }
        }
    }

    pub fn set_runtime_sprite_color(&mut self, entity: EntityId, color: [f32; 4]) -> bool {
        let Some(index) = self.runtime_sprite_index(entity) else {
            return false;
        };
        self.render.sprites[index].color = color;
        self.render.bump_sprite_generation();
        true
    }

    pub fn set_runtime_sprite_sorting(
        &mut self,
        entity: EntityId,
        sorting_layer: i32,
        sorting_order: i32,
    ) -> bool {
        let Some(index) = self.runtime_sprite_index(entity) else {
            return false;
        };
        let sprite = &mut self.render.sprites[index];
        sprite.sorting_layer = sorting_layer;
        sprite.sorting_order = sorting_order;
        self.render.bump_sprite_generation();
        true
    }

    pub fn set_runtime_sprite_flip(
        &mut self,
        entity: EntityId,
        flip_x: bool,
        flip_y: bool,
    ) -> bool {
        let Some(index) = self.runtime_sprite_index(entity) else {
            return false;
        };
        let sprite = &mut self.render.sprites[index];
        sprite.flip_x = flip_x;
        sprite.flip_y = flip_y;
        self.render.bump_sprite_generation();
        true
    }

    pub fn set_runtime_sprite_enabled(&mut self, entity: EntityId, enabled: bool) -> bool {
        let Some(index) = self.runtime_sprite_index(entity) else {
            return false;
        };
        self.render.sprites[index].enabled = enabled;
        self.render.bump_sprite_generation();
        true
    }

    pub fn runtime_sorting_group_state(&self, entity: EntityId) -> Option<[i32; 3]> {
        let group = self.render.sorting_groups.get(&entity)?;
        Some([
            group.sorting_layer,
            group.sorting_order,
            i32::from(u8::from(group.enabled)),
        ])
    }

    /// Sets the sorting group on the entity. Renderers on the entity and its
    /// descendants draw at the group's layer and order from the next frame.
    pub fn set_runtime_sorting_group(
        &mut self,
        entity: EntityId,
        sorting_layer: i32,
        sorting_order: i32,
        enabled: bool,
    ) -> bool {
        if entity.as_u64() == 0 {
            return false;
        }
        self.render.sorting_groups.insert(
            entity,
            RenderSortingGroup {
                sorting_layer,
                sorting_order,
                enabled,
            },
        );
        self.render.bump_sprite_generation();
        true
    }

    pub fn clear_runtime_sorting_group(&mut self, entity: EntityId) -> bool {
        if entity.as_u64() == 0 {
            return false;
        }
        let removed = self.render.sorting_groups.remove(&entity).is_some();
        if removed {
            self.render.bump_sprite_generation();
        }
        removed
    }

    /// The sorting key a sprite draws with: the nearest enabled sorting group
    /// on the sprite's own entity or an ancestor overrides the sprite's own
    /// layer and order.
    fn effective_sprite_sorting(
        &self,
        entity: EntityId,
        layer: i32,
        order: i32,
    ) -> EffectiveSorting {
        let Some(group) = self.nearest_sorting_group(entity) else {
            return EffectiveSorting {
                layer,
                order,
                group: None,
            };
        };
        let state = &self.render.sorting_groups[&group];
        EffectiveSorting {
            layer: state.sorting_layer,
            order: state.sorting_order,
            group: Some(group),
        }
    }

    /// The nearest enabled sorting group on the sprite's own entity or on one
    /// of its ancestors.
    fn nearest_sorting_group(&self, entity: EntityId) -> Option<EntityId> {
        if self.render.sorting_groups.is_empty() {
            return None;
        }
        let mut current = Some(entity);
        while let Some(id) = current {
            if let Some(group) = self.render.sorting_groups.get(&id)
                && group.enabled
            {
                return Some(id);
            }
            current = self.scenes.iter().find_map(|scene| scene.graph.parent(id));
        }
        None
    }

    pub fn set_runtime_sprite_draw_mode(&mut self, entity: EntityId, mode: SpriteDrawMode) -> bool {
        if entity.as_u64() == 0 {
            return false;
        }
        if let Some(index) = self.runtime_sprite_index(entity) {
            self.render.sprites[index].draw_mode = mode;
            *self.render.sprites[index].slices.borrow_mut() = None;
            self.render.bump_sprite_generation();
        }
        true
    }

    pub fn runtime_sprite_state(&self, entity: EntityId) -> Option<[f32; 12]> {
        let sprite = self
            .render
            .sprites
            .iter()
            .find(|sprite| sprite.entity == entity)?;
        let texture = self.effective_sprite_texture(sprite);
        let size = match texture.as_ref() {
            Some(image) => [
                image.width as f32 / SPRITE_PIXELS_PER_UNIT,
                image.height as f32 / SPRITE_PIXELS_PER_UNIT,
            ],
            None => sprite.size,
        };
        Some([
            sprite.color[0],
            sprite.color[1],
            sprite.color[2],
            sprite.color[3],
            sprite.sorting_layer as f32,
            sprite.sorting_order as f32,
            f32::from(u8::from(sprite.flip_x)),
            f32::from(u8::from(sprite.flip_y)),
            f32::from(u8::from(sprite.enabled)),
            f32::from(u8::from(texture.is_some())),
            size[0] * SPRITE_PIXELS_PER_UNIT,
            size[1] * SPRITE_PIXELS_PER_UNIT,
        ])
    }

    pub fn register_sprite_asset(&mut self, guid: &str, path: &Path) {
        self.register_sprite_asset_root(path);
        let lower = guid.trim().to_ascii_lowercase();
        self.render
            .sprite_asset_paths
            .insert(lower.clone(), path.to_path_buf());
        self.animation.register_sprite_asset(&lower, path);
        if let Some(image) = load_texture_image(Some(path)).map(Arc::new) {
            self.render
                .sprite_texture_cache
                .insert(path.to_path_buf(), Arc::clone(&image));
            self.animation.register_sprite_texture(&lower, path, image);
        }
    }

    pub(crate) fn register_sprite_asset_root(&mut self, asset_path: &Path) {
        let Some(parent) = asset_path.parent() else {
            return;
        };
        let mut index_root = parent.to_path_buf();
        for ancestor in parent.ancestors() {
            if ancestor.join("ProjectSettings").is_dir() {
                let assets = ancestor.join("Assets");
                index_root = if assets.is_dir() {
                    assets
                } else {
                    ancestor.to_path_buf()
                };
                break;
            }
            if ancestor.file_name().and_then(|n| n.to_str()) == Some("Assets") {
                index_root = ancestor.to_path_buf();
                break;
            }
        }
        if let Ok(index) = GuidIndex::build(&index_root) {
            for (guid, path) in index.iter() {
                let lower = guid.to_ascii_lowercase();
                self.render
                    .sprite_asset_paths
                    .entry(lower.clone())
                    .or_insert_with(|| path.to_path_buf());
                self.animation.register_sprite_asset(&lower, path);
            }
        }
    }

    pub(crate) fn load_cached_sprite_texture(&self, path: Option<&Path>) -> Option<Arc<Image>> {
        let path = path?;
        if let Some(cached) = self.render.sprite_texture_cache.get(path) {
            return Some(Arc::clone(cached));
        }
        load_texture_image(Some(path)).map(Arc::new)
    }

    fn resolve_sprite_reference_texture(&self, reference: AssetReference) -> Option<Arc<Image>> {
        if reference.is_null() {
            return None;
        }
        let guid = reference.guid_hex();
        let path = self.render.sprite_asset_paths.get(&guid)?;
        self.load_cached_sprite_texture(Some(path))
    }

    fn animated_sprite_reference_for(
        &self,
        sprite_entity: EntityId,
    ) -> Option<(EntityId, CurveBindingTarget, AssetReference)> {
        for anim_entity in self.animation.entities() {
            for applied in self.animation.applied_object_references(anim_entity) {
                if !is_sprite_renderer_sprite_binding(&applied.target) {
                    continue;
                }
                let target_entity = if applied.target.object_path.is_empty() {
                    Some(anim_entity)
                } else {
                    self.resolve_animated_child_entity(anim_entity, &applied.target.object_path)
                };
                if target_entity == Some(sprite_entity) {
                    return Some((anim_entity, applied.target.clone(), applied.reference));
                }
            }
        }
        None
    }

    fn resolve_animated_child_entity(&self, root: EntityId, object_path: &str) -> Option<EntityId> {
        for scene in &self.scenes {
            if !scene.graph.contains(root) {
                continue;
            }
            let mut current = root;
            for segment in object_path.split('/') {
                let trimmed = segment.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let mut next = None;
                for child_id in scene.graph.children(current) {
                    if let Some(entity) = scene.graph.entity(*child_id)
                        && entity.name == trimmed
                    {
                        next = Some(*child_id);
                        break;
                    }
                }
                current = next?;
            }
            return (current != root).then_some(current);
        }
        None
    }

    fn effective_sprite_texture(&self, sprite: &RenderSprite) -> Option<Arc<Image>> {
        if let Some((anim_entity, target, reference)) =
            self.animated_sprite_reference_for(sprite.entity)
        {
            if reference.is_null() {
                return None;
            }
            if let Some(Some(texture)) = self.animation.resolved_sprite(anim_entity, &target) {
                return Some(Arc::clone(texture));
            }
            if let Some(texture) = self.resolve_sprite_reference_texture(reference) {
                return Some(texture);
            }
        }
        sprite.texture.clone()
    }

    fn push_runtime_diagnostic(&mut self, entity: EntityId, message: String) {
        let Some(index) = self.active_scene else {
            return;
        };
        let Some(scene) = self.scenes.get_mut(index) else {
            return;
        };
        if scene
            .diagnostics
            .iter()
            .any(|(id, text)| *id == entity && *text == message)
        {
            return;
        }
        scene.diagnostics.push((entity, message));
    }
}
