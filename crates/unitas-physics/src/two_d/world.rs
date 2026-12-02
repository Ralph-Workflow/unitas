use std::collections::{BTreeMap, BTreeSet, HashMap};

use rapier2d::geometry::ColliderHandle;
use rapier2d::math::{Pose, Vector};
use unitas_core::EntityId;

use crate::event::Phase;
use crate::matrix::{CollisionMatrix, LAYER_COUNT};
use crate::two_d::backend::Backend;
use crate::two_d::body::{
    BodyDesc2D, BodyId2D, CollisionDetectionMode2D, ConstantForce2D, DistanceJoint2D, FixedJoint2D,
    FrictionJoint2D, HingeJoint2D, Joint2D, JointId2D, RelativeJoint2D, Rigidbody2D,
    RigidbodySleepMode2D, SliderJoint2D, SpringJoint2D, TargetJoint2D, WheelJoint2D,
};
use crate::two_d::collider::{
    compute_contact2d, convex_gap, dot2, inverse_transform_point2, length2, normal_angle_degrees,
    normalize2, point_in_shape2d, raycast_shape2d, rotate_vec2, shape_convex_polygons,
    shape_to_local_shapes_in_frame, shape_vertices_world, sub2, surface_normal_at_point,
    transform_point2, Collider2D, ColliderDesc2D, ColliderId2D, PhysicsMaterial2D, Shape2D,
};
use crate::two_d::composite::{
    CompositeCollider2D, CompositeGenerationType2D, TileColliderType2D, TilemapCollider2D,
};
use crate::two_d::effector::{Effector2D, PlatformEffector2D, SurfaceEffector2D};
use crate::two_d::event::{route_pair_messages_2d, ContactPoint2D, Endpoint2D, RoutedMessage2D};

const DEFAULT_GRAVITY_2D: [f32; 2] = [0.0, -9.81];
const DEFAULT_FIXED_TIMESTEP_2D: f32 = 0.02;
const DEFAULT_MAX_TIMESTEP_2D: f32 = 0.333_333_34;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule2D {
    pub size: [f32; 2],
    pub direction: u8,
    pub angle: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactFilter2D {
    pub use_triggers: bool,
    pub use_layer_mask: bool,
    pub layer_mask: u32,
    pub use_depth: bool,
    pub min_depth: f32,
    pub max_depth: f32,
    pub use_normal_angle: bool,
    pub min_normal_angle: f32,
    pub max_normal_angle: f32,
}

impl Default for ContactFilter2D {
    fn default() -> Self {
        Self {
            use_triggers: true,
            use_layer_mask: false,
            layer_mask: u32::MAX,
            use_depth: false,
            min_depth: f32::NEG_INFINITY,
            max_depth: f32::INFINITY,
            use_normal_angle: false,
            min_normal_angle: 0.0,
            max_normal_angle: 360.0,
        }
    }
}

impl ContactFilter2D {
    pub fn no_filter() -> Self {
        Self::default()
    }

    pub fn with_triggers(mut self, use_triggers: bool) -> Self {
        self.use_triggers = use_triggers;
        self
    }

    pub fn with_layer_mask(mut self, layer_mask: u32) -> Self {
        self.use_layer_mask = true;
        self.layer_mask = layer_mask;
        self
    }

    pub fn with_depth(mut self, min_depth: f32, max_depth: f32) -> Self {
        self.use_depth = true;
        self.min_depth = min_depth;
        self.max_depth = max_depth;
        self
    }

    pub fn with_normal_angle(mut self, min_normal_angle: f32, max_normal_angle: f32) -> Self {
        self.use_normal_angle = true;
        self.min_normal_angle = min_normal_angle;
        self.max_normal_angle = max_normal_angle;
        self
    }

    pub fn matches_normal_angle(&self, normal: [f32; 2]) -> bool {
        if !self.use_normal_angle {
            return true;
        }
        let angle = normal_angle_degrees(normal);
        if self.min_normal_angle <= self.max_normal_angle {
            angle >= self.min_normal_angle && angle <= self.max_normal_angle
        } else {
            angle >= self.min_normal_angle || angle <= self.max_normal_angle
        }
    }

    pub fn matches_collider(&self, collider: &Collider2D) -> bool {
        if !collider.enabled || !collider.active {
            return false;
        }
        if collider.is_trigger && !self.use_triggers {
            return false;
        }
        if self.use_layer_mask
            && (collider.layer >= 32 || (self.layer_mask & (1u32 << collider.layer)) == 0)
        {
            return false;
        }
        let has_depth_filter = self.use_depth
            || (self.min_depth.is_finite() && self.min_depth > f32::NEG_INFINITY)
            || (self.max_depth.is_finite() && self.max_depth < f32::INFINITY);
        if has_depth_filter
            && (collider.max_depth < self.min_depth || collider.min_depth > self.max_depth)
        {
            return false;
        }
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaycastHit2D {
    pub collider: ColliderId2D,
    pub body: Option<BodyId2D>,
    pub game_object: EntityId,
    pub point: [f32; 2],
    pub normal: [f32; 2],
    pub distance: f32,
    pub fraction: f32,
}

#[derive(Clone, Debug)]
struct PairState2D {
    is_trigger: bool,
    endpoint_a: Endpoint2D,
    endpoint_b: Endpoint2D,
    contacts_for_a: Vec<ContactPoint2D>,
    rel_vel_for_a: [f32; 2],
}

/// The mirror-side view of one narrow-phase contact pair.
struct PairEndpoints2D {
    id_a: ColliderId2D,
    id_b: ColliderId2D,
    col_a: Collider2D,
    col_b: Collider2D,
    ep_a: Endpoint2D,
    ep_b: Endpoint2D,
}

/// A rider held at a fixed offset in the carrier's frame.
#[derive(Clone, Copy, Debug)]
struct RiderStick2D {
    carrier: BodyId2D,
    offset: [f32; 2],
}

pub struct World2D {
    gravity: [f32; 2],
    fixed_timestep: f32,
    max_allowed_timestep: f32,
    accumulator: f32,
    step_count: u64,
    bodies: BTreeMap<BodyId2D, Rigidbody2D>,
    colliders: BTreeMap<ColliderId2D, Collider2D>,
    composites: BTreeMap<ColliderId2D, CompositeCollider2D>,
    tilemaps: BTreeMap<ColliderId2D, TilemapCollider2D>,
    effectors: BTreeMap<ColliderId2D, Vec<Effector2D>>,
    constant_forces: BTreeMap<BodyId2D, ConstantForce2D>,
    joints: BTreeMap<JointId2D, Joint2D>,
    riders: BTreeMap<BodyId2D, RiderStick2D>,
    broken_joints: Vec<JointId2D>,
    next_body_id: u64,
    next_collider_id: u64,
    next_joint_id: u64,
    collision_matrix: CollisionMatrix,
    ignored_pairs: BTreeSet<(ColliderId2D, ColliderId2D)>,
    touching_pairs: BTreeMap<(ColliderId2D, ColliderId2D), PairState2D>,
    pass_through_pairs: BTreeSet<(ColliderId2D, ColliderId2D)>,
    messages: Vec<RoutedMessage2D>,
    default_material: PhysicsMaterial2D,
    queries_start_in_colliders: bool,
    queries_hit_triggers: bool,
    callbacks_on_disable: bool,
    auto_sync_transforms: bool,
    velocity_iterations: usize,
    position_iterations: usize,
    backend: Backend,
}

impl Default for World2D {
    fn default() -> Self {
        Self::new()
    }
}

impl World2D {
    pub fn new() -> Self {
        Self::with_gravity(DEFAULT_GRAVITY_2D)
    }

    pub fn with_gravity(gravity: [f32; 2]) -> Self {
        Self {
            gravity,
            fixed_timestep: DEFAULT_FIXED_TIMESTEP_2D,
            max_allowed_timestep: DEFAULT_MAX_TIMESTEP_2D,
            accumulator: 0.0,
            step_count: 0,
            bodies: BTreeMap::new(),
            colliders: BTreeMap::new(),
            composites: BTreeMap::new(),
            tilemaps: BTreeMap::new(),
            effectors: BTreeMap::new(),
            constant_forces: BTreeMap::new(),
            joints: BTreeMap::new(),
            riders: BTreeMap::new(),
            broken_joints: Vec::new(),
            next_body_id: 1,
            next_collider_id: 1,
            next_joint_id: 1,
            collision_matrix: CollisionMatrix::new(),
            ignored_pairs: BTreeSet::new(),
            touching_pairs: BTreeMap::new(),
            pass_through_pairs: BTreeSet::new(),
            messages: Vec::new(),
            default_material: PhysicsMaterial2D::default(),
            queries_start_in_colliders: true,
            queries_hit_triggers: true,
            callbacks_on_disable: true,
            auto_sync_transforms: true,
            velocity_iterations: 8,
            position_iterations: 3,
            backend: Backend::new(),
        }
    }

    pub fn clear_entities(&mut self) {
        self.accumulator = 0.0;
        self.step_count = 0;
        self.bodies.clear();
        self.colliders.clear();
        self.composites.clear();
        self.tilemaps.clear();
        self.effectors.clear();
        self.constant_forces.clear();
        self.joints.clear();
        self.riders.clear();
        self.broken_joints.clear();
        self.next_body_id = 1;
        self.next_collider_id = 1;
        self.next_joint_id = 1;
        self.ignored_pairs.clear();
        self.touching_pairs.clear();
        self.pass_through_pairs.clear();
        self.messages.clear();
        self.backend = Backend::new();
    }

    pub fn velocity_iterations(&self) -> usize {
        self.velocity_iterations
    }

    pub fn set_velocity_iterations(&mut self, iterations: usize) {
        self.velocity_iterations = iterations.max(1);
    }

    pub fn position_iterations(&self) -> usize {
        self.position_iterations
    }

    pub fn set_position_iterations(&mut self, iterations: usize) {
        self.position_iterations = iterations.max(1);
    }

    pub fn queries_hit_triggers(&self) -> bool {
        self.queries_hit_triggers
    }

    pub fn set_queries_hit_triggers(&mut self, value: bool) {
        self.queries_hit_triggers = value;
    }

    pub fn gravity(&self) -> [f32; 2] {
        self.gravity
    }

    pub fn set_gravity(&mut self, gravity: [f32; 2]) {
        self.gravity = gravity;
    }

    pub fn fixed_timestep(&self) -> f32 {
        self.fixed_timestep
    }

    pub fn set_fixed_timestep(&mut self, dt: f32) {
        if dt.is_finite() && dt > 0.0 {
            self.fixed_timestep = dt;
        }
    }

    pub fn default_material(&self) -> PhysicsMaterial2D {
        self.default_material
    }

    pub fn set_default_material(&mut self, material: PhysicsMaterial2D) {
        self.default_material = material;
        for collider in self.colliders.values_mut() {
            if collider.uses_default_material {
                collider.material = material;
            }
        }
    }

    pub fn queries_start_in_colliders(&self) -> bool {
        self.queries_start_in_colliders
    }

    pub fn set_queries_start_in_colliders(&mut self, value: bool) {
        self.queries_start_in_colliders = value;
    }

    pub fn callbacks_on_disable(&self) -> bool {
        self.callbacks_on_disable
    }

    pub fn set_callbacks_on_disable(&mut self, value: bool) {
        self.callbacks_on_disable = value;
    }

    pub fn auto_sync_transforms(&self) -> bool {
        self.auto_sync_transforms
    }

    pub fn set_auto_sync_transforms(&mut self, auto_sync: bool) {
        self.auto_sync_transforms = auto_sync;
        if auto_sync {
            self.sync_transforms();
        }
    }

    pub fn sync_transforms(&mut self) {
        for body in self.bodies.values_mut() {
            body.query_position = body.position;
            body.query_rotation = body.rotation;
        }
        for collider in self.colliders.values_mut() {
            collider.query_offset = collider.offset;
            collider.query_rotation = collider.rotation;
        }
    }

    pub fn set_body_position(&mut self, id: BodyId2D, position: [f32; 2]) -> bool {
        let Some(body) = self.bodies.get_mut(&id) else {
            return false;
        };
        body.position = position;
        if self.auto_sync_transforms {
            body.query_position = position;
        }
        self.backend
            .set_body_pose(id, position, body.rotation, true);
        true
    }

    pub fn set_body_rotation(&mut self, id: BodyId2D, rotation: f32) -> bool {
        let Some(body) = self.bodies.get_mut(&id) else {
            return false;
        };
        body.rotation = rotation;
        if self.auto_sync_transforms {
            body.query_rotation = rotation;
        }
        self.backend
            .set_body_pose(id, body.position, rotation, true);
        true
    }

    pub fn set_collider_offset(&mut self, id: ColliderId2D, offset: [f32; 2]) -> bool {
        let Some(collider) = self.colliders.get_mut(&id) else {
            return false;
        };
        collider.offset = offset;
        if self.auto_sync_transforms {
            collider.query_offset = offset;
        }
        true
    }

    pub fn attach_constant_force(&mut self, body: BodyId2D, constant_force: ConstantForce2D) {
        self.constant_forces.insert(body, constant_force);
    }

    pub fn constant_force(&self, body: BodyId2D) -> Option<&ConstantForce2D> {
        self.constant_forces.get(&body)
    }

    pub fn remove_constant_force(&mut self, body: BodyId2D) -> bool {
        self.constant_forces.remove(&body).is_some()
    }

    pub fn add_joint(&mut self, joint: Joint2D) -> JointId2D {
        let id = JointId2D::new(self.next_joint_id);
        self.next_joint_id += 1;
        self.joints.insert(id, joint);
        id
    }

    pub fn joint(&self, id: JointId2D) -> Option<&Joint2D> {
        self.joints.get(&id)
    }

    pub fn remove_joint(&mut self, id: JointId2D) -> bool {
        self.joints.remove(&id).is_some()
    }

    pub fn drain_broken_joints(&mut self) -> Vec<JointId2D> {
        std::mem::take(&mut self.broken_joints)
    }

    /// Holds `rider` at a fixed offset in `carrier`'s frame so a carried body
    /// cannot drift away from the body that carries it. The rider rides rigidly:
    /// it keeps the offset and the carrier's velocity until it is unstuck.
    pub fn stick_rider(&mut self, rider: BodyId2D, carrier: BodyId2D) -> bool {
        if rider == carrier {
            return false;
        }
        let (Some(rider_body), Some(carrier_body)) =
            (self.bodies.get(&rider), self.bodies.get(&carrier))
        else {
            return false;
        };
        let relative = sub2(rider_body.position, carrier_body.position);
        let offset = rotate_vec2(relative, -carrier_body.rotation);
        self.riders.insert(rider, RiderStick2D { carrier, offset });
        true
    }

    pub fn unstick_rider(&mut self, rider: BodyId2D) -> bool {
        self.riders.remove(&rider).is_some()
    }

    pub fn rider_carrier(&self, rider: BodyId2D) -> Option<BodyId2D> {
        self.riders.get(&rider).map(|stick| stick.carrier)
    }

    pub fn collision_matrix(&self) -> &CollisionMatrix {
        &self.collision_matrix
    }

    pub fn set_collision_matrix(&mut self, matrix: CollisionMatrix) {
        self.collision_matrix = matrix;
    }

    pub fn ignore_layer_collision(&mut self, layer1: u8, layer2: u8, ignore: bool) {
        self.collision_matrix
            .ignore_layer_collision(layer1 as usize, layer2 as usize, ignore);
    }

    pub fn get_ignore_layer_collision(&self, layer1: u8, layer2: u8) -> bool {
        let a = layer1 as usize;
        let b = layer2 as usize;
        if a >= LAYER_COUNT || b >= LAYER_COUNT {
            return true;
        }
        !self.collision_matrix.is_enabled(a, b)
    }

    pub fn layer_mask_for_layer(&self, layer: u8) -> u32 {
        if layer >= 32 {
            return 0;
        }
        let mut mask = 0u32;
        for other in 0..32u8 {
            if !self.get_ignore_layer_collision(layer, other) {
                mask |= 1u32 << other;
            }
        }
        mask
    }

    pub fn ignore_collision(&mut self, c1: ColliderId2D, c2: ColliderId2D, ignore: bool) {
        if c1 == c2 {
            return;
        }
        let key = ordered_pair(c1, c2);
        if ignore {
            self.ignored_pairs.insert(key);
            self.touching_pairs.remove(&key);
        } else {
            self.ignored_pairs.remove(&key);
        }
    }

    pub fn get_ignore_collision(&self, c1: ColliderId2D, c2: ColliderId2D) -> bool {
        self.ignored_pairs.contains(&ordered_pair(c1, c2))
    }

    pub fn add_body(&mut self, desc: BodyDesc2D) -> BodyId2D {
        let id = BodyId2D::new(self.next_body_id);
        self.next_body_id += 1;
        let body = Rigidbody2D::from_desc(id, desc.clone());
        self.bodies.insert(id, body);
        self.backend.add_body(id, &desc);
        id
    }

    pub fn body(&self, id: BodyId2D) -> Option<&Rigidbody2D> {
        self.bodies.get(&id)
    }

    pub fn body_mut(&mut self, id: BodyId2D) -> Option<&mut Rigidbody2D> {
        self.bodies.get_mut(&id)
    }

    pub fn remove_body(&mut self, id: BodyId2D) -> bool {
        let existed = self.bodies.remove(&id).is_some();
        if existed {
            self.backend.remove_body(id);
            for collider in self.colliders.values_mut() {
                if collider.attached_body == Some(id) {
                    collider.attached_body = None;
                }
            }
            self.riders
                .retain(|rider, stick| *rider != id && stick.carrier != id);
        }
        existed
    }

    pub fn add_collider(&mut self, desc: ColliderDesc2D) -> ColliderId2D {
        let id = ColliderId2D::new(self.next_collider_id);
        self.next_collider_id += 1;
        let used_by_composite = desc.used_by_composite;
        let attached_body = desc.attached_body;
        let game_object = desc.game_object;
        let mut collider = Collider2D::from_desc(id, desc.clone());
        if collider.uses_default_material {
            collider.material = self.default_material;
        }
        self.backend.add_collider(
            id,
            &desc,
            collider.material,
            collider.layer,
            collider.attached_body,
        );
        self.colliders.insert(id, collider);
        if used_by_composite {
            self.sync_composites_for_owner(attached_body, game_object);
        }
        id
    }

    pub fn collider(&self, id: ColliderId2D) -> Option<&Collider2D> {
        self.colliders.get(&id)
    }

    pub fn collider_mut(&mut self, id: ColliderId2D) -> Option<&mut Collider2D> {
        self.colliders.get_mut(&id)
    }

    pub fn remove_collider(&mut self, id: ColliderId2D) -> bool {
        let removed = self.colliders.remove(&id);
        let existed = removed.is_some();
        if existed {
            self.backend.remove_collider(id);
        }
        if let Some(col) = removed {
            self.composites.remove(&id);
            self.tilemaps.remove(&id);
            self.effectors.remove(&id);
            self.ignored_pairs.retain(|(a, b)| *a != id && *b != id);
            self.touching_pairs.retain(|(a, b), _| *a != id && *b != id);
            self.pass_through_pairs
                .retain(|(a, b)| *a != id && *b != id);
            if col.used_by_composite {
                self.sync_composites_for_owner(col.attached_body, col.game_object);
            }
        }
        existed
    }

    pub fn attach_composite(&mut self, collider: ColliderId2D, composite: CompositeCollider2D) {
        let is_sync = composite.generation_type == CompositeGenerationType2D::Synchronous;
        self.composites.insert(collider, composite);
        if is_sync {
            self.regenerate_composite(collider);
        }
    }

    pub fn composite(&self, collider: ColliderId2D) -> Option<&CompositeCollider2D> {
        self.composites.get(&collider)
    }

    pub fn set_composite_generation_type(
        &mut self,
        collider: ColliderId2D,
        generation_type: CompositeGenerationType2D,
    ) {
        if let Some(comp) = self.composites.get_mut(&collider) {
            comp.generation_type = generation_type;
            if generation_type == CompositeGenerationType2D::Synchronous {
                self.regenerate_composite(collider);
            }
        }
    }

    pub fn regenerate_composite(&mut self, composite_collider: ColliderId2D) -> bool {
        if !self.composites.contains_key(&composite_collider) {
            return false;
        }
        let Some(comp_col) = self.colliders.get(&composite_collider).cloned() else {
            return false;
        };
        let (comp_center, comp_angle) = self.collider_world_pose(&comp_col);
        let mut merged_shapes: Vec<Shape2D> = Vec::new();

        if let Some(own_tilemap) = self.tilemaps.get(&composite_collider) {
            if own_tilemap.used_by_composite {
                merged_shapes.extend(own_tilemap.build_shapes());
            }
        }

        let all_ids: Vec<ColliderId2D> = self.colliders.keys().copied().collect();
        for other_id in all_ids {
            if other_id == composite_collider {
                continue;
            }
            let Some(other_col) = self.colliders.get(&other_id) else {
                continue;
            };
            if !other_col.enabled || !other_col.active {
                continue;
            }
            let same_owner = if comp_col.attached_body.is_some() {
                other_col.attached_body == comp_col.attached_body
            } else {
                other_col.attached_body.is_none() && other_col.game_object == comp_col.game_object
            };
            if !same_owner {
                continue;
            }
            let (other_center, other_angle) = self.collider_world_pose(other_col);
            let rel_offset = inverse_transform_point2(other_center, comp_center, comp_angle);
            let rel_angle = other_angle - comp_angle;

            if let Some(tm) = self.tilemaps.get(&other_id) {
                if tm.used_by_composite || other_col.used_by_composite {
                    for tm_shape in tm.build_shapes() {
                        merged_shapes.extend(shape_to_local_shapes_in_frame(
                            &tm_shape, rel_offset, rel_angle,
                        ));
                    }
                }
                continue;
            }

            if other_col.used_by_composite {
                merged_shapes.extend(shape_to_local_shapes_in_frame(
                    &other_col.shape,
                    rel_offset,
                    rel_angle,
                ));
            }
        }

        if let Some(col_mut) = self.colliders.get_mut(&composite_collider) {
            col_mut.shape = Shape2D::Composite {
                shapes: merged_shapes,
            };
        }
        if let Some(shape) = self
            .colliders
            .get(&composite_collider)
            .map(|collider| collider.shape.clone())
        {
            self.backend.set_collider_shape(composite_collider, &shape);
        }
        true
    }

    pub fn attach_tilemap(&mut self, collider: ColliderId2D, tilemap: TilemapCollider2D) {
        let used_by_comp = tilemap.used_by_composite;
        if let Some(col) = self.colliders.get_mut(&collider) {
            if used_by_comp && !self.composites.contains_key(&collider) {
                col.used_by_composite = true;
            }
        }
        self.tilemaps.insert(collider, tilemap);
        self.rebuild_tilemap_and_composites(collider);
    }

    pub fn tilemap(&self, collider: ColliderId2D) -> Option<&TilemapCollider2D> {
        self.tilemaps.get(&collider)
    }

    pub fn set_tilemap_tile(
        &mut self,
        collider: ColliderId2D,
        cell: [i32; 2],
        collider_type: TileColliderType2D,
    ) -> bool {
        let Some(tilemap) = self.tilemaps.get_mut(&collider) else {
            return false;
        };
        tilemap.set_tile(cell, collider_type);
        self.rebuild_tilemap_and_composites(collider);
        true
    }

    pub fn remove_tilemap_tile(&mut self, collider: ColliderId2D, cell: [i32; 2]) -> bool {
        let Some(tilemap) = self.tilemaps.get_mut(&collider) else {
            return false;
        };
        let existed = tilemap.remove_tile(cell);
        if existed {
            self.rebuild_tilemap_and_composites(collider);
        }
        existed
    }

    fn rebuild_tilemap_and_composites(&mut self, collider: ColliderId2D) {
        let Some(tilemap) = self.tilemaps.get(&collider).cloned() else {
            return;
        };
        let is_also_composite = self.composites.contains_key(&collider);
        if !tilemap.used_by_composite && !is_also_composite {
            let shapes = tilemap.build_shapes();
            if let Some(col) = self.colliders.get_mut(&collider) {
                col.shape = Shape2D::Composite { shapes };
            }
            if let Some(shape) = self
                .colliders
                .get(&collider)
                .map(|collider| collider.shape.clone())
            {
                self.backend.set_collider_shape(collider, &shape);
            }
            return;
        }
        if is_also_composite {
            let is_sync = self
                .composites
                .get(&collider)
                .is_some_and(|c| c.generation_type == CompositeGenerationType2D::Synchronous);
            if is_sync {
                self.regenerate_composite(collider);
            }
            return;
        }
        if let Some(col) = self.colliders.get(&collider) {
            self.sync_composites_for_owner(col.attached_body, col.game_object);
        }
    }

    fn sync_composites_for_owner(
        &mut self,
        attached_body: Option<BodyId2D>,
        game_object: EntityId,
    ) {
        let comp_ids: Vec<ColliderId2D> = self
            .composites
            .iter()
            .filter_map(|(id, comp)| {
                if comp.generation_type == CompositeGenerationType2D::Synchronous {
                    Some(*id)
                } else {
                    None
                }
            })
            .collect();
        for comp_id in comp_ids {
            let matches_owner = self.colliders.get(&comp_id).is_some_and(|c| {
                if attached_body.is_some() {
                    c.attached_body == attached_body
                } else {
                    c.attached_body.is_none() && c.game_object == game_object
                }
            });
            if matches_owner {
                self.regenerate_composite(comp_id);
            }
        }
    }

    pub fn attach_effector(&mut self, collider: ColliderId2D, effector: impl Into<Effector2D>) {
        if let Some(col) = self.colliders.get_mut(&collider) {
            col.used_by_effector = true;
        }
        self.effectors
            .entry(collider)
            .or_default()
            .push(effector.into());
    }

    pub fn clear_effectors(&mut self, collider: ColliderId2D) {
        self.effectors.remove(&collider);
    }

    pub fn effectors(&self, collider: ColliderId2D) -> &[Effector2D] {
        self.effectors
            .get(&collider)
            .map_or(&[], |list| list.as_slice())
    }

    pub fn is_touching(&self, c1: ColliderId2D, c2: ColliderId2D) -> bool {
        if c1 == c2 {
            return false;
        }
        self.touching_pairs.contains_key(&ordered_pair(c1, c2))
    }

    pub fn is_touching_layers(&self, collider: ColliderId2D, layer_mask: u32) -> bool {
        for ((a, b), state) in &self.touching_pairs {
            if *a == collider {
                let layer = state.endpoint_b.layer;
                if layer < 32 && (layer_mask & (1u32 << layer)) != 0 {
                    return true;
                }
            } else if *b == collider {
                let layer = state.endpoint_a.layer;
                if layer < 32 && (layer_mask & (1u32 << layer)) != 0 {
                    return true;
                }
            }
        }
        false
    }

    pub fn get_contacts(&self, collider: ColliderId2D) -> Vec<ContactPoint2D> {
        let mut out = Vec::new();
        for ((a, b), state) in &self.touching_pairs {
            if state.is_trigger {
                continue;
            }
            if *a == collider {
                out.extend_from_slice(&state.contacts_for_a);
            } else if *b == collider {
                for c in &state.contacts_for_a {
                    out.push(ContactPoint2D {
                        point: c.point,
                        normal: [-c.normal[0], -c.normal[1]],
                        separation: c.separation,
                        normal_impulse: c.normal_impulse,
                    });
                }
            }
        }
        out
    }

    pub fn drain_messages(&mut self) -> Vec<RoutedMessage2D> {
        std::mem::take(&mut self.messages)
    }

    pub fn advance(&mut self, frame_dt: f32) -> usize {
        if !frame_dt.is_finite() || frame_dt <= 0.0 {
            return 0;
        }
        let clamped = frame_dt.min(self.max_allowed_timestep);
        self.accumulator += clamped;
        let mut steps = 0usize;
        while self.accumulator + 1e-7 >= self.fixed_timestep {
            self.step(self.fixed_timestep);
            self.accumulator = (self.accumulator - self.fixed_timestep).max(0.0);
            steps += 1;
        }
        steps
    }

    pub fn interpolation_alpha(&self) -> f32 {
        if self.fixed_timestep > 0.0 {
            (self.accumulator / self.fixed_timestep).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn presented_pose(&self, id: BodyId2D) -> Option<([f32; 2], f32)> {
        self.presented_pose_at(id, self.interpolation_alpha())
    }

    pub fn presented_pose_at(&self, id: BodyId2D, alpha: f32) -> Option<([f32; 2], f32)> {
        let body = self.bodies.get(&id)?;
        Some(body.interpolated_pose(alpha, self.fixed_timestep))
    }

    pub fn step(&mut self, dt: f32) {
        if !dt.is_finite() || dt < 0.0 {
            return;
        }
        self.step_count = self.step_count.wrapping_add(1);
        self.apply_constant_forces();
        self.apply_area_and_point_effectors(dt);
        self.sync_bodies_to_backend(dt);
        self.step_backend(dt);
        self.sync_bodies_from_backend();
        self.apply_rider_sticks();
        self.solve_joints(dt);
        let current_pairs = self.collect_contacts();
        self.sync_transforms();
        self.emit_transition_messages(current_pairs);
        self.backend.set_touching(self.touching_pairs.keys());
    }

    pub fn raycast(
        &self,
        origin: [f32; 2],
        direction: [f32; 2],
        max_distance: f32,
        filter: ContactFilter2D,
    ) -> Vec<RaycastHit2D> {
        if !max_distance.is_finite() || max_distance < 0.0 {
            return Vec::new();
        }
        let Some(dir) = normalize2(direction) else {
            return Vec::new();
        };
        let mut hits = Vec::new();
        for collider in self.colliders.values() {
            if !self.is_collider_simulated(collider)
                || !filter.matches_collider(collider)
                || (!self.queries_hit_triggers && collider.is_trigger)
                || (!filter.use_layer_mask && self.get_ignore_layer_collision(0, collider.layer))
            {
                continue;
            }
            let (center, angle) = self.collider_query_pose(collider);
            if let Some((distance, point, normal)) = raycast_shape2d(
                origin,
                dir,
                max_distance,
                &collider.shape,
                center,
                angle,
                self.queries_start_in_colliders,
            ) {
                if !filter.matches_normal_angle(normal) {
                    continue;
                }
                let fraction = if max_distance > 0.0 {
                    distance / max_distance
                } else {
                    0.0
                };
                hits.push(RaycastHit2D {
                    collider: collider.id,
                    body: collider.attached_body,
                    game_object: collider.game_object,
                    point,
                    normal,
                    distance,
                    fraction,
                });
            }
        }
        hits.sort_by(|a, b| {
            a.distance
                .total_cmp(&b.distance)
                .then(a.collider.cmp(&b.collider))
        });
        hits
    }

    pub fn raycast_default_layer(
        &self,
        origin: [f32; 2],
        direction: [f32; 2],
        max_distance: f32,
        query_layer: u8,
    ) -> Vec<RaycastHit2D> {
        let mask = self.layer_mask_for_layer(query_layer);
        let filter = ContactFilter2D::default().with_layer_mask(mask);
        self.raycast(origin, direction, max_distance, filter)
    }

    pub fn overlap_point(&self, point: [f32; 2], filter: ContactFilter2D) -> Vec<ColliderId2D> {
        let mut out = Vec::new();
        for collider in self.colliders.values() {
            if !self.is_collider_simulated(collider)
                || !filter.matches_collider(collider)
                || (!self.queries_hit_triggers && collider.is_trigger)
            {
                continue;
            }
            let (center, angle) = self.collider_query_pose(collider);
            if point_in_shape2d(point, &collider.shape, center, angle) {
                if filter.use_normal_angle {
                    let Some(normal) =
                        surface_normal_at_point(&collider.shape, center, angle, point)
                    else {
                        continue;
                    };
                    if !filter.matches_normal_angle(normal) {
                        continue;
                    }
                }
                out.push(collider.id);
            }
        }
        out
    }

    pub fn overlap_point_default_layer(
        &self,
        point: [f32; 2],
        query_layer: u8,
    ) -> Vec<ColliderId2D> {
        let mask = self.layer_mask_for_layer(query_layer);
        let filter = ContactFilter2D::default().with_layer_mask(mask);
        self.overlap_point(point, filter)
    }

    pub fn overlap_circle(
        &self,
        center: [f32; 2],
        radius: f32,
        filter: ContactFilter2D,
    ) -> Vec<ColliderId2D> {
        if !radius.is_finite() || radius < 0.0 {
            return Vec::new();
        }
        let probe = Shape2D::Circle { radius };
        self.overlap_shape(&probe, center, 0.0, filter)
    }

    pub fn overlap_circle_default_layer(
        &self,
        center: [f32; 2],
        radius: f32,
        query_layer: u8,
    ) -> Vec<ColliderId2D> {
        let mask = self.layer_mask_for_layer(query_layer);
        let filter = ContactFilter2D::default().with_layer_mask(mask);
        self.overlap_circle(center, radius, filter)
    }

    pub fn overlap_box(
        &self,
        center: [f32; 2],
        half_extents: [f32; 2],
        angle: f32,
        filter: ContactFilter2D,
    ) -> Vec<ColliderId2D> {
        if !half_extents[0].is_finite()
            || !half_extents[1].is_finite()
            || half_extents[0] < 0.0
            || half_extents[1] < 0.0
        {
            return Vec::new();
        }
        let probe = Shape2D::Box { half_extents };
        self.overlap_shape(&probe, center, angle, filter)
    }

    pub fn circle_cast(
        &self,
        origin: [f32; 2],
        radius: f32,
        direction: [f32; 2],
        distance: f32,
        filter: ContactFilter2D,
    ) -> Vec<RaycastHit2D> {
        if !radius.is_finite() || radius <= 0.0 {
            return Vec::new();
        }
        let probe = Shape2D::Circle { radius };
        self.shape_cast_2d(&probe, origin, 0.0, direction, distance, filter)
    }

    pub fn capsule_cast(
        &self,
        origin: [f32; 2],
        capsule: Capsule2D,
        direction: [f32; 2],
        distance: f32,
        filter: ContactFilter2D,
    ) -> Vec<RaycastHit2D> {
        let size = capsule.size;
        if !size[0].is_finite() || !size[1].is_finite() || size[0] <= 0.0 || size[1] <= 0.0 {
            return Vec::new();
        }
        let (radius, height, shape_dir) = if capsule.direction == 0 {
            (size[0] * 0.5, size[1], 1u8)
        } else {
            (size[1] * 0.5, size[0], 0u8)
        };
        let probe = Shape2D::Capsule {
            radius,
            height,
            direction: shape_dir,
        };
        self.shape_cast_2d(&probe, origin, capsule.angle, direction, distance, filter)
    }

    fn shape_cast_2d(
        &self,
        probe: &Shape2D,
        center: [f32; 2],
        angle: f32,
        direction: [f32; 2],
        distance: f32,
        filter: ContactFilter2D,
    ) -> Vec<RaycastHit2D> {
        let mut filter = filter;
        if !self.queries_hit_triggers {
            filter.use_triggers = false;
        }
        if distance.is_nan() || distance < 0.0 {
            return Vec::new();
        }
        let max_distance = if distance.is_infinite() {
            1.0e6
        } else {
            distance
        };
        let Some(dir) = normalize2(direction) else {
            return Vec::new();
        };
        let Some(probe_verts) = shape_convex_polygons(probe, center, angle)
            .into_iter()
            .next()
        else {
            return Vec::new();
        };
        let mut hits = Vec::new();
        for collider in self.colliders.values() {
            if !self.is_collider_simulated(collider) || !filter.matches_collider(collider) {
                continue;
            }
            if let Some(hit) = self.cast_probe_against_collider(
                &probe_verts,
                (center, dir, max_distance, distance),
                collider,
                &filter,
            ) {
                hits.push(hit);
            }
        }
        hits.sort_by(|a, b| {
            a.distance
                .total_cmp(&b.distance)
                .then(a.collider.cmp(&b.collider))
        });
        hits
    }

    fn cast_probe_against_collider(
        &self,
        probe_verts: &[[f32; 2]],
        sweep: ([f32; 2], [f32; 2], f32, f32),
        collider: &Collider2D,
        filter: &ContactFilter2D,
    ) -> Option<RaycastHit2D> {
        let (center, dir, max_distance, raw_distance) = sweep;
        let (target_center, target_angle) = self.collider_query_pose(collider);
        let mut best: Option<(f32, [f32; 2])> = None;
        for outline in shape_convex_polygons(&collider.shape, target_center, target_angle) {
            if outline.len() < 2 {
                continue;
            }
            if let Some((travel, axis)) = box_cast_travel(probe_verts, dir, max_distance, &outline)
            {
                if best.is_none_or(|(best_travel, _)| travel < best_travel) {
                    best = Some((travel, axis));
                }
            }
        }
        let (travel, axis) = best?;
        if travel <= 0.0 && !self.queries_start_in_colliders {
            return None;
        }
        let hit_center = [center[0] + dir[0] * travel, center[1] + dir[1] * travel];
        let (point, normal) = (hit_center, axis);
        if !filter.matches_normal_angle(normal) {
            return None;
        }
        Some(RaycastHit2D {
            collider: collider.id,
            body: collider.attached_body,
            game_object: collider.game_object,
            point,
            normal,
            distance: travel,
            fraction: if raw_distance.is_finite() && raw_distance > 0.0 {
                travel / raw_distance
            } else {
                0.0
            },
        })
    }

    fn overlap_shape(
        &self,
        probe: &Shape2D,
        probe_center: [f32; 2],
        probe_angle: f32,
        filter: ContactFilter2D,
    ) -> Vec<ColliderId2D> {
        let mut out = Vec::new();
        for collider in self.colliders.values() {
            if !self.is_collider_simulated(collider) || !filter.matches_collider(collider) {
                continue;
            }
            let (center, angle) = self.collider_query_pose(collider);
            let Some(contact) = compute_contact2d(
                probe,
                probe_center,
                probe_angle,
                &collider.shape,
                center,
                angle,
            ) else {
                continue;
            };
            let collider_normal = [-contact.normal[0], -contact.normal[1]];
            if !filter.matches_normal_angle(collider_normal) {
                continue;
            }
            out.push(collider.id);
        }
        out
    }

    /// Sweeps a box along `direction` and reports every collider it reaches, nearest
    /// first, filtered by the same rules the other 2D queries use.
    pub fn box_cast(
        &self,
        center: [f32; 2],
        half_extents: [f32; 2],
        angle: f32,
        direction: [f32; 2],
        distance: f32,
        filter: ContactFilter2D,
    ) -> Vec<RaycastHit2D> {
        if !distance.is_finite() || distance < 0.0 {
            return Vec::new();
        }
        if !half_extents[0].is_finite()
            || !half_extents[1].is_finite()
            || half_extents[0] < 0.0
            || half_extents[1] < 0.0
        {
            return Vec::new();
        }
        let Some(dir) = normalize2(direction) else {
            return Vec::new();
        };
        let probe = Shape2D::Box { half_extents };
        let probe_verts: Vec<[f32; 2]> = [
            [-half_extents[0], -half_extents[1]],
            [half_extents[0], -half_extents[1]],
            [half_extents[0], half_extents[1]],
            [-half_extents[0], half_extents[1]],
        ]
        .iter()
        .map(|corner| transform_point2(*corner, center, angle))
        .collect();

        let mut hits = Vec::new();
        for collider in self.colliders.values() {
            if !self.is_collider_simulated(collider)
                || !filter.matches_collider(collider)
                || (!self.queries_hit_triggers && collider.is_trigger)
                || (!filter.use_layer_mask && self.get_ignore_layer_collision(0, collider.layer))
            {
                continue;
            }
            let (target_center, target_angle) = self.collider_query_pose(collider);
            let mut best: Option<(f32, [f32; 2])> = None;
            for outline in shape_convex_polygons(&collider.shape, target_center, target_angle) {
                if outline.len() < 2 {
                    continue;
                }
                if let Some((travel, axis)) = box_cast_travel(&probe_verts, dir, distance, &outline)
                {
                    if best.is_none_or(|(best_travel, _)| travel < best_travel) {
                        best = Some((travel, axis));
                    }
                }
            }
            let Some((travel, axis)) = best else {
                continue;
            };
            if travel <= 0.0 && !self.queries_start_in_colliders {
                continue;
            }
            let hit_center = [center[0] + dir[0] * travel, center[1] + dir[1] * travel];
            let (point, normal) = match compute_contact2d(
                &probe,
                hit_center,
                angle,
                &collider.shape,
                target_center,
                target_angle,
            ) {
                Some(contact) => (contact.point, [-contact.normal[0], -contact.normal[1]]),
                None => (hit_center, axis),
            };
            if !filter.matches_normal_angle(normal) {
                continue;
            }
            hits.push(RaycastHit2D {
                collider: collider.id,
                body: collider.attached_body,
                game_object: collider.game_object,
                point,
                normal,
                distance: travel,
                fraction: if distance > 0.0 {
                    travel / distance
                } else {
                    0.0
                },
            });
        }
        hits.sort_by(|a, b| {
            a.distance
                .total_cmp(&b.distance)
                .then(a.collider.cmp(&b.collider))
        });
        hits
    }

    fn is_collider_simulated(&self, collider: &Collider2D) -> bool {
        if !collider.enabled || !collider.active {
            return false;
        }
        if collider.used_by_composite && !self.composites.contains_key(&collider.id) {
            return false;
        }
        if let Some(tm) = self.tilemaps.get(&collider.id) {
            if tm.used_by_composite && !self.composites.contains_key(&collider.id) {
                return false;
            }
        }
        if let Some(body_id) = collider.attached_body {
            if let Some(body) = self.bodies.get(&body_id) {
                if !body.simulated {
                    return false;
                }
            }
        }
        true
    }

    fn collider_world_pose(&self, collider: &Collider2D) -> ([f32; 2], f32) {
        if let Some(body_id) = collider.attached_body {
            if let Some(body) = self.bodies.get(&body_id) {
                let world_pos = transform_point2(collider.offset, body.position, body.rotation);
                return (world_pos, body.rotation + collider.rotation);
            }
        }
        (collider.offset, collider.rotation)
    }

    fn collider_query_pose(&self, collider: &Collider2D) -> ([f32; 2], f32) {
        if self.auto_sync_transforms {
            return self.collider_world_pose(collider);
        }
        if let Some(body_id) = collider.attached_body {
            if let Some(body) = self.bodies.get(&body_id) {
                let world_pos = transform_point2(
                    collider.query_offset,
                    body.query_position,
                    body.query_rotation,
                );
                return (world_pos, body.query_rotation + collider.query_rotation);
            }
        }
        (collider.query_offset, collider.query_rotation)
    }

    fn apply_constant_forces(&mut self) {
        let entries: Vec<(BodyId2D, ConstantForce2D)> =
            self.constant_forces.iter().map(|(k, v)| (*k, *v)).collect();
        for (body_id, cf) in entries {
            let Some(body) = self.bodies.get_mut(&body_id) else {
                continue;
            };
            if !body.simulated || !body.is_dynamic() {
                continue;
            }
            let rel_world = rotate_vec2(cf.relative_force, body.rotation);
            let total_force = [cf.force[0] + rel_world[0], cf.force[1] + rel_world[1]];
            if total_force[0] != 0.0 || total_force[1] != 0.0 {
                body.add_force(total_force);
            }
            if cf.torque != 0.0 {
                body.add_torque(cf.torque);
            }
        }
    }

    fn solve_joints(&mut self, dt: f32) {
        if dt <= 0.0 || self.joints.is_empty() {
            return;
        }
        let joint_entries: Vec<(JointId2D, Joint2D)> =
            self.joints.iter().map(|(id, j)| (*id, *j)).collect();
        let mut broken = Vec::new();

        for (joint_id, joint) in joint_entries {
            let broke = match joint {
                Joint2D::Distance(dj) => self.solve_distance_joint(dj, dt),
                Joint2D::Spring(sj) => self.solve_spring_joint(sj, dt),
                Joint2D::Target(tj) => self.solve_target_joint(tj, dt),
                Joint2D::Fixed(fj) => self.solve_fixed_joint(fj, dt),
                Joint2D::Relative(rj) => self.solve_relative_joint(rj, dt),
                Joint2D::Friction(frj) => self.solve_friction_joint(frj, dt),
                Joint2D::Hinge(hj) => self.solve_hinge_joint(hj, dt),
                Joint2D::Slider(slj) => self.solve_slider_joint(slj, dt),
                Joint2D::Wheel(wj) => self.solve_wheel_joint(wj, dt),
            };
            if broke {
                broken.push(joint_id);
            }
        }

        for id in broken {
            self.joints.remove(&id);
            self.broken_joints.push(id);
        }
    }

    fn solve_distance_joint(&mut self, dj: DistanceJoint2D, dt: f32) -> bool {
        let (pos_a, rot_a, _) = self.body_pose_and_inv(dj.body_a);
        let world_a = transform_point2(dj.anchor_a, pos_a, rot_a);
        if let Some(bid_b) = dj.body_b {
            let (pos_b, rot_b, inv_b) = self.body_pose_and_inv(bid_b);
            if inv_b <= 0.0 {
                return false;
            }
            let world_b = transform_point2(dj.anchor_b, pos_b, rot_b);
            let delta = sub2(world_b, world_a);
            let dist = length2(delta);
            let err = dist - dj.distance.max(0.0);
            if dj.max_distance_only && err <= 0.0 {
                return false;
            }
            let reaction_force = (err.abs() / (inv_b * dt * dt)).min(1e9);
            if dj.break_force.is_finite() && reaction_force > dj.break_force {
                return true;
            }
            let dir = normalize2(delta).unwrap_or([1.0, 0.0]);
            if let Some(b) = self.bodies.get_mut(&bid_b) {
                b.position[0] -= dir[0] * err;
                b.position[1] -= dir[1] * err;
                let radial_v = dot2(b.linear_velocity, dir);
                b.linear_velocity[0] -= dir[0] * radial_v;
                b.linear_velocity[1] -= dir[1] * radial_v;
            }
        }
        false
    }

    fn solve_spring_joint(&mut self, sj: SpringJoint2D, dt: f32) -> bool {
        let (pos_a, rot_a, _) = self.body_pose_and_inv(sj.body_a);
        let world_a = transform_point2(sj.anchor_a, pos_a, rot_a);
        if let Some(bid_b) = sj.body_b {
            let (pos_b, rot_b, inv_b) = self.body_pose_and_inv(bid_b);
            if inv_b <= 0.0 {
                return false;
            }
            let world_b = transform_point2(sj.anchor_b, pos_b, rot_b);
            let delta = sub2(world_b, world_a);
            let dist = length2(delta);
            let stretch = dist - sj.distance.max(0.0);
            let dir = normalize2(delta).unwrap_or([1.0, 0.0]);
            let k = (sj.frequency.max(0.5) * std::f32::consts::TAU).powi(2) / inv_b;
            let force_mag = -k * stretch;
            if sj.break_force.is_finite() && force_mag.abs() > sj.break_force {
                return true;
            }
            if let Some(b) = self.bodies.get_mut(&bid_b) {
                let dv = force_mag * inv_b * dt;
                b.linear_velocity[0] += dir[0] * dv;
                b.linear_velocity[1] += dir[1] * dv;
                let damp = (1.0 - sj.damping_ratio.clamp(0.0, 1.0) * dt).max(0.0);
                b.linear_velocity[0] *= damp;
                b.linear_velocity[1] *= damp;
                b.position[0] += b.linear_velocity[0] * dt;
                b.position[1] += b.linear_velocity[1] * dt;
            }
        }
        false
    }

    fn solve_target_joint(&mut self, tj: TargetJoint2D, dt: f32) -> bool {
        let (pos, rot, inv_m) = self.body_pose_and_inv(tj.body);
        if inv_m <= 0.0 {
            return false;
        }
        let world_anchor = transform_point2(tj.anchor, pos, rot);
        let to_target = sub2(tj.target, world_anchor);
        let dist = length2(to_target);
        if dist <= 1e-6 {
            return false;
        }
        let dir = [to_target[0] / dist, to_target[1] / dist];
        let k = (tj.frequency.max(0.5) * std::f32::consts::TAU).powi(2) / inv_m;
        let force_mag = (k * dist).min(tj.max_force.max(0.0));
        if tj.break_force.is_finite() && force_mag > tj.break_force {
            return true;
        }
        if let Some(b) = self.bodies.get_mut(&tj.body) {
            let dv = force_mag * inv_m * dt;
            b.linear_velocity[0] += dir[0] * dv;
            b.linear_velocity[1] += dir[1] * dv;
            b.position[0] += b.linear_velocity[0] * dt;
            b.position[1] += b.linear_velocity[1] * dt;
        }
        false
    }

    fn solve_fixed_joint(&mut self, fj: FixedJoint2D, dt: f32) -> bool {
        let (pos_a, rot_a, _) = self.body_pose_and_inv(fj.body_a);
        if let Some(bid_b) = fj.body_b {
            let (pos_b, rot_b, inv_b) = self.body_pose_and_inv(bid_b);
            if inv_b <= 0.0 {
                return false;
            }
            let target_pos = transform_point2(fj.local_offset, pos_a, rot_a);
            let target_rot = rot_a + fj.reference_angle;
            let pos_err = length2(sub2(target_pos, pos_b));
            let rot_err = (target_rot - rot_b).abs();
            if (fj.break_force.is_finite() && pos_err / (inv_b * dt * dt) > fj.break_force)
                || (fj.break_torque.is_finite() && rot_err / (inv_b * dt * dt) > fj.break_torque)
            {
                return true;
            }
            if let Some(b) = self.bodies.get_mut(&bid_b) {
                b.position = target_pos;
                b.rotation = target_rot;
                b.linear_velocity = [0.0, 0.0];
                b.angular_velocity = 0.0;
            }
        }
        false
    }

    fn solve_relative_joint(&mut self, rj: RelativeJoint2D, dt: f32) -> bool {
        let (pos_a, rot_a, _) = self.body_pose_and_inv(rj.body_a);
        if let Some(bid_b) = rj.body_b {
            let (pos_b, rot_b, inv_b) = self.body_pose_and_inv(bid_b);
            if inv_b <= 0.0 {
                return false;
            }
            let desired_pos = transform_point2(rj.linear_offset, pos_a, rot_a);
            let desired_rot = rot_a + rj.angular_offset;
            let scale = rj.correction_scale.clamp(0.0, 1.0);
            let delta_p = sub2(desired_pos, pos_b);
            let max_disp = rj.max_force.max(0.0) * inv_b * dt * dt;
            let disp_len = length2(delta_p);
            let step_p = if disp_len > max_disp && disp_len > 1e-6 {
                [
                    delta_p[0] / disp_len * max_disp * scale,
                    delta_p[1] / disp_len * max_disp * scale,
                ]
            } else {
                [delta_p[0] * scale, delta_p[1] * scale]
            };
            let delta_r = (desired_rot - rot_b) * scale;
            if let Some(b) = self.bodies.get_mut(&bid_b) {
                b.position[0] += step_p[0];
                b.position[1] += step_p[1];
                b.rotation += delta_r;
            }
        }
        false
    }

    fn solve_friction_joint(&mut self, frj: FrictionJoint2D, dt: f32) -> bool {
        if let Some(bid_b) = frj.body_b {
            let (_, _, inv_b) = self.body_pose_and_inv(bid_b);
            if inv_b <= 0.0 {
                return false;
            }
            if (frj.break_force.is_finite() && frj.max_force > frj.break_force)
                || (frj.break_torque.is_finite() && frj.max_torque > frj.break_torque)
            {
                return true;
            }
            if let Some(b) = self.bodies.get_mut(&bid_b) {
                let speed = length2(b.linear_velocity);
                let max_dv = frj.max_force.max(0.0) * inv_b * dt;
                if speed <= max_dv {
                    b.linear_velocity = [0.0, 0.0];
                } else if speed > 1e-6 {
                    let factor = (speed - max_dv) / speed;
                    b.linear_velocity[0] *= factor;
                    b.linear_velocity[1] *= factor;
                }
                let ang_speed = b.angular_velocity.abs();
                let max_dw = frj.max_torque.max(0.0) * inv_b * dt;
                if ang_speed <= max_dw {
                    b.angular_velocity = 0.0;
                } else {
                    b.angular_velocity -= b.angular_velocity.signum() * max_dw;
                }
            }
        }
        false
    }

    fn solve_hinge_joint(&mut self, hj: HingeJoint2D, dt: f32) -> bool {
        let (pos_a, rot_a, _) = self.body_pose_and_inv(hj.body_a);
        let world_a = transform_point2(hj.anchor_a, pos_a, rot_a);
        if let Some(bid_b) = hj.body_b {
            let (_, _, inv_b) = self.body_pose_and_inv(bid_b);
            if inv_b <= 0.0 {
                return false;
            }
            if let Some(b) = self.bodies.get_mut(&bid_b) {
                if hj.use_motor {
                    let max_dw = hj.motor.max_motor_torque.max(0.0) * inv_b * dt;
                    let diff = (hj.motor.motor_speed - b.angular_velocity).clamp(-max_dw, max_dw);
                    b.angular_velocity += diff;
                    b.rotation += b.angular_velocity * dt;
                }
                if hj.use_limits {
                    let rel_angle = b.rotation - rot_a;
                    let clamped = rel_angle.clamp(hj.limits.min, hj.limits.max);
                    b.rotation = rot_a + clamped;
                }
                let rotated_anchor_b = rotate_vec2(hj.anchor_b, b.rotation);
                b.position = sub2(world_a, rotated_anchor_b);
            }
        }
        false
    }

    fn solve_slider_joint(&mut self, slj: SliderJoint2D, dt: f32) -> bool {
        let (pos_a, rot_a, _) = self.body_pose_and_inv(slj.body_a);
        let world_a = transform_point2(slj.anchor_a, pos_a, rot_a);
        let axis_angle = rot_a + slj.angle_degrees.to_radians();
        let axis = rotate_vec2([1.0, 0.0], axis_angle);
        if let Some(bid_b) = slj.body_b {
            let (_, _, inv_b) = self.body_pose_and_inv(bid_b);
            if inv_b <= 0.0 {
                return false;
            }
            if let Some(b) = self.bodies.get_mut(&bid_b) {
                let rel = sub2(b.position, world_a);
                let mut coord = dot2(rel, axis);
                if slj.use_motor {
                    let max_dv = slj.motor.max_motor_torque.max(0.0) * inv_b * dt;
                    let v_along = dot2(b.linear_velocity, axis);
                    let dv = (slj.motor.motor_speed - v_along).clamp(-max_dv, max_dv);
                    let new_v = v_along + dv;
                    b.linear_velocity = [axis[0] * new_v, axis[1] * new_v];
                    coord += new_v * dt;
                }
                if slj.use_limits {
                    coord = coord.clamp(slj.limits.min, slj.limits.max);
                }
                b.position = [world_a[0] + axis[0] * coord, world_a[1] + axis[1] * coord];
            }
        }
        false
    }

    fn solve_wheel_joint(&mut self, wj: WheelJoint2D, dt: f32) -> bool {
        let (pos_a, rot_a, _) = self.body_pose_and_inv(wj.body_a);
        let world_a = transform_point2(wj.anchor_a, pos_a, rot_a);
        let susp_angle = rot_a + wj.suspension_angle_degrees.to_radians();
        let susp_axis = rotate_vec2([1.0, 0.0], susp_angle);
        if let Some(bid_b) = wj.body_b {
            let (_, _, inv_b) = self.body_pose_and_inv(bid_b);
            if inv_b <= 0.0 {
                return false;
            }
            if let Some(b) = self.bodies.get_mut(&bid_b) {
                let rel = sub2(b.position, world_a);
                let offset_along = dot2(rel, susp_axis);
                let k = (wj.suspension_frequency.max(0.5) * std::f32::consts::TAU).powi(2) / inv_b;
                let spring_acc = -k * offset_along * inv_b;
                let v_along = dot2(b.linear_velocity, susp_axis) + spring_acc * dt;
                let damp = (1.0 - wj.suspension_damping_ratio.clamp(0.0, 1.0) * dt).max(0.0);
                let new_v_along = v_along * damp;
                let new_coord = offset_along + new_v_along * dt;
                b.linear_velocity = [susp_axis[0] * new_v_along, susp_axis[1] * new_v_along];
                b.position = [
                    world_a[0] + susp_axis[0] * new_coord,
                    world_a[1] + susp_axis[1] * new_coord,
                ];
                if wj.use_motor {
                    let max_dw = wj.motor.max_motor_torque.max(0.0) * inv_b * dt;
                    let dw = (wj.motor.motor_speed - b.angular_velocity).clamp(-max_dw, max_dw);
                    b.angular_velocity += dw;
                    b.rotation += b.angular_velocity * dt;
                }
            }
        }
        false
    }

    fn body_pose_and_inv(&self, id: BodyId2D) -> ([f32; 2], f32, f32) {
        self.bodies.get(&id).map_or(([0.0, 0.0], 0.0, 0.0), |b| {
            (b.position, b.rotation, b.inverse_mass())
        })
    }

    fn endpoint_for(&self, collider: &Collider2D) -> Endpoint2D {
        let mut body_game_object = None;
        let mut body_type = None;
        let mut use_full_kinematic_contacts = false;
        let mut active = collider.active && collider.enabled;
        let mut layer = collider.layer;
        if let Some(body_id) = collider.attached_body {
            if let Some(body) = self.bodies.get(&body_id) {
                body_game_object = Some(body.game_object);
                body_type = Some(body.body_type);
                use_full_kinematic_contacts = body.use_full_kinematic_contacts;
                if !body.simulated {
                    active = false;
                }
                if layer == 0 && body.layer != 0 {
                    layer = body.layer;
                }
            }
        }
        Endpoint2D {
            collider_id: collider.id,
            collider_game_object: collider.game_object,
            body_id: collider.attached_body,
            body_game_object,
            body_type,
            use_full_kinematic_contacts,
            is_trigger: collider.is_trigger,
            layer,
            active,
        }
    }

    fn collider_velocity(&self, collider: &Collider2D) -> [f32; 2] {
        if let Some(body_id) = collider.attached_body {
            if let Some(body) = self.bodies.get(&body_id) {
                return body.linear_velocity;
            }
        }
        [0.0, 0.0]
    }

    fn apply_area_and_point_effectors(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let collider_ids: Vec<ColliderId2D> = self.colliders.keys().copied().collect();
        for eff_col_id in &collider_ids {
            let Some(eff_col) = self.colliders.get(eff_col_id).cloned() else {
                continue;
            };
            if !eff_col.used_by_effector || !self.is_collider_simulated(&eff_col) {
                continue;
            }
            let Some(eff_list) = self.effectors.get(eff_col_id).cloned() else {
                continue;
            };
            let has_area_or_point = eff_list.iter().any(|e| {
                matches!(
                    e,
                    Effector2D::Area(_) | Effector2D::Point(_) | Effector2D::Buoyancy(_)
                )
            });
            if !has_area_or_point {
                continue;
            }
            let (eff_center, eff_angle) = self.collider_world_pose(&eff_col);
            for other_col_id in &collider_ids {
                if other_col_id == eff_col_id {
                    continue;
                }
                let Some(other_col) = self.colliders.get(other_col_id).cloned() else {
                    continue;
                };
                if !self.is_collider_simulated(&other_col) {
                    continue;
                }
                let Some(other_body_id) = other_col.attached_body else {
                    continue;
                };
                let (other_center, other_angle) = self.collider_world_pose(&other_col);
                if compute_contact2d(
                    &eff_col.shape,
                    eff_center,
                    eff_angle,
                    &other_col.shape,
                    other_center,
                    other_angle,
                )
                .is_none()
                {
                    continue;
                }
                let other_layer = self.endpoint_for(&other_col).layer;
                for effector in &eff_list {
                    match effector {
                        Effector2D::Area(area) => {
                            if !area.allows_layer(other_layer) {
                                continue;
                            }
                            let force = area.force_vector(eff_angle);
                            if let Some(body) = self.bodies.get_mut(&other_body_id) {
                                if body.is_dynamic() && body.simulated {
                                    body.add_force(force);
                                    if area.drag > 0.0 {
                                        let factor = (1.0 - area.drag * dt).max(0.0);
                                        body.linear_velocity[0] *= factor;
                                        body.linear_velocity[1] *= factor;
                                    }
                                    if area.angular_drag > 0.0 {
                                        let factor = (1.0 - area.angular_drag * dt).max(0.0);
                                        body.angular_velocity *= factor;
                                    }
                                }
                            }
                        }
                        Effector2D::Point(point_eff) => {
                            if !point_eff.allows_layer(other_layer) {
                                continue;
                            }
                            let delta = sub2(other_center, eff_center);
                            let dist = length2(delta);
                            let dir = normalize2(delta).unwrap_or([1.0, 0.0]);
                            let scaled_dist = (dist * point_eff.distance_scale).max(1.0);
                            let mag = point_eff.force_magnitude / scaled_dist;
                            let force = [dir[0] * mag, dir[1] * mag];
                            if let Some(body) = self.bodies.get_mut(&other_body_id) {
                                if body.is_dynamic() && body.simulated {
                                    body.add_force(force);
                                    if point_eff.drag > 0.0 {
                                        let factor = (1.0 - point_eff.drag * dt).max(0.0);
                                        body.linear_velocity[0] *= factor;
                                        body.linear_velocity[1] *= factor;
                                    }
                                }
                            }
                        }
                        Effector2D::Buoyancy(buoyancy) => {
                            if !buoyancy.allows_layer(other_layer) {
                                continue;
                            }
                            let surface_y = eff_center[1] + buoyancy.surface_level;
                            let (min_y, max_y, area) = shape_vertical_bounds_and_area(
                                &other_col.shape,
                                other_center,
                                other_angle,
                            );
                            if min_y >= surface_y || area <= 0.0 {
                                continue;
                            }
                            let height = (max_y - min_y).max(1e-4);
                            let submerged_fraction = ((surface_y - min_y) / height).clamp(0.0, 1.0);
                            let displaced_volume = area * submerged_fraction;
                            let grav_mag = length2(self.gravity);
                            let effective_g = if grav_mag > 1e-5 { grav_mag } else { 9.81 };
                            let upward_buoyancy =
                                buoyancy.density.max(0.0) * displaced_volume * effective_g;
                            let step_phase = (self.step_count as f32) * 0.7
                                + (other_body_id.as_u64() as f32) * 1.3;
                            let flow = buoyancy.flow_force_vector(step_phase);
                            let total_force = [
                                flow[0] * submerged_fraction,
                                upward_buoyancy + flow[1] * submerged_fraction,
                            ];
                            if let Some(body) = self.bodies.get_mut(&other_body_id) {
                                if body.is_dynamic() && body.simulated {
                                    body.add_force(total_force);
                                    if buoyancy.linear_drag > 0.0 {
                                        let factor = (1.0
                                            - buoyancy.linear_drag * submerged_fraction * dt)
                                            .max(0.0);
                                        body.linear_velocity[0] *= factor;
                                        body.linear_velocity[1] *= factor;
                                    }
                                    if buoyancy.angular_drag > 0.0 {
                                        let factor = (1.0
                                            - buoyancy.angular_drag * submerged_fraction * dt)
                                            .max(0.0);
                                        body.angular_velocity *= factor;
                                    }
                                }
                            }
                        }
                        Effector2D::Platform(_) | Effector2D::Surface(_) => {}
                    }
                }
            }
        }
    }

    fn apply_rider_sticks(&mut self) {
        let sticks: Vec<(BodyId2D, RiderStick2D)> =
            self.riders.iter().map(|(k, v)| (*k, *v)).collect();
        for (rider_id, stick) in sticks {
            let Some(carrier) = self.bodies.get(&stick.carrier) else {
                continue;
            };
            let carrier_position = carrier.position;
            let carrier_rotation = carrier.rotation;
            let carrier_velocity = carrier.linear_velocity;
            let carrier_awake = !carrier.sleeping;
            let Some(rider) = self.bodies.get_mut(&rider_id) else {
                continue;
            };
            let world_offset = rotate_vec2(stick.offset, carrier_rotation);
            rider.position = [
                carrier_position[0] + world_offset[0],
                carrier_position[1] + world_offset[1],
            ];
            rider.linear_velocity = carrier_velocity;
            if carrier_awake {
                rider.wake_up();
            }
        }
    }

    fn sync_bodies_to_backend(&mut self, dt: f32) {
        for body in self.bodies.values_mut() {
            body.previous_position = body.position;
            body.previous_rotation = body.rotation;
        }
        let ids: Vec<BodyId2D> = self.bodies.keys().copied().collect();
        for id in ids {
            let Some(body) = self.bodies.get(&id) else {
                continue;
            };
            if !body.simulated {
                continue;
            }
            let position = body.move_target_position.unwrap_or(body.position);
            let rotation = body.move_target_rotation.unwrap_or(body.rotation);
            self.backend.set_body_pose(id, position, rotation, false);
            let angular = if body.freeze_rotation {
                0.0
            } else {
                body.angular_velocity
            };
            self.backend
                .set_body_velocity(id, body.linear_velocity, angular, false);
            self.backend.set_body_gravity_scale(id, body.gravity_scale);
            self.backend
                .set_body_damping(id, body.linear_drag, body.angular_drag);
            self.backend
                .set_body_freeze_rotation(id, body.freeze_rotation);
            let continuous = body.collision_detection_mode == CollisionDetectionMode2D::Continuous;
            self.backend.set_body_ccd(id, continuous);
            let travel = body.linear_velocity[0].hypot(body.linear_velocity[1]) * dt;
            self.backend
                .set_body_soft_ccd(id, if continuous { travel } else { 0.0 });
            self.backend.set_body_sleeping(id, body.sleeping);
            self.backend.reset_forces(id);
            if body.accumulated_force != [0.0, 0.0] {
                self.backend.apply_force(id, body.accumulated_force);
            }
            if body.accumulated_torque != 0.0 {
                self.backend.apply_torque(id, body.accumulated_torque);
            }
        }
        for body in self.bodies.values_mut() {
            body.accumulated_force = [0.0, 0.0];
            body.accumulated_torque = 0.0;
        }
        for (&id, collider) in &self.colliders {
            self.backend.set_collider_material(id, collider.material);
        }
    }

    fn step_backend(&mut self, dt: f32) {
        let platforms = self.platform_handles();
        self.backend
            .step(self.gravity, dt, &self.collision_matrix, &platforms);
    }

    fn sync_bodies_from_backend(&mut self) {
        let ids: Vec<BodyId2D> = self.bodies.keys().copied().collect();
        for id in ids {
            let Some(state) = self.backend.body_state(id) else {
                continue;
            };
            let Some(body) = self.bodies.get_mut(&id) else {
                continue;
            };
            if !body.simulated {
                continue;
            }
            body.position = state.position;
            body.rotation = state.rotation;
            body.linear_velocity = state.linear_velocity;
            body.angular_velocity = if body.freeze_rotation {
                0.0
            } else {
                state.angular_velocity
            };
            body.sleeping = state.sleeping && body.sleep_mode != RigidbodySleepMode2D::NeverSleep;
            if let Some(target) = body.move_target_position.take() {
                body.position = target;
            }
            if let Some(target) = body.move_target_rotation.take() {
                body.rotation = target;
            }
        }
    }

    fn platform_handles(&self) -> HashMap<ColliderHandle, PlatformEffector2D> {
        let mut map = HashMap::new();
        for (id, collider) in &self.colliders {
            let Some(platform) = self.platform_effector_for(collider) else {
                continue;
            };
            let Some(handle) = self.backend.collider_handle(*id) else {
                continue;
            };
            map.insert(handle, platform);
        }
        map
    }

    fn platform_effector_for(&self, collider: &Collider2D) -> Option<PlatformEffector2D> {
        if !collider.used_by_effector {
            return None;
        }
        let list = self.effectors.get(&collider.id)?;
        for eff in list {
            if let Effector2D::Platform(p) = eff {
                return Some(*p);
            }
        }
        None
    }

    fn surface_effector_for(&self, collider: &Collider2D) -> Option<SurfaceEffector2D> {
        if !collider.used_by_effector {
            return None;
        }
        let list = self.effectors.get(&collider.id)?;
        for eff in list {
            if let Effector2D::Surface(s) = eff {
                return Some(*s);
            }
        }
        None
    }

    fn collect_contacts(&mut self) -> BTreeMap<(ColliderId2D, ColliderId2D), PairState2D> {
        let mut active_pairs: BTreeMap<(ColliderId2D, ColliderId2D), PairState2D> = BTreeMap::new();
        let pairs: Vec<(ColliderHandle, ColliderHandle)> = self
            .backend
            .contact_pairs()
            .filter(|pair| pair.has_any_active_contact())
            .map(|pair| (pair.collider1, pair.collider2))
            .collect();
        for (first, second) in pairs {
            self.insert_contact_pair(&mut active_pairs, first, second);
        }
        let triggers: Vec<(ColliderHandle, ColliderHandle)> = self
            .backend
            .intersection_pairs()
            .into_iter()
            .filter(|(_, _, intersecting)| *intersecting)
            .map(|(first, second, _)| (first, second))
            .collect();
        for (first, second) in triggers {
            self.insert_trigger_pair(&mut active_pairs, first, second);
        }
        active_pairs
    }

    fn insert_contact_pair(
        &mut self,
        active_pairs: &mut BTreeMap<(ColliderId2D, ColliderId2D), PairState2D>,
        first: ColliderHandle,
        second: ColliderHandle,
    ) {
        let Some(pair) = self.pair_endpoints(first, second) else {
            return;
        };
        let (id_a, id_b) = (pair.id_a, pair.id_b);
        let (col_a, col_b) = (&pair.col_a, &pair.col_b);
        let (ep_a, ep_b) = (pair.ep_a, pair.ep_b);
        let Some(contact) = self.backend_contact(first, second, id_a) else {
            return;
        };
        let rel_vel = sub2(self.collider_velocity(col_b), self.collider_velocity(col_a));
        let outward = [-contact.normal[0], -contact.normal[1]];
        let angle_a = self.collider_world_pose(col_a).1;
        let angle_b = self.collider_world_pose(col_b).1;
        self.apply_surface_effector_on_pair(col_a, angle_a, col_b, ep_b.layer, outward);
        self.apply_surface_effector_on_pair(
            col_b,
            angle_b,
            col_a,
            ep_a.layer,
            [-outward[0], -outward[1]],
        );
        active_pairs.insert(
            (id_a, id_b),
            PairState2D {
                is_trigger: false,
                endpoint_a: ep_a,
                endpoint_b: ep_b,
                contacts_for_a: vec![contact],
                rel_vel_for_a: rel_vel,
            },
        );
    }

    fn insert_trigger_pair(
        &mut self,
        active_pairs: &mut BTreeMap<(ColliderId2D, ColliderId2D), PairState2D>,
        first: ColliderHandle,
        second: ColliderHandle,
    ) {
        let Some(pair) = self.pair_endpoints(first, second) else {
            return;
        };
        let (id_a, id_b) = (pair.id_a, pair.id_b);
        let (col_a, col_b) = (&pair.col_a, &pair.col_b);
        let (ep_a, ep_b) = (pair.ep_a, pair.ep_b);
        if !ep_a.is_trigger && !ep_b.is_trigger {
            return;
        }
        let rel_vel = sub2(self.collider_velocity(col_b), self.collider_velocity(col_a));
        active_pairs.insert(
            (id_a, id_b),
            PairState2D {
                is_trigger: true,
                endpoint_a: ep_a,
                endpoint_b: ep_b,
                contacts_for_a: Vec::new(),
                rel_vel_for_a: rel_vel,
            },
        );
    }

    fn pair_endpoints(
        &self,
        first: ColliderHandle,
        second: ColliderHandle,
    ) -> Option<PairEndpoints2D> {
        let id_first = self.backend.collider_id(first)?;
        let id_second = self.backend.collider_id(second)?;
        let (id_a, id_b) = ordered_pair(id_first, id_second);
        let col_a = self.colliders.get(&id_a)?.clone();
        let col_b = self.colliders.get(&id_b)?.clone();
        if self.ignored_pairs.contains(&(id_a, id_b)) {
            return None;
        }
        if !self.is_collider_simulated(&col_a) || !self.is_collider_simulated(&col_b) {
            return None;
        }
        if col_a.attached_body.is_some() && col_a.attached_body == col_b.attached_body {
            return None;
        }
        let ep_a = self.endpoint_for(&col_a);
        let ep_b = self.endpoint_for(&col_b);
        if !self
            .collision_matrix
            .is_enabled(ep_a.layer as usize, ep_b.layer as usize)
        {
            return None;
        }
        Some(PairEndpoints2D {
            id_a,
            id_b,
            col_a,
            col_b,
            ep_a,
            ep_b,
        })
    }

    fn backend_contact(
        &self,
        first: ColliderHandle,
        second: ColliderHandle,
        id_a: ColliderId2D,
    ) -> Option<ContactPoint2D> {
        let pair = self.backend.contact_pair(first, second)?;
        let id_first = self.backend.collider_id(first)?;
        let first_is_a = id_first == id_a;
        let pose_first = self.backend.collider_world_pose(first)?;
        let pose_second = self.backend.collider_world_pose(second)?;
        let mut best: Option<(f32, [f32; 2], [f32; 2], f32)> = None;
        for manifold in pair.manifolds() {
            let normal = manifold.data.normal;
            let raw = [normal.x, normal.y];
            let normal_for_a = if first_is_a {
                [-raw[0], -raw[1]]
            } else {
                [raw[0], raw[1]]
            };
            let sub_first = manifold.subshape_pos1();
            let sub_second = manifold.subshape_pos2();
            for point in &manifold.points {
                let p1 = transformed_point(pose_first, sub_first, point.local_p1);
                let p2 = transformed_point(pose_second, sub_second, point.local_p2);
                let world = [0.5 * (p1[0] + p2[0]), 0.5 * (p1[1] + p2[1])];
                let impulse = point.data.impulse;
                let better = best.is_none_or(|(dist, _, _, _)| point.dist < dist);
                if better {
                    best = Some((point.dist, world, normal_for_a, impulse));
                }
            }
        }
        let (dist, world, normal_for_a, impulse) = best?;
        Some(ContactPoint2D {
            point: world,
            normal: normal_for_a,
            separation: dist,
            normal_impulse: impulse.abs(),
        })
    }

    fn apply_surface_effector_on_pair(
        &mut self,
        surface_col: &Collider2D,
        surface_angle: f32,
        other_col: &Collider2D,
        other_layer: u8,
        outward_normal_from_surface: [f32; 2],
    ) {
        let Some(surf) = self.surface_effector_for(surface_col) else {
            return;
        };
        if !surf.allows_layer(other_layer) {
            return;
        }
        let Some(other_body_id) = other_col.attached_body else {
            return;
        };
        let Some(body) = self.bodies.get_mut(&other_body_id) else {
            return;
        };
        if !body.is_dynamic() || !body.simulated {
            return;
        }
        let mut tangent = [
            outward_normal_from_surface[1],
            -outward_normal_from_surface[0],
        ];
        let local_right = rotate_vec2([1.0, 0.0], surface_angle);
        if dot2(tangent, local_right) < 0.0 {
            tangent = [-tangent[0], -tangent[1]];
        }
        let current_tangent_speed = dot2(body.linear_velocity, tangent);
        let delta_speed = (surf.speed - current_tangent_speed) * surf.force_scale.clamp(0.0, 1.0);
        body.linear_velocity[0] += tangent[0] * delta_speed;
        body.linear_velocity[1] += tangent[1] * delta_speed;
        body.wake_up();
    }

    fn emit_transition_messages(
        &mut self,
        current_pairs: BTreeMap<(ColliderId2D, ColliderId2D), PairState2D>,
    ) {
        for (key, state) in &current_pairs {
            let phase = if self.touching_pairs.contains_key(key) {
                Phase::Stay
            } else {
                Phase::Enter
            };
            let routed = route_pair_messages_2d(
                phase,
                state.is_trigger,
                state.endpoint_a,
                state.endpoint_b,
                &state.contacts_for_a,
                state.rel_vel_for_a,
                &self.collision_matrix,
            );
            self.messages.extend(routed);
        }

        for (key, prev_state) in &self.touching_pairs {
            if current_pairs.contains_key(key) {
                continue;
            }
            if self.ignored_pairs.contains(key) {
                continue;
            }
            if !self.callbacks_on_disable {
                let a_active = self
                    .colliders
                    .get(&key.0)
                    .is_some_and(|c| self.is_collider_simulated(c));
                let b_active = self
                    .colliders
                    .get(&key.1)
                    .is_some_and(|c| self.is_collider_simulated(c));
                if !a_active || !b_active {
                    continue;
                }
            }
            let routed = route_pair_messages_2d(
                Phase::Exit,
                prev_state.is_trigger,
                prev_state.endpoint_a,
                prev_state.endpoint_b,
                &prev_state.contacts_for_a,
                prev_state.rel_vel_for_a,
                &self.collision_matrix,
            );
            self.messages.extend(routed);
        }

        self.touching_pairs = current_pairs;
    }
}

fn shape_vertical_bounds_and_area(
    shape: &Shape2D,
    center: [f32; 2],
    angle: f32,
) -> (f32, f32, f32) {
    match shape {
        Shape2D::Circle { radius } => {
            let r = radius.max(0.0);
            (center[1] - r, center[1] + r, std::f32::consts::PI * r * r)
        }
        Shape2D::Box { half_extents } => {
            let hx = half_extents[0].max(0.0);
            let hy = half_extents[1].max(0.0);
            let locals = [[-hx, -hy], [hx, -hy], [hx, hy], [-hx, hy]];
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for p in &locals {
                let wp = transform_point2(*p, center, angle);
                min_y = min_y.min(wp[1]);
                max_y = max_y.max(wp[1]);
            }
            (min_y, max_y, 4.0 * hx * hy)
        }
        Shape2D::Edge { start, end } => {
            let a = transform_point2(*start, center, angle);
            let b = transform_point2(*end, center, angle);
            (a[1].min(b[1]), a[1].max(b[1]), 0.0)
        }
        Shape2D::Capsule { .. } => {
            let Some(verts) = shape_vertices_world(shape, center, angle) else {
                return (center[1], center[1], 0.0);
            };
            polygon_vertical_bounds_and_area(&verts)
        }
        Shape2D::Polygon { vertices } => {
            if vertices.len() < 3 {
                return (center[1], center[1], 0.0);
            }
            let mut verts = Vec::with_capacity(vertices.len());
            for v in vertices {
                verts.push(transform_point2(*v, center, angle));
            }
            polygon_vertical_bounds_and_area(&verts)
        }
        Shape2D::Composite { shapes } => {
            if shapes.is_empty() {
                return (center[1], center[1], 0.0);
            }
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            let mut total_area = 0.0f32;
            for sub in shapes {
                let (s_min, s_max, s_area) = shape_vertical_bounds_and_area(sub, center, angle);
                min_y = min_y.min(s_min);
                max_y = max_y.max(s_max);
                total_area += s_area;
            }
            (min_y, max_y, total_area)
        }
    }
}

fn transformed_point(pose: ([f32; 2], f32), subshape: Option<&Pose>, local: Vector) -> [f32; 2] {
    let mut point = [local.x, local.y];
    if let Some(sub) = subshape {
        let (sin, cos) = sub.rotation.angle().sin_cos();
        point = [
            cos * point[0] - sin * point[1] + sub.translation.x,
            sin * point[0] + cos * point[1] + sub.translation.y,
        ];
    }
    let (sin, cos) = pose.1.sin_cos();
    [
        pose.0[0] + cos * point[0] - sin * point[1],
        pose.0[1] + sin * point[0] + cos * point[1],
    ]
}

fn ordered_pair(a: ColliderId2D, b: ColliderId2D) -> (ColliderId2D, ColliderId2D) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Conservative-advancement sweep of a translated box against a convex outline.
/// Returns the travelled distance and the surface normal at the contact.
fn box_cast_travel(
    probe_verts: &[[f32; 2]],
    dir: [f32; 2],
    max_distance: f32,
    outline: &[[f32; 2]],
) -> Option<(f32, [f32; 2])> {
    let mut travel = 0.0f32;
    for _ in 0..96 {
        let moved: Vec<[f32; 2]> = probe_verts
            .iter()
            .map(|corner| [corner[0] + dir[0] * travel, corner[1] + dir[1] * travel])
            .collect();
        let (gap, axis) = convex_gap(&moved, outline);
        if gap <= 0.0 {
            let mut normal = axis;
            if dot2(normal, dir) > 0.0 {
                normal = [-normal[0], -normal[1]];
            }
            return Some((travel, normal));
        }
        travel += gap;
        if travel > max_distance {
            return None;
        }
    }
    None
}

fn polygon_vertical_bounds_and_area(verts: &[[f32; 2]]) -> (f32, f32, f32) {
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut signed_twice_area = 0.0f32;
    for i in 0..verts.len() {
        let a = verts[i];
        let b = verts[(i + 1) % verts.len()];
        min_y = min_y.min(a[1]);
        max_y = max_y.max(a[1]);
        signed_twice_area += a[0] * b[1] - b[0] * a[1];
    }
    (min_y, max_y, 0.5 * signed_twice_area.abs())
}
