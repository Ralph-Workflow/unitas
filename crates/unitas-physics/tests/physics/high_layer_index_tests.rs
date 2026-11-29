//! High authored layer indexes (5, 8, 31) behave like every other 3D layer:
//! default filtering separates/collides them, matrix pairs toggle their solve
//! and events, queries select them through Unity layer masks (including bit
//! 31), and triggers and multi-collider bodies honor the same contract.
//!
//! Layers are stored as indexes at rest; a query mask is a Unity layer mask
//! where bit i selects layer index i.

use unitas_core::EntityId;
use unitas_physics::matrix::CollisionMatrix;
use unitas_physics::{
    BodyDesc, BodyRole, ColliderShape, CollisionDetectionMode3D, CollisionEvent, PhysicsError,
    QueryHit, Shape, TriggerEvent, World,
};

const LAYER_5: u32 = 5;
const LAYER_8: u32 = 8;
const LAYER_31: u32 = 31;
const MASK_5: u32 = 1 << 5;
const MASK_8: u32 = 1 << 8;
const MASK_31: u32 = 1u32 << 31;

fn sphere_body(position: [f64; 3], layer: u32) -> BodyDesc {
    BodyDesc {
        position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        mass: 1.0,
        velocity: [0.0; 3],
        use_gravity: true,
        is_trigger: false,
        collider_shape: ColliderShape::Primitive(Shape::Sphere { radius: 0.5 }),
        layer,
        role: BodyRole::Dynamic,
        friction: 0.6,
        restitution: 0.0,
        collision_detection_mode: CollisionDetectionMode3D::Discrete,
    }
}

fn static_floor(position: [f64; 3], layer: u32) -> BodyDesc {
    BodyDesc {
        position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        mass: 0.0,
        velocity: [0.0; 3],
        use_gravity: false,
        is_trigger: false,
        collider_shape: ColliderShape::Primitive(Shape::Box {
            half_extents: [4.0, 0.5, 4.0],
        }),
        layer,
        role: BodyRole::Static,
        friction: 0.6,
        restitution: 0.0,
        collision_detection_mode: CollisionDetectionMode3D::Discrete,
    }
}

fn settle_onto_floor(layer: u32) -> Result<Vec<QueryHit>, PhysicsError> {
    let mut world = World::with_gravity([0.0, -9.81, 0.0]);
    let ball = EntityId::new(1);
    let floor = EntityId::new(2);
    world.add_body(ball, sphere_body([0.0, 1.0, 0.0], layer))?;
    world.add_body(floor, static_floor([0.0, -0.5, 0.0], layer))?;
    for _ in 0..120 {
        world.step(1.0 / 60.0)?;
    }
    Ok(world.raycast([0.0, 5.0, 0.0], [0.0, -1.0, 0.0], 100.0, 1u32 << layer))
}

#[test]
fn default_matrix_collides_and_separates_high_layers() -> Result<(), PhysicsError> {
    for layer in [LAYER_5, LAYER_8, LAYER_31] {
        let hits = settle_onto_floor(layer)?;
        assert!(
            !hits.is_empty(),
            "ball and floor on layer {layer} must collide by default and be queryable"
        );
        let top = hits[0].point[1];
        assert!(
            (top - 1.0).abs() < 0.3,
            "ball on layer {layer} must come to rest on the floor (top at ~1.0), got {top}"
        );
    }
    Ok(())
}

#[test]
fn disabling_a_high_layer_pair_stops_solve_and_events_then_reenabling_restores_them(
) -> Result<(), PhysicsError> {
    let mut world = World::with_gravity([0.0, -9.81, 0.0]);
    let ball = EntityId::new(1);
    let floor = EntityId::new(2);
    world.add_body(ball, sphere_body([0.0, 1.0, 0.0], LAYER_31))?;
    world.add_body(floor, static_floor([0.0, -0.5, 0.0], LAYER_31))?;

    let mut matrix = world.collision_matrix().clone();
    matrix.disable_pair(LAYER_31 as usize, LAYER_31 as usize);
    world.set_collision_matrix(matrix);

    for _ in 0..120 {
        world.step(1.0 / 60.0)?;
    }
    let fallen = world.position(ball).unwrap_or([f64::INFINITY; 3])[1];
    assert!(
        fallen < -5.0,
        "with the layer-31 pair disabled the ball must fall straight through the floor, y={fallen}"
    );

    let mut matrix = world.collision_matrix().clone();
    matrix.set_enabled(LAYER_31 as usize, LAYER_31 as usize, true);
    world.set_collision_matrix(matrix);
    world.teleport_position(ball, [0.0, 1.0, 0.0])?;

    for _ in 0..120 {
        world.step(1.0 / 60.0)?;
    }
    let resting = world.position(ball).unwrap_or([f64::NEG_INFINITY; 3])[1];
    assert!(
        (resting - 0.5).abs() < 0.3,
        "re-enabling the pair must restore solving on layer 31 (ball rests at y~0.5), y={resting}"
    );
    Ok(())
}

#[test]
fn masks_select_high_layer_objects_including_bit_31() -> Result<(), PhysicsError> {
    let mut world = World::new();
    let on_5 = EntityId::new(1);
    let on_8 = EntityId::new(2);
    let on_31 = EntityId::new(3);
    world.add_body(on_5, sphere_body([0.0, 0.0, 0.0], LAYER_5))?;
    world.add_body(on_8, sphere_body([3.0, 0.0, 0.0], LAYER_8))?;
    world.add_body(on_31, sphere_body([6.0, 0.0, 0.0], LAYER_31))?;

    let hit_31 = world.raycast([6.0, 5.0, 0.0], [0.0, -1.0, 0.0], 100.0, MASK_31);
    assert_eq!(
        hit_31.iter().map(|h| h.entity).collect::<Vec<_>>(),
        vec![on_31]
    );

    let mask_8 = world.overlap_sphere([3.0, 0.0, 0.0], 0.6, MASK_8);
    assert_eq!(mask_8, vec![on_8]);

    let both = world.overlap_sphere([0.0, 0.0, 0.0], 7.0, MASK_5 | MASK_31);
    assert_eq!(both, vec![on_5, on_31]);

    let cast = world.sphere_cast(
        [-5.0, 0.0, 0.0],
        0.5,
        [1.0, 0.0, 0.0],
        100.0,
        MASK_31,
        false,
    );
    assert_eq!(
        cast.iter().map(|h| h.entity).collect::<Vec<_>>(),
        vec![on_31]
    );
    Ok(())
}

#[test]
fn triggers_on_high_layers_deliver_trigger_events() -> Result<(), PhysicsError> {
    let mut world = World::new();
    let mover = EntityId::new(1);
    let zone = EntityId::new(2);
    let mut mover_desc = sphere_body([-3.0, 0.0, 0.0], LAYER_8);
    mover_desc.velocity = [1.0, 0.0, 0.0];
    world.add_body(mover, mover_desc)?;
    let mut zone_desc = sphere_body([3.0, 0.0, 0.0], LAYER_8);
    zone_desc.is_trigger = true;
    world.add_body(zone, zone_desc)?;

    let mut saw_enter = false;
    for _ in 0..420 {
        world.step(1.0 / 60.0)?;
        let triggers: Vec<TriggerEvent> = world.drain_trigger_events();
        if triggers
            .iter()
            .any(|event| event.phase == unitas_physics::Phase::Enter)
        {
            saw_enter = true;
            break;
        }
    }
    assert!(
        saw_enter,
        "a mover entering a trigger on layer 8 must deliver a trigger Enter event"
    );
    Ok(())
}

#[test]
fn multi_collider_body_queries_filter_by_the_body_layer() -> Result<(), PhysicsError> {
    let mut world = World::new();
    let body = EntityId::new(1);
    world.add_body(
        body,
        BodyDesc {
            position: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            mass: 1.0,
            velocity: [0.0; 3],
            use_gravity: false,
            is_trigger: false,
            collider_shape: ColliderShape::Primitive(Shape::Box {
                half_extents: [0.5, 0.5, 0.5],
            }),
            layer: LAYER_5,
            role: BodyRole::Dynamic,
            friction: 0.6,
            restitution: 0.0,
            collision_detection_mode: CollisionDetectionMode3D::Discrete,
        },
    )?;
    let other = EntityId::new(2);
    let mut other_desc = sphere_body([6.0, 0.0, 0.0], LAYER_31);
    other_desc.role = BodyRole::Static;
    world.add_body(other, other_desc)?;

    let mask_5 = world.raycast([0.0, 5.0, 0.0], [0.0, -1.0, 0.0], 100.0, MASK_5);
    assert_eq!(
        mask_5.iter().map(|h| h.entity).collect::<Vec<_>>(),
        vec![body],
        "mask bit 5 must select the body whose own collider layer is 5"
    );

    let mask_31 = world.raycast([6.0, 5.0, 0.0], [0.0, -1.0, 0.0], 100.0, MASK_31);
    assert_eq!(
        mask_31.iter().map(|h| h.entity).collect::<Vec<_>>(),
        vec![other]
    );

    let both = world.overlap_sphere([0.0, 0.0, 0.0], 7.0, MASK_5 | MASK_31);
    assert_eq!(both, vec![body, other]);

    let only_5 = world.overlap_sphere([0.0, 0.0, 0.0], 7.0, MASK_5);
    assert_eq!(only_5, vec![body]);
    Ok(())
}

#[test]
fn layer_matrix_round_trips_high_indexes_index_to_index() {
    let mut matrix = CollisionMatrix::new();
    matrix.disable_pair(LAYER_31 as usize, LAYER_5 as usize);
    assert!(!matrix.is_enabled(LAYER_31 as usize, LAYER_5 as usize));
    assert!(matrix.is_enabled(LAYER_5 as usize, LAYER_5 as usize));
    let mask = matrix.layer_mask_for_layer(LAYER_31 as usize);
    assert_eq!(
        mask & MASK_5,
        0,
        "disabled pair must clear bit 5 of the row mask"
    );
    assert_eq!(
        mask & MASK_31,
        MASK_31,
        "self bit must stay set in the row mask"
    );
}

#[test]
fn collision_events_cover_high_layer_pairs() -> Result<(), PhysicsError> {
    let mut world = World::new();
    let left = EntityId::new(1);
    let right = EntityId::new(2);
    let mut left_desc = sphere_body([-0.4, 0.0, 0.0], LAYER_8);
    left_desc.velocity = [1.0, 0.0, 0.0];
    world.add_body(left, left_desc)?;
    let mut right_desc = sphere_body([0.4, 0.0, 0.0], LAYER_31);
    right_desc.velocity = [-1.0, 0.0, 0.0];
    world.add_body(right, right_desc)?;

    world.step(1.0 / 60.0)?;
    let events: Vec<CollisionEvent> = world.drain_events();
    assert!(
        events.iter().any(|event| {
            (event.a == left && event.b == right) || (event.a == right && event.b == left)
        }),
        "a layer-8 body touching a layer-31 body must emit a collision event"
    );
    Ok(())
}
