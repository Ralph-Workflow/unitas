use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use unitas_asset::collision::{CollisionMesh, cook_builtin_collision_mesh, cook_collision_mesh};
use unitas_asset::scene::{
    ArticulationBodyComponent, CharacterControllerComponent, ColliderComponent,
    MeshColliderComponent, PhysicsBinding, RigidbodyComponent, WheelColliderComponent,
};
use unitas_core::{EntityId, IDENTITY_ROTATION, SceneGraph, normalize_rotation, rotate_vector};
use unitas_physics::{
    BodyDesc, BodyRole, CharacterController, ColliderDesc, ColliderShape, CollisionDetectionMode3D,
    Phase, PhysicsMaterial3D, Shape, World,
    articulation::{ArticulationBody, ArticulationJoint, JointKind},
    wheel::{SuspensionSpring, Vehicle, WheelCollider, WheelDesc, WheelFrictionCurve},
};

use super::Runtime;
use crate::error::RuntimeError;
use crate::physics_settings::{collision_detection_of, interpolation_of, material_of};
use crate::runtime_cooked::BakedColliderMesh;

pub(super) struct BodySpec {
    desc: BodyDesc,
    colliders: Vec<ColliderDesc>,
    collider_layer_overrides: Vec<(Option<u32>, Option<u32>, u32)>,
    offset: [f32; 3],
    material: Option<PhysicsMaterial3D>,
    wheels: Vec<WheelSpec>,
    articulation: Option<ArticulationSpec>,
}

pub(super) struct WheelSpec {
    desc: WheelDesc,
    local_position: [f64; 3],
}

pub(super) struct ArticulationSpec {
    parent_index: usize,
    kind: JointKind,
    anchor: [f64; 3],
    child_anchor: [f64; 3],
    axis: [f64; 3],
    lower: f64,
    upper: f64,
    drive_target: f64,
    drive_stiffness: f64,
    drive_damping: f64,
}

pub(super) type BodySpecs = Vec<(EntityId, BodySpec)>;
pub(super) type ColliderDiagnostics = Vec<(EntityId, String)>;

pub(super) type ShiftedBodies = (
    Vec<EntityId>,
    Vec<(EntityId, [f32; 3])>,
    Vec<(EntityId, Vec<ColliderDesc>)>,
);

pub(super) fn shift_scene_bodies(
    descs: &[(EntityId, BodySpec)],
    entity_base: u64,
) -> ShiftedBodies {
    let bodies = descs
        .iter()
        .map(|(entity, _)| EntityId::new(entity_base + entity.as_u64()))
        .collect::<Vec<_>>();
    let body_offsets = descs
        .iter()
        .map(|(entity, spec)| (EntityId::new(entity_base + entity.as_u64()), spec.offset))
        .collect::<Vec<_>>();
    let body_colliders = descs
        .iter()
        .map(|(entity, spec)| {
            (
                EntityId::new(entity_base + entity.as_u64()),
                spec.colliders.clone(),
            )
        })
        .collect::<Vec<_>>();
    (bodies, body_offsets, body_colliders)
}

pub(super) fn body_descs(
    graph: &SceneGraph,
    bindings: &[PhysicsBinding],
    mut baked_colliders: BTreeMap<u64, Vec<BakedColliderMesh>>,
) -> (BodySpecs, ColliderDiagnostics) {
    let rigid_entities: std::collections::BTreeSet<EntityId> = bindings
        .iter()
        .filter(|binding| binding.rigidbody.is_some())
        .map(|binding| binding.entity)
        .collect();
    let mut descs = Vec::new();
    let mut diagnostics = Vec::new();
    for binding in bindings {
        let spec = match body_spec(
            graph,
            binding,
            &rigid_entities,
            &mut diagnostics,
            &mut baked_colliders,
        ) {
            Some(spec) => spec,
            None => continue,
        };
        descs.push((binding.entity, spec));
    }
    attach_scene_wheels_and_articulations(graph, bindings, &rigid_entities, &mut descs);
    (descs, diagnostics)
}

fn attach_scene_wheels_and_articulations(
    graph: &SceneGraph,
    bindings: &[PhysicsBinding],
    rigid_entities: &std::collections::BTreeSet<EntityId>,
    descs: &mut [(EntityId, BodySpec)],
) {
    let articulation_entities: std::collections::HashSet<EntityId> = bindings
        .iter()
        .filter(|binding| binding.articulation.is_some())
        .map(|binding| binding.entity)
        .collect();
    for binding in bindings {
        if let Some(component) = &binding.articulation {
            let Some(parent) = graph.parent(binding.entity) else {
                continue;
            };
            if !articulation_entities.contains(&parent) {
                continue;
            }
            let Some(parent_index) = descs.iter().position(|(entity, _)| *entity == parent) else {
                continue;
            };
            let Some(spec) = articulation_spec(graph, binding.entity, parent, component) else {
                continue;
            };
            if let Some((_, body_spec)) = descs
                .iter_mut()
                .find(|(entity, _)| *entity == binding.entity)
            {
                body_spec.articulation = Some(ArticulationSpec {
                    parent_index,
                    ..spec
                });
            }
        }
        if binding.wheels.is_empty() {
            continue;
        }
        let Some(root) = vehicle_root(graph, binding.entity, rigid_entities) else {
            continue;
        };
        let wheels: Vec<WheelSpec> = binding
            .wheels
            .iter()
            .filter_map(|wheel| {
                let desc = wheel_desc(wheel)?;
                let local_position =
                    wheel_local_position(graph, binding.entity, root, wheel.center);
                Some(WheelSpec {
                    desc,
                    local_position,
                })
            })
            .collect();
        if wheels.is_empty() {
            continue;
        }
        if let Some((_, body_spec)) = descs.iter_mut().find(|(entity, _)| *entity == root) {
            body_spec.wheels.extend(wheels);
        }
    }
}

fn vehicle_root(
    graph: &SceneGraph,
    entity: EntityId,
    rigid_entities: &std::collections::BTreeSet<EntityId>,
) -> Option<EntityId> {
    let mut current = Some(entity);
    while let Some(candidate) = current {
        if rigid_entities.contains(&candidate) {
            return Some(candidate);
        }
        current = graph.parent(candidate);
    }
    None
}

fn wheel_desc(component: &WheelColliderComponent) -> Option<WheelDesc> {
    let base = WheelDesc::new(component.radius, component.suspension_distance).ok()?;
    let mut desc = base
        .with_mass(component.mass)
        .with_suspension_spring(SuspensionSpring::new(
            component.spring,
            component.damper,
            component.target_position,
        ))
        .with_forward_friction(WheelFrictionCurve::new(
            component.forward_friction.extremum_slip,
            component.forward_friction.extremum_value,
            component.forward_friction.asymptote_slip,
            component.forward_friction.asymptote_value,
            component.forward_friction.stiffness,
        ))
        .with_sideways_friction(WheelFrictionCurve::new(
            component.sideways_friction.extremum_slip,
            component.sideways_friction.extremum_value,
            component.sideways_friction.asymptote_slip,
            component.sideways_friction.asymptote_value,
            component.sideways_friction.stiffness,
        ));
    if component.motor_torque != 0.0 {
        desc = desc.with_motor_torque(component.motor_torque);
    }
    if component.brake_torque != 0.0 {
        desc = desc.with_brake_torque(component.brake_torque);
    }
    if component.steer_angle != 0.0 {
        desc = desc.with_steer_angle(component.steer_angle);
    }
    if desc.validate().is_err() {
        return None;
    }
    Some(desc)
}

fn wheel_local_position(
    graph: &SceneGraph,
    wheel_entity: EntityId,
    root_entity: EntityId,
    center: [f64; 3],
) -> [f64; 3] {
    let Some(wheel) = graph.world_transform(wheel_entity) else {
        return center;
    };
    let Some(root) = graph.world_transform(root_entity) else {
        return center;
    };
    let offset = [
        f64::from(wheel.translation[0]) - f64::from(root.translation[0]),
        f64::from(wheel.translation[1]) - f64::from(root.translation[1]),
        f64::from(wheel.translation[2]) - f64::from(root.translation[2]),
    ];
    let root_rotation = [
        f64::from(root.rotation[0]),
        f64::from(root.rotation[1]),
        f64::from(root.rotation[2]),
        f64::from(root.rotation[3]),
    ];
    let wheel_rotation = [
        f64::from(wheel.rotation[0]),
        f64::from(wheel.rotation[1]),
        f64::from(wheel.rotation[2]),
        f64::from(wheel.rotation[3]),
    ];
    let local = rotate_vector_f64(conjugate_rotation(root_rotation), offset);
    let center = rotate_vector_f64(wheel_rotation, center);
    [
        local[0] + center[0],
        local[1] + center[1],
        local[2] + center[2],
    ]
}

fn conjugate_rotation(rotation: [f64; 4]) -> [f64; 4] {
    [-rotation[0], -rotation[1], -rotation[2], rotation[3]]
}

fn rotate_vector_f64(rotation: [f64; 4], vector: [f64; 3]) -> [f64; 3] {
    let result = rotate_vector(
        [
            rotation[0] as f32,
            rotation[1] as f32,
            rotation[2] as f32,
            rotation[3] as f32,
        ],
        [vector[0] as f32, vector[1] as f32, vector[2] as f32],
    );
    [
        f64::from(result[0]),
        f64::from(result[1]),
        f64::from(result[2]),
    ]
}

fn articulation_spec(
    graph: &SceneGraph,
    entity: EntityId,
    parent: EntityId,
    component: &ArticulationBodyComponent,
) -> Option<ArticulationSpec> {
    let kind = match component.joint_type {
        1 => JointKind::Revolute,
        2 => JointKind::Prismatic,
        _ => return None,
    };
    let child_world = graph.world_transform(entity)?;
    let parent_world = graph.world_transform(parent)?;
    let child_rotation = [
        f64::from(child_world.rotation[0]),
        f64::from(child_world.rotation[1]),
        f64::from(child_world.rotation[2]),
        f64::from(child_world.rotation[3]),
    ];
    let parent_rotation = [
        f64::from(parent_world.rotation[0]),
        f64::from(parent_world.rotation[1]),
        f64::from(parent_world.rotation[2]),
        f64::from(parent_world.rotation[3]),
    ];
    let child_position = [
        f64::from(child_world.translation[0]),
        f64::from(child_world.translation[1]),
        f64::from(child_world.translation[2]),
    ];
    let parent_position = [
        f64::from(parent_world.translation[0]),
        f64::from(parent_world.translation[1]),
        f64::from(parent_world.translation[2]),
    ];
    let joint_point = add3(
        child_position,
        rotate_vector_f64(child_rotation, component.anchor),
    );
    let anchor = rotate_vector_f64(
        conjugate_rotation(parent_rotation),
        subtract3(joint_point, parent_position),
    );
    let axis = match kind {
        JointKind::Revolute => [1.0, 0.0, 0.0],
        JointKind::Prismatic => [0.0, 0.0, 1.0],
    };
    Some(ArticulationSpec {
        parent_index: 0,
        kind,
        anchor,
        child_anchor: component.anchor,
        axis,
        lower: component.lower_limit,
        upper: component.upper_limit,
        drive_target: component.drive_target,
        drive_stiffness: component.drive_stiffness,
        drive_damping: component.drive_damping,
    })
}

fn add3(first: [f64; 3], second: [f64; 3]) -> [f64; 3] {
    [
        first[0] + second[0],
        first[1] + second[1],
        first[2] + second[2],
    ]
}

fn subtract3(first: [f64; 3], second: [f64; 3]) -> [f64; 3] {
    [
        first[0] - second[0],
        first[1] - second[1],
        first[2] - second[2],
    ]
}

pub(super) fn validate_bodies(descs: &[(EntityId, BodySpec)]) -> Result<(), RuntimeError> {
    let mut world = World::new();
    for (entity, spec) in descs {
        world.add_body(*entity, spec.desc.clone())?;
        for collider in spec.colliders.iter().skip(1) {
            world.add_collider(*entity, collider.clone())?;
        }
    }
    Ok(())
}

pub(super) fn collect_scene_rigidbodies(
    bindings: &[PhysicsBinding],
    entity_base: u64,
) -> HashMap<EntityId, RigidbodyComponent> {
    bindings
        .iter()
        .filter_map(|binding| {
            binding.rigidbody.as_ref().map(|rigidbody| {
                (
                    EntityId::new(entity_base + binding.entity.as_u64()),
                    rigidbody.clone(),
                )
            })
        })
        .collect::<HashMap<EntityId, RigidbodyComponent>>()
}

fn layer_override_mask(mask: Option<u32>) -> Option<u32> {
    mask.filter(|bits| *bits != 0)
}

pub(super) fn collect_character_controllers(
    bindings: &[PhysicsBinding],
    entity_base: u64,
) -> Vec<(EntityId, CharacterControllerComponent)> {
    let mut controllers = Vec::new();
    for binding in bindings {
        if let Some(controller) = &binding.character_controller {
            let entity = EntityId::new(entity_base + binding.entity.as_u64());
            controllers.push((entity, controller.clone()));
        }
    }
    controllers
}

pub(super) fn controller_from_component(
    entity: Option<EntityId>,
    component: &CharacterControllerComponent,
) -> CharacterController {
    let mut controller = CharacterController::default();
    controller.radius = component.radius;
    controller.height = component.height;
    controller.center = component.center;
    controller.slope_limit_deg = component.slope_limit;
    controller.step_offset = component.step_offset;
    controller.skin_width = component.skin_width;
    controller.min_move_distance = if component.min_move_distance > 0.0 {
        component.min_move_distance
    } else {
        0.001
    };
    controller.layer_mask = u32::MAX;
    controller.enabled = component.enabled;
    controller.excluded_entity = entity;
    if controller.validate().is_err() {
        controller = CharacterController::default();
        controller.excluded_entity = entity;
    }
    controller
}

pub(super) fn collect_material_diagnostics(
    bindings: &[PhysicsBinding],
    entity_base: u64,
) -> Vec<(EntityId, String)> {
    let mut diagnostics = Vec::new();
    for binding in bindings {
        let entity = EntityId::new(entity_base + binding.entity.as_u64());
        for collider in &binding.colliders {
            let (material_diagnostic, geometry_diagnostic) = match collider {
                ColliderComponent::Box(component) => (component.material_diagnostic.as_ref(), None),
                ColliderComponent::Sphere(component) => {
                    (component.material_diagnostic.as_ref(), None)
                }
                ColliderComponent::Capsule(component) => (
                    component.material_diagnostic.as_ref(),
                    component.geometry_diagnostic.as_ref(),
                ),
                ColliderComponent::Mesh(component) => {
                    (component.material_diagnostic.as_ref(), None)
                }
            };
            if let Some(diag) = material_diagnostic {
                diagnostics.push((entity, diag.clone()));
            }
            if let Some(diag) = geometry_diagnostic {
                diagnostics.push((entity, diag.clone()));
            }
        }
    }
    diagnostics
}

pub(super) fn has_rigidbody_ancestor(
    graph: &SceneGraph,
    entity: EntityId,
    rigid_entities: &std::collections::BTreeSet<EntityId>,
) -> bool {
    let mut current = graph.parent(entity);
    while let Some(ancestor) = current {
        if rigid_entities.contains(&ancestor) {
            return true;
        }
        current = graph.parent(ancestor);
    }
    false
}

/// One Unity collider component, resolved into the shape the world needs.
struct ColliderPlan {
    shape: ColliderShape,
    center: [f64; 3],
    is_trigger: bool,
    material: Option<PhysicsMaterial3D>,
}

/// The colliders of one GameObject, in the order the scene lists them. A
/// collider whose mesh cannot be cooked is dropped with a diagnostic.
fn collider_plans(
    graph: &SceneGraph,
    binding: &PhysicsBinding,
    scale: [f32; 3],
    diagnostics: &mut Vec<(EntityId, String)>,
    baked_colliders: &mut BTreeMap<u64, Vec<BakedColliderMesh>>,
) -> Vec<ColliderPlan> {
    let mut plans = Vec::new();
    for collider in &binding.colliders {
        let plan = match collider {
            ColliderComponent::Box(component) => ColliderPlan {
                shape: ColliderShape::Primitive(Shape::Box {
                    half_extents: [
                        component.size[0] / 2.0,
                        component.size[1] / 2.0,
                        component.size[2] / 2.0,
                    ],
                }),
                center: component.center,
                is_trigger: component.is_trigger,
                material: component.material.as_ref().map(material_of),
            },
            ColliderComponent::Sphere(component) => ColliderPlan {
                shape: ColliderShape::Primitive(Shape::Sphere {
                    radius: component.radius,
                }),
                center: component.center,
                is_trigger: component.is_trigger,
                material: component.material.as_ref().map(material_of),
            },
            ColliderComponent::Capsule(component) => ColliderPlan {
                shape: ColliderShape::Primitive(Shape::Capsule {
                    radius: component.radius,
                    height: component.height,
                    direction: component.direction as u8,
                }),
                center: component.center,
                is_trigger: component.is_trigger,
                material: component.material.as_ref().map(material_of),
            },
            ColliderComponent::Mesh(component) => {
                match mesh_shape(
                    graph,
                    binding.entity,
                    component,
                    scale,
                    diagnostics,
                    baked_colliders,
                ) {
                    Some(shape) => ColliderPlan {
                        shape,
                        center: component.center,
                        is_trigger: component.is_trigger,
                        material: component.material.as_ref().map(material_of),
                    },
                    None => continue,
                }
            }
        };
        plans.push(plan);
    }
    plans
}

/// Cook the geometry a mesh collider names: Unity's built-in primitive mesh
/// by identity, the referenced asset file, or the triangle soup the cooked
/// payload already baked.
fn mesh_shape(
    graph: &SceneGraph,
    entity: EntityId,
    component: &MeshColliderComponent,
    scale: [f32; 3],
    diagnostics: &mut Vec<(EntityId, String)>,
    baked_colliders: &mut BTreeMap<u64, Vec<BakedColliderMesh>>,
) -> Option<ColliderShape> {
    let cooked = match &component.mesh_path {
        Some(path) => match cook_file_mesh(path, component.mesh_file_id) {
            Ok(mesh) => Some(mesh),
            Err(reason) => {
                diagnostics.push((
                    entity,
                    mesh_diagnostic_text(graph, entity, component, Some(&reason)),
                ));
                return None;
            }
        },
        None => component
            .mesh_file_id
            .zip(component.mesh_guid.as_deref())
            .and_then(|(file_id, guid)| cook_builtin_collision_mesh(file_id, guid)),
    };
    if let Some(mesh) = cooked {
        return Some(ColliderShape::Mesh {
            vertices: mesh
                .vertices
                .iter()
                .map(|vertex| {
                    [
                        f64::from(vertex[0]) * f64::from(scale[0]),
                        f64::from(vertex[1]) * f64::from(scale[1]),
                        f64::from(vertex[2]) * f64::from(scale[2]),
                    ]
                })
                .collect(),
            indices: mesh.indices,
            convex: component.convex,
        });
    }
    if let Some(meshes) = baked_colliders.get_mut(&entity.as_u64())
        && !meshes.is_empty()
    {
        let baked = meshes.remove(0);
        return Some(ColliderShape::Mesh {
            vertices: baked
                .vertices
                .iter()
                .map(|vertex| {
                    [
                        vertex[0] * f64::from(scale[0]),
                        vertex[1] * f64::from(scale[1]),
                        vertex[2] * f64::from(scale[2]),
                    ]
                })
                .collect(),
            indices: baked.indices,
            convex: baked.convex,
        });
    }
    diagnostics.push((entity, mesh_diagnostic_text(graph, entity, component, None)));
    None
}

fn cook_file_mesh(path: &Path, file_id: Option<i64>) -> Result<CollisionMesh, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    cook_collision_mesh(&bytes, file_name, file_id).map_err(|error| error.to_string())
}

/// The diagnostic a mesh collider that names no cookable geometry produces.
/// It always names the object and the asset it could not resolve.
fn mesh_diagnostic_text(
    graph: &SceneGraph,
    entity: EntityId,
    component: &MeshColliderComponent,
    reason: Option<&str>,
) -> String {
    if let Some(diagnostic) = &component.mesh_diagnostic {
        return diagnostic.clone();
    }
    let name = graph
        .entity(entity)
        .map_or("?", |entity| entity.name.as_str());
    let owner = format!("MeshCollider on '{name}' (entity {})", entity.as_u64());
    match (&component.mesh_path, component.mesh_guid.as_deref(), reason) {
        (Some(path), _, Some(reason)) => {
            format!(
                "{owner} references mesh '{}' that could not be cooked: {reason}",
                path.display()
            )
        }
        (Some(path), _, None) => {
            format!(
                "{owner} references mesh '{}' that could not be cooked",
                path.display()
            )
        }
        (None, Some(guid), Some(reason)) => {
            format!("{owner} references mesh guid {guid} that could not be cooked: {reason}")
        }
        (None, Some(guid), None) => {
            format!("{owner} references mesh guid {guid} that could not be cooked")
        }
        (None, None, _) => format!("{owner} has no mesh reference"),
    }
}

/// The offset of a collider from the body, in the body's own frame. The body
/// sits at the centre of the first collider, so the first collider's offset is
/// the origin and every other collider keeps its distance from it.
fn collider_offset(center: [f64; 3], first_center: [f64; 3], scale: [f32; 3]) -> [f64; 3] {
    [
        ((center[0] as f32 - first_center[0] as f32) * scale[0]) as f64,
        ((center[1] as f32 - first_center[1] as f32) * scale[1]) as f64,
        ((center[2] as f32 - first_center[2] as f32) * scale[2]) as f64,
    ]
}

fn resolve_body_role_params(
    graph: &SceneGraph,
    binding: &PhysicsBinding,
    rigid_entities: &std::collections::BTreeSet<EntityId>,
) -> (f64, bool, bool, BodyRole, CollisionDetectionMode3D) {
    let (mass, use_gravity, rigidbody_trigger, role) = match &binding.rigidbody {
        Some(rigidbody) if rigidbody.is_kinematic => (
            rigidbody.mass,
            rigidbody.use_gravity,
            rigidbody.is_trigger,
            BodyRole::Kinematic,
        ),
        Some(rigidbody) => (
            rigidbody.mass,
            rigidbody.use_gravity,
            rigidbody.is_trigger,
            BodyRole::Dynamic,
        ),
        None if has_rigidbody_ancestor(graph, binding.entity, rigid_entities) => {
            (0.0, false, false, BodyRole::Kinematic)
        }
        None => (0.0, false, false, BodyRole::Static),
    };
    let collision_detection_mode = binding
        .rigidbody
        .as_ref()
        .map_or(CollisionDetectionMode3D::Discrete, |rigidbody| {
            collision_detection_of(rigidbody.collision_detection)
        });
    (
        mass,
        use_gravity,
        rigidbody_trigger,
        role,
        collision_detection_mode,
    )
}

fn build_body_desc(
    translation: [f32; 3],
    rotation: [f32; 4],
    offset: [f32; 3],
    role_params: (f64, bool, bool, BodyRole, CollisionDetectionMode3D),
    layer: u32,
    first: &ColliderDesc,
) -> BodyDesc {
    let (mass, use_gravity, _, role, collision_detection_mode) = role_params;
    let material = first.material;
    BodyDesc {
        position: [
            f64::from(translation[0]) + f64::from(offset[0]),
            f64::from(translation[1]) + f64::from(offset[1]),
            f64::from(translation[2]) + f64::from(offset[2]),
        ],
        rotation: [
            f64::from(rotation[0]),
            f64::from(rotation[1]),
            f64::from(rotation[2]),
            f64::from(rotation[3]),
        ],
        mass,
        velocity: [0.0; 3],
        use_gravity,
        is_trigger: first.is_trigger,
        collider_shape: first.shape.clone(),
        layer,
        role,
        friction: material.map_or(0.6, |m| m.friction),
        restitution: material.map_or(0.0, |m| m.restitution),
        collision_detection_mode,
    }
}

fn body_spec(
    graph: &SceneGraph,
    binding: &PhysicsBinding,
    rigid_entities: &std::collections::BTreeSet<EntityId>,
    diagnostics: &mut Vec<(EntityId, String)>,
    baked_colliders: &mut BTreeMap<u64, Vec<BakedColliderMesh>>,
) -> Option<BodySpec> {
    let (translation, rotation, scale) = match graph.world_transform(binding.entity) {
        Some(world) => (world.translation, world.rotation, world.scale),
        None => ([0.0f32; 3], IDENTITY_ROTATION, [1.0f32; 3]),
    };
    let plans = collider_plans(graph, binding, scale, diagnostics, baked_colliders);
    let first_center = plans.first()?.center;
    let role_params = resolve_body_role_params(graph, binding, rigid_entities);
    let rigidbody_trigger = role_params.2;
    let layer = binding.layer;
    let colliders: Vec<ColliderDesc> = plans
        .into_iter()
        .enumerate()
        .map(|(index, plan)| ColliderDesc {
            shape: plan.shape,
            offset: if index == 0 {
                [0.0; 3]
            } else {
                collider_offset(plan.center, first_center, scale)
            },
            rotation: [0.0, 0.0, 0.0, 1.0],
            is_trigger: plan.is_trigger || rigidbody_trigger,
            material: plan.material,
            layer,
        })
        .collect();
    let first = colliders.first()?;
    let material = first.material;
    let scaled_center = [
        first_center[0] as f32 * scale[0],
        first_center[1] as f32 * scale[1],
        first_center[2] as f32 * scale[2],
    ];
    let offset = rotate_vector(rotation, scaled_center);
    let collider_layer_overrides = binding
        .colliders
        .iter()
        .map(|collider| match collider {
            ColliderComponent::Box(c) => (
                c.include_layers,
                c.exclude_layers,
                c.layer_override_priority,
            ),
            ColliderComponent::Sphere(c) => (
                c.include_layers,
                c.exclude_layers,
                c.layer_override_priority,
            ),
            ColliderComponent::Capsule(c) => (
                c.include_layers,
                c.exclude_layers,
                c.layer_override_priority,
            ),
            ColliderComponent::Mesh(c) => (
                c.include_layers,
                c.exclude_layers,
                c.layer_override_priority,
            ),
        })
        .collect();
    let desc = build_body_desc(translation, rotation, offset, role_params, layer, first);
    Some(BodySpec {
        desc,
        colliders,
        collider_layer_overrides,
        offset,
        material,
        wheels: Vec::new(),
        articulation: None,
    })
}

pub(super) fn normalized(vector: [f64; 3]) -> Option<[f64; 3]> {
    let length = (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt();
    if !length.is_finite() || length <= 0.0 {
        return None;
    }
    Some([vector[0] / length, vector[1] / length, vector[2] / length])
}

pub(super) fn rotations_equivalent(a: [f64; 4], b: [f64; 4]) -> bool {
    let a = normalize_rotation([a[0] as f32, a[1] as f32, a[2] as f32, a[3] as f32]);
    let b = normalize_rotation([b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32]);
    let dot = f64::from(a[0]) * f64::from(b[0])
        + f64::from(a[1]) * f64::from(b[1])
        + f64::from(a[2]) * f64::from(b[2])
        + f64::from(a[3]) * f64::from(b[3]);
    (1.0 - dot.abs()) <= 1e-6
}

pub(super) fn ordered_pair(first: u64, second: u64) -> (u64, u64) {
    if first <= second {
        (first, second)
    } else {
        (second, first)
    }
}

fn phase_code(phase: Phase) -> u32 {
    match phase {
        Phase::Enter => 0,
        Phase::Stay => 1,
        Phase::Exit => 2,
    }
}

pub const CONTACT_PHASE_2D_FLAG: u32 = 0x100;

pub(super) fn contact_phase_code(phase: Phase, is_2d: bool) -> u32 {
    let code = phase_code(phase);
    if is_2d {
        code | CONTACT_PHASE_2D_FLAG
    } else {
        code
    }
}

impl Runtime {
    pub(super) fn register_scene_bodies(
        &mut self,
        bodies: &[EntityId],
        descs: &[(EntityId, BodySpec)],
        rigidbodies: &HashMap<EntityId, RigidbodyComponent>,
    ) -> Result<(), RuntimeError> {
        for (body, (_, spec)) in bodies.iter().zip(descs.iter()) {
            self.physics.world_3d_mut().add_body_with_material(
                *body,
                spec.desc.clone(),
                spec.material,
            )?;
            // The body's own shape already is the first Unity collider, so
            // only the remaining ones become extra colliders. Adding the
            // first one again would put a second copy of it in the world.
            for collider in spec.colliders.iter().skip(1) {
                self.physics
                    .world_3d_mut()
                    .add_collider(*body, collider.clone())?;
            }
            if let Some(rigidbody) = rigidbodies.get(body) {
                let world = self.physics.world_3d_mut();
                world.set_body_drag(*body, rigidbody.drag, rigidbody.angular_drag);
                world.set_body_interpolation(*body, interpolation_of(rigidbody.interpolation));
                world.set_body_layer_overrides(
                    *body,
                    layer_override_mask(rigidbody.include_layers),
                    layer_override_mask(rigidbody.exclude_layers),
                    rigidbody.layer_override_priority,
                );
            }
            for (collider_index, &(include, exclude, priority)) in
                spec.collider_layer_overrides.iter().enumerate()
            {
                let include = layer_override_mask(include);
                let exclude = layer_override_mask(exclude);
                if include.is_some() || exclude.is_some() || priority != 0 {
                    self.physics.world_3d_mut().set_collider_layer_overrides(
                        *body,
                        collider_index,
                        include,
                        exclude,
                        priority,
                    );
                }
            }
            self.cook_scene_vehicle(*body, spec);
            self.cook_scene_articulation(*body, spec, bodies);
        }
        Ok(())
    }

    fn cook_scene_vehicle(&mut self, entity: EntityId, spec: &BodySpec) {
        if spec.wheels.is_empty() {
            return;
        }
        let Some(vehicle) = cook_vehicle(spec) else {
            return;
        };
        self.physics.set_vehicle(entity, vehicle);
    }

    fn cook_scene_articulation(&mut self, entity: EntityId, spec: &BodySpec, bodies: &[EntityId]) {
        let Some(articulation) = &spec.articulation else {
            return;
        };
        let Some(parent) = bodies.get(articulation.parent_index) else {
            return;
        };
        let Some(body) = cook_articulation(entity, *parent, articulation) else {
            return;
        };
        self.physics.set_articulation(entity, body);
    }
}

fn cook_vehicle(spec: &BodySpec) -> Option<Vehicle> {
    let mass = spec.desc.mass;
    if !mass.is_finite() || mass <= 0.0 {
        return None;
    }
    let mut wheels = Vec::with_capacity(spec.wheels.len());
    for wheel in &spec.wheels {
        let collider = WheelCollider::new(wheel.desc, wheel.local_position).ok()?;
        wheels.push(collider);
    }
    if wheels.is_empty() {
        return None;
    }
    Vehicle::new(mass, wheels).ok()
}

fn cook_articulation(
    entity: EntityId,
    parent: EntityId,
    spec: &ArticulationSpec,
) -> Option<ArticulationBody> {
    let joint = match spec.kind {
        JointKind::Revolute => ArticulationJoint::revolute(parent, entity),
        JointKind::Prismatic => ArticulationJoint::prismatic(parent, entity),
    }
    .with_anchor(spec.anchor)
    .with_child_anchor(spec.child_anchor)
    .with_axis(spec.axis)
    .with_limits(spec.lower, spec.upper)
    .with_target(spec.drive_target)
    .with_drive(spec.drive_stiffness, spec.drive_damping);
    ArticulationBody::new(vec![joint]).ok()
}
