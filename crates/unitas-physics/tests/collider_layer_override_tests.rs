use unitas_core::EntityId;
use unitas_physics::matrix::CollisionMatrix;
use unitas_physics::{
    BodyDesc, BodyRole, ColliderDesc, ColliderShape, CollisionDetectionMode3D, PhysicsError, Shape,
    World,
};

const STEP_SECONDS: f64 = 1.0 / 60.0;
const STEPS: usize = 120;

fn box_desc(position: [f64; 3], half_extents: [f64; 3], layer: u32, role: BodyRole) -> BodyDesc {
    BodyDesc {
        position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        mass: if role == BodyRole::Dynamic { 1.0 } else { 0.0 },
        velocity: [0.0; 3],
        use_gravity: role == BodyRole::Dynamic,
        is_trigger: false,
        collider_shape: ColliderShape::Primitive(Shape::Box { half_extents }),
        layer,
        role,
        friction: 0.0,
        restitution: 0.0,
        collision_detection_mode: CollisionDetectionMode3D::Discrete,
    }
}

fn sphere_desc(position: [f64; 3], radius: f64, layer: u32, role: BodyRole) -> BodyDesc {
    BodyDesc {
        position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        mass: if role == BodyRole::Dynamic { 1.0 } else { 0.0 },
        velocity: [0.0; 3],
        use_gravity: role == BodyRole::Dynamic,
        is_trigger: false,
        collider_shape: ColliderShape::Primitive(Shape::Sphere { radius }),
        layer,
        role,
        friction: 0.0,
        restitution: 0.0,
        collision_detection_mode: CollisionDetectionMode3D::Discrete,
    }
}

fn settle(world: &mut World) -> Result<(), PhysicsError> {
    for _ in 0..STEPS {
        world.step(STEP_SECONDS)?;
    }
    Ok(())
}

fn height_of(world: &World, entity: EntityId) -> Result<f64, PhysicsError> {
    let position = world
        .position(entity)
        .ok_or(PhysicsError::InvalidBody(entity))?;
    Ok(position[1])
}

#[test]
fn the_matrix_separates_layers_without_an_override() -> Result<(), PhysicsError> {
    let mut world = World::new();
    let mut matrix = CollisionMatrix::new();
    matrix.disable_pair(1, 2);
    world.set_collision_matrix(matrix);

    let floor = EntityId::new(1);
    let ball = EntityId::new(2);
    world.add_body(
        floor,
        box_desc([0.0, 0.0, 0.0], [2.0, 0.5, 2.0], 1, BodyRole::Static),
    )?;
    world.add_body(
        ball,
        box_desc([0.0, 3.0, 0.0], [0.5, 0.5, 0.5], 2, BodyRole::Dynamic),
    )?;

    settle(&mut world)?;

    let height = height_of(&world, ball)?;
    assert!(
        height < 0.0,
        "expected the ball to fall through the separated layer, got {height}"
    );
    Ok(())
}

#[test]
fn include_layers_adds_a_matrix_separated_layer() -> Result<(), PhysicsError> {
    let mut world = World::new();
    let mut matrix = CollisionMatrix::new();
    matrix.disable_pair(1, 2);
    world.set_collision_matrix(matrix);

    let floor = EntityId::new(1);
    let ball = EntityId::new(2);
    world.add_body(
        floor,
        box_desc([0.0, 0.0, 0.0], [2.0, 0.5, 2.0], 1, BodyRole::Static),
    )?;
    world.add_body(
        ball,
        box_desc([0.0, 3.0, 0.0], [0.5, 0.5, 0.5], 2, BodyRole::Dynamic),
    )?;

    settle(&mut world)?;
    let height = height_of(&world, ball)?;
    assert!(
        height < 0.0,
        "expected the ball to fall through the separated layer, got {height}"
    );

    world.set_collider_layer_overrides(ball, 0, Some(1 << 1), None, 0);
    world.teleport_position(ball, [0.0, 3.0, 0.0])?;
    settle(&mut world)?;
    let height = height_of(&world, ball)?;
    assert!(
        height >= 0.9,
        "expected the ball to rest on the floor through includeLayers, got {height}"
    );

    world.set_collider_layer_overrides(ball, 0, None, None, 0);
    world.teleport_position(ball, [0.0, 3.0, 0.0])?;
    settle(&mut world)?;
    let height = height_of(&world, ball)?;
    assert!(
        height < 0.0,
        "expected the ball to fall through again without the override, got {height}"
    );
    Ok(())
}

#[test]
fn exclude_layers_removes_a_matrix_enabled_layer() -> Result<(), PhysicsError> {
    let mut world = World::new();

    let floor = EntityId::new(1);
    let ball = EntityId::new(2);
    world.add_body(
        floor,
        box_desc([0.0, 0.0, 0.0], [2.0, 0.5, 2.0], 0, BodyRole::Static),
    )?;
    world.add_body(
        ball,
        box_desc([0.0, 3.0, 0.0], [0.5, 0.5, 0.5], 0, BodyRole::Dynamic),
    )?;

    world.set_collider_layer_overrides(ball, 0, None, Some(1 << 0), 0);
    settle(&mut world)?;

    let height = height_of(&world, ball)?;
    assert!(
        height < 0.0,
        "expected the excluded layer to stop the collision, got {height}"
    );
    Ok(())
}

#[test]
fn a_collider_override_reaches_only_its_own_collider() -> Result<(), PhysicsError> {
    let mut world = World::new();
    let mut matrix = CollisionMatrix::new();
    matrix.disable_pair(1, 2);
    matrix.disable_pair(1, 3);
    matrix.disable_pair(2, 3);
    world.set_collision_matrix(matrix);

    let platform = EntityId::new(1);
    let ball = EntityId::new(2);
    world.add_body(
        platform,
        box_desc([0.0, 0.0, 0.0], [2.0, 0.5, 2.0], 2, BodyRole::Static),
    )?;
    world.add_collider(
        platform,
        ColliderDesc {
            shape: ColliderShape::Primitive(Shape::Box {
                half_extents: [2.0, 0.5, 2.0],
            }),
            offset: [0.0, 3.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            is_trigger: false,
            material: None,
            layer: 3,
        },
    )?;
    world.add_body(
        ball,
        sphere_desc([0.0, 4.5, 0.0], 0.5, 1, BodyRole::Dynamic),
    )?;

    settle(&mut world)?;
    let height = height_of(&world, ball)?;
    assert!(
        height < 0.0,
        "expected the ball to fall through the separated layers, got {height}"
    );

    world.set_collider_layer_overrides(platform, 1, Some(1 << 1), None, 0);
    world.teleport_position(ball, [0.0, 4.5, 0.0])?;
    settle(&mut world)?;
    let height = height_of(&world, ball)?;
    assert!(
        height >= 3.9,
        "expected the ball to rest on the overridden collider, got {height}"
    );
    Ok(())
}

#[test]
fn the_collider_priority_wins_a_conflict_with_the_body() -> Result<(), PhysicsError> {
    let mut world = World::new();
    let mut matrix = CollisionMatrix::new();
    matrix.disable_pair(1, 2);
    world.set_collision_matrix(matrix);

    let floor = EntityId::new(1);
    let ball = EntityId::new(2);
    world.add_body(
        floor,
        box_desc([0.0, 0.0, 0.0], [2.0, 0.5, 2.0], 1, BodyRole::Static),
    )?;
    world.add_body(
        ball,
        box_desc([0.0, 3.0, 0.0], [0.5, 0.5, 0.5], 2, BodyRole::Dynamic),
    )?;

    world.set_body_layer_overrides(ball, None, Some(1 << 1), 1);
    world.set_collider_layer_overrides(ball, 0, Some(1 << 1), None, 5);
    settle(&mut world)?;

    let height = height_of(&world, ball)?;
    assert!(
        height >= 0.9,
        "expected the higher priority collider override to win, got {height}"
    );
    Ok(())
}

#[test]
fn the_body_priority_wins_a_conflict_with_the_collider() -> Result<(), PhysicsError> {
    let mut world = World::new();
    let mut matrix = CollisionMatrix::new();
    matrix.disable_pair(1, 2);
    world.set_collision_matrix(matrix);

    let floor = EntityId::new(1);
    let ball = EntityId::new(2);
    world.add_body(
        floor,
        box_desc([0.0, 0.0, 0.0], [2.0, 0.5, 2.0], 1, BodyRole::Static),
    )?;
    world.add_body(
        ball,
        box_desc([0.0, 3.0, 0.0], [0.5, 0.5, 0.5], 2, BodyRole::Dynamic),
    )?;

    world.set_body_layer_overrides(ball, None, Some(1 << 1), 5);
    world.set_collider_layer_overrides(ball, 0, Some(1 << 1), None, 1);
    settle(&mut world)?;

    let height = height_of(&world, ball)?;
    assert!(
        height < 0.0,
        "expected the higher priority body override to win, got {height}"
    );
    Ok(())
}
