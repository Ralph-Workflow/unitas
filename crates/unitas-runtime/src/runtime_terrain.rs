use unitas_asset::scene_terrain::TerrainBinding;
use unitas_core::{EntityId, SceneGraph};
use unitas_physics::terrain::TerrainData;
use unitas_render::Vec3;

use super::Runtime;
use crate::terrain::{TerrainHeightMesh, TerrainRenderHandles, TerrainRenderStats};

impl Runtime {
    pub fn register_scene_terrains(
        &mut self,
        bindings: &[TerrainBinding],
        entity_base: u64,
        graph: &SceneGraph,
        diagnostics: &mut Vec<(EntityId, String)>,
    ) -> Vec<EntityId> {
        let mut terrain_entities = Vec::with_capacity(bindings.len());
        for binding in bindings {
            let entity = EntityId::new(entity_base + binding.entity.as_u64());
            for diag in &binding.diagnostics {
                diagnostics.push((entity, diag.clone()));
            }
            let res = binding.terrain_data.heightmap_resolution.max(1);
            let size = binding.terrain_data.size;
            let Ok(data) = TerrainData::new(res, size) else {
                continue;
            };
            let max_y = size[1];
            let mut updates = Vec::with_capacity(binding.terrain_data.heights.len());
            for row in 0..res {
                for col in 0..res {
                    let idx = row * res + col;
                    if let Some(&norm_h) = binding.terrain_data.heights.get(idx) {
                        updates.push(([col, row], norm_h.clamp(0.0, 1.0) * max_y));
                    }
                }
            }
            data.set_heights(&updates);
            let world_origin = graph.world_transform(entity).map_or([0.0; 3], |t| {
                [
                    f64::from(t.translation[0]),
                    f64::from(t.translation[1]),
                    f64::from(t.translation[2]),
                ]
            });
            let center_position = [
                world_origin[0] + size[0] * 0.5,
                world_origin[1],
                world_origin[2] + size[2] * 0.5,
            ];
            self.release_terrain_render_mesh(entity);
            let _ = self.terrain.remove_terrain(entity);
            self.terrain.set_render_origin(entity, world_origin);
            if self
                .terrain
                .register_terrain(entity, &data, center_position)
                .is_ok()
            {
                if !binding.enabled
                    && let Some(terrain) = self.terrain.terrain_mut(entity)
                {
                    *terrain = terrain.clone().with_collider_enabled(false);
                }
                terrain_entities.push(entity);
            }
        }
        if !terrain_entities.is_empty() {
            self.apply_terrain_render_meshes();
        }
        terrain_entities
    }

    pub fn apply_terrain_render_meshes(&mut self) {
        let mut pending = Vec::new();
        self.terrain
            .apply_terrain_render_meshes(|entity, mesh| pending.push((entity, mesh)));
        for (entity, mesh) in pending {
            self.upsert_terrain_render_mesh(entity, mesh);
        }
    }

    pub fn terrain_render_stats(&self, entity: EntityId) -> Option<TerrainRenderStats> {
        let mut stats = self.terrain.render_stats(entity)?;
        stats.rendered = self
            .terrain
            .render_handles(entity)
            .is_some_and(|handles| self.render_renderer_is_live(handles.renderer));
        Some(stats)
    }

    fn release_terrain_render_mesh(&mut self, entity: EntityId) {
        if let Some(previous) = self.terrain.take_render_handles(entity) {
            let _ = self.destroy_render_renderer(previous.renderer);
            let _ = self.destroy_render_mesh(previous.mesh);
        }
        self.terrain.clear_render_bookkeeping(entity);
    }

    /// The world origin of the terrain entity. The heightmap mesh is
    /// authored in world space, so the entity frame origin is what turns it
    /// into the entity local mesh the entity transform then places.
    fn terrain_render_origin(&self, entity: EntityId) -> [f32; 3] {
        let origin = self.terrain.render_origin(entity);
        [origin[0] as f32, origin[1] as f32, origin[2] as f32]
    }

    fn upsert_terrain_render_mesh(&mut self, entity: EntityId, mesh: TerrainHeightMesh) {
        let origin = self.terrain_render_origin(entity);
        let positions = mesh
            .positions
            .iter()
            .map(|p| Vec3::new(p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]))
            .collect();
        let normals = mesh
            .normals
            .iter()
            .map(|n| Vec3::new(n[0], n[1], n[2]))
            .collect();
        let previous = self.terrain.take_render_handles(entity);
        let material = match previous {
            Some(previous) => {
                let _ = self.destroy_render_renderer(previous.renderer);
                let _ = self.destroy_render_mesh(previous.mesh);
                previous.material
            }
            None => self.create_render_material(),
        };
        let mesh_handle =
            self.create_render_mesh_with_uvs(positions, normals, mesh.indices, mesh.uvs);
        let renderer = self.create_render_renderer(Some(entity), Some(mesh_handle), Some(material));
        self.terrain.set_render_handles(
            entity,
            TerrainRenderHandles {
                renderer,
                mesh: mesh_handle,
                material,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use unitas_core::EntityId;
    use unitas_physics::terrain::TerrainData;

    use super::Runtime;

    #[test]
    fn register_terrain_publishes_render_mesh_and_stats() -> Result<(), Box<dyn Error>> {
        let mut runtime = Runtime::new()?;
        let entity = EntityId::new(21);
        let data = TerrainData::new(3, [30.0, 40.0, 30.0])?;
        let mut updates = Vec::new();
        for row in 0..3 {
            for col in 0..3 {
                updates.push(([col, row], 5.0));
            }
        }
        data.set_heights(&updates);
        runtime
            .terrain_mut()
            .register_terrain(entity, &data, [15.0, 0.0, 15.0])?;
        runtime.apply_terrain_render_meshes();
        let renderable = runtime
            .scene_renderables()
            .into_iter()
            .find(|item| item.entity == entity)
            .ok_or("terrain renderable")?;
        assert_eq!(renderable.mesh.positions.len(), 9);
        let first = renderable.mesh.positions[0];
        assert!((first.x - 0.0).abs() < 1e-5);
        assert!((first.y - 5.0).abs() < 1e-5);
        assert!((first.z - 0.0).abs() < 1e-5);
        for normal in &renderable.mesh.normals {
            assert!((normal.x - 0.0).abs() < 1e-5);
            assert!((normal.y - 1.0).abs() < 1e-5);
            assert!((normal.z - 0.0).abs() < 1e-5);
        }
        let stats = runtime.terrain_render_stats(entity).ok_or("stats")?;
        assert_eq!(stats.entity, entity);
        assert_eq!(stats.resolution, 3);
        assert_eq!(stats.size, [30.0, 40.0, 30.0]);
        assert_eq!(stats.vertices, 9);
        assert_eq!(stats.indices, 24);
        assert!(stats.rendered);
        assert_eq!(stats.revision, data.revision());
        Ok(())
    }

    #[test]
    fn tick_rebuilds_terrain_render_mesh_after_set_heights() -> Result<(), Box<dyn Error>> {
        let mut runtime = Runtime::new()?;
        let entity = EntityId::new(22);
        let data = TerrainData::new(3, [30.0, 10.0, 30.0])?;
        runtime
            .terrain_mut()
            .register_terrain(entity, &data, [0.0, 0.0, 0.0])?;
        runtime.apply_terrain_render_meshes();
        let before = runtime
            .scene_renderables()
            .into_iter()
            .find(|item| item.entity == entity)
            .ok_or("before")?
            .mesh
            .positions[0]
            .y;
        runtime.terrain().set_heights(entity, &[([0, 0], 7.5)])?;
        runtime.tick(0.0)?;
        runtime.tick(0.0)?;
        let after = runtime
            .scene_renderables()
            .into_iter()
            .find(|item| item.entity == entity)
            .ok_or("after")?
            .mesh
            .positions[0]
            .y;
        assert!((before - 0.0).abs() < 1e-5);
        assert!((after - 7.5).abs() < 1e-5);
        let stats = runtime.terrain_render_stats(entity).ok_or("stats")?;
        assert_eq!(stats.revision, data.revision());
        assert!(stats.rendered);
        Ok(())
    }
}
