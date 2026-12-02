use std::collections::{BTreeMap, HashMap, HashSet};

use rapier2d::dynamics::{
    CCDSolver, ImpulseJointSet, IntegrationParameters, IslandManager, MultibodyJointSet,
    RigidBodyActivation, RigidBodyBuilder, RigidBodyHandle, RigidBodySet, SoftBodySet,
};
use rapier2d::geometry::{
    ActiveCollisionTypes, BroadPhaseBvh, ColliderBuilder, ColliderHandle, ColliderSet, ContactPair,
    NarrowPhase, SharedShape, SolverFlags,
};
use rapier2d::math::{Pose, Vector};
use rapier2d::pipeline::{
    ActiveHooks, ContactModificationContext, PairFilterContext, PhysicsHooks, PhysicsPipeline,
};

use crate::matrix::CollisionMatrix;
use crate::two_d::body::{BodyDesc2D, BodyId2D, BodyType2D, CollisionDetectionMode2D};
use crate::two_d::collider::{
    capsule_half_segment, ColliderDesc2D, ColliderId2D, PhysicsMaterial2D, Shape2D,
};
use crate::two_d::effector::PlatformEffector2D;

pub(crate) fn vector2(value: [f32; 2]) -> Vector {
    Vector::new(value[0], value[1])
}

pub(crate) fn shared_shape(shape: &Shape2D) -> Option<SharedShape> {
    match shape {
        Shape2D::Circle { radius } => Some(SharedShape::ball(*radius)),
        Shape2D::Box { half_extents } => {
            Some(SharedShape::cuboid(half_extents[0], half_extents[1]))
        }
        Shape2D::Capsule {
            radius,
            height,
            direction,
        } => {
            let half_segment = capsule_half_segment(*radius, *height);
            let radius = *radius;
            Some(if *direction == 0 {
                SharedShape::capsule_x(half_segment, radius)
            } else {
                SharedShape::capsule_y(half_segment, radius)
            })
        }
        Shape2D::Edge { start, end } => Some(SharedShape::segment(vector2(*start), vector2(*end))),
        Shape2D::Polygon { vertices } => {
            let points: Vec<Vector> = vertices.iter().map(|v| vector2(*v)).collect();
            SharedShape::convex_hull(&points)
        }
        Shape2D::Composite { shapes } => {
            let mut parts = Vec::with_capacity(shapes.len());
            for sub_shape in shapes {
                let Some(shape) = shared_shape(sub_shape) else {
                    continue;
                };
                parts.push((Pose::identity(), shape));
            }
            if parts.is_empty() {
                return None;
            }
            Some(SharedShape::compound(parts))
        }
    }
}

fn unity_friction(first: f32, second: f32) -> f32 {
    (first * second).sqrt()
}

fn unity_restitution(first: f32, second: f32) -> f32 {
    0.5 * (first + second)
}

struct UnityHooks<'a> {
    layers: &'a HashMap<ColliderHandle, u8>,
    platforms: &'a HashMap<ColliderHandle, PlatformEffector2D>,
    matrix: &'a CollisionMatrix,
    ids: &'a HashMap<ColliderHandle, ColliderId2D>,
    touching: &'a HashSet<(ColliderId2D, ColliderId2D)>,
}

impl UnityHooks<'_> {
    fn layer(&self, collider: ColliderHandle) -> u8 {
        self.layers.get(&collider).copied().unwrap_or(0)
    }

    fn layers_enabled(&self, first: ColliderHandle, second: ColliderHandle) -> bool {
        self.matrix
            .is_enabled(self.layer(first) as usize, self.layer(second) as usize)
    }

    fn world_position(context: &PairFilterContext, collider: ColliderHandle) -> Vector {
        // rapier keeps the collider pose in world space: it already carries the parent
        // body's transform, so it must not be composed a second time.
        context.colliders[collider].translation()
    }

    fn world_velocity(context: &PairFilterContext, collider: ColliderHandle) -> Vector {
        match context.colliders[collider].parent() {
            Some(parent) => context.bodies[parent].linvel(),
            None => Vector::ZERO,
        }
    }

    fn collider_angle(context: &PairFilterContext, collider: ColliderHandle) -> f32 {
        context.colliders[collider].rotation().angle()
    }

    fn platform_passes_through(
        &self,
        context: &PairFilterContext,
        platform: ColliderHandle,
        other: ColliderHandle,
    ) -> bool {
        let Some(effector) = self.platforms.get(&platform) else {
            return false;
        };
        if !effector.allows_layer(self.layer(other)) {
            return true;
        }
        if self.already_touching(platform, other) {
            return false;
        }
        let relative_velocity =
            Self::world_velocity(context, other) - Self::world_velocity(context, platform);
        let relative_position =
            Self::world_position(context, other) - Self::world_position(context, platform);
        effector.should_pass_through(
            Self::collider_angle(context, platform),
            [relative_position.x, relative_position.y],
            [relative_velocity.x, relative_velocity.y],
        )
    }

    fn already_touching(&self, first: ColliderHandle, second: ColliderHandle) -> bool {
        let (Some(id_first), Some(id_second)) = (self.ids.get(&first), self.ids.get(&second))
        else {
            return false;
        };
        let key = if id_first <= id_second {
            (*id_first, *id_second)
        } else {
            (*id_second, *id_first)
        };
        self.touching.contains(&key)
    }

    fn side_rules(
        &self,
        colliders: &ColliderSet,
        first: ColliderHandle,
        second: ColliderHandle,
        normal: [f32; 2],
    ) -> Option<(bool, bool)> {
        if let Some(effector) = self.platforms.get(&first) {
            if effector.is_side_contact(Self::angle_of(colliders, first), normal) {
                return Some((effector.use_side_friction, effector.use_side_bounce));
            }
        }
        if let Some(effector) = self.platforms.get(&second) {
            let flipped = [-normal[0], -normal[1]];
            if effector.is_side_contact(Self::angle_of(colliders, second), flipped) {
                return Some((effector.use_side_friction, effector.use_side_bounce));
            }
        }
        None
    }

    fn angle_of(colliders: &ColliderSet, collider: ColliderHandle) -> f32 {
        colliders[collider].rotation().angle()
    }
}

fn material_of(colliders: &ColliderSet, collider: ColliderHandle) -> (f32, f32) {
    let material = colliders[collider].material();
    (material.friction, material.restitution)
}

impl PhysicsHooks for UnityHooks<'_> {
    fn filter_contact_pair(&self, context: &PairFilterContext) -> Option<SolverFlags> {
        if !self.layers_enabled(context.collider1, context.collider2) {
            return None;
        }
        if self.platform_passes_through(context, context.collider1, context.collider2)
            || self.platform_passes_through(context, context.collider2, context.collider1)
        {
            return None;
        }
        Some(SolverFlags::COMPUTE_RIGID_IMPULSES)
    }

    fn filter_intersection_pair(&self, context: &PairFilterContext) -> bool {
        self.layers_enabled(context.collider1, context.collider2)
    }

    fn modify_solver_contacts(&self, context: &mut ContactModificationContext) {
        let first = context.collider1;
        let second = context.collider2;
        let colliders = context.colliders;
        let first_material = material_of(colliders, first);
        let second_material = material_of(colliders, second);
        let Some(manifold) = context.rigid_mut() else {
            return;
        };
        *manifold.friction = unity_friction(first_material.0, second_material.0);
        *manifold.restitution = unity_restitution(first_material.1, second_material.1);
        let normal = *manifold.normal;
        let normal = [normal.x, normal.y];
        if let Some((use_side_friction, use_side_bounce)) =
            self.side_rules(colliders, first, second, normal)
        {
            if !use_side_friction {
                *manifold.friction = 0.0;
            }
            if !use_side_bounce {
                *manifold.restitution = 0.0;
            }
        }
    }
}

fn mass_properties(mass: f32) -> rapier2d::dynamics::MassProperties {
    rapier2d::dynamics::MassProperties::new(Vector::ZERO, mass, mass)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BodyState2D {
    pub(crate) position: [f32; 2],
    pub(crate) rotation: f32,
    pub(crate) linear_velocity: [f32; 2],
    pub(crate) angular_velocity: f32,
    pub(crate) sleeping: bool,
}

pub(crate) struct Backend {
    pipeline: PhysicsPipeline,
    islands: IslandManager,
    broad_phase: BroadPhaseBvh,
    narrow_phase: NarrowPhase,
    bodies: RigidBodySet,
    colliders: ColliderSet,
    impulse_joints: ImpulseJointSet,
    multibody_joints: MultibodyJointSet,
    soft_bodies: SoftBodySet,
    ccd_solver: CCDSolver,
    integration: IntegrationParameters,
    body_handles: BTreeMap<BodyId2D, RigidBodyHandle>,
    collider_handles: BTreeMap<ColliderId2D, ColliderHandle>,
    collider_ids: HashMap<ColliderHandle, ColliderId2D>,
    layers: HashMap<ColliderHandle, u8>,
    touching: HashSet<(ColliderId2D, ColliderId2D)>,
    linear_sleep_threshold: f32,
}

impl Default for Backend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend {
    pub(crate) fn new() -> Self {
        Self {
            pipeline: PhysicsPipeline::new(),
            islands: IslandManager::new(),
            broad_phase: BroadPhaseBvh::new(),
            narrow_phase: NarrowPhase::new(),
            bodies: RigidBodySet::new(),
            colliders: ColliderSet::new(),
            impulse_joints: ImpulseJointSet::new(),
            multibody_joints: MultibodyJointSet::new(),
            soft_bodies: SoftBodySet::new(),
            ccd_solver: CCDSolver::new(),
            integration: IntegrationParameters {
                max_ccd_substeps: 0,
                ..IntegrationParameters::default()
            },
            body_handles: BTreeMap::new(),
            collider_handles: BTreeMap::new(),
            collider_ids: HashMap::new(),
            layers: HashMap::new(),
            touching: HashSet::new(),
            linear_sleep_threshold: RigidBodyActivation::default()
                .normalized_linear_threshold,
        }
    }

    pub(crate) fn collider_handle(&self, id: ColliderId2D) -> Option<ColliderHandle> {
        self.collider_handles.get(&id).copied()
    }

    pub(crate) fn contact_pair(
        &self,
        first: ColliderHandle,
        second: ColliderHandle,
    ) -> Option<&ContactPair> {
        self.narrow_phase.contact_pair(first, second)
    }

    pub(crate) fn set_touching<'a>(
        &mut self,
        pairs: impl Iterator<Item = &'a (ColliderId2D, ColliderId2D)>,
    ) {
        self.touching.clear();
        for (first, second) in pairs {
            self.touching.insert((*first, *second));
        }
    }

    pub(crate) fn add_body(&mut self, id: BodyId2D, desc: &BodyDesc2D) {
        let builder = match desc.body_type {
            BodyType2D::Dynamic => RigidBodyBuilder::dynamic(),
            BodyType2D::Kinematic => RigidBodyBuilder::kinematic_velocity_based(),
            BodyType2D::Static => RigidBodyBuilder::fixed(),
        };
        let mut builder = builder
            .pose(Pose::new(vector2(desc.position), desc.rotation))
            .gravity_scale(desc.gravity_scale)
            .linear_damping(desc.linear_drag)
            .angular_damping(desc.angular_drag)
            .ccd_enabled(desc.collision_detection_mode == CollisionDetectionMode2D::Continuous)
            .can_sleep(desc.sleep_mode != crate::two_d::body::RigidbodySleepMode2D::NeverSleep);
        if desc.body_type == BodyType2D::Dynamic {
            builder = builder
                .linvel(vector2(desc.linear_velocity))
                .angvel(desc.angular_velocity)
                .additional_mass_properties(mass_properties(desc.mass));
            if desc.freeze_rotation {
                builder = builder.lock_rotations();
            }
        }
        let handle = self.bodies.insert(builder.build());
        self.bodies[handle].recompute_mass_properties_from_colliders(&self.colliders);
        if desc.sleep_mode == crate::two_d::body::RigidbodySleepMode2D::StartAsleep {
            self.bodies[handle].sleep();
        }
        self.body_handles.insert(id, handle);
    }

    pub(crate) fn remove_body(&mut self, id: BodyId2D) {
        let Some(handle) = self.body_handles.remove(&id) else {
            return;
        };
        let owned: Vec<ColliderHandle> = self
            .collider_handles
            .values()
            .copied()
            .filter(|collider| {
                self.colliders
                    .get(*collider)
                    .and_then(|collider| collider.parent())
                    .is_some_and(|parent| parent == handle)
            })
            .collect();
        for collider in owned {
            if self
                .colliders
                .remove(
                    collider,
                    &mut self.islands,
                    &mut self.bodies,
                    &mut self.soft_bodies,
                    true,
                )
                .is_some()
            {
                self.layers.remove(&collider);
                self.collider_ids.remove(&collider);
            }
            self.collider_handles.retain(|_, value| *value != collider);
        }
        self.bodies.remove(
            handle,
            &mut self.islands,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.soft_bodies,
            true,
        );
    }

    pub(crate) fn add_collider(
        &mut self,
        id: ColliderId2D,
        desc: &ColliderDesc2D,
        material: PhysicsMaterial2D,
        layer: u8,
        body: Option<BodyId2D>,
    ) {
        let Some(shape) = shared_shape(&desc.shape) else {
            return;
        };
        let builder = ColliderBuilder::new(shape)
            .position(Pose::new(vector2(desc.offset), desc.rotation))
            .friction(material.friction)
            .restitution(material.bounciness)
            .sensor(desc.is_trigger)
            .mass(0.0)
            .active_collision_types(ActiveCollisionTypes::all())
            .active_hooks(
                ActiveHooks::FILTER_CONTACT_PAIRS
                    | ActiveHooks::FILTER_INTERSECTION_PAIR
                    | ActiveHooks::MODIFY_SOLVER_CONTACTS,
            );
        let handle = match body.and_then(|body| self.body_handles.get(&body).copied()) {
            Some(body_handle) => {
                self.colliders
                    .insert_with_parent(builder.build(), body_handle, &mut self.bodies)
            }
            None => self.colliders.insert(builder.build()),
        };
        self.layers.insert(handle, layer);
        self.collider_ids.insert(handle, id);
        self.collider_handles.insert(id, handle);
        if let Some(parent) = self.colliders.get(handle).and_then(|c| c.parent()) {
            self.bodies[parent].recompute_mass_properties_from_colliders(&self.colliders);
        }
    }

    pub(crate) fn remove_collider(&mut self, id: ColliderId2D) {
        let Some(handle) = self.collider_handles.remove(&id) else {
            return;
        };
        if self
            .colliders
            .remove(
                handle,
                &mut self.islands,
                &mut self.bodies,
                &mut self.soft_bodies,
                true,
            )
            .is_some()
        {
            self.layers.remove(&handle);
            self.collider_ids.remove(&handle);
        }
    }

    pub(crate) fn set_collider_shape(&mut self, id: ColliderId2D, shape: &Shape2D) {
        let Some(handle) = self.collider_handles.get(&id).copied() else {
            return;
        };
        let Some(shape) = shared_shape(shape) else {
            return;
        };
        if let Some(collider) = self.colliders.get_mut(handle) {
            collider.set_shape(shape);
        }
    }

    pub(crate) fn set_collider_material(&mut self, id: ColliderId2D, material: PhysicsMaterial2D) {
        let Some(handle) = self.collider_handles.get(&id).copied() else {
            return;
        };
        if let Some(collider) = self.colliders.get_mut(handle) {
            collider.set_friction(material.friction);
            collider.set_restitution(material.bounciness);
        }
    }

    pub(crate) fn set_body_pose(
        &mut self,
        id: BodyId2D,
        position: [f32; 2],
        rotation: f32,
        wake: bool,
    ) {
        let Some(handle) = self.body_handles.get(&id).copied() else {
            return;
        };
        let body = &mut self.bodies[handle];
        body.set_position(Pose::new(vector2(position), rotation), wake);
    }

    pub(crate) fn set_body_velocity(
        &mut self,
        id: BodyId2D,
        linear: [f32; 2],
        angular: f32,
        wake: bool,
    ) {
        let Some(handle) = self.body_handles.get(&id).copied() else {
            return;
        };
        let body = &mut self.bodies[handle];
        body.set_linvel(vector2(linear), wake);
        body.set_angvel(angular, wake);
    }

    pub(crate) fn set_body_gravity_scale(&mut self, id: BodyId2D, scale: f32) {
        let Some(handle) = self.body_handles.get(&id).copied() else {
            return;
        };
        self.bodies[handle].set_gravity_scale(scale, false);
    }

    pub(crate) fn set_body_damping(&mut self, id: BodyId2D, linear: f32, angular: f32) {
        let Some(handle) = self.body_handles.get(&id).copied() else {
            return;
        };
        let body = &mut self.bodies[handle];
        body.set_linear_damping(linear);
        body.set_angular_damping(angular);
    }

    pub(crate) fn set_body_freeze_rotation(&mut self, id: BodyId2D, frozen: bool) {
        let Some(handle) = self.body_handles.get(&id).copied() else {
            return;
        };
        self.bodies[handle].lock_rotations(frozen, false);
    }

    pub(crate) fn set_body_ccd(&mut self, id: BodyId2D, enabled: bool) {
        let Some(handle) = self.body_handles.get(&id).copied() else {
            return;
        };
        self.bodies[handle].enable_ccd(enabled);
    }

    pub(crate) fn set_body_soft_ccd(&mut self, id: BodyId2D, distance: f32) {
        let Some(handle) = self.body_handles.get(&id).copied() else {
            return;
        };
        self.bodies[handle].set_soft_ccd_prediction(distance);
    }

    pub(crate) fn set_body_sleeping(&mut self, id: BodyId2D, sleeping: bool) {
        let Some(handle) = self.body_handles.get(&id).copied() else {
            return;
        };
        let body = &mut self.bodies[handle];
        if body.is_sleeping() == sleeping {
            return;
        }
        if sleeping {
            body.sleep();
        } else {
            body.wake_up(false);
        }
    }

    pub(crate) fn reset_forces(&mut self, id: BodyId2D) {
        let Some(handle) = self.body_handles.get(&id).copied() else {
            return;
        };
        let body = &mut self.bodies[handle];
        body.reset_forces(false);
        body.reset_torques(false);
    }

    pub(crate) fn apply_force(&mut self, id: BodyId2D, force: [f32; 2]) {
        let Some(handle) = self.body_handles.get(&id).copied() else {
            return;
        };
        self.bodies[handle].add_force(vector2(force), true);
    }

    pub(crate) fn apply_torque(&mut self, id: BodyId2D, torque: f32) {
        let Some(handle) = self.body_handles.get(&id).copied() else {
            return;
        };
        self.bodies[handle].add_torque(torque, true);
    }

    pub(crate) fn body_state(&self, id: BodyId2D) -> Option<BodyState2D> {
        let handle = self.body_handles.get(&id).copied()?;
        let body = &self.bodies[handle];
        let translation = body.translation();
        let linear = body.linvel();
        Some(BodyState2D {
            position: [translation.x, translation.y],
            rotation: body.rotation().angle(),
            linear_velocity: [linear.x, linear.y],
            angular_velocity: body.angvel(),
            sleeping: body.is_sleeping(),
        })
    }

    pub(crate) fn step(
        &mut self,
        gravity: [f32; 2],
        delta_seconds: f32,
        matrix: &CollisionMatrix,
        platforms: &HashMap<ColliderHandle, PlatformEffector2D>,
    ) {
        self.integration.dt = delta_seconds;
        self.sync_sleep_policy(gravity);
        let hooks = UnityHooks {
            layers: &self.layers,
            platforms,
            matrix,
            ids: &self.collider_ids,
            touching: &self.touching,
        };
        self.pipeline.step(
            vector2(gravity),
            &self.integration,
            &mut self.islands,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.bodies,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.soft_bodies,
            &mut self.ccd_solver,
            &hooks,
            &(),
        );
    }

    /// Rapier commits its sleep decision at the start of a step, before it integrates the
    /// bodies, so a body that becomes sleep-eligible in the very step that carries work for
    /// it is frozen before that work reaches it. Unity integrates first and only lets a
    /// body fall asleep afterwards, so keep a body that still has work to do awake: a
    /// negative linear threshold makes rapier read it as always moving.
    fn sync_sleep_policy(&mut self, gravity: [f32; 2]) {
        let default = self.linear_sleep_threshold;
        let gravity_active = gravity[0] != 0.0 || gravity[1] != 0.0;
        for (_, body) in self.bodies.iter_mut() {
            if !body.is_dynamic() {
                continue;
            }
            let unsupported = body.colliders().is_empty()
                && gravity_active
                && body.gravity_scale() != 0.0;
            let busy = body.user_force() != Vector::ZERO || body.user_torque() != 0.0 || unsupported;
            let target = if busy { -1.0 } else { default };
            if body.activation().normalized_linear_threshold != target {
                body.activation_mut().normalized_linear_threshold = target;
            }
        }
    }

    pub(crate) fn contact_pairs(&self) -> impl Iterator<Item = &ContactPair> {
        self.narrow_phase.contact_pairs()
    }

    pub(crate) fn intersection_pairs(&self) -> Vec<(ColliderHandle, ColliderHandle, bool)> {
        self.narrow_phase.intersection_pairs().collect()
    }

    pub(crate) fn collider_id(&self, handle: ColliderHandle) -> Option<ColliderId2D> {
        self.collider_ids.get(&handle).copied()
    }

    pub(crate) fn collider_world_pose(&self, handle: ColliderHandle) -> Option<([f32; 2], f32)> {
        let collider = self.colliders.get(handle)?;
        // rapier keeps the collider pose in world space: it already carries the parent
        // body's transform, so it must not be composed a second time.
        let translation = collider.translation();
        Some(([translation.x, translation.y], collider.rotation().angle()))
    }
}
