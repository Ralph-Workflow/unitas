use std::collections::HashMap;

use unitas_core::EntityId;
use unitas_physics::articulation::ArticulationBody;
use unitas_physics::matrix::{
    CollisionMatrix, CollisionMessage, MessageDelivery, PhysicsObject, message_is_eligible,
    route_message,
};
use unitas_physics::two_d::body::{
    CollisionDetectionMode2D, Joint2D, JointId2D, RigidbodyInterpolation2D,
};
use unitas_physics::two_d::effector::BuoyancyEffector2D;
use unitas_physics::two_d::{
    AreaEffector2D, BodyDesc2D, BodyId2D, BodyType2D, ColliderDesc2D, ColliderId2D,
    ContactFilter2D, ContactPoint2D, Effector2D, PlatformEffector2D, PointEffector2D, RaycastHit2D,
    RoutedMessage2D, Shape2D, SurfaceEffector2D, TileColliderType2D, World2D,
};
use unitas_physics::wheel::Vehicle;
use unitas_physics::{
    BodyDesc, BodyRole, CollisionDetectionMode3D, CollisionEvent, ForceMode, Joint3D, JointId3D,
    Phase, PhysicsError, QueryHit, SolverSettings, TriggerEvent, World, cloth::Cloth,
};

pub const FREEZE_ROTATION_CONSTRAINT_2D: u32 = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct PhysicsWorldSummary {
    pub body_count_3d: usize,
    pub gravity_3d: [f64; 3],
    pub gravity_2d: [f32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct BodySnapshot3D {
    pub entity: EntityId,
    pub role: BodyRole,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct BodySnapshot2D {
    pub id: BodyId2D,
    pub game_object: EntityId,
    pub body_type: BodyType2D,
    pub position: [f32; 2],
    pub rotation: f32,
    pub linear_velocity: [f32; 2],
    pub simulated: bool,
    pub sleeping: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ContactEvent {
    pub a: EntityId,
    pub b: EntityId,
    pub trigger: bool,
    pub phase: Phase,
    pub is_2d: bool,
    pub contacts: Vec<ContactPoint2D>,
    pub relative_velocity: [f32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct CollisionPayload2D {
    pub impulse: f32,
    pub relative_velocity: [f32; 2],
    pub contacts: Vec<ContactPoint2D>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TilemapDeltaKind {
    Add,
    Remove,
    Clear(Vec<[i32; 2]>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TilemapDelta {
    pub entity: EntityId,
    pub cell: [i32; 2],
    pub kind: TilemapDeltaKind,
}

/// The physics mode a scene is loaded with. A scene that owns a local physics
/// scene simulates on its own, apart from the default physics scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalPhysicsMode {
    /// The scene shares the default physics scene.
    None = 0,
    /// The scene owns a local 2D physics scene.
    Physics2D = 1,
    /// The scene owns a local 3D physics scene.
    Physics3D = 2,
    /// The scene owns a local 2D and a local 3D physics scene.
    Physics2D3D = 3,
}

/// A physics scene that owns a world of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalPhysicsScene {
    /// The handle the host uses to simulate this scene.
    pub id: u32,
    /// The mode the scene was loaded with.
    pub mode: LocalPhysicsMode,
}

#[derive(Default)]
pub struct PhysicsRuntimeWorld {
    world_3d: World,
    world_2d: World2D,
    interpolation_alpha_3d: f64,
    bodies_2d: HashMap<EntityId, BodyId2D>,
    colliders_2d: HashMap<EntityId, Vec<ColliderId2D>>,
    joints_3d: HashMap<(EntityId, u32), JointId3D>,
    joints_2d: HashMap<(EntityId, u32), JointId2D>,
    world_anchor_2d: Option<BodyId2D>,
    vehicles: Vec<(EntityId, Vehicle)>,
    articulations: Vec<(EntityId, ArticulationBody)>,
    /// The cloths the scene simulates, each with the entity that owns it.
    cloths: Vec<(EntityId, Cloth)>,
    tilemap_deltas: Vec<TilemapDelta>,
    /// The worlds of the scenes that were loaded with a local physics mode.
    /// Each one simulates on its own, so the default world never sees its bodies.
    local_worlds: HashMap<u32, World>,
    /// The local physics scenes and the mode each one was loaded with.
    local_scenes: HashMap<u32, LocalPhysicsScene>,
    /// The local world a scene load registers its bodies into.
    load_target: Option<u32>,
    /// The local scene the next scene load materializes into.
    pending_local_scene: Option<u32>,
    /// The local world that owns an entity, so a body read reaches its world.
    local_entities: HashMap<EntityId, u32>,
    next_local_scene_id: u32,
}

impl PhysicsRuntimeWorld {
    pub fn new() -> Self {
        Self {
            world_3d: World::new(),
            world_2d: World2D::new(),
            interpolation_alpha_3d: 0.0,
            bodies_2d: HashMap::new(),
            colliders_2d: HashMap::new(),
            joints_3d: HashMap::new(),
            joints_2d: HashMap::new(),
            world_anchor_2d: None,
            vehicles: Vec::new(),
            articulations: Vec::new(),
            cloths: Vec::new(),
            tilemap_deltas: Vec::new(),
            local_worlds: HashMap::new(),
            local_scenes: HashMap::new(),
            load_target: None,
            pending_local_scene: None,
            local_entities: HashMap::new(),
            next_local_scene_id: 0,
        }
    }

    pub fn world_3d(&self) -> &World {
        &self.world_3d
    }

    pub fn world_3d_mut(&mut self) -> &mut World {
        match self.load_target {
            Some(id) => match self.local_worlds.get_mut(&id) {
                Some(world) => world,
                None => &mut self.world_3d,
            },
            None => &mut self.world_3d,
        }
    }

    pub fn world_2d(&self) -> &World2D {
        &self.world_2d
    }

    pub fn world_2d_mut(&mut self) -> &mut World2D {
        &mut self.world_2d
    }

    /// Creates a local physics scene and returns its handle. The scene owns a
    /// world of its own, so the default world never sees its bodies.
    pub fn create_local_scene(&mut self, mode: LocalPhysicsMode) -> u32 {
        self.next_local_scene_id += 1;
        let id = self.next_local_scene_id;
        self.local_scenes.insert(id, LocalPhysicsScene { id, mode });
        self.local_worlds.insert(id, World::new());
        id
    }

    /// Marks a local scene as the target of the next scene load.
    pub fn set_pending_local_scene(&mut self, id: u32) -> bool {
        if !self.local_scenes.contains_key(&id) {
            return false;
        }
        self.pending_local_scene = Some(id);
        true
    }

    /// The local scene the next scene load materializes into.
    pub fn take_pending_local_scene(&mut self) -> Option<u32> {
        self.pending_local_scene.take()
    }

    /// Points the body registration at a local world while a scene loads.
    pub fn begin_local_world_load(&mut self, id: u32) {
        self.load_target = Some(id);
    }

    /// Restores the body registration to the default world.
    pub fn end_local_world_load(&mut self) {
        self.load_target = None;
    }

    /// The local physics scene with the given handle.
    pub fn local_scene(&self, id: u32) -> Option<LocalPhysicsScene> {
        self.local_scenes.get(&id).copied()
    }

    /// The world a local physics scene owns.
    pub fn local_world(&self, id: u32) -> Option<&World> {
        self.local_worlds.get(&id)
    }

    /// The world a local physics scene owns, for the scene that simulates on it.
    pub fn local_world_mut(&mut self, id: u32) -> Option<&mut World> {
        self.local_worlds.get_mut(&id)
    }

    /// Drops a local physics scene and the world it owns.
    pub fn remove_local_scene(&mut self, id: u32) {
        self.local_scenes.remove(&id);
        if let Some(world) = self.local_worlds.remove(&id) {
            let entities: Vec<EntityId> = world.body_entities().collect();
            for entity in entities {
                self.local_entities.remove(&entity);
            }
        }
        if self.pending_local_scene == Some(id) {
            self.pending_local_scene = None;
        }
    }

    /// Drops every local physics scene except the one the current load fills.
    pub fn clear_local_scenes_except(&mut self, keep: Option<u32>) {
        let stale: Vec<u32> = self
            .local_scenes
            .keys()
            .copied()
            .filter(|id| Some(*id) != keep)
            .collect();
        for id in stale {
            self.remove_local_scene(id);
        }
    }

    /// Records the entities a local world owns, so a body read reaches it.
    pub fn note_local_world_entities(&mut self, id: u32) {
        let Some(world) = self.local_worlds.get(&id) else {
            return;
        };
        let entities: Vec<EntityId> = world.body_entities().collect();
        for entity in entities {
            self.local_entities.insert(entity, id);
        }
    }

    /// The world that owns an entity: its local world, or the default world.
    pub fn world_of(&self, entity: EntityId) -> &World {
        match self.local_entities.get(&entity) {
            Some(id) => self.local_worlds.get(id).unwrap_or(&self.world_3d),
            None => &self.world_3d,
        }
    }

    /// The world that owns an entity, for a body write.
    pub fn world_of_mut(&mut self, entity: EntityId) -> &mut World {
        let local = self.local_entities.get(&entity).copied();
        if let Some(world) = local.and_then(|id| self.local_worlds.get_mut(&id)) {
            return world;
        }
        &mut self.world_3d
    }

    /// The pose of a body in the world that owns it.
    pub fn position_of(&self, entity: EntityId) -> Option<[f64; 3]> {
        self.world_of(entity).position(entity)
    }

    /// The velocity of a body in the world that owns it.
    pub fn velocity_of(&self, entity: EntityId) -> Option<[f64; 3]> {
        self.world_of(entity).velocity(entity)
    }

    /// The rotation of a body in the world that owns it.
    pub fn rotation_of(&self, entity: EntityId) -> Option<[f64; 4]> {
        self.world_of(entity).rotation(entity)
    }

    /// The role of a body in the world that owns it.
    pub fn body_role_of(&self, entity: EntityId) -> Option<BodyRole> {
        self.world_of(entity).body_role(entity)
    }

    /// Sets the pose of a body in the world that owns it.
    pub fn set_position(
        &mut self,
        entity: EntityId,
        position: [f64; 3],
    ) -> Result<(), PhysicsError> {
        self.world_of_mut(entity).set_position(entity, position)
    }

    /// Moves a body to a pose in the world that owns it.
    pub fn teleport_position(
        &mut self,
        entity: EntityId,
        position: [f64; 3],
    ) -> Result<(), PhysicsError> {
        self.world_of_mut(entity)
            .teleport_position(entity, position)
    }

    /// Moves a body towards a pose in the world that owns it.
    pub fn move_position(
        &mut self,
        entity: EntityId,
        position: [f64; 3],
    ) -> Result<(), PhysicsError> {
        self.world_of_mut(entity).move_position(entity, position)
    }

    /// Sets the velocity of a body in the world that owns it.
    pub fn set_velocity(
        &mut self,
        entity: EntityId,
        velocity: [f64; 3],
    ) -> Result<(), PhysicsError> {
        self.world_of_mut(entity).set_velocity(entity, velocity)
    }

    /// Sets the rotation of a body in the world that owns it.
    pub fn set_rotation(
        &mut self,
        entity: EntityId,
        rotation: [f64; 4],
    ) -> Result<(), PhysicsError> {
        self.world_of_mut(entity).set_rotation(entity, rotation)
    }

    /// Turns a body to a rotation in the world that owns it.
    pub fn teleport_rotation(
        &mut self,
        entity: EntityId,
        rotation: [f64; 4],
    ) -> Result<(), PhysicsError> {
        self.world_of_mut(entity)
            .teleport_rotation(entity, rotation)
    }

    /// Adds a force to a body in the world that owns it.
    pub fn add_force(
        &mut self,
        entity: EntityId,
        force: [f64; 3],
        mode: ForceMode,
    ) -> Result<(), PhysicsError> {
        self.world_of_mut(entity).add_force(entity, force, mode)
    }

    pub fn clear_2d(&mut self) {
        self.world_2d.clear_entities();
        self.bodies_2d.clear();
        self.colliders_2d.clear();
        self.joints_2d.clear();
        self.world_anchor_2d = None;
        self.tilemap_deltas.clear();
    }

    pub fn queue_tilemap_delta(
        &mut self,
        entity: EntityId,
        cell: [i32; 2],
        kind: TilemapDeltaKind,
    ) {
        self.tilemap_deltas
            .push(TilemapDelta { entity, cell, kind });
    }

    fn tilemap_collider_2d(&self, entity: EntityId) -> Option<ColliderId2D> {
        self.colliders_2d
            .get(&entity)?
            .iter()
            .copied()
            .find(|id| self.world_2d.tilemap(*id).is_some())
    }

    fn drain_tilemap_deltas(&mut self) {
        if self.tilemap_deltas.is_empty() {
            return;
        }
        let deltas = std::mem::take(&mut self.tilemap_deltas);
        for delta in deltas {
            let Some(collider) = self.tilemap_collider_2d(delta.entity) else {
                continue;
            };
            match delta.kind {
                TilemapDeltaKind::Add => {
                    self.world_2d
                        .set_tilemap_tile(collider, delta.cell, TileColliderType2D::Grid);
                }
                TilemapDeltaKind::Remove => {
                    self.world_2d.remove_tilemap_tile(collider, delta.cell);
                }
                TilemapDeltaKind::Clear(cells) => {
                    for cell in cells {
                        self.world_2d.remove_tilemap_tile(collider, cell);
                    }
                }
            }
        }
    }

    pub fn set_joint_3d(
        &mut self,
        entity: EntityId,
        slot: u32,
        joint: Joint3D,
    ) -> Result<JointId3D, PhysicsError> {
        if let Some(prev) = self.joints_3d.remove(&(entity, slot)) {
            self.world_3d.remove_joint_3d(prev);
        }
        let id = self.world_3d.add_joint_3d(joint)?;
        self.joints_3d.insert((entity, slot), id);
        Ok(id)
    }

    pub fn remove_joint_3d(&mut self, entity: EntityId, slot: u32) -> bool {
        self.joints_3d
            .remove(&(entity, slot))
            .is_some_and(|id| self.world_3d.remove_joint_3d(id))
    }

    pub fn joint_id_3d(&self, entity: EntityId, slot: u32) -> Option<JointId3D> {
        self.joints_3d.get(&(entity, slot)).copied()
    }

    pub fn set_joint_2d(&mut self, entity: EntityId, slot: u32, joint: Joint2D) -> JointId2D {
        if let Some(prev) = self.joints_2d.remove(&(entity, slot)) {
            self.world_2d.remove_joint(prev);
        }
        let id = self.world_2d.add_joint(joint);
        self.joints_2d.insert((entity, slot), id);
        id
    }

    pub fn remove_joint_2d(&mut self, entity: EntityId, slot: u32) -> bool {
        self.joints_2d
            .remove(&(entity, slot))
            .is_some_and(|id| self.world_2d.remove_joint(id))
    }

    pub fn ensure_world_anchor_2d(&mut self) -> BodyId2D {
        if let Some(id) = self.world_anchor_2d
            && self.world_2d.body(id).is_some()
        {
            return id;
        }
        let id = self
            .world_2d
            .add_body(BodyDesc2D::static_body(EntityId::new(u64::MAX), [0.0, 0.0]));
        self.world_anchor_2d = Some(id);
        id
    }

    pub fn summary(&self) -> PhysicsWorldSummary {
        PhysicsWorldSummary {
            body_count_3d: self.world_3d.body_count(),
            gravity_3d: self.world_3d.gravity(),
            gravity_2d: self.world_2d.gravity(),
        }
    }

    pub fn add_body_3d(&mut self, entity: EntityId, desc: BodyDesc) -> Result<(), PhysicsError> {
        self.world_3d.add_body(entity, desc)
    }

    pub fn set_collision_detection_mode_3d(
        &mut self,
        entity: EntityId,
        mode: CollisionDetectionMode3D,
    ) -> Result<(), PhysicsError> {
        self.world_3d.set_collision_detection_mode(entity, mode)
    }

    pub fn inspect_body_3d(&self, entity: EntityId) -> Option<BodySnapshot3D> {
        Some(BodySnapshot3D {
            entity,
            role: self.world_3d.body_role(entity)?,
            position: self.world_3d.position(entity)?,
            velocity: self.world_3d.velocity(entity)?,
        })
    }

    pub fn step_3d(
        &mut self,
        delta_seconds: f64,
    ) -> Result<(Vec<CollisionEvent>, Vec<TriggerEvent>), PhysicsError> {
        self.step_vehicles_3d(delta_seconds);
        self.world_3d.step(delta_seconds)?;
        self.step_articulations_3d(delta_seconds);
        self.step_cloths_3d(delta_seconds);
        Ok((
            self.world_3d.drain_events(),
            self.world_3d.drain_trigger_events(),
        ))
    }
    /// The cloths simulate after the bodies, so they collide against the
    /// poses the step produced.
    fn step_cloths_3d(&mut self, delta_seconds: f64) {
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return;
        }
        let world = &self.world_3d;
        for (_, cloth) in &mut self.cloths {
            // A cloth whose collider left the world keeps its own motion;
            // the error it reports is not the world's to resolve here.
            let _ = cloth.simulate(world, delta_seconds);
        }
    }

    fn step_vehicles_3d(&mut self, delta_seconds: f64) {
        let world = &mut self.world_3d;
        for (entity, vehicle) in &mut self.vehicles {
            let Some(position) = world.position(*entity) else {
                continue;
            };
            let Some(rotation) = world.rotation(*entity) else {
                continue;
            };
            vehicle.set_pose(position, rotation);
            vehicle.set_motion(
                world.velocity(*entity).unwrap_or([0.0; 3]),
                world.angular_velocity(*entity).unwrap_or([0.0; 3]),
            );
            // The world already applies gravity to the body, so the vehicle
            // only adds the tire and suspension forces.
            let Ok((force, torque)) = vehicle.tire_and_suspension_forces(world, delta_seconds)
            else {
                continue;
            };
            let _ = world.add_force(*entity, force, ForceMode::Force);
            let _ = world.add_torque(*entity, torque, ForceMode::Force);
        }
    }

    fn step_articulations_3d(&mut self, delta_seconds: f64) {
        let world = &mut self.world_3d;
        for (_, articulation) in &mut self.articulations {
            let _ = articulation.step(world, delta_seconds);
        }
    }

    /// The cloth the entity owns, if the scene gave it one.
    pub fn cloth(&self, entity: EntityId) -> Option<&Cloth> {
        self.cloths
            .iter()
            .find(|(existing, _)| *existing == entity)
            .map(|(_, cloth)| cloth)
    }

    /// The cloth the entity owns, for the runtime to tune.
    pub fn cloth_mut(&mut self, entity: EntityId) -> Option<&mut Cloth> {
        self.cloths
            .iter_mut()
            .find(|(existing, _)| *existing == entity)
            .map(|(_, cloth)| cloth)
    }

    /// Replaces the cloth the entity owns.
    pub fn set_cloth(&mut self, entity: EntityId, cloth: Cloth) {
        self.cloths.retain(|(existing, _)| *existing != entity);
        self.cloths.push((entity, cloth));
    }

    /// Drops the cloth the entity owns.
    pub fn remove_cloth(&mut self, entity: EntityId) -> bool {
        let before = self.cloths.len();
        self.cloths.retain(|(existing, _)| *existing != entity);
        self.cloths.len() != before
    }

    pub fn set_vehicle(&mut self, entity: EntityId, vehicle: Vehicle) {
        self.vehicles.retain(|(existing, _)| *existing != entity);
        // The wheel suspension cast must not hit the body the wheels belong to.
        self.vehicles
            .push((entity, vehicle.with_excluded_entity(entity)));
    }

    pub fn vehicle_mut(&mut self, entity: EntityId) -> Option<&mut Vehicle> {
        self.vehicles
            .iter_mut()
            .find(|(existing, _)| *existing == entity)
            .map(|(_, vehicle)| vehicle)
    }

    pub fn vehicle(&self, entity: EntityId) -> Option<&Vehicle> {
        self.vehicles
            .iter()
            .find(|(existing, _)| *existing == entity)
            .map(|(_, vehicle)| vehicle)
    }

    pub fn set_articulation(&mut self, entity: EntityId, articulation: ArticulationBody) {
        self.articulations
            .retain(|(existing, _)| *existing != entity);
        self.articulations.push((entity, articulation));
    }

    pub fn articulation_mut(&mut self, entity: EntityId) -> Option<&mut ArticulationBody> {
        self.articulations
            .iter_mut()
            .find(|(existing, _)| *existing == entity)
            .map(|(_, articulation)| articulation)
    }

    pub fn articulation(&self, entity: EntityId) -> Option<&ArticulationBody> {
        self.articulations
            .iter()
            .find(|(existing, _)| *existing == entity)
            .map(|(_, articulation)| articulation)
    }

    pub fn remove_articulation(&mut self, entity: EntityId) -> bool {
        let before = self.articulations.len();
        self.articulations
            .retain(|(existing, _)| *existing != entity);
        self.articulations.len() != before
    }

    pub fn interpolation_alpha_3d(&self) -> f64 {
        self.interpolation_alpha_3d
    }

    pub fn set_interpolation_alpha_3d(&mut self, alpha: f64) {
        self.interpolation_alpha_3d = alpha.clamp(0.0, 1.0);
    }

    pub fn presented_pose_3d(&self, entity: EntityId) -> Option<([f64; 3], [f64; 4])> {
        self.world_3d
            .interpolated_pose(entity, self.interpolation_alpha_3d)
    }

    pub fn set_layer_collision_3d(&mut self, layer_a: usize, layer_b: usize, enabled: bool) {
        let mut matrix = self.world_3d.collision_matrix().clone();
        matrix.set_enabled(layer_a, layer_b, enabled);
        self.world_3d.set_collision_matrix(matrix);
    }

    pub fn set_layer_collision_matrix_3d(&mut self, source: &CollisionMatrix) {
        self.world_3d.set_collision_matrix(source.clone());
    }

    pub fn layer_collision_enabled_3d(&self, layer_a: usize, layer_b: usize) -> bool {
        self.world_3d
            .collision_matrix()
            .is_enabled(layer_a, layer_b)
    }

    pub fn set_solver_settings_3d(&mut self, settings: SolverSettings) {
        self.world_3d.set_solver_settings(settings);
    }

    pub fn raycast_3d(
        &self,
        origin: [f64; 3],
        direction: [f64; 3],
        max_distance: f64,
        layer_mask: u32,
    ) -> Vec<QueryHit> {
        self.world_3d
            .raycast(origin, direction, max_distance, layer_mask)
    }

    pub fn route_3d_message(
        &self,
        message: CollisionMessage,
        object_a: &PhysicsObject,
        object_b: &PhysicsObject,
    ) -> Vec<MessageDelivery> {
        if !message_is_eligible(object_a, object_b, self.world_3d.collision_matrix()) {
            return Vec::new();
        }
        route_message(message, object_a, object_b)
    }

    pub fn add_body_2d(&mut self, desc: BodyDesc2D) -> BodyId2D {
        let entity = desc.game_object;
        let id = self.world_2d.add_body(desc);
        self.bodies_2d.insert(entity, id);
        id
    }

    pub fn add_collider_2d(&mut self, desc: ColliderDesc2D) -> ColliderId2D {
        let entity = desc.game_object;
        let id = self.world_2d.add_collider(desc);
        self.colliders_2d.entry(entity).or_default().push(id);
        id
    }

    pub fn set_capsule_collider_2d(&mut self, entity: EntityId, desc: ColliderDesc2D) -> bool {
        let existing = self.colliders_2d.get(&entity).and_then(|ids| {
            ids.iter().copied().find(|id| {
                self.world_2d
                    .collider(*id)
                    .is_some_and(|collider| matches!(&collider.shape, Shape2D::Capsule { .. }))
            })
        });
        if let Some(existing) = existing {
            let Some(collider) = self.world_2d.collider_mut(existing) else {
                return false;
            };
            collider.shape = desc.shape;
            collider.is_trigger = desc.is_trigger;
            collider.layer = desc.layer;
            collider.attached_body = desc.attached_body;
            let _ = self.world_2d.set_collider_offset(existing, desc.offset);
            return true;
        }
        self.add_collider_2d(desc);
        true
    }

    pub fn set_polygon_collider_2d(&mut self, entity: EntityId, desc: ColliderDesc2D) -> bool {
        let existing = self.colliders_2d.get(&entity).and_then(|ids| {
            ids.iter().copied().find(|id| {
                self.world_2d
                    .collider(*id)
                    .is_some_and(|collider| matches!(&collider.shape, Shape2D::Polygon { .. }))
            })
        });
        if let Some(existing) = existing {
            let Some(collider) = self.world_2d.collider_mut(existing) else {
                return false;
            };
            collider.shape = desc.shape;
            collider.is_trigger = desc.is_trigger;
            collider.layer = desc.layer;
            collider.attached_body = desc.attached_body;
            let _ = self.world_2d.set_collider_offset(existing, desc.offset);
            return true;
        }
        self.add_collider_2d(desc);
        true
    }

    pub fn set_edge_collider_2d(&mut self, entity: EntityId, desc: ColliderDesc2D) -> bool {
        let existing = self.colliders_2d.get(&entity).and_then(|ids| {
            ids.iter().copied().find(|id| {
                self.world_2d.collider(*id).is_some_and(|collider| {
                    matches!(&collider.shape, Shape2D::Edge { .. })
                        || matches!(
                            &collider.shape,
                            Shape2D::Composite { shapes }
                                if !shapes.is_empty()
                                    && shapes.iter().all(|s| matches!(s, Shape2D::Edge { .. }))
                        )
                })
            })
        });
        if let Some(existing) = existing {
            let Some(collider) = self.world_2d.collider_mut(existing) else {
                return false;
            };
            collider.shape = desc.shape;
            collider.is_trigger = desc.is_trigger;
            collider.layer = desc.layer;
            collider.attached_body = desc.attached_body;
            let _ = self.world_2d.set_collider_offset(existing, desc.offset);
            return true;
        }
        self.add_collider_2d(desc);
        true
    }

    pub fn body_id_2d(&self, entity: EntityId) -> Option<BodyId2D> {
        self.bodies_2d.get(&entity).copied()
    }

    pub fn collider_ids_2d(&self, entity: EntityId) -> &[ColliderId2D] {
        self.colliders_2d
            .get(&entity)
            .map_or(&[][..], |ids| ids.as_slice())
    }

    pub fn collider_game_object_2d(&self, collider: ColliderId2D) -> Option<EntityId> {
        self.world_2d
            .collider(collider)
            .map(|collider| collider.game_object)
    }

    pub fn body_position_2d(&self, entity: EntityId) -> Option<[f32; 2]> {
        let id = self.body_id_2d(entity)?;
        self.world_2d.body(id).map(|body| body.position)
    }

    pub fn body_velocity_2d(&self, entity: EntityId) -> Option<[f32; 2]> {
        let id = self.body_id_2d(entity)?;
        self.world_2d.body(id).map(|body| body.linear_velocity)
    }

    pub fn set_body_velocity_2d(&mut self, entity: EntityId, velocity: [f32; 2]) -> bool {
        let Some(id) = self.body_id_2d(entity) else {
            return false;
        };
        let Some(body) = self.world_2d.body_mut(id) else {
            return false;
        };
        body.linear_velocity = velocity;
        true
    }

    pub fn move_body_position_2d(&mut self, entity: EntityId, target: [f32; 2]) -> bool {
        let Some(id) = self.body_id_2d(entity) else {
            return false;
        };
        let is_dynamic = self.world_2d.body(id).is_some_and(|body| body.is_dynamic());
        if is_dynamic {
            if !self.world_2d.set_body_position(id, target) {
                return false;
            }
            if let Some(body) = self.world_2d.body_mut(id) {
                body.wake_up();
            }
            return true;
        }
        let Some(body) = self.world_2d.body_mut(id) else {
            return false;
        };
        body.move_position(target);
        self.stick_touching_riders_to_kinematic_carrier_2d(id);
        true
    }

    fn colliders_for_body_2d(&self, body_id: BodyId2D) -> Vec<ColliderId2D> {
        self.colliders_2d
            .values()
            .flatten()
            .copied()
            .filter(|cid| {
                self.world_2d
                    .collider(*cid)
                    .is_some_and(|col| col.attached_body == Some(body_id))
            })
            .collect()
    }

    fn stick_touching_riders_to_kinematic_carrier_2d(&mut self, carrier_id: BodyId2D) {
        if !self
            .world_2d
            .body(carrier_id)
            .is_some_and(|b| b.is_kinematic())
        {
            return;
        }
        let carrier_colliders = self.colliders_for_body_2d(carrier_id);
        let mut riders_to_stick = Vec::new();
        for other_id in self.bodies_2d.values().copied() {
            if other_id == carrier_id
                || !self.world_2d.body(other_id).is_some_and(|b| b.is_dynamic())
            {
                continue;
            }
            let rider_colliders = self.colliders_for_body_2d(other_id);
            let supported_from_below = rider_colliders.iter().any(|rc| {
                carrier_colliders
                    .iter()
                    .any(|cc| self.world_2d.is_touching(*rc, *cc))
                    && self
                        .world_2d
                        .get_contacts(*rc)
                        .iter()
                        .any(|c| c.normal[1] > 0.7)
            });
            if supported_from_below && self.world_2d.rider_carrier(other_id) != Some(carrier_id) {
                riders_to_stick.push(other_id);
            }
        }
        for rider_id in riders_to_stick {
            self.world_2d.stick_rider(rider_id, carrier_id);
        }
    }

    pub fn set_body_simulated_2d(&mut self, entity: EntityId, simulated: bool) -> bool {
        let Some(id) = self.body_id_2d(entity) else {
            return false;
        };
        let Some(body) = self.world_2d.body_mut(id) else {
            return false;
        };
        body.simulated = simulated;
        true
    }

    pub fn set_body_mass_2d(&mut self, entity: EntityId, mass: f32) -> bool {
        let Some(id) = self.body_id_2d(entity) else {
            return false;
        };
        let Some(body) = self.world_2d.body_mut(id) else {
            return false;
        };
        body.mass = mass;
        true
    }

    pub fn set_body_gravity_scale_2d(&mut self, entity: EntityId, gravity_scale: f32) -> bool {
        let Some(id) = self.body_id_2d(entity) else {
            return false;
        };
        let Some(body) = self.world_2d.body_mut(id) else {
            return false;
        };
        body.gravity_scale = gravity_scale;
        true
    }

    pub fn set_body_type_2d(&mut self, entity: EntityId, body_type: BodyType2D) -> bool {
        let Some(id) = self.body_id_2d(entity) else {
            return false;
        };
        let Some(body) = self.world_2d.body_mut(id) else {
            return false;
        };
        body.body_type = body_type;
        true
    }

    pub fn set_body_interpolation_2d(
        &mut self,
        entity: EntityId,
        interpolation: RigidbodyInterpolation2D,
    ) -> bool {
        let Some(id) = self.body_id_2d(entity) else {
            return false;
        };
        let Some(body) = self.world_2d.body_mut(id) else {
            return false;
        };
        body.interpolation = interpolation;
        true
    }

    pub fn set_body_collision_detection_mode_2d(
        &mut self,
        entity: EntityId,
        mode: CollisionDetectionMode2D,
    ) -> bool {
        let Some(id) = self.body_id_2d(entity) else {
            return false;
        };
        let Some(body) = self.world_2d.body_mut(id) else {
            return false;
        };
        body.collision_detection_mode = mode;
        true
    }

    pub fn set_body_constraints_2d(&mut self, entity: EntityId, constraints: u32) -> bool {
        let Some(id) = self.body_id_2d(entity) else {
            return false;
        };
        let Some(body) = self.world_2d.body_mut(id) else {
            return false;
        };
        body.freeze_rotation = constraints & FREEZE_ROTATION_CONSTRAINT_2D != 0;
        true
    }

    pub fn set_effector_2d(&mut self, collider: ColliderId2D, effector: Effector2D) -> bool {
        if self.world_2d.collider(collider).is_none() {
            return false;
        }
        self.world_2d.clear_effectors(collider);
        self.world_2d.attach_effector(collider, effector);
        true
    }

    pub fn set_platform_effector_2d(
        &mut self,
        collider: ColliderId2D,
        effector: PlatformEffector2D,
    ) -> bool {
        self.set_effector_2d(collider, Effector2D::Platform(effector))
    }

    pub fn set_surface_effector_2d(
        &mut self,
        collider: ColliderId2D,
        effector: SurfaceEffector2D,
    ) -> bool {
        self.set_effector_2d(collider, Effector2D::Surface(effector))
    }

    pub fn set_area_effector_2d(
        &mut self,
        collider: ColliderId2D,
        effector: AreaEffector2D,
    ) -> bool {
        self.set_effector_2d(collider, Effector2D::Area(effector))
    }

    pub fn set_point_effector_2d(
        &mut self,
        collider: ColliderId2D,
        effector: PointEffector2D,
    ) -> bool {
        self.set_effector_2d(collider, Effector2D::Point(effector))
    }

    pub fn set_buoyancy_effector_2d(
        &mut self,
        collider: ColliderId2D,
        effector: BuoyancyEffector2D,
    ) -> bool {
        self.set_effector_2d(collider, Effector2D::Buoyancy(effector))
    }

    /// The entity of every registered 2D body, in registration order.
    pub fn registered_bodies_2d(&self) -> Vec<EntityId> {
        self.bodies_2d.keys().copied().collect()
    }

    pub fn inspect_body_2d(&self, id: BodyId2D) -> Option<BodySnapshot2D> {
        let body = self.world_2d.body(id)?;
        Some(BodySnapshot2D {
            id,
            game_object: body.game_object,
            body_type: body.body_type,
            position: body.position,
            rotation: body.rotation,
            linear_velocity: body.linear_velocity,
            simulated: body.simulated,
            sleeping: body.sleeping,
        })
    }

    pub fn step_2d(&mut self, delta_seconds: f32) -> Vec<RoutedMessage2D> {
        self.drain_tilemap_deltas();
        self.world_2d.step(delta_seconds);
        self.world_2d.drain_messages()
    }

    pub fn step_2d_contacts(&mut self, delta_seconds: f32) -> Vec<ContactEvent> {
        let messages = self.step_2d(delta_seconds);
        messages
            .iter()
            .map(|message| ContactEvent {
                a: message.recipient,
                b: self
                    .world_2d
                    .collider(message.other_collider)
                    .map_or(message.recipient, |collider| collider.game_object),
                trigger: message.kind.is_trigger(),
                phase: message.kind.phase(),
                is_2d: true,
                contacts: message.contacts.clone(),
                relative_velocity: message.relative_velocity,
            })
            .collect()
    }

    pub fn ignore_layer_collision_2d(&mut self, layer_a: u8, layer_b: u8, ignore: bool) {
        self.world_2d
            .ignore_layer_collision(layer_a, layer_b, ignore);
    }

    pub fn ignore_collision_2d(
        &mut self,
        collider_a: ColliderId2D,
        collider_b: ColliderId2D,
        ignore: bool,
    ) {
        self.world_2d
            .ignore_collision(collider_a, collider_b, ignore);
    }

    pub fn raycast_2d(
        &self,
        origin: [f32; 2],
        direction: [f32; 2],
        max_distance: f32,
        filter: ContactFilter2D,
    ) -> Vec<RaycastHit2D> {
        self.world_2d
            .raycast(origin, direction, max_distance, filter)
    }

    pub fn box_cast_2d(
        &self,
        center: [f32; 2],
        half_extents: [f32; 2],
        angle: f32,
        direction: [f32; 2],
        distance: f32,
        filter: ContactFilter2D,
    ) -> Vec<RaycastHit2D> {
        self.world_2d
            .box_cast(center, half_extents, angle, direction, distance, filter)
    }

    pub fn overlap_point_2d(&self, point: [f32; 2], filter: ContactFilter2D) -> Vec<ColliderId2D> {
        self.world_2d.overlap_point(point, filter)
    }

    pub fn overlap_circle_2d(
        &self,
        center: [f32; 2],
        radius: f32,
        filter: ContactFilter2D,
    ) -> Vec<ColliderId2D> {
        self.world_2d.overlap_circle(center, radius, filter)
    }

    pub fn overlap_box_2d(
        &self,
        center: [f32; 2],
        half_extents: [f32; 2],
        angle: f32,
        filter: ContactFilter2D,
    ) -> Vec<ColliderId2D> {
        self.world_2d
            .overlap_box(center, half_extents, angle, filter)
    }

    pub fn matrix_3d(&self) -> &CollisionMatrix {
        self.world_3d.collision_matrix()
    }
}
