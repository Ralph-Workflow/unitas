use std::f64::consts::PI;

use unitas_asset::scene::{
    CollectObjects, NavMeshAgentComponent, NavMeshObstacleComponent, NavMeshSurfaceComponent,
    NavigationBinding, OffMeshLinkComponent,
};
use unitas_core::{EntityId, SceneGraph, rotate_vector};
use unitas_physics::navigation::{NavMeshBuildSettings, NavMeshLink, NavMeshTriangle};
use unitas_physics::{ColliderDesc, ColliderShape, Shape};

use super::{LoadedScene, Runtime};
use crate::navigation::AgentExtraProps;
use crate::navigation::RuntimeObstacleEntry;

const GEOMETRY_RENDER_MESHES: i32 = 1;

const SPHERE_LON_SEGMENTS: usize = 8;
const SPHERE_LAT_SEGMENTS: usize = 4;
const CAPSULE_RADIAL_SEGMENTS: usize = 8;
const CAPSULE_HEMI_SEGMENTS: usize = 2;

impl Runtime {
    pub(crate) fn register_scene_navigation(
        &mut self,
        navigation: &NavigationBinding,
        entity_base: u64,
        graph: &SceneGraph,
    ) -> Vec<EntityId> {
        self.register_scene_navmesh_surfaces(&navigation.surfaces, entity_base);
        self.register_scene_navmesh_obstacles(&navigation.obstacles, entity_base, graph);
        self.register_scene_off_mesh_links(&navigation.links, entity_base, graph);
        self.register_scene_navmesh_agents(&navigation.agents, entity_base, graph)
    }

    fn register_scene_navmesh_surfaces(
        &mut self,
        surfaces: &[NavMeshSurfaceComponent],
        entity_base: u64,
    ) {
        for surface in surfaces {
            if !surface.enabled {
                continue;
            }
            let entity = EntityId::new(entity_base + surface.entity.as_u64());
            let authored: Vec<[[f64; 3]; 3]> = surface
                .triangles
                .iter()
                .map(|triangle| triangle.vertices)
                .collect();
            let settings = NavMeshBuildSettings {
                walkable_area: surface.default_area,
                ..NavMeshBuildSettings::default()
            };
            self.navigation
                .register_navmesh_surface_with_geometry_and_mask(
                    entity,
                    authored,
                    settings,
                    surface.use_geometry,
                    surface.layer_mask,
                );
            self.navigation.set_navmesh_surface_collect(
                entity,
                surface.collect_objects,
                surface.center,
                surface.size,
            );
        }
    }

    pub(crate) fn bind_navmesh_scene_geometry(&mut self) {
        let Some(index) = self.active_scene else {
            return;
        };
        if self.navigation.navmesh_surfaces().is_empty() {
            return;
        }
        let entities: Vec<EntityId> = self
            .navigation
            .navmesh_surfaces()
            .iter()
            .map(|surface| surface.entity)
            .collect();
        if self.recollect_navmesh_surface_sources_for(index, &entities) {
            let _ = self.navigation.bake_navmesh_surfaces();
            return;
        }
        let mut authored = Vec::new();
        for surface in self.navigation.navmesh_surfaces() {
            for triangle in &surface.source {
                authored.push(NavMeshTriangle::new(
                    *triangle,
                    surface.settings.walkable_area,
                ));
            }
        }
        if !authored.is_empty() {
            let _ = self.navigation.set_surface_triangles(authored);
        }
    }

    pub fn refresh_navmesh_surfaces(&mut self) -> usize {
        let Some(index) = self.active_scene else {
            return 0;
        };
        let changes = {
            let scene = &mut self.scenes[index];
            scene.graph.read_changes(scene.change_readers.navigation)
        };
        if changes.is_empty() {
            return 0;
        }
        self.scenes[index].graph.recompute_dirty_transforms();
        let touched = self.navigation.touched_navmesh_surfaces(&changes);
        let affected = self.navigation.apply_scene_changes(&changes);
        self.recollect_navmesh_surface_sources_for(index, &touched);
        for entity in touched {
            let _ = self.navigation.mark_navmesh_surface_stale(entity);
        }
        affected
    }

    /// Re-collect every surface's source from the current scene state, so
    /// an explicit build bakes the newest geometry even when the tick
    /// already consumed the change events.
    pub(crate) fn recollect_navmesh_surface_sources(&mut self) {
        let Some(index) = self.active_scene else {
            return;
        };
        self.scenes[index].graph.recompute_dirty_transforms();
        let entities: Vec<EntityId> = self
            .navigation
            .navmesh_surfaces()
            .iter()
            .map(|surface| surface.entity)
            .collect();
        self.recollect_navmesh_surface_sources_for(index, &entities);
    }

    /// Record the authored layer of an entity and re-collect the surfaces
    /// that collect it, so a layer-masked surface honors the authored layer.
    pub fn set_navmesh_entity_layer(&mut self, entity: EntityId, layer: u32) -> bool {
        if !self.navigation.set_entity_layer(entity, layer) {
            return false;
        }
        self.recollect_navmesh_surface_sources();
        let entities: Vec<EntityId> = self
            .navigation
            .navmesh_surfaces()
            .iter()
            .map(|surface| surface.entity)
            .collect();
        for surface_entity in entities {
            let _ = self.navigation.mark_navmesh_surface_stale(surface_entity);
        }
        true
    }

    /// Collect the scene source once per geometry flag and filter it per
    /// surface: walking the whole scene again for every surface is the cost
    /// this replaces.
    fn recollect_navmesh_surface_sources_for(
        &mut self,
        scene_index: usize,
        entities: &[EntityId],
    ) -> bool {
        let mut snapshots: Vec<SurfaceSourceSnapshot> = Vec::with_capacity(entities.len());
        for entity in entities {
            let Some(surface) = self.navigation.navmesh_surface_mut(*entity) else {
                continue;
            };
            snapshots.push(SurfaceSourceSnapshot {
                query: SurfaceCollectQuery {
                    surface_entity: *entity,
                    collect_objects: surface.collect_objects,
                    center: surface.center,
                    size: surface.size,
                    layer_mask: surface.layer_mask,
                },
                use_geometry: surface.use_geometry,
                authored: surface.source.clone(),
                collected: surface.collected,
            });
        }
        let mut collider_source: Vec<(EntityId, Vec<[[f64; 3]; 3]>)> = Vec::new();
        let mut render_source: Vec<(EntityId, Vec<[[f64; 3]; 3]>)> = Vec::new();
        let mut have_collider = false;
        let mut have_render = false;
        for snapshot in &snapshots {
            if snapshot.use_geometry == GEOMETRY_RENDER_MESHES {
                if !have_render {
                    render_source =
                        self.collect_scene_navmesh_source(scene_index, snapshot.use_geometry);
                    have_render = true;
                }
            } else if !have_collider {
                collider_source =
                    self.collect_scene_navmesh_source(scene_index, snapshot.use_geometry);
                have_collider = true;
            }
        }
        let entity_layers = self.entity_layers(scene_index);
        let mut live_geometry = false;
        for snapshot in snapshots {
            let collected = if snapshot.use_geometry == GEOMETRY_RENDER_MESHES {
                &render_source
            } else {
                &collider_source
            };
            if self.apply_surface_source(scene_index, snapshot, collected, &entity_layers) {
                live_geometry = true;
            }
        }
        live_geometry
    }

    fn apply_surface_source(
        &mut self,
        scene_index: usize,
        snapshot: SurfaceSourceSnapshot,
        collected: &[(EntityId, Vec<[[f64; 3]; 3]>)],
        entity_layers: &std::collections::HashMap<EntityId, u32>,
    ) -> bool {
        let (source, contributors) = collect_surface_source(
            &snapshot.query,
            entity_layers,
            collected,
            &self.scenes[scene_index].graph,
        );
        if source.is_empty() {
            if !snapshot.collected && !snapshot.authored.is_empty() {
                self.navigation.set_navmesh_surface_source(
                    snapshot.query.surface_entity,
                    snapshot.authored,
                    Vec::new(),
                );
                return false;
            }
            self.navigation.set_navmesh_surface_source(
                snapshot.query.surface_entity,
                Vec::new(),
                Vec::new(),
            );
            return false;
        }
        self.navigation.set_navmesh_surface_source(
            snapshot.query.surface_entity,
            source,
            contributors,
        );
        if let Some(surface) = self
            .navigation
            .navmesh_surface_mut(snapshot.query.surface_entity)
        {
            surface.collected = true;
        }
        true
    }

    fn entity_layers(&self, scene_index: usize) -> std::collections::HashMap<EntityId, u32> {
        let mut layers = entity_layers_from_scene(&self.scenes[scene_index]);
        for (entity, layer) in self.navigation.entity_layers() {
            layers.insert(*entity, *layer);
        }
        layers
    }

    fn collect_scene_navmesh_source(
        &self,
        scene_index: usize,
        use_geometry: i32,
    ) -> Vec<(EntityId, Vec<[[f64; 3]; 3]>)> {
        if use_geometry == GEOMETRY_RENDER_MESHES {
            return self.collect_render_navmesh_source();
        }
        let scene = &self.scenes[scene_index];
        let mut collected = collect_physics_navmesh_source(scene, &scene.graph);
        collected.extend(self.collect_terrain_navmesh_source());
        merge_entity_triangles(collected)
    }

    fn collect_render_navmesh_source(&self) -> Vec<(EntityId, Vec<[[f64; 3]; 3]>)> {
        let mut collected = Vec::new();
        for renderable in self.scene_renderables() {
            if self.terrain().has_terrain(renderable.entity) {
                continue;
            }
            let Some(world) = self
                .scene_graph()
                .and_then(|graph| graph.world_transform(renderable.entity))
            else {
                continue;
            };
            let mut triangles = Vec::new();
            for chunk in renderable.mesh.indices.chunks_exact(3) {
                let (Some(&i0), Some(&i1), Some(&i2)) = (chunk.first(), chunk.get(1), chunk.get(2))
                else {
                    continue;
                };
                let (Some(v0), Some(v1), Some(v2)) = (
                    renderable.mesh.positions.get(i0 as usize),
                    renderable.mesh.positions.get(i1 as usize),
                    renderable.mesh.positions.get(i2 as usize),
                ) else {
                    continue;
                };
                let corners = [v0, v1, v2].map(|vertex| {
                    let rotated = rotate_vector(world.rotation, [vertex.x, vertex.y, vertex.z]);
                    [
                        f64::from(world.translation[0]) + f64::from(rotated[0]),
                        f64::from(world.translation[1]) + f64::from(rotated[1]),
                        f64::from(world.translation[2]) + f64::from(rotated[2]),
                    ]
                });
                triangles.push(corners);
            }
            if !triangles.is_empty() {
                collected.push((renderable.entity, triangles));
            }
        }
        collected
    }

    fn collect_terrain_navmesh_source(&self) -> Vec<(EntityId, Vec<[[f64; 3]; 3]>)> {
        let mut collected = Vec::new();
        let Some(graph) = self.scene_graph() else {
            return collected;
        };
        let world = self.terrain();
        for entity in graph.breadth_first_order() {
            if !world.has_terrain(entity) {
                continue;
            }
            let Some(triangles) = terrain_grid_triangles(world, entity) else {
                continue;
            };
            if !triangles.is_empty() {
                collected.push((entity, triangles));
            }
        }
        collected
    }

    fn register_scene_navmesh_obstacles(
        &mut self,
        obstacles: &[NavMeshObstacleComponent],
        entity_base: u64,
        graph: &SceneGraph,
    ) {
        for obstacle in obstacles {
            let entity = EntityId::new(entity_base + obstacle.entity.as_u64());
            let world_tf = graph.world_transform(entity).unwrap_or_default();
            let world_center = [
                f64::from(world_tf.translation[0]) + obstacle.center[0],
                f64::from(world_tf.translation[1]) + obstacle.center[1],
                f64::from(world_tf.translation[2]) + obstacle.center[2],
            ];
            let entry = RuntimeObstacleEntry {
                enabled: obstacle.enabled,
                shape: obstacle.shape,
                center: world_center,
                size: obstacle.size,
                radius: obstacle.radius,
                height: obstacle.height,
                carving: obstacle.carving,
                carve_only_stationary: obstacle.carve_only_stationary,
                is_stationary: true,
                navmesh_index: None,
            };
            let _ = self.navigation.upsert_entity_obstacle(entity, entry);
        }
    }

    fn register_scene_off_mesh_links(
        &mut self,
        links: &[OffMeshLinkComponent],
        entity_base: u64,
        graph: &SceneGraph,
    ) {
        for link in links {
            if !link.enabled || !link.activated {
                continue;
            }
            let (Some(start_raw), Some(end_raw)) = (link.start, link.end) else {
                continue;
            };
            let start_entity = EntityId::new(entity_base + start_raw.as_u64());
            let end_entity = EntityId::new(entity_base + end_raw.as_u64());
            let (Some(start_tf), Some(end_tf)) = (
                graph.world_transform(start_entity),
                graph.world_transform(end_entity),
            ) else {
                continue;
            };
            let start_pos = [
                f64::from(start_tf.translation[0]),
                f64::from(start_tf.translation[1]),
                f64::from(start_tf.translation[2]),
            ];
            let end_pos = [
                f64::from(end_tf.translation[0]),
                f64::from(end_tf.translation[1]),
                f64::from(end_tf.translation[2]),
            ];
            let mut nav_link = NavMeshLink::new(start_pos, end_pos, link.bi_directional)
                .with_area(link.area_index)
                .with_activated(link.activated);
            if link.cost_override > 0.0 {
                nav_link = nav_link.with_cost_override(link.cost_override);
            }
            let _ = self.navigation.add_link(nav_link);
        }
    }

    fn register_scene_navmesh_agents(
        &mut self,
        agents: &[NavMeshAgentComponent],
        entity_base: u64,
        graph: &SceneGraph,
    ) -> Vec<EntityId> {
        let mut registered = Vec::with_capacity(agents.len());
        for comp in agents {
            let entity = EntityId::new(entity_base + comp.entity.as_u64());
            let world_tf = graph.world_transform(entity).unwrap_or_default();
            let pos = [
                f64::from(world_tf.translation[0]),
                f64::from(world_tf.translation[1]),
                f64::from(world_tf.translation[2]),
            ];
            let name = graph
                .entity(entity)
                .map_or_else(|| format!("Agent_{entity}"), |e| e.name.clone());
            if self.navigation.add_agent(entity, name, pos).is_ok() {
                if let Some(agent) = self.navigation.agent_mut(entity) {
                    agent.speed = comp.speed;
                    agent.radius = comp.radius;
                    agent.avoidance_priority = comp.avoidance_priority;
                    agent.auto_traverse_off_mesh_link = comp.auto_traverse_off_mesh_link;
                    agent.auto_repath = comp.auto_repath;
                    agent.area_mask = comp.walkable_mask;
                }
                if let Some(props) = self.navigation.agent_props_mut(entity) {
                    *props = AgentExtraProps {
                        enabled: comp.enabled,
                        acceleration: comp.acceleration,
                        angular_speed: comp.angular_speed,
                        stopping_distance: comp.stopping_distance,
                        height: comp.height,
                        auto_braking: comp.auto_braking,
                    };
                }
                registered.push(entity);
            }
        }
        registered
    }

    pub fn ensure_navmesh_agent(&mut self, entity: EntityId) {
        let pos = self.entity_transform(entity).map_or([0.0; 3], |tf| {
            [
                f64::from(tf.translation[0]),
                f64::from(tf.translation[1]),
                f64::from(tf.translation[2]),
            ]
        });
        let _ = self.navigation.ensure_agent(entity, pos);
    }

    pub fn warp_navmesh_agent(
        &mut self,
        entity: EntityId,
        position: [f64; 3],
    ) -> Result<(), crate::navigation::NavigationRuntimeError> {
        self.ensure_navmesh_agent(entity);
        self.navigation.warp(entity, position)?;
        self.write_back_entity_transform(entity, position);
        Ok(())
    }

    pub fn move_navmesh_agent(&mut self, entity: EntityId, offset: [f64; 3]) -> bool {
        if !offset.iter().all(|c| c.is_finite()) {
            return false;
        }
        self.ensure_navmesh_agent(entity);
        let Some(current) = self.navigation.position(entity) else {
            return false;
        };
        let candidate = [
            current[0] + offset[0],
            current[1] + offset[1],
            current[2] + offset[2],
        ];
        let area_mask = self
            .navigation
            .agent(entity)
            .map_or(u32::MAX, |a| a.area_mask);
        let resolved = if self.navigation.navmesh().polygon_at(candidate).is_some() {
            candidate
        } else if let Some(hit) = self.navigation.sample_position(candidate, 1.0, area_mask) {
            hit.position
        } else {
            candidate
        };
        if let Some(agent) = self.navigation.agent_mut(entity) {
            let dest = agent.destination();
            let _ = agent.warp(resolved);
            if let Some(target) = dest {
                let navmesh = self.navigation.navmesh().clone();
                if let Some(agent_again) = self.navigation.agent_mut(entity) {
                    let _ = agent_again.set_destination(&navmesh, target);
                }
            }
        }
        self.write_back_entity_transform(entity, resolved);
        true
    }
}

fn collect_physics_navmesh_source(
    scene: &LoadedScene,
    graph: &SceneGraph,
) -> Vec<(EntityId, Vec<[[f64; 3]; 3]>)> {
    let mut collected = Vec::new();
    for (entity, colliders) in &scene.body_colliders {
        let Some(world) = graph.world_transform(*entity) else {
            continue;
        };
        let offset = scene
            .body_offsets
            .iter()
            .find(|(id, _)| *id == *entity)
            .map_or([0.0; 3], |(_, offset)| *offset);
        let mut triangles = Vec::new();
        for collider in colliders {
            if collider.is_trigger {
                continue;
            }
            append_collider_triangles(
                &mut triangles,
                collider,
                world.rotation,
                world.translation,
                offset,
            );
        }
        if !triangles.is_empty() {
            collected.push((*entity, triangles));
        }
    }
    collected
}

fn append_collider_triangles(
    triangles: &mut Vec<[[f64; 3]; 3]>,
    collider: &ColliderDesc,
    rotation: [f32; 4],
    translation: [f32; 3],
    body_offset: [f32; 3],
) {
    match &collider.shape {
        ColliderShape::Mesh {
            vertices, indices, ..
        } => {
            for chunk in indices.chunks_exact(3) {
                let (Some(&first), Some(&second), Some(&third)) =
                    (chunk.first(), chunk.get(1), chunk.get(2))
                else {
                    continue;
                };
                let (Some(v0), Some(v1), Some(v2)) = (
                    vertices.get(first as usize),
                    vertices.get(second as usize),
                    vertices.get(third as usize),
                ) else {
                    continue;
                };
                let corners = [v0, v1, v2].map(|vertex| {
                    transform_local_point(
                        [
                            vertex[0] + collider.offset[0],
                            vertex[1] + collider.offset[1],
                            vertex[2] + collider.offset[2],
                        ],
                        rotation,
                        translation,
                        body_offset,
                    )
                });
                triangles.push(corners);
            }
        }
        ColliderShape::Primitive(Shape::Box { half_extents }) => {
            triangles.extend(
                box_triangles(*half_extents, collider.offset)
                    .into_iter()
                    .map(|tri| {
                        [
                            transform_local_point(tri[0], rotation, translation, body_offset),
                            transform_local_point(tri[1], rotation, translation, body_offset),
                            transform_local_point(tri[2], rotation, translation, body_offset),
                        ]
                    }),
            );
        }
        ColliderShape::Primitive(Shape::Sphere { radius }) => {
            triangles.extend(
                sphere_triangles(*radius, collider.offset)
                    .into_iter()
                    .map(|tri| {
                        [
                            transform_local_point(tri[0], rotation, translation, body_offset),
                            transform_local_point(tri[1], rotation, translation, body_offset),
                            transform_local_point(tri[2], rotation, translation, body_offset),
                        ]
                    }),
            );
        }
        ColliderShape::Primitive(Shape::Capsule {
            radius,
            height,
            direction,
        }) => {
            triangles.extend(
                capsule_triangles(*radius, *height, *direction, collider.offset)
                    .into_iter()
                    .map(|tri| {
                        [
                            transform_local_point(tri[0], rotation, translation, body_offset),
                            transform_local_point(tri[1], rotation, translation, body_offset),
                            transform_local_point(tri[2], rotation, translation, body_offset),
                        ]
                    }),
            );
        }
        ColliderShape::Heightfield { .. } => {}
    }
}

fn transform_local_point(
    local: [f64; 3],
    rotation: [f32; 4],
    translation: [f32; 3],
    body_offset: [f32; 3],
) -> [f64; 3] {
    let rotated = rotate_vector(
        rotation,
        [local[0] as f32, local[1] as f32, local[2] as f32],
    );
    [
        f64::from(translation[0]) + f64::from(body_offset[0]) + f64::from(rotated[0]),
        f64::from(translation[1]) + f64::from(body_offset[1]) + f64::from(rotated[1]),
        f64::from(translation[2]) + f64::from(body_offset[2]) + f64::from(rotated[2]),
    ]
}

fn box_triangles(half_extents: [f64; 3], offset: [f64; 3]) -> Vec<[[f64; 3]; 3]> {
    let hx = half_extents[0];
    let hy = half_extents[1];
    let hz = half_extents[2];
    let corners = [
        [-hx, -hy, -hz],
        [hx, -hy, -hz],
        [hx, hy, -hz],
        [-hx, hy, -hz],
        [-hx, -hy, hz],
        [hx, -hy, hz],
        [hx, hy, hz],
        [-hx, hy, hz],
    ]
    .map(|point| {
        [
            point[0] + offset[0],
            point[1] + offset[1],
            point[2] + offset[2],
        ]
    });
    let faces = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 4, 7, 3],
        [1, 2, 6, 5],
        [3, 7, 6, 2],
        [0, 1, 5, 4],
    ];
    let mut triangles = Vec::with_capacity(12);
    for face in faces {
        triangles.push([corners[face[0]], corners[face[1]], corners[face[2]]]);
        triangles.push([corners[face[0]], corners[face[2]], corners[face[3]]]);
    }
    triangles
}

fn sphere_triangles(radius: f64, offset: [f64; 3]) -> Vec<[[f64; 3]; 3]> {
    if !(radius.is_finite() && radius > 0.0) {
        return Vec::new();
    }
    let mut vertices = Vec::with_capacity((SPHERE_LAT_SEGMENTS + 1) * (SPHERE_LON_SEGMENTS + 1));
    for lat in 0..=SPHERE_LAT_SEGMENTS {
        let v = lat as f64 / SPHERE_LAT_SEGMENTS as f64;
        let phi = v * PI;
        let y = radius * phi.cos();
        let ring = radius * phi.sin();
        for lon in 0..=SPHERE_LON_SEGMENTS {
            let u = lon as f64 / SPHERE_LON_SEGMENTS as f64;
            let theta = u * 2.0 * PI;
            vertices.push([
                offset[0] + ring * theta.cos(),
                offset[1] + y,
                offset[2] + ring * theta.sin(),
            ]);
        }
    }
    let stride = SPHERE_LON_SEGMENTS + 1;
    let mut triangles = Vec::new();
    for lat in 0..SPHERE_LAT_SEGMENTS {
        for lon in 0..SPHERE_LON_SEGMENTS {
            let i0 = lat * stride + lon;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            triangles.push([vertices[i0], vertices[i2], vertices[i1]]);
            triangles.push([vertices[i1], vertices[i2], vertices[i3]]);
        }
    }
    triangles
}

fn capsule_triangles(
    radius: f64,
    height: f64,
    direction: u8,
    offset: [f64; 3],
) -> Vec<[[f64; 3]; 3]> {
    if !(radius.is_finite() && radius > 0.0 && height.is_finite() && height >= 0.0) {
        return Vec::new();
    }
    // Unity's m_Height is the total height, caps included, so the cylinder
    // half-length is what is left after the two hemispheres.
    let half_cyl = (height * 0.5 - radius).max(0.0);
    let mut local = Vec::new();
    for seg in 0..CAPSULE_RADIAL_SEGMENTS {
        let a0 = seg as f64 / CAPSULE_RADIAL_SEGMENTS as f64 * 2.0 * PI;
        let a1 = (seg + 1) as f64 / CAPSULE_RADIAL_SEGMENTS as f64 * 2.0 * PI;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());
        let x0 = radius * c0;
        let z0 = radius * s0;
        let x1 = radius * c1;
        let z1 = radius * s1;
        local.push([[x0, -half_cyl, z0], [x1, -half_cyl, z1], [x1, half_cyl, z1]]);
        local.push([[x0, -half_cyl, z0], [x1, half_cyl, z1], [x0, half_cyl, z0]]);
        for hemi in 0..CAPSULE_HEMI_SEGMENTS {
            let t0 = hemi as f64 / CAPSULE_HEMI_SEGMENTS as f64;
            let t1 = (hemi + 1) as f64 / CAPSULE_HEMI_SEGMENTS as f64;
            let phi0 = t0 * (PI * 0.5);
            let phi1 = t1 * (PI * 0.5);
            let ring0 = radius * phi0.cos();
            let ring1 = radius * phi1.cos();
            let top0 = half_cyl + radius * phi0.sin();
            let top1 = half_cyl + radius * phi1.sin();
            local.push([
                [ring0 * c0, top0, ring0 * s0],
                [ring0 * c1, top0, ring0 * s1],
                [ring1 * c1, top1, ring1 * s1],
            ]);
            local.push([
                [ring0 * c0, top0, ring0 * s0],
                [ring1 * c1, top1, ring1 * s1],
                [ring1 * c0, top1, ring1 * s0],
            ]);
            let bot0 = -half_cyl - radius * phi0.sin();
            let bot1 = -half_cyl - radius * phi1.sin();
            local.push([
                [ring0 * c0, bot0, ring0 * s0],
                [ring1 * c1, bot1, ring1 * s1],
                [ring0 * c1, bot0, ring0 * s1],
            ]);
            local.push([
                [ring0 * c0, bot0, ring0 * s0],
                [ring1 * c0, bot1, ring1 * s0],
                [ring1 * c1, bot1, ring1 * s1],
            ]);
        }
    }
    local
        .into_iter()
        .map(|tri| {
            [
                remap_capsule_point(tri[0], direction, offset),
                remap_capsule_point(tri[1], direction, offset),
                remap_capsule_point(tri[2], direction, offset),
            ]
        })
        .collect()
}

fn remap_capsule_point(point: [f64; 3], direction: u8, offset: [f64; 3]) -> [f64; 3] {
    let remapped = match direction {
        0 => [point[1], point[0], point[2]],
        2 => [point[0], point[2], point[1]],
        _ => point,
    };
    [
        remapped[0] + offset[0],
        remapped[1] + offset[1],
        remapped[2] + offset[2],
    ]
}

fn terrain_grid_triangles(
    world: &crate::terrain::TerrainWorld,
    entity: EntityId,
) -> Option<Vec<[[f64; 3]; 3]>> {
    let terrain = world.terrain(entity)?;
    let data = terrain.data();
    let resolution = data.heightmap_resolution();
    if resolution < 2 {
        return Some(Vec::new());
    }
    let size = terrain.size();
    let position = terrain.position();
    let origin_x = position[0] - size[0] * 0.5;
    let origin_z = position[2] - size[2] * 0.5;
    let step_x = size[0] / (resolution - 1) as f64;
    let step_z = size[2] / (resolution - 1) as f64;
    let holes = data.holes();
    let mut triangles = Vec::new();
    for row in 0..(resolution - 1) {
        for col in 0..(resolution - 1) {
            let hole_index = row * resolution + col;
            if holes.get(hole_index).copied().unwrap_or(false) {
                continue;
            }
            let x0 = origin_x + col as f64 * step_x;
            let x1 = origin_x + (col + 1) as f64 * step_x;
            let z0 = origin_z + row as f64 * step_z;
            let z1 = origin_z + (row + 1) as f64 * step_z;
            let y00 = position[1] + data.height_at(col, row);
            let y10 = position[1] + data.height_at(col + 1, row);
            let y01 = position[1] + data.height_at(col, row + 1);
            let y11 = position[1] + data.height_at(col + 1, row + 1);
            let p00 = [x0, y00, z0];
            let p10 = [x1, y10, z0];
            let p01 = [x0, y01, z1];
            let p11 = [x1, y11, z1];
            triangles.push([p00, p01, p10]);
            triangles.push([p10, p01, p11]);
        }
    }
    Some(triangles)
}

fn merge_entity_triangles(
    entries: Vec<(EntityId, Vec<[[f64; 3]; 3]>)>,
) -> Vec<(EntityId, Vec<[[f64; 3]; 3]>)> {
    let mut merged: Vec<(EntityId, Vec<[[f64; 3]; 3]>)> = Vec::new();
    for (entity, triangles) in entries {
        if let Some((_, existing)) = merged.iter_mut().find(|(id, _)| *id == entity) {
            existing.extend(triangles);
        } else {
            merged.push((entity, triangles));
        }
    }
    merged
}

fn entity_layers_from_scene(scene: &LoadedScene) -> std::collections::HashMap<EntityId, u32> {
    let mut layers = std::collections::HashMap::new();
    for (entity, colliders) in &scene.body_colliders {
        let layer = colliders.first().map_or(0, |collider| collider.layer);
        layers.insert(*entity, layer);
    }
    layers
}

fn layer_allowed(layer_mask: u32, layer: u32) -> bool {
    layer >= 32 || (layer_mask & (1u32 << layer)) != 0
}

struct SurfaceCollectQuery {
    surface_entity: EntityId,
    collect_objects: CollectObjects,
    center: [f64; 3],
    size: [f64; 3],
    layer_mask: u32,
}

/// The per-surface state one collection pass needs, captured before the
/// shared scene source is applied.
struct SurfaceSourceSnapshot {
    query: SurfaceCollectQuery,
    use_geometry: i32,
    authored: Vec<[[f64; 3]; 3]>,
    collected: bool,
}

fn collect_surface_source(
    query: &SurfaceCollectQuery,
    entity_layers: &std::collections::HashMap<EntityId, u32>,
    collected: &[(EntityId, Vec<[[f64; 3]; 3]>)],
    graph: &SceneGraph,
) -> (Vec<[[f64; 3]; 3]>, Vec<EntityId>) {
    let mut source = Vec::new();
    let mut contributors = Vec::new();
    for (entity, triangles) in collected {
        let layer = entity_layers.get(entity).copied().unwrap_or(0);
        if !layer_allowed(query.layer_mask, layer) {
            continue;
        }
        if !surface_collects(query, *entity, graph) {
            continue;
        }
        source.extend_from_slice(triangles);
        contributors.push(*entity);
    }
    (source, contributors)
}

fn surface_collects(query: &SurfaceCollectQuery, candidate: EntityId, graph: &SceneGraph) -> bool {
    match query.collect_objects {
        CollectObjects::All => true,
        CollectObjects::Children => is_self_or_descendant(graph, candidate, query.surface_entity),
        CollectObjects::Volume => {
            let Some(surface_world) = graph.world_transform(query.surface_entity) else {
                return false;
            };
            let Some(candidate_world) = graph.world_transform(candidate) else {
                return false;
            };
            let volume_center = [
                f64::from(surface_world.translation[0]) + query.center[0],
                f64::from(surface_world.translation[1]) + query.center[1],
                f64::from(surface_world.translation[2]) + query.center[2],
            ];
            let position = [
                f64::from(candidate_world.translation[0]),
                f64::from(candidate_world.translation[1]),
                f64::from(candidate_world.translation[2]),
            ];
            (position[0] - volume_center[0]).abs() <= query.size[0] * 0.5
                && (position[1] - volume_center[1]).abs() <= query.size[1] * 0.5
                && (position[2] - volume_center[2]).abs() <= query.size[2] * 0.5
        }
    }
}

fn is_self_or_descendant(graph: &SceneGraph, candidate: EntityId, ancestor: EntityId) -> bool {
    let mut current = Some(candidate);
    while let Some(entity) = current {
        if entity == ancestor {
            return true;
        }
        current = graph.parent(entity);
    }
    false
}
