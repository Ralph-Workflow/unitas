use unitas_core::EntityId;
use unitas_physics::{BodyDesc, BodyRole, ColliderShape, PhysicsError, Shape, World};

const LAYER_MASK: u32 = 1;

fn static_sphere_body(position: [f64; 3], is_trigger: bool) -> BodyDesc {
    BodyDesc {
        position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        mass: 0.0,
        velocity: [0.0; 3],
        use_gravity: false,
        is_trigger,
        collider_shape: ColliderShape::Primitive(Shape::Sphere { radius: 0.5 }),
        layer: 0,
        role: BodyRole::Static,
        friction: 0.6,
        restitution: 0.0,
        collision_detection_mode: unitas_physics::CollisionDetectionMode3D::Discrete,
    }
}

fn dynamic_sphere_body(position: [f64; 3]) -> BodyDesc {
    BodyDesc {
        mass: 1.0,
        ..static_sphere_body(position, false)
    }
}

fn angular_speed_around_z(world: &World, entity: EntityId) -> f64 {
    world
        .angular_velocity(entity)
        .map_or(0.0, |velocity| velocity[2].abs())
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1.0e-9
}

#[test]
fn three_d_auto_sync_transforms_off_hides_a_moved_collider_from_queries_until_sync_transforms(
) -> Result<(), PhysicsError> {
    let mut world = World::with_gravity([0.0; 3]);
    let body = EntityId::new(1);
    world.add_body(body, static_sphere_body([0.0, 0.0, 0.0], false))?;
    world.set_auto_sync_transforms(false);
    assert!(!world.auto_sync_transforms());

    assert_eq!(
        world.overlap_sphere([0.0, 0.0, 0.0], 0.25, LAYER_MASK),
        vec![body],
        "the collider must be visible to a query at its initial position"
    );

    world.set_position(body, [5.0, 0.0, 0.0])?;
    assert_eq!(world.position(body), Some([5.0, 0.0, 0.0]));
    assert_eq!(
        world.query_position(body),
        Some([0.0, 0.0, 0.0]),
        "with auto_sync_transforms off the query transform must stay where the body was"
    );
    assert_eq!(
        world.overlap_sphere([0.0, 0.0, 0.0], 0.25, LAYER_MASK),
        vec![body],
        "with auto_sync_transforms off the old position must still be visible to a query"
    );
    assert!(
        world
            .overlap_sphere([5.0, 0.0, 0.0], 0.25, LAYER_MASK)
            .is_empty(),
        "with auto_sync_transforms off the moved collider must not be visible at its new position"
    );
    assert!(
        world
            .raycast([5.0, 3.0, 0.0], [0.0, -1.0, 0.0], 10.0, LAYER_MASK)
            .is_empty(),
        "with auto_sync_transforms off a raycast must not hit the moved collider"
    );

    world.sync_transforms();
    assert_eq!(world.query_position(body), Some([5.0, 0.0, 0.0]));
    assert!(
        world
            .overlap_sphere([0.0, 0.0, 0.0], 0.25, LAYER_MASK)
            .is_empty(),
        "after sync_transforms the old position must no longer be visible to a query"
    );
    assert_eq!(
        world.overlap_sphere([5.0, 0.0, 0.0], 0.25, LAYER_MASK),
        vec![body],
        "after sync_transforms the moved collider must be visible at its new position"
    );
    let hits = world.raycast([5.0, 3.0, 0.0], [0.0, -1.0, 0.0], 10.0, LAYER_MASK);
    assert_eq!(
        hits.iter().map(|hit| hit.entity).collect::<Vec<_>>(),
        vec![body],
        "after sync_transforms a raycast must hit the moved collider"
    );

    world.set_position(body, [10.0, 0.0, 0.0])?;
    assert!(
        world
            .overlap_sphere([10.0, 0.0, 0.0], 0.25, LAYER_MASK)
            .is_empty(),
        "a second move with auto_sync_transforms off must stay hidden until the step"
    );
    world.step(0.02)?;
    assert_eq!(
        world.overlap_sphere([10.0, 0.0, 0.0], 0.25, LAYER_MASK),
        vec![body],
        "the simulation step must synchronize the moved collider for the next queries"
    );
    Ok(())
}

#[test]
fn three_d_queries_hit_triggers_setting_decides_whether_a_query_hits_a_trigger(
) -> Result<(), PhysicsError> {
    let mut world = World::with_gravity([0.0; 3]);
    let trigger = EntityId::new(1);
    world.add_body(trigger, static_sphere_body([0.0, 0.0, 0.0], true))?;

    assert!(
        world.queries_hit_triggers(),
        "a fresh 3D world must include triggers in queries, as Unity does"
    );
    assert_eq!(
        world.overlap_sphere([0.0, 0.0, 0.0], 0.25, LAYER_MASK),
        vec![trigger],
        "the default 3D query must hit a trigger collider"
    );

    world.set_queries_hit_triggers(true);
    assert!(world.queries_hit_triggers());
    assert_eq!(
        world.overlap_sphere([0.0, 0.0, 0.0], 0.25, LAYER_MASK),
        vec![trigger],
        "with queries_hit_triggers on a query must hit a trigger collider"
    );
    let hits = world.raycast([-5.0, 0.0, 0.0], [1.0, 0.0, 0.0], 20.0, LAYER_MASK);
    assert_eq!(
        hits.iter().map(|hit| hit.entity).collect::<Vec<_>>(),
        vec![trigger],
        "with queries_hit_triggers on a raycast must hit a trigger collider"
    );

    world.set_queries_hit_triggers(false);
    assert!(!world.queries_hit_triggers());
    assert!(
        world
            .overlap_sphere([0.0, 0.0, 0.0], 0.25, LAYER_MASK)
            .is_empty(),
        "with queries_hit_triggers off a query must not hit a trigger collider"
    );
    assert!(
        world
            .raycast([-5.0, 0.0, 0.0], [1.0, 0.0, 0.0], 20.0, LAYER_MASK)
            .is_empty(),
        "with queries_hit_triggers off a raycast must not hit a trigger collider"
    );
    Ok(())
}

#[test]
fn three_d_default_max_angular_speed_clamps_the_bodies_without_their_own_limit(
) -> Result<(), PhysicsError> {
    let mut world = World::with_gravity([0.0; 3]);
    let body = EntityId::new(1);
    let limited = EntityId::new(2);
    world.add_body(body, dynamic_sphere_body([0.0, 0.0, 0.0]))?;
    world.add_body(limited, dynamic_sphere_body([3.0, 0.0, 0.0]))?;
    world.set_body_max_angular_velocity(limited, 3.0);

    world.set_angular_velocity(body, [0.0, 0.0, 5.0])?;
    assert!(
        close(angular_speed_around_z(&world, body), 5.0),
        "without a default maximum angular speed the body must spin freely"
    );

    world.set_default_max_angular_speed(1.0);
    assert!(close(world.default_max_angular_speed(), 1.0));
    assert!(
        close(angular_speed_around_z(&world, body), 1.0),
        "the default maximum angular speed must clamp a body that does not set its own"
    );
    assert!(
        close(angular_speed_around_z(&world, limited), 0.0),
        "a body that sets its own maximum angular speed must keep its own limit"
    );

    world.set_angular_velocity(body, [0.0, 0.0, 9.0])?;
    assert!(
        close(angular_speed_around_z(&world, body), 1.0),
        "a new angular velocity must be clamped to the default maximum"
    );
    world.set_angular_velocity(limited, [0.0, 0.0, 9.0])?;
    assert!(
        close(angular_speed_around_z(&world, limited), 3.0),
        "a body that sets its own maximum angular speed must be clamped to its own limit"
    );
    Ok(())
}
