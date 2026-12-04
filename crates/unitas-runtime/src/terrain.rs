use std::collections::BTreeMap;

use unitas_core::EntityId;
use unitas_physics::World;
use unitas_physics::terrain::{
    LargeWorldImpact, Terrain, TerrainBody, TerrainData, TerrainInstancedDrawData, TerrainRayHit,
    TerrainWindReport, WindZone, heightfield_collider,
};
use unitas_physics::{BodyDesc, BodyRole, CollisionDetectionMode3D};

pub const DEFAULT_TERRAIN_RESOLUTION: usize = 33;
pub const DEFAULT_TERRAIN_SIZE: [f64; 3] = [1000.0, 600.0, 1000.0];
const TERRAIN_COLLIDER_ENTITY_BIT: u64 = 0x8000_0000_0000_0000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerrainRuntimeError {
    DuplicateTerrain(EntityId),
    UnknownTerrain(EntityId),
}

impl std::fmt::Display for TerrainRuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateTerrain(entity) => {
                write!(formatter, "terrain entity {entity} is already registered")
            }
            Self::UnknownTerrain(entity) => {
                write!(formatter, "terrain entity {entity} is not registered")
            }
        }
    }
}

impl std::error::Error for TerrainRuntimeError {}

#[derive(Clone, Debug, PartialEq)]
pub struct TerrainHeightMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainRenderStats {
    pub entity: EntityId,
    pub resolution: usize,
    pub size: [f64; 3],
    pub revision: u64,
    pub vertices: usize,
    pub indices: usize,
    pub rendered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainRenderHandles {
    pub renderer: u64,
    pub mesh: u64,
    pub material: u64,
}

#[derive(Clone, Debug, Default)]
pub struct TerrainWorld {
    terrains: BTreeMap<EntityId, Terrain>,
    colliders: BTreeMap<EntityId, EntityId>,
    tree_colliders: BTreeMap<EntityId, Vec<EntityId>>,
    applied_revisions: BTreeMap<EntityId, u64>,
    applied_render_revisions: BTreeMap<EntityId, u64>,
    render_vertex_counts: BTreeMap<EntityId, usize>,
    render_index_counts: BTreeMap<EntityId, usize>,
    render_handles: BTreeMap<EntityId, TerrainRenderHandles>,
    render_origins: BTreeMap<EntityId, [f64; 3]>,
    wind_zones: BTreeMap<EntityId, WindZone>,
    heightfield_apply_pending: bool,
    heightfield_apply_count: u64,
}

impl TerrainWorld {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_terrain(
        &mut self,
        entity: EntityId,
        data: &TerrainData,
        position: [f64; 3],
    ) -> Result<(), TerrainRuntimeError> {
        if self.terrains.contains_key(&entity) {
            return Err(TerrainRuntimeError::DuplicateTerrain(entity));
        }
        self.terrains
            .insert(entity, Terrain::new(data.clone()).with_position(position));
        self.track_collider(entity);
        Ok(())
    }

    fn track_collider(&mut self, entity: EntityId) {
        self.colliders
            .insert(entity, terrain_collider_entity(entity));
        self.heightfield_apply_pending = true;
    }

    pub fn ensure_terrain(&mut self, entity: EntityId, resolution: usize) -> bool {
        let res = if resolution == 0 {
            DEFAULT_TERRAIN_RESOLUTION
        } else {
            resolution
        };
        if self.terrains.contains_key(&entity) {
            if resolution > 0 {
                return self.set_resolution(entity, res);
            }
            return true;
        }
        let Ok(data) = TerrainData::new(res, DEFAULT_TERRAIN_SIZE) else {
            return false;
        };
        self.terrains.insert(entity, Terrain::new(data));
        self.track_collider(entity);
        true
    }

    pub fn set_terrain_data(
        &mut self,
        entity: EntityId,
        resolution: usize,
        size: [f64; 3],
        position: [f64; 3],
    ) -> bool {
        let Ok(data) = TerrainData::new(resolution, size) else {
            return false;
        };
        self.terrains
            .insert(entity, Terrain::new(data).with_position(position));
        self.track_collider(entity);
        true
    }

    pub fn has_terrain(&self, entity: EntityId) -> bool {
        self.terrains.contains_key(&entity)
    }

    pub fn position(&self, entity: EntityId) -> Option<[f64; 3]> {
        self.terrains.get(&entity).map(Terrain::position)
    }

    pub fn set_position(&mut self, entity: EntityId, position: [f64; 3]) -> bool {
        if !position.iter().all(|c| c.is_finite()) {
            return false;
        }
        let Some(existing) = self.terrains.get(&entity) else {
            return false;
        };
        let updated = existing.clone().with_position(position);
        self.terrains.insert(entity, updated);
        self.heightfield_apply_pending = true;
        true
    }

    pub fn resolution(&self, entity: EntityId) -> Option<[usize; 2]> {
        let terrain = self.terrains.get(&entity)?;
        let res = terrain.data().heightmap_resolution();
        Some([res, res])
    }

    pub fn set_resolution(&mut self, entity: EntityId, resolution: usize) -> bool {
        if resolution == 0 {
            return false;
        }
        let Some(existing) = self.terrains.get(&entity) else {
            return false;
        };
        if existing.data().heightmap_resolution() == resolution {
            return true;
        }
        let size = existing.size();
        let position = existing.position();
        self.set_terrain_data(entity, resolution, size, position)
    }

    pub fn size(&self, entity: EntityId) -> Option<[f64; 3]> {
        self.terrains.get(&entity).map(Terrain::size)
    }

    pub fn set_size(&mut self, entity: EntityId, size: [f64; 3]) -> bool {
        if !size.iter().all(|c| c.is_finite() && *c > 0.0) {
            return false;
        }
        let Some(existing) = self.terrains.get(&entity) else {
            return false;
        };
        let old_size = existing.size();
        let res = existing.data().heightmap_resolution();
        let pos = existing.position();
        let old_heights = existing.data().heights();
        let Ok(new_data) = TerrainData::new(res, size) else {
            return false;
        };
        let scale_y = if old_size[1] > 0.0 {
            size[1] / old_size[1]
        } else {
            1.0
        };
        let mut updates = Vec::with_capacity(old_heights.len());
        for row in 0..res {
            for col in 0..res {
                let idx = row * res + col;
                if let Some(&h) = old_heights.get(idx) {
                    updates.push(([col, row], h * scale_y));
                }
            }
        }
        new_data.set_heights(&updates);
        self.terrains
            .insert(entity, Terrain::new(new_data).with_position(pos));
        self.track_collider(entity);
        true
    }

    pub fn set_resolution_and_size(
        &mut self,
        entity: EntityId,
        resolution: usize,
        size: [f64; 3],
    ) -> bool {
        let pos = self.position(entity).unwrap_or([0.0; 3]);
        self.set_terrain_data(entity, resolution, size, pos)
    }

    pub fn get_heights(
        &self,
        entity: EntityId,
        x_base: usize,
        y_base: usize,
        width: usize,
        height: usize,
    ) -> Option<Vec<f32>> {
        let terrain = self.terrains.get(&entity)?;
        let res = terrain.data().heightmap_resolution();
        if x_base.checked_add(width)? > res || y_base.checked_add(height)? > res {
            return None;
        }
        let max_y = terrain.size()[1];
        let inv_y = if max_y > 0.0 { 1.0 / max_y } else { 0.0 };
        let mut out = Vec::with_capacity(width * height);
        for row in 0..height {
            for col in 0..width {
                let world_h = terrain.data().height_at(x_base + col, y_base + row);
                out.push((world_h * inv_y) as f32);
            }
        }
        Some(out)
    }

    pub fn set_heights_block(
        &self,
        entity: EntityId,
        x_base: usize,
        y_base: usize,
        width: usize,
        height: usize,
        heights_normalized: &[f32],
    ) -> bool {
        let Some(terrain) = self.terrains.get(&entity) else {
            return false;
        };
        let res = terrain.data().heightmap_resolution();
        let Some(end_x) = x_base.checked_add(width) else {
            return false;
        };
        let Some(end_y) = y_base.checked_add(height) else {
            return false;
        };
        if end_x > res || end_y > res || heights_normalized.len() < width * height {
            return false;
        }
        let max_y = terrain.size()[1];
        let mut updates = Vec::with_capacity(width * height);
        for row in 0..height {
            for col in 0..width {
                let sample = f64::from(heights_normalized[row * width + col]);
                if !sample.is_finite() {
                    return false;
                }
                updates.push(([x_base + col, y_base + row], sample.clamp(0.0, 1.0) * max_y));
            }
        }
        terrain.data().set_heights(&updates);
        true
    }

    pub fn sample_height(&self, entity: EntityId, world_position: [f64; 3]) -> Option<f64> {
        let terrain = self.terrains.get(&entity)?;
        let size = terrain.size();
        let pos = terrain.position();
        let half_x = size[0] * 0.5;
        let half_z = size[2] * 0.5;
        let clamped = [
            world_position[0].clamp(pos[0] - half_x, pos[0] + half_x),
            world_position[1],
            world_position[2].clamp(pos[2] - half_z, pos[2] + half_z),
        ];
        terrain.height_at(clamped).map(|world_y| world_y - pos[1])
    }

    pub fn remove_terrain(&mut self, entity: EntityId) -> Option<Terrain> {
        self.colliders.remove(&entity);
        self.tree_colliders.remove(&entity);
        self.applied_revisions.remove(&entity);
        self.clear_render_bookkeeping(entity);
        self.render_handles.remove(&entity);
        self.render_origins.remove(&entity);
        self.terrains.remove(&entity)
    }

    /// Drops the bookkeeping of the rendered mesh, so a released renderer
    /// leaves no vertex, index or revision claim behind.
    pub fn clear_render_bookkeeping(&mut self, entity: EntityId) {
        self.applied_render_revisions.remove(&entity);
        self.render_vertex_counts.remove(&entity);
        self.render_index_counts.remove(&entity);
    }

    /// The world origin of the entity that owns the terrain. The heightmap
    /// mesh is authored in world space, so this origin is what turns it into
    /// the entity local mesh the entity transform then places.
    pub fn set_render_origin(&mut self, entity: EntityId, origin: [f64; 3]) {
        self.render_origins.insert(entity, origin);
    }

    pub fn render_origin(&self, entity: EntityId) -> [f64; 3] {
        self.render_origins
            .get(&entity)
            .copied()
            .unwrap_or([0.0; 3])
    }

    pub fn terrain(&self, entity: EntityId) -> Option<&Terrain> {
        self.terrains.get(&entity)
    }

    pub fn terrain_mut(&mut self, entity: EntityId) -> Option<&mut Terrain> {
        self.terrains.get_mut(&entity)
    }

    pub fn set_heights(
        &self,
        entity: EntityId,
        updates: &[([usize; 2], f64)],
    ) -> Result<(), TerrainRuntimeError> {
        let terrain = self
            .terrains
            .get(&entity)
            .ok_or(TerrainRuntimeError::UnknownTerrain(entity))?;
        terrain.data().set_heights(updates);
        Ok(())
    }

    pub fn height_at(&self, entity: EntityId, world_position: [f64; 3]) -> Option<f64> {
        self.terrain(entity)?.height_at(world_position)
    }

    pub fn normal_at(&self, entity: EntityId, world_position: [f64; 3]) -> Option<[f64; 3]> {
        self.terrain(entity)?.normal_at(world_position)
    }

    pub fn is_hole(&self, entity: EntityId, world_position: [f64; 3]) -> bool {
        self.terrain(entity)
            .is_some_and(|terrain| terrain.is_hole(world_position))
    }

    pub fn raycast(
        &self,
        entity: EntityId,
        origin: [f64; 3],
        direction: [f64; 3],
        max_distance: f64,
    ) -> Option<TerrainRayHit> {
        self.terrain(entity)?
            .raycast(origin, direction, max_distance)
    }

    pub fn register_wind_zone(&mut self, entity: EntityId, wind_zone: WindZone) {
        self.wind_zones.insert(entity, wind_zone);
    }

    pub fn wind_zone(&self, entity: EntityId) -> Option<&WindZone> {
        self.wind_zones.get(&entity)
    }

    pub fn evaluate_wind(
        &self,
        terrain_entity: EntityId,
        wind_entity: EntityId,
        time_seconds: f64,
    ) -> Result<TerrainWindReport, TerrainRuntimeError> {
        let terrain = self
            .terrains
            .get(&terrain_entity)
            .ok_or(TerrainRuntimeError::UnknownTerrain(terrain_entity))?;
        let zone = self
            .wind_zones
            .get(&wind_entity)
            .copied()
            .unwrap_or_else(|| WindZone::directional([1.0, 0.0, 0.0], 0.0, 0.0));
        Ok(terrain.evaluate_wind(&zone, time_seconds))
    }

    pub fn instanced_draw_data(
        &self,
        terrain_entity: EntityId,
    ) -> Result<TerrainInstancedDrawData, TerrainRuntimeError> {
        let terrain = self
            .terrains
            .get(&terrain_entity)
            .ok_or(TerrainRuntimeError::UnknownTerrain(terrain_entity))?;
        Ok(terrain.instanced_draw_data())
    }

    pub fn register_heightfield(
        &mut self,
        terrain_entity: EntityId,
        _body: TerrainBody,
    ) -> Result<(), TerrainRuntimeError> {
        if !self.terrains.contains_key(&terrain_entity) {
            return Err(TerrainRuntimeError::UnknownTerrain(terrain_entity));
        }
        self.track_collider(terrain_entity);
        Ok(())
    }

    pub fn needs_heightfield_apply(&self) -> bool {
        if self.colliders.is_empty() {
            return false;
        }
        if self.heightfield_apply_pending || self.heightfield_apply_count == 0 {
            return true;
        }
        self.colliders.keys().any(|entity| {
            let Some(terrain) = self.terrains.get(entity) else {
                return false;
            };
            self.applied_revisions.get(entity) != Some(&terrain.data().revision())
        })
    }

    pub fn mark_heightfields_dirty(&mut self) {
        self.heightfield_apply_pending = true;
    }

    pub fn apply_count(&self) -> u64 {
        self.heightfield_apply_count
    }

    pub fn tree_collider_count(&self, entity: EntityId) -> usize {
        self.tree_colliders.get(&entity).map_or(0, Vec::len)
    }

    pub fn apply_heightfields(&mut self, world: &mut World) {
        self.heightfield_apply_count += 1;
        self.heightfield_apply_pending = false;
        let entities: Vec<EntityId> = self.colliders.keys().copied().collect();
        for entity in entities {
            let Some(terrain) = self.terrains.get(&entity) else {
                continue;
            };
            let revision = terrain.data().revision();
            let collider_entity = self.colliders[&entity];
            if !terrain.collider_enabled() {
                world.remove_body(collider_entity);
                if let Some(prev_trees) = self.tree_colliders.remove(&entity) {
                    for tree_entity in prev_trees {
                        world.remove_body(tree_entity);
                    }
                }
                self.applied_revisions.insert(entity, revision);
                continue;
            }
            if self.applied_revisions.get(&entity) == Some(&revision)
                && world.position(collider_entity).is_some()
            {
                continue;
            }
            let Some(shape) = heightfield_collider(terrain) else {
                continue;
            };
            world.remove_body(collider_entity);
            if let Some(prev_trees) = self.tree_colliders.remove(&entity) {
                for tree_entity in prev_trees {
                    world.remove_body(tree_entity);
                }
            }
            let desc = BodyDesc {
                position: terrain.position(),
                rotation: [0.0, 0.0, 0.0, 1.0],
                mass: 0.0,
                velocity: [0.0; 3],
                use_gravity: false,
                is_trigger: false,
                collider_shape: shape,
                layer: 1,
                role: BodyRole::Static,
                friction: 0.6,
                restitution: 0.0,
                collision_detection_mode: CollisionDetectionMode3D::Discrete,
            };
            if world.add_body(collider_entity, desc).is_err() {
                continue;
            }
            let capsules = terrain.tree_collider_capsules();
            if !capsules.is_empty() {
                let mut tree_entities = Vec::with_capacity(capsules.len());
                for (idx, capsule) in capsules.into_iter().enumerate() {
                    let tree_entity = terrain_tree_collider_entity(entity, idx);
                    let tree_desc = BodyDesc {
                        position: capsule.world_position,
                        rotation: [0.0, 0.0, 0.0, 1.0],
                        mass: 0.0,
                        velocity: [0.0; 3],
                        use_gravity: false,
                        is_trigger: false,
                        collider_shape: unitas_physics::ColliderShape::Primitive(
                            unitas_physics::Shape::Capsule {
                                radius: capsule.radius,
                                height: capsule.height,
                                direction: 1,
                            },
                        ),
                        layer: 1,
                        role: BodyRole::Static,
                        friction: 0.6,
                        restitution: 0.0,
                        collision_detection_mode: CollisionDetectionMode3D::Discrete,
                    };
                    if world.add_body(tree_entity, tree_desc).is_ok() {
                        tree_entities.push(tree_entity);
                    }
                }
                self.tree_colliders.insert(entity, tree_entities);
            }
            self.applied_revisions.insert(entity, revision);
        }
    }

    pub fn needs_render_mesh_apply(&self) -> bool {
        if self.terrains.is_empty() {
            return false;
        }
        self.terrains.iter().any(|(entity, terrain)| {
            self.applied_render_revisions.get(entity) != Some(&terrain.data().revision())
        })
    }

    pub fn apply_terrain_render_meshes(
        &mut self,
        mut upload: impl FnMut(EntityId, TerrainHeightMesh),
    ) {
        let entities: Vec<EntityId> = self.terrains.keys().copied().collect();
        for entity in entities {
            let Some(terrain) = self.terrains.get(&entity) else {
                continue;
            };
            let revision = terrain.data().revision();
            if self.applied_render_revisions.get(&entity) == Some(&revision) {
                continue;
            }
            let mesh = build_terrain_height_mesh(terrain);
            let vertices = mesh.positions.len();
            let indices = mesh.indices.len();
            upload(entity, mesh);
            self.applied_render_revisions.insert(entity, revision);
            self.render_vertex_counts.insert(entity, vertices);
            self.render_index_counts.insert(entity, indices);
        }
    }

    pub fn render_stats(&self, entity: EntityId) -> Option<TerrainRenderStats> {
        let terrain = self.terrains.get(&entity)?;
        let resolution = terrain.data().heightmap_resolution();
        let vertices = self.render_vertex_counts.get(&entity).copied().unwrap_or(0);
        let indices = self.render_index_counts.get(&entity).copied().unwrap_or(0);
        let rendered = self.applied_render_revisions.contains_key(&entity) && vertices > 0;
        Some(TerrainRenderStats {
            entity,
            resolution,
            size: terrain.size(),
            revision: terrain.data().revision(),
            vertices,
            indices,
            rendered,
        })
    }

    pub fn render_handles(&self, entity: EntityId) -> Option<TerrainRenderHandles> {
        self.render_handles.get(&entity).copied()
    }

    pub fn set_render_handles(&mut self, entity: EntityId, handles: TerrainRenderHandles) {
        self.render_handles.insert(entity, handles);
    }

    pub fn take_render_handles(&mut self, entity: EntityId) -> Option<TerrainRenderHandles> {
        self.render_handles.remove(&entity)
    }

    pub fn terrain_entities(&self) -> Vec<EntityId> {
        self.terrains.keys().copied().collect()
    }
}

pub fn build_terrain_height_mesh(terrain: &Terrain) -> TerrainHeightMesh {
    let data = terrain.data();
    let resolution = data.heightmap_resolution();
    let size = data.size();
    let position = terrain.position();
    let heights = data.heights();
    let holes = data.holes();
    let last = resolution.saturating_sub(1).max(1) as f64;
    let step_x = if resolution > 1 { size[0] / last } else { 0.0 };
    let step_z = if resolution > 1 { size[2] / last } else { 0.0 };
    let origin_x = position[0] - size[0] * 0.5;
    let origin_z = position[2] - size[2] * 0.5;
    let mut positions = Vec::with_capacity(resolution * resolution);
    let mut normals = Vec::with_capacity(resolution * resolution);
    let mut uvs = Vec::with_capacity(resolution * resolution);
    for row in 0..resolution {
        for col in 0..resolution {
            let index = row * resolution + col;
            let height = heights.get(index).copied().unwrap_or(0.0);
            let x = origin_x + col as f64 * step_x;
            let z = origin_z + row as f64 * step_z;
            let y = position[1] + height;
            positions.push([x as f32, y as f32, z as f32]);
            let left = if col > 0 { heights[index - 1] } else { height };
            let right = if col + 1 < resolution {
                heights[index + 1]
            } else {
                height
            };
            let down = if row > 0 {
                heights[index - resolution]
            } else {
                height
            };
            let up = if row + 1 < resolution {
                heights[index + resolution]
            } else {
                height
            };
            let span_x = if col > 0 && col + 1 < resolution {
                step_x * 2.0
            } else if resolution > 1 {
                step_x
            } else {
                1.0
            };
            let span_z = if row > 0 && row + 1 < resolution {
                step_z * 2.0
            } else if resolution > 1 {
                step_z
            } else {
                1.0
            };
            let slope_x = (right - left) / span_x;
            let slope_z = (up - down) / span_z;
            let length = (slope_x * slope_x + 1.0 + slope_z * slope_z).sqrt();
            normals.push([
                (-slope_x / length) as f32,
                (1.0 / length) as f32,
                (-slope_z / length) as f32,
            ]);
            let u = if resolution > 1 {
                col as f32 / last as f32
            } else {
                0.0
            };
            let v = if resolution > 1 {
                row as f32 / last as f32
            } else {
                0.0
            };
            uvs.push([u, v]);
        }
    }
    let mut indices = Vec::new();
    if resolution >= 2 {
        for row in 0..(resolution - 1) {
            for col in 0..(resolution - 1) {
                let hole_index = row * resolution + col;
                if holes.get(hole_index).copied().unwrap_or(false) {
                    continue;
                }
                let i0 = (row * resolution + col) as u32;
                let i1 = i0 + 1;
                let i2 = i0 + resolution as u32;
                let i3 = i2 + 1;
                indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }
    }
    TerrainHeightMesh {
        positions,
        normals,
        uvs,
        indices,
    }
}

fn terrain_collider_entity(terrain_entity: EntityId) -> EntityId {
    EntityId::new(terrain_entity.as_u64() | TERRAIN_COLLIDER_ENTITY_BIT)
}

fn terrain_tree_collider_entity(terrain_entity: EntityId, index: usize) -> EntityId {
    let base = terrain_entity.as_u64() | TERRAIN_COLLIDER_ENTITY_BIT;
    EntityId::new(base.wrapping_add((index as u64 + 1) << 32))
}

pub fn far_position_impact(position: [f64; 3]) -> LargeWorldImpact {
    LargeWorldImpact::for_position(position)
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use unitas_core::EntityId;
    use unitas_physics::terrain::TerrainData;

    use super::{
        DEFAULT_TERRAIN_RESOLUTION, DEFAULT_TERRAIN_SIZE, TerrainWorld, build_terrain_height_mesh,
    };

    #[test]
    fn ensure_terrain_get_set_heights_block_and_sample_height_round_trip() {
        let mut world = TerrainWorld::new();
        let entity = EntityId::new(42);
        assert!(world.ensure_terrain(entity, 0));
        assert!(world.has_terrain(entity));
        assert_eq!(
            world.resolution(entity),
            Some([DEFAULT_TERRAIN_RESOLUTION, DEFAULT_TERRAIN_RESOLUTION])
        );
        assert_eq!(world.size(entity), Some(DEFAULT_TERRAIN_SIZE));

        assert!(world.set_resolution(entity, 3));
        assert_eq!(world.resolution(entity), Some([3, 3]));
        assert!(world.set_size(entity, [30.0, 40.0, 30.0]));
        assert_eq!(world.size(entity), Some([30.0, 40.0, 30.0]));
        assert!(world.set_position(entity, [15.0, 0.0, 15.0]));
        assert_eq!(world.position(entity), Some([15.0, 0.0, 15.0]));

        let heights = [0.25f32, 0.25, 0.25, 0.50, 0.50, 0.50, 0.75, 0.75, 0.75];
        assert!(world.set_heights_block(entity, 0, 0, 3, 3, &heights));
        let fetched = world.get_heights(entity, 0, 0, 3, 3).unwrap_or_default();
        assert_eq!(fetched.len(), 9);
        assert!((fetched[0] - 0.25).abs() < 1e-5);
        assert!((fetched[4] - 0.50).abs() < 1e-5);
        assert!((fetched[8] - 0.75).abs() < 1e-5);

        let sampled = world
            .sample_height(entity, [15.0, 0.0, 15.0])
            .unwrap_or(-1.0);
        assert!((sampled - 20.0).abs() < 1e-5);
    }

    fn flat_terrain(
        resolution: usize,
        size: [f64; 3],
        height: f64,
        position: [f64; 3],
    ) -> Result<unitas_physics::terrain::Terrain, Box<dyn Error>> {
        let data = TerrainData::new(resolution, size)?;
        let mut updates = Vec::new();
        for row in 0..resolution {
            for col in 0..resolution {
                updates.push(([col, row], height));
            }
        }
        data.set_heights(&updates);
        Ok(unitas_physics::terrain::Terrain::new(data).with_position(position))
    }

    #[test]
    fn height_mesh_has_resolution_squared_vertices_for_res_3() -> Result<(), Box<dyn Error>> {
        let terrain = flat_terrain(3, [30.0, 40.0, 30.0], 5.0, [15.0, 0.0, 15.0])?;
        let mesh = build_terrain_height_mesh(&terrain);
        assert_eq!(mesh.positions.len(), 9);
        assert_eq!(mesh.normals.len(), 9);
        assert_eq!(mesh.uvs.len(), 9);
        assert_eq!(mesh.indices.len(), 24);
        Ok(())
    }

    #[test]
    fn height_mesh_first_vertex_is_min_corner_for_res_3() -> Result<(), Box<dyn Error>> {
        let terrain = flat_terrain(3, [30.0, 40.0, 30.0], 5.0, [15.0, 0.0, 15.0])?;
        let mesh = build_terrain_height_mesh(&terrain);
        let first = mesh.positions[0];
        assert!((first[0] - 0.0).abs() < 1e-5);
        assert!((first[1] - 5.0).abs() < 1e-5);
        assert!((first[2] - 0.0).abs() < 1e-5);
        Ok(())
    }

    #[test]
    fn height_mesh_normals_point_up_on_flat_ground() -> Result<(), Box<dyn Error>> {
        let terrain = flat_terrain(3, [30.0, 10.0, 30.0], 2.0, [0.0, 0.0, 0.0])?;
        let mesh = build_terrain_height_mesh(&terrain);
        for normal in &mesh.normals {
            assert!((normal[0] - 0.0).abs() < 1e-5);
            assert!((normal[1] - 1.0).abs() < 1e-5);
            assert!((normal[2] - 0.0).abs() < 1e-5);
        }
        Ok(())
    }

    #[test]
    fn height_mesh_drops_hole_quad() -> Result<(), Box<dyn Error>> {
        let terrain = flat_terrain(3, [30.0, 10.0, 30.0], 2.0, [0.0, 0.0, 0.0])?;
        terrain.data().set_hole(0, 0, true);
        let mesh = build_terrain_height_mesh(&terrain);
        assert_eq!(mesh.positions.len(), 9);
        assert_eq!(mesh.indices.len(), 18);
        Ok(())
    }

    #[test]
    fn render_mesh_apply_is_gated_by_revision() -> Result<(), Box<dyn Error>> {
        let mut world = TerrainWorld::new();
        let entity = EntityId::new(7);
        let data = TerrainData::new(3, [30.0, 10.0, 30.0])?;
        world.register_terrain(entity, &data, [0.0, 0.0, 0.0])?;
        let mut uploads = 0_u32;
        world.apply_terrain_render_meshes(|_, _| {
            uploads += 1;
        });
        assert_eq!(uploads, 1);
        assert!(!world.needs_render_mesh_apply());
        world.apply_terrain_render_meshes(|_, _| {
            uploads += 1;
        });
        assert_eq!(uploads, 1);
        world.set_heights(entity, &[([1, 1], 4.0)])?;
        assert!(world.needs_render_mesh_apply());
        world.apply_terrain_render_meshes(|_, _| {
            uploads += 1;
        });
        assert_eq!(uploads, 2);
        let stats = world.render_stats(entity).ok_or("stats")?;
        assert_eq!(stats.entity, entity);
        assert_eq!(stats.resolution, 3);
        assert_eq!(stats.size, [30.0, 10.0, 30.0]);
        assert_eq!(stats.vertices, 9);
        assert_eq!(stats.indices, 24);
        assert!(stats.rendered);
        assert_eq!(stats.revision, data.revision());
        Ok(())
    }
}
