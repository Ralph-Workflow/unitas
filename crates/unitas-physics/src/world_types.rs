use super::{BounceCombine, ColliderShape, EntityId, FrictionCombine, SolverType};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolverSettings {
    pub num_solver_iterations: usize,
    pub num_additional_friction_iterations: usize,
    pub num_internal_pgs_iterations: usize,
    pub contact_offset: f64,
    pub allowed_linear_error: f64,
    pub max_depenetration_velocity: f64,
    pub deterministic_accumulation: bool,
    pub solver_type: SolverType,
}

impl Default for SolverSettings {
    fn default() -> Self {
        Self {
            num_solver_iterations: 4,
            num_additional_friction_iterations: 1,
            num_internal_pgs_iterations: 1,
            contact_offset: 0.02,
            allowed_linear_error: 0.005,
            max_depenetration_velocity: 3.0,
            deterministic_accumulation: true,
            solver_type: SolverType::Default,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionContact {
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub impulse: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CollisionPayload {
    pub contacts: Vec<CollisionContact>,
    pub relative_velocity: [f64; 3],
    pub total_impulse: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsMaterial3D {
    pub friction: f64,
    pub restitution: f64,
    pub friction_combine: FrictionCombine,
    pub restitution_combine: BounceCombine,
}

impl Default for PhysicsMaterial3D {
    fn default() -> Self {
        Self {
            friction: 0.6,
            restitution: 0.0,
            friction_combine: FrictionCombine::Average,
            restitution_combine: BounceCombine::Average,
        }
    }
}

impl PhysicsMaterial3D {
    pub fn new(friction: f64, restitution: f64) -> Self {
        Self {
            friction: friction.max(0.0),
            restitution: restitution.max(0.0),
            friction_combine: FrictionCombine::Average,
            restitution_combine: BounceCombine::Average,
        }
    }
}

pub fn combine_materials(a: &PhysicsMaterial3D, b: &PhysicsMaterial3D) -> PhysicsMaterial3D {
    let friction_combine =
        if friction_priority(a.friction_combine) >= friction_priority(b.friction_combine) {
            a.friction_combine
        } else {
            b.friction_combine
        };
    let restitution_combine =
        if bounce_priority(a.restitution_combine) >= bounce_priority(b.restitution_combine) {
            a.restitution_combine
        } else {
            b.restitution_combine
        };
    PhysicsMaterial3D {
        friction: combine_friction(a.friction, b.friction, friction_combine),
        restitution: combine_restitution(a.restitution, b.restitution, restitution_combine),
        friction_combine,
        restitution_combine,
    }
}

fn friction_priority(rule: FrictionCombine) -> u8 {
    match rule {
        FrictionCombine::Average => 0,
        FrictionCombine::Minimum => 1,
        FrictionCombine::Multiply => 2,
        FrictionCombine::Maximum => 3,
    }
}

fn bounce_priority(rule: BounceCombine) -> u8 {
    match rule {
        BounceCombine::Average => 0,
        BounceCombine::Minimum => 1,
        BounceCombine::Multiply => 2,
        BounceCombine::Maximum => 3,
    }
}

fn combine_friction(first: f64, second: f64, rule: FrictionCombine) -> f64 {
    match rule {
        FrictionCombine::Average => (first + second) / 2.0,
        FrictionCombine::Minimum => first.min(second).abs(),
        FrictionCombine::Multiply => first * second,
        FrictionCombine::Maximum => first.max(second),
    }
}

fn combine_restitution(first: f64, second: f64, rule: BounceCombine) -> f64 {
    match rule {
        BounceCombine::Average => (first + second) / 2.0,
        BounceCombine::Minimum => first.min(second).abs(),
        BounceCombine::Maximum => first.max(second),
        BounceCombine::Multiply => first * second,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColliderDesc {
    pub shape: ColliderShape,
    pub offset: [f64; 3],
    pub rotation: [f64; 4],
    pub is_trigger: bool,
    pub material: Option<PhysicsMaterial3D>,
    pub layer: u32,
}

/// A capsule described by its segment endpoints and radius, as used by shape casts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule {
    pub point1: [f64; 3],
    pub point2: [f64; 3],
    pub radius: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhysicsDiagnostic {
    pub entity: EntityId,
    pub object_name: String,
    pub code: &'static str,
    pub message: String,
}
