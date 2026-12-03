use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedCollider2D {
    pub entity: u64,
    pub layer: u32,
    pub enabled: bool,
    pub is_trigger: bool,
    pub used_by_effector: bool,
    pub used_by_composite: bool,
    pub offset: [f32; 2],
    pub shape: CookedColliderShape2D,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CookedColliderShape2D {
    Box {
        size: [f32; 2],
    },
    Circle {
        radius: f32,
    },
    Capsule {
        size: [f32; 2],
        direction: u32,
    },
    Polygon {
        vertices: Vec<[f32; 2]>,
    },
    Edge {
        points: Vec<[f32; 2]>,
    },
    Composite {
        geometry_type: u32,
        generation_type: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedRigidbody2D {
    pub entity: u64,
    pub body_type: u32,
    pub simulated: bool,
    pub mass: f32,
    pub gravity_scale: f32,
    pub linear_drag: f32,
    pub angular_drag: f32,
    pub interpolation: u32,
    pub collision_detection: u32,
    pub sleep_mode: u32,
    pub constraints: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedEffector2D {
    pub entity: u64,
    pub enabled: bool,
    pub use_collider_mask: bool,
    pub collider_mask: u32,
    pub kind: CookedEffectorKind2D,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CookedEffectorKind2D {
    Platform {
        use_one_way: bool,
        use_one_way_grouping: bool,
        surface_arc: f32,
        use_side_friction: bool,
        use_side_bounce: bool,
        side_arc: f32,
        rotational_offset: f32,
    },
    Surface {
        speed: f32,
        speed_variation: f32,
        force_scale: f32,
        use_contact_force: bool,
        use_friction: bool,
        use_bounce: bool,
    },
    Area {
        use_global_angle: bool,
        force_angle: f32,
        force_magnitude: f32,
        force_variation: f32,
        force_target: u32,
        drag: f32,
        angular_drag: f32,
    },
    Point {
        force_magnitude: f32,
        force_variation: f32,
        distance_scale: f32,
        force_source: u32,
        force_target: u32,
        force_mode: u32,
        drag: f32,
        angular_drag: f32,
    },
    Buoyancy {
        surface_level: f32,
        density: f32,
        linear_drag: f32,
        angular_drag: f32,
        flow_angle: f32,
        flow_magnitude: f32,
        flow_variation: f32,
    },
}

pub(crate) fn cook_physics_2d(
    physics: &crate::scene::scene_physics::AssembledScenePhysics,
) -> (
    Vec<CookedCollider2D>,
    Vec<CookedEffector2D>,
    Vec<CookedRigidbody2D>,
) {
    let colliders = physics
        .colliders
        .iter()
        .map(|collider| CookedCollider2D {
            entity: collider.entity.as_u64(),
            layer: collider.layer,
            enabled: collider.enabled,
            is_trigger: collider.is_trigger,
            used_by_effector: collider.used_by_effector,
            used_by_composite: collider.used_by_composite,
            offset: collider.offset,
            shape: match &collider.shape {
                crate::scene::scene_physics::ColliderShape2DDesc::Box { size } => {
                    CookedColliderShape2D::Box { size: *size }
                }
                crate::scene::scene_physics::ColliderShape2DDesc::Circle { radius } => {
                    CookedColliderShape2D::Circle { radius: *radius }
                }
                crate::scene::scene_physics::ColliderShape2DDesc::Capsule { size, direction } => {
                    CookedColliderShape2D::Capsule {
                        size: *size,
                        direction: *direction,
                    }
                }
                crate::scene::scene_physics::ColliderShape2DDesc::Polygon { vertices } => {
                    CookedColliderShape2D::Polygon {
                        vertices: vertices.clone(),
                    }
                }
                crate::scene::scene_physics::ColliderShape2DDesc::Edge { points } => {
                    CookedColliderShape2D::Edge {
                        points: points.clone(),
                    }
                }
                crate::scene::scene_physics::ColliderShape2DDesc::Composite {
                    geometry_type,
                    generation_type,
                } => CookedColliderShape2D::Composite {
                    geometry_type: *geometry_type,
                    generation_type: *generation_type,
                },
            },
        })
        .collect();
    let effectors = physics
        .effectors
        .iter()
        .map(|effector| CookedEffector2D {
            entity: effector.entity.as_u64(),
            enabled: effector.enabled,
            use_collider_mask: effector.use_collider_mask,
            collider_mask: effector.collider_mask,
            kind: cook_effector_kind(&effector.kind),
        })
        .collect();
    let rigidbodies = physics
        .rigidbodies
        .iter()
        .map(|body| CookedRigidbody2D {
            entity: body.entity.as_u64(),
            body_type: body.body_type,
            simulated: body.simulated,
            mass: body.mass,
            gravity_scale: body.gravity_scale,
            linear_drag: body.linear_drag,
            angular_drag: body.angular_drag,
            interpolation: body.interpolation,
            collision_detection: body.collision_detection,
            sleep_mode: body.sleep_mode,
            constraints: body.constraints,
        })
        .collect();
    (colliders, effectors, rigidbodies)
}

pub(crate) fn cook_effector_kind(
    kind: &crate::scene::scene_physics::SceneEffectorKind2D,
) -> CookedEffectorKind2D {
    use crate::scene::scene_physics::SceneEffectorKind2D as From;
    match kind {
        From::Platform(platform) => CookedEffectorKind2D::Platform {
            use_one_way: platform.use_one_way,
            use_one_way_grouping: platform.use_one_way_grouping,
            surface_arc: platform.surface_arc,
            use_side_friction: platform.use_side_friction,
            use_side_bounce: platform.use_side_bounce,
            side_arc: platform.side_arc,
            rotational_offset: platform.rotational_offset,
        },
        From::Surface(surface) => CookedEffectorKind2D::Surface {
            speed: surface.speed,
            speed_variation: surface.speed_variation,
            force_scale: surface.force_scale,
            use_contact_force: surface.use_contact_force,
            use_friction: surface.use_friction,
            use_bounce: surface.use_bounce,
        },
        From::Area(area) => CookedEffectorKind2D::Area {
            use_global_angle: area.use_global_angle,
            force_angle: area.force_angle,
            force_magnitude: area.force_magnitude,
            force_variation: area.force_variation,
            force_target: area.force_target,
            drag: area.drag,
            angular_drag: area.angular_drag,
        },
        From::Point(point) => CookedEffectorKind2D::Point {
            force_magnitude: point.force_magnitude,
            force_variation: point.force_variation,
            distance_scale: point.distance_scale,
            force_source: point.force_source,
            force_target: point.force_target,
            force_mode: point.force_mode,
            drag: point.drag,
            angular_drag: point.angular_drag,
        },
        From::Buoyancy(buoyancy) => CookedEffectorKind2D::Buoyancy {
            surface_level: buoyancy.surface_level,
            density: buoyancy.density,
            linear_drag: buoyancy.linear_drag,
            angular_drag: buoyancy.angular_drag,
            flow_angle: buoyancy.flow_angle,
            flow_magnitude: buoyancy.flow_magnitude,
            flow_variation: buoyancy.flow_variation,
        },
    }
}
