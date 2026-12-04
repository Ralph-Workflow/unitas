use unitas_core::EntityId;
use unitas_physics::{BodyDesc, BodyRole, ColliderShape, CollisionDetectionMode3D, Shape, World};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const SPHERE_RADIUS: f64 = 0.5;
const SPHERE_START: [f64; 3] = [-0.6, 0.0, 0.0];
const SPHERE_SPEED: f64 = 10.0;
const STEP: f64 = 0.02;

fn slab_vertices() -> Vec<[f64; 3]> {
    vec![
        [-0.1, -2.0, -2.0],
        [-0.1, -2.0, 2.0],
        [-0.1, 2.0, 2.0],
        [-0.1, 2.0, -2.0],
        [0.1, -2.0, -2.0],
        [0.1, -2.0, 2.0],
        [0.1, 2.0, 2.0],
        [0.1, 2.0, -2.0],
    ]
}

fn slab_indices() -> Vec<u32> {
    vec![
        0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 4, 5, 0, 5, 1, 3, 2, 6, 3, 6, 7, 0, 3, 7, 0, 7, 4,
        1, 5, 6, 1, 6, 2,
    ]
}

fn body_desc(position: [f64; 3], role: BodyRole, collider_shape: ColliderShape) -> BodyDesc {
    BodyDesc {
        position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        mass: if role == BodyRole::Dynamic { 1.0 } else { 0.0 },
        velocity: if role == BodyRole::Dynamic {
            [SPHERE_SPEED, 0.0, 0.0]
        } else {
            [0.0; 3]
        },
        use_gravity: false,
        is_trigger: false,
        collider_shape,
        layer: 1,
        role,
        friction: 0.6,
        restitution: 0.0,
        collision_detection_mode: CollisionDetectionMode3D::Discrete,
    }
}

fn add_slab(
    world: &mut World,
    wall: EntityId,
    convex: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    world.add_body(
        wall,
        body_desc(
            [0.0, 0.0, 0.0],
            BodyRole::Static,
            ColliderShape::Mesh {
                vertices: slab_vertices(),
                indices: slab_indices(),
                convex,
            },
        ),
    )?;
    Ok(())
}

fn add_sphere(world: &mut World, sphere: EntityId) -> Result<(), Box<dyn std::error::Error>> {
    world.add_body(
        sphere,
        body_desc(
            SPHERE_START,
            BodyRole::Dynamic,
            ColliderShape::Primitive(Shape::Sphere {
                radius: SPHERE_RADIUS,
            }),
        ),
    )?;
    Ok(())
}

#[test]
fn a_static_non_convex_mesh_body_blocks_a_dynamic_sphere_in_the_same_frame() -> TestResult {
    let mut world = World::with_gravity([0.0, 0.0, 0.0]);
    let wall = EntityId::new(1);
    let sphere = EntityId::new(2);
    add_slab(&mut world, wall, false)?;
    add_sphere(&mut world, sphere)?;

    world.step(STEP)?;

    let position = world
        .position(sphere)
        .ok_or("the sphere has no physics body")?;
    assert!(
        position[0] < -0.55,
        "the static non-convex mesh must stop the sphere on the frame it is assigned: {position:?}"
    );
    let events = world.drain_events();
    assert!(
        events
            .iter()
            .any(|event| event.a == wall && event.b == sphere),
        "the static non-convex mesh must report the contact with the sphere"
    );
    Ok(())
}

#[test]
fn a_non_convex_mesh_body_is_accepted_on_a_kinematic_body() -> TestResult {
    let mut world = World::with_gravity([0.0, 0.0, 0.0]);
    let wall = EntityId::new(1);
    world.add_body(
        wall,
        body_desc(
            [0.0, 0.0, 0.0],
            BodyRole::Kinematic,
            ColliderShape::Mesh {
                vertices: slab_vertices(),
                indices: slab_indices(),
                convex: false,
            },
        ),
    )?;

    assert!(world.is_body_simulated(wall));
    assert!(world.entity_diagnostics(wall).is_empty());
    Ok(())
}

#[test]
fn a_convex_mesh_body_blocks_a_dynamic_sphere() -> TestResult {
    let mut world = World::with_gravity([0.0, 0.0, 0.0]);
    let wall = EntityId::new(1);
    let sphere = EntityId::new(2);
    add_slab(&mut world, wall, true)?;
    add_sphere(&mut world, sphere)?;

    world.step(STEP)?;

    let position = world
        .position(sphere)
        .ok_or("the sphere has no physics body")?;
    assert!(
        position[0] < -0.55,
        "the convex mesh hull must stop the dynamic sphere: {position:?}"
    );
    Ok(())
}
