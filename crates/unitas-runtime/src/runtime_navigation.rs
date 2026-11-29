use unitas_asset::scene::{
    CollectObjects, NavMeshAgentComponent, NavMeshObstacleComponent, NavMeshSurfaceComponent,
    NavigationBinding, OffMeshLinkComponent,
};
use unitas_core::{EntityId, SceneGraph, rotate_vector};
use unitas_physics::ColliderShape;
use unitas_physics::navigation::{NavMeshLink, NavMeshTriangle};

use super::{LoadedScene, Runtime};
use crate::navigation::{AgentExtraProps, RuntimeNavMeshSurface, RuntimeObstacleEntry};

impl Runtime {
    pub(crate) fn register_scene_navigation(
        &mut self,
        navigation: &NavigationBinding,
        entity_base: u64,
        graph: &SceneGraph,
    ) -> Vec<EntityId> {
        self.register_scene_navmesh_surfaces(&navigation.surfaces);
        self.register_scene_navmesh_obstacles(&navigation.obstacles, entity_base, graph);
        self.register_scene_off_mesh_links(&navigation.links, entity_base, graph);
        self.register_scene_navmesh_agents(&navigation.agents, entity_base, graph)
    }

    fn register_scene_navmesh_surfaces(&mut self, surfaces: &[NavMeshSurfaceComponent]) {
        let mut triangles = Vec::new();
        for surface in surfaces {
            if !surface.enabled {
                continue;
            }
            for tri in &surface.triangles {
                triangles.push(NavMeshTriangle::new(tri.vertices, tri.area));
            }
        }
        if !triangles.is_empty() {
            let _ = self.navigation.append_surface_triangles(&triangles);
        }
    }
    /// Rebuild the navmesh surfaces whose source geometry changed.
    ///
    /// The cost follows the change: a scene that stands still is never baked
    /// again.
    pub fn refresh_navmesh_surfaces(&mut self) -> usize {
        let Some(index) = self.active_scene else {
            return 0;
        };
        let changes = {
            let scene = &mut self.scenes[index];
            scene.graph.read_changes(scene.change_readers.navigation)
        };
        self.scenes[index].graph.recompute_dirty_transforms();
        if changes.is_empty() {
            return 0;
        }
        let affected = self.navigation.apply_scene_changes(&changes);
        if affected == 0 {
            return 0;
        }
        let collected = {
            let scene = &self.scenes[index];
            collect_scene_navmesh_source(scene, &scene.graph)
        };
        let stale = self.navigation.stale_navmesh_surfaces();
        for entity in stale {
            let Some(surface) = self.navigation.navmesh_surface_mut(entity) else {
                continue;
            };
            let (source, contributors) =
                collect_surface_source(surface, &collected, &self.scenes[index].graph);
            if source.is_empty() {
                continue;
            }
            self.navigation
                .set_navmesh_surface_source(entity, source, contributors);
        }
        let _ = self.navigation.bake_navmesh_surfaces();
        affected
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

/// The source geometry of the loaded scene, in world space, per entity.
///
/// The geometry is the collider mesh the runtime already cooked for the
/// physics world; the world transform of the entity places it in the world.
fn collect_scene_navmesh_source(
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
            let ColliderShape::Mesh {
                vertices, indices, ..
            } = &collider.shape
            else {
                continue;
            };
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
                    let local = [
                        vertex[0] + collider.offset[0],
                        vertex[1] + collider.offset[1],
                        vertex[2] + collider.offset[2],
                    ];
                    let rotated = rotate_vector(
                        world.rotation,
                        [local[0] as f32, local[1] as f32, local[2] as f32],
                    );
                    [
                        f64::from(world.translation[0])
                            + f64::from(offset[0])
                            + f64::from(rotated[0]),
                        f64::from(world.translation[1])
                            + f64::from(offset[1])
                            + f64::from(rotated[1]),
                        f64::from(world.translation[2])
                            + f64::from(offset[2])
                            + f64::from(rotated[2]),
                    ]
                });
                triangles.push(corners);
            }
        }
        if !triangles.is_empty() {
            collected.push((*entity, triangles));
        }
    }
    collected
}

/// The source geometry a surface collects, in world space, and the entities
/// it came from.
fn collect_surface_source(
    surface: &RuntimeNavMeshSurface,
    collected: &[(EntityId, Vec<[[f64; 3]; 3]>)],
    graph: &SceneGraph,
) -> (Vec<[[f64; 3]; 3]>, Vec<EntityId>) {
    let mut source = Vec::new();
    let mut contributors = Vec::new();
    for (entity, triangles) in collected {
        if !surface_collects(surface, *entity, graph) {
            continue;
        }
        source.extend_from_slice(triangles);
        contributors.push(*entity);
    }
    (source, contributors)
}

/// Whether an entity contributes geometry to the surface.
fn surface_collects(
    surface: &RuntimeNavMeshSurface,
    candidate: EntityId,
    graph: &SceneGraph,
) -> bool {
    match surface.collect_objects {
        CollectObjects::All => true,
        CollectObjects::Children => is_self_or_descendant(graph, candidate, surface.entity),
        CollectObjects::Volume => {
            let Some(surface_world) = graph.world_transform(surface.entity) else {
                return false;
            };
            let Some(candidate_world) = graph.world_transform(candidate) else {
                return false;
            };
            let center = [
                f64::from(surface_world.translation[0]) + surface.center[0],
                f64::from(surface_world.translation[1]) + surface.center[1],
                f64::from(surface_world.translation[2]) + surface.center[2],
            ];
            let position = [
                f64::from(candidate_world.translation[0]),
                f64::from(candidate_world.translation[1]),
                f64::from(candidate_world.translation[2]),
            ];
            (position[0] - center[0]).abs() <= surface.size[0] * 0.5
                && (position[1] - center[1]).abs() <= surface.size[1] * 0.5
                && (position[2] - center[2]).abs() <= surface.size[2] * 0.5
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
