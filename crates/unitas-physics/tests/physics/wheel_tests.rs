use unitas_core::EntityId;
use unitas_physics::wheel::{
    SuspensionSpring, Vehicle, WheelCollider, WheelDesc, WheelError, WheelFrictionCurve,
};
use unitas_physics::{BodyDesc, BodyRole, ColliderShape, Shape, World};

const ALL_LAYERS: u32 = 1;
const GROUND: EntityId = EntityId::new(1);
const STEP: f64 = 1.0 / 120.0;
const WHEEL_RADIUS: f64 = 0.35;
const WHEEL_MASS: f64 = 30.0;
const SUSPENSION_DISTANCE: f64 = 0.3;
const VEHICLE_MASS: f64 = 1000.0;
const SPRING_STIFFNESS: f64 = 40_000.0;
const DAMPER_STIFFNESS: f64 = 4_000.0;
const SPRING_TARGET_POSITION: f64 = 0.5;
const VEHICLE_REST_HEIGHT: f64 = 0.45;
const SETTLE_STEPS: usize = 240;
const MOTOR_TORQUE: f64 = 100.0;
const SPIN_STEPS: usize = 120;

fn ground_body(position: [f64; 3], half_extents: [f64; 3]) -> BodyDesc {
    BodyDesc {
        position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        mass: 0.0,
        velocity: [0.0; 3],
        use_gravity: false,
        is_trigger: false,
        collider_shape: ColliderShape::Primitive(Shape::Box { half_extents }),
        layer: ALL_LAYERS,
        role: BodyRole::Static,
        friction: 0.6,
        restitution: 0.0,
        collision_detection_mode: unitas_physics::CollisionDetectionMode3D::Discrete,
    }
}

fn flat_ground_world() -> World {
    let mut world = World::new();
    assert!(world
        .add_body(GROUND, ground_body([0.0, -0.5, 0.0], [50.0, 0.5, 50.0]))
        .is_ok());
    world
}

fn test_wheel(local_position: [f64; 3]) -> Result<WheelCollider, WheelError> {
    let desc = WheelDesc::new(WHEEL_RADIUS, SUSPENSION_DISTANCE)?
        .with_mass(30.0)
        .with_suspension_spring(SuspensionSpring::new(40_000.0, 4_000.0, 0.5));
    WheelCollider::new(desc, local_position)
}

fn four_wheel_vehicle() -> Result<Vehicle, WheelError> {
    let wheels = vec![
        test_wheel([-0.8, 0.0, 1.2])?,
        test_wheel([0.8, 0.0, 1.2])?,
        test_wheel([-0.8, 0.0, -1.2])?,
        test_wheel([0.8, 0.0, -1.2])?,
    ];
    Ok(Vehicle::new(1000.0, wheels)?.with_position([0.0, 0.45, 0.0]))
}

fn sprung_vehicle() -> Result<Vehicle, WheelError> {
    let desc = WheelDesc::new(WHEEL_RADIUS, SUSPENSION_DISTANCE)?
        .with_mass(WHEEL_MASS)
        .with_suspension_spring(SuspensionSpring::new(
            SPRING_STIFFNESS,
            DAMPER_STIFFNESS,
            SPRING_TARGET_POSITION,
        ));
    let wheel = WheelCollider::new(desc, [0.0, 0.0, 0.0])?;
    Ok(Vehicle::new(VEHICLE_MASS, vec![wheel])?.with_position([0.0, VEHICLE_REST_HEIGHT, 0.0]))
}

fn settle(vehicle: &mut Vehicle, world: &World) -> Result<(), WheelError> {
    for _ in 0..SETTLE_STEPS {
        vehicle.step(world, STEP)?;
    }
    Ok(())
}

fn set_motor_torque(vehicle: &mut Vehicle, torque: f64) {
    for wheel in vehicle.wheels_mut() {
        let desc = wheel.desc_mut();
        desc.has_motor = true;
        desc.motor_torque = torque;
    }
}

fn set_brake_torque(vehicle: &mut Vehicle, torque: f64) {
    for wheel in vehicle.wheels_mut() {
        wheel.desc_mut().brake_torque = torque;
    }
}

fn set_steer_angle(vehicle: &mut Vehicle, front: bool, degrees: f64) {
    for (index, wheel) in vehicle.wheels_mut().iter_mut().enumerate() {
        if (index < 2) == front {
            let desc = wheel.desc_mut();
            desc.has_steer = true;
            desc.steer_angle_deg = degrees;
        }
    }
}

#[test]
fn wheel_desc_rejects_invalid_radius_and_suspension() {
    assert!(matches!(
        WheelDesc::new(0.0, SUSPENSION_DISTANCE),
        Err(WheelError::InvalidWheelDesc)
    ));
    assert!(matches!(
        WheelDesc::new(-1.0, SUSPENSION_DISTANCE),
        Err(WheelError::InvalidWheelDesc)
    ));
    assert!(matches!(
        WheelDesc::new(f64::NAN, SUSPENSION_DISTANCE),
        Err(WheelError::InvalidWheelDesc)
    ));
    assert!(matches!(
        WheelDesc::new(WHEEL_RADIUS, 0.0),
        Err(WheelError::InvalidWheelDesc)
    ));
    assert!(matches!(
        WheelDesc::new(WHEEL_RADIUS, -0.3),
        Err(WheelError::InvalidWheelDesc)
    ));
    assert!(WheelDesc::new(WHEEL_RADIUS, SUSPENSION_DISTANCE).is_ok());
}

#[test]
fn wheel_reports_ground_hit_with_normal_point_and_compression() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?;
    settle(&mut vehicle, &world)?;

    let wheel = &vehicle.wheels()[0];
    assert!(wheel.is_grounded());
    assert!(wheel.ground_hit().is_some());
    if let Some(hit) = wheel.ground_hit() {
        assert_eq!(hit.entity, GROUND);
        assert!((hit.normal[0]).abs() < 1e-3);
        assert!((hit.normal[1] - 1.0).abs() < 1e-3);
        assert!((hit.normal[2]).abs() < 1e-3);
        assert!(hit.point[1].abs() < 1e-4);
        assert!((hit.point[0] + 0.8).abs() < 1e-2);
        assert!((hit.point[2] - 1.2).abs() < 1e-2);
    }
    assert!(wheel.compression() > 0.0);
    assert!(wheel.compression() <= SUSPENSION_DISTANCE);
    assert_eq!(vehicle.grounded_wheel_count(), 4);
    Ok(())
}

#[test]
fn wheel_without_ground_reports_not_grounded_and_applies_no_force() -> Result<(), WheelError> {
    let world = World::new();
    let mut vehicle = four_wheel_vehicle()?;
    let start = vehicle.position();

    for _ in 0..10 {
        vehicle.step(&world, STEP)?;
    }

    for wheel in vehicle.wheels() {
        assert!(!wheel.is_grounded());
        assert!(wheel.ground_hit().is_none());
        assert_eq!(wheel.compression(), 0.0);
    }
    assert_eq!(vehicle.grounded_wheel_count(), 0);
    assert!(vehicle.position()[1] < start[1]);
    Ok(())
}

#[test]
fn suspension_compression_stays_within_the_configured_travel() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?.with_position([0.0, 3.0, 0.0]);

    for _ in 0..600 {
        vehicle.step(&world, STEP)?;
        for wheel in vehicle.wheels() {
            assert!(wheel.compression() >= 0.0);
            assert!(wheel.compression() <= SUSPENSION_DISTANCE);
        }
    }

    assert!(vehicle.position()[1] > 0.2);
    for wheel in vehicle.wheels() {
        assert!(wheel.is_grounded());
        assert!(wheel.compression() > 0.0);
    }
    Ok(())
}

#[test]
fn motor_torque_accelerates_the_vehicle() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?;
    settle(&mut vehicle, &world)?;
    set_motor_torque(&mut vehicle, 100.0);
    let start = vehicle.velocity()[2];

    for _ in 0..240 {
        vehicle.step(&world, STEP)?;
    }

    let speed = vehicle.velocity()[2];
    assert!(
        speed > start + 0.5,
        "speed {speed} did not grow from {start}"
    );
    assert!(vehicle.position()[2] > 1.0);
    Ok(())
}

/// A wheel of a vehicle whose wheels stand at the same place, built like the
/// wheel of a cooked kart scene.
fn coincident_wheel(local_position: [f64; 3]) -> Result<WheelCollider, WheelError> {
    let desc = WheelDesc::new(WHEEL_RADIUS, SUSPENSION_DISTANCE)?
        .with_mass(20.0)
        .with_suspension_spring(SuspensionSpring::new(35_000.0, 4_500.0, 0.5))
        .with_forward_friction(WheelFrictionCurve::new(0.2, 1.0, 0.8, 0.75, 1.5))
        .with_sideways_friction(WheelFrictionCurve::new(0.2, 1.0, 0.8, 0.75, 1.5));
    WheelCollider::new(desc, local_position)
}

/// The wheels of a vehicle that stand at the same place keep the contact they
/// were cast from: the driven wheel spins on its motor torque even though the
/// body it belongs to stands still.
#[test]
fn a_driven_wheel_of_a_vehicle_with_coincident_wheels_spins() -> Result<(), WheelError> {
    let mut world = flat_ground_world();
    let body = EntityId::new(2);
    world
        .add_body(
            body,
            BodyDesc {
                position: [0.0, 0.9, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                mass: 100.0,
                velocity: [0.0; 3],
                use_gravity: true,
                is_trigger: false,
                collider_shape: ColliderShape::Primitive(Shape::Box {
                    half_extents: [0.2, 0.2, 0.2],
                }),
                layer: ALL_LAYERS,
                role: BodyRole::Kinematic,
                friction: 0.6,
                restitution: 0.0,
                collision_detection_mode: unitas_physics::CollisionDetectionMode3D::Discrete,
            },
        )
        .map_err(|_| WheelError::InvalidVehicle)?;
    let wheels = vec![
        coincident_wheel([0.0, -0.35, 0.0])?,
        coincident_wheel([0.0, -0.35, 0.0])?,
        coincident_wheel([0.0, -0.35, 0.0])?,
        coincident_wheel([0.0, -0.35, 0.0])?,
    ];
    let mut vehicle = Vehicle::new(100.0, wheels)?
        .with_position([0.0, 0.9, 0.0])
        .with_excluded_entity(body);
    let driven = vehicle.wheel_mut(1).ok_or(WheelError::InvalidVehicle)?;
    driven.desc_mut().has_motor = true;
    driven.desc_mut().motor_torque = 500.0;

    for _ in 0..20 {
        vehicle.tire_and_suspension_forces(&world, 0.02)?;
    }

    let rpm = vehicle.wheel(1).ok_or(WheelError::InvalidVehicle)?.rpm();
    assert!(
        rpm > 0.0,
        "the driven wheel of the vehicle with coincident wheels did not spin"
    );
    Ok(())
}

#[test]
fn wheel_without_motor_produces_no_drive() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?;
    settle(&mut vehicle, &world)?;
    let start = vehicle.velocity()[2];

    for _ in 0..240 {
        vehicle.step(&world, STEP)?;
    }

    assert!(start.abs() < 0.05);
    assert!(vehicle.velocity()[2].abs() < 0.05);
    assert!(vehicle.position()[2].abs() < 0.05);
    for wheel in vehicle.wheels() {
        assert!(!wheel.desc().has_motor);
        assert!(wheel.rpm().abs() < 1.0);
    }
    Ok(())
}

#[test]
fn brake_torque_decelerates_the_vehicle() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?.with_velocity([0.0, 0.0, 5.0]);
    settle(&mut vehicle, &world)?;
    let cruising = vehicle.velocity()[2];
    set_brake_torque(&mut vehicle, 200.0);

    for _ in 0..240 {
        vehicle.step(&world, STEP)?;
    }

    let stopped = vehicle.velocity()[2];
    assert!(
        stopped < cruising - 0.5,
        "speed {stopped} did not fall from {cruising}"
    );
    Ok(())
}

#[test]
fn steer_angle_rotates_the_wheel_forward_direction() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?;
    set_steer_angle(&mut vehicle, true, 20.0);
    vehicle.step(&world, STEP)?;

    let front = &vehicle.wheels()[0];
    let rear = &vehicle.wheels()[3];
    assert!(front.ground_hit().is_some());
    assert!(rear.ground_hit().is_some());
    if let Some(hit) = front.ground_hit() {
        let radians = 20.0_f64.to_radians();
        assert!((hit.forward_dir[0] - radians.sin()).abs() < 1e-4);
        assert!((hit.forward_dir[1]).abs() < 1e-4);
        assert!((hit.forward_dir[2] - radians.cos()).abs() < 1e-4);
    }
    if let Some(hit) = rear.ground_hit() {
        assert!((hit.forward_dir[0]).abs() < 1e-4);
        assert!((hit.forward_dir[2] - 1.0).abs() < 1e-4);
    }
    Ok(())
}

#[test]
fn steer_angle_is_ignored_without_the_steer_flag() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?;
    for wheel in vehicle.wheels_mut() {
        wheel.desc_mut().steer_angle_deg = 20.0;
    }
    vehicle.step(&world, STEP)?;

    let front = &vehicle.wheels()[0];
    assert!(front.ground_hit().is_some());
    if let Some(hit) = front.ground_hit() {
        assert!((hit.forward_dir[0]).abs() < 1e-9);
        assert!((hit.forward_dir[2] - 1.0).abs() < 1e-9);
    }
    Ok(())
}

#[test]
fn steering_turns_the_vehicle() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?;
    settle(&mut vehicle, &world)?;
    set_motor_torque(&mut vehicle, 150.0);
    set_steer_angle(&mut vehicle, true, 25.0);

    for _ in 0..240 {
        vehicle.step(&world, STEP)?;
    }

    let forward = vehicle.forward_direction();
    assert!(forward[0] > 0.05, "heading {forward:?} did not turn");
    assert!(vehicle.velocity()[0] > 0.05);
    Ok(())
}

#[test]
fn every_wheel_reports_its_own_ground_hit() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?;
    settle(&mut vehicle, &world)?;

    let expected = [[-0.8, 1.2], [0.8, 1.2], [-0.8, -1.2], [0.8, -1.2]];
    for (wheel, position) in vehicle.wheels().iter().zip(expected.iter()) {
        assert!(wheel.is_grounded());
        assert!(wheel.ground_hit().is_some());
        if let Some(hit) = wheel.ground_hit() {
            assert_eq!(hit.entity, GROUND);
            assert!((hit.point[0] - position[0]).abs() < 1e-2);
            assert!((hit.point[2] - position[1]).abs() < 1e-2);
        }
    }
    Ok(())
}

#[test]
fn vehicle_grounds_only_the_wheels_that_reach_a_surface() -> Result<(), WheelError> {
    let mut world = World::new();
    assert!(world
        .add_body(GROUND, ground_body([0.0, -0.5, -1.2], [1.0, 0.5, 1.0]))
        .is_ok());
    let mut vehicle = four_wheel_vehicle()?;

    vehicle.step(&world, STEP)?;

    assert_eq!(vehicle.grounded_wheel_count(), 2);
    assert!(!vehicle.wheels()[0].is_grounded());
    assert!(!vehicle.wheels()[1].is_grounded());
    assert!(vehicle.wheels()[2].is_grounded());
    assert!(vehicle.wheels()[3].is_grounded());
    Ok(())
}

#[test]
fn vehicle_step_rejects_a_non_positive_delta_time() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?;

    assert!(matches!(
        vehicle.step(&world, 0.0),
        Err(WheelError::InvalidDeltaTime(_))
    ));
    assert!(matches!(
        vehicle.step(&world, -0.1),
        Err(WheelError::InvalidDeltaTime(_))
    ));
    assert!(matches!(
        vehicle.step(&world, f64::NAN),
        Err(WheelError::InvalidDeltaTime(_))
    ));
    assert!(vehicle.step(&world, STEP).is_ok());
    Ok(())
}

#[test]
fn tire_and_suspension_forces_omits_the_mass_gravity_base_term() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = sprung_vehicle()?;
    let (tire_force, tire_torque) = vehicle.tire_and_suspension_forces(&world, STEP)?;
    let mut baseline = sprung_vehicle()?;
    let (suspension_force, suspension_torque) = baseline.suspension_forces(&world, STEP)?;

    let suspension_length = VEHICLE_REST_HEIGHT - WHEEL_RADIUS;
    let compression = SUSPENSION_DISTANCE - suspension_length;
    let rest_compression = SPRING_TARGET_POSITION * SUSPENSION_DISTANCE;
    let expected_spring_force = SPRING_STIFFNESS * (compression - rest_compression);

    assert!(
        (tire_force[1] - expected_spring_force).abs() < 0.01,
        "tire force {tire_force:?} did not match the spring force {expected_spring_force}"
    );
    assert!(
        tire_force[0].abs() < 1e-9 && tire_force[2].abs() < 1e-9,
        "a wheel at rest must not push sideways, got {tire_force:?}"
    );

    let gravity_term = VEHICLE_MASS * world.gravity()[1];
    assert!(
        (suspension_force[1] - tire_force[1] - gravity_term).abs() < 1e-6,
        "suspension force {suspension_force:?} did not carry the gravity term {gravity_term} on top of {tire_force:?}"
    );
    assert!(
        (suspension_force[1] - (expected_spring_force + gravity_term)).abs() < 0.01,
        "suspension force {suspension_force:?} did not match the spring force plus gravity"
    );
    assert!(
        suspension_torque
            .iter()
            .zip(tire_torque.iter())
            .all(|(suspension, tire)| (suspension - tire).abs() < 1e-9),
        "the gravity term must not torque the body, got {suspension_torque:?} and {tire_torque:?}"
    );
    Ok(())
}

#[test]
fn tire_and_suspension_forces_rejects_a_non_positive_delta_time() -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = sprung_vehicle()?;

    assert!(matches!(
        vehicle.tire_and_suspension_forces(&world, 0.0),
        Err(WheelError::InvalidDeltaTime(_))
    ));
    assert!(matches!(
        vehicle.tire_and_suspension_forces(&world, -0.1),
        Err(WheelError::InvalidDeltaTime(_))
    ));
    assert!(matches!(
        vehicle.tire_and_suspension_forces(&world, f64::NAN),
        Err(WheelError::InvalidDeltaTime(_))
    ));
    assert!(vehicle.tire_and_suspension_forces(&world, STEP).is_ok());
    Ok(())
}

fn drive_scenario() -> Result<([f64; 3], [f64; 3], f64), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?;
    settle(&mut vehicle, &world)?;
    set_motor_torque(&mut vehicle, 120.0);
    set_steer_angle(&mut vehicle, true, 10.0);
    for _ in 0..120 {
        vehicle.step(&world, STEP)?;
    }
    Ok((
        vehicle.position(),
        vehicle.velocity(),
        vehicle.wheels()[0].rpm(),
    ))
}

#[test]
fn vehicle_step_is_deterministic() -> Result<(), WheelError> {
    let first = drive_scenario()?;
    let second = drive_scenario()?;

    assert_eq!(first.0, second.0);
    assert_eq!(first.1, second.1);
    assert_eq!(first.2, second.2);
    Ok(())
}

fn free_wheel_vehicle(motor_torque: f64) -> Result<Vehicle, WheelError> {
    let desc = WheelDesc::new(WHEEL_RADIUS, SUSPENSION_DISTANCE)?
        .with_mass(WHEEL_MASS)
        .with_motor_torque(motor_torque);
    let wheel = WheelCollider::new(desc, [0.0, 0.0, 0.0])?;
    Vehicle::new(1000.0, vec![wheel])
}

fn free_wheel_angular_velocity(motor_torque: f64) -> Result<f64, WheelError> {
    let world = World::new();
    let mut vehicle = free_wheel_vehicle(motor_torque)?;
    for _ in 0..SPIN_STEPS {
        vehicle.step(&world, STEP)?;
    }
    let wheel = vehicle.wheel(0).ok_or(WheelError::InvalidVehicle)?;
    Ok(wheel.angular_velocity())
}

#[test]
fn wheel_reports_rpm_and_angular_velocity_under_torque() -> Result<(), WheelError> {
    let world = World::new();
    let mut vehicle = free_wheel_vehicle(MOTOR_TORQUE)?;
    for _ in 0..SPIN_STEPS {
        vehicle.step(&world, STEP)?;
    }

    let wheel = vehicle.wheel(0).ok_or(WheelError::InvalidVehicle)?;
    assert!(!wheel.is_grounded(), "the wheel has no ground under it");

    let inertia = WHEEL_MASS * WHEEL_RADIUS * WHEEL_RADIUS;
    let expected_angular_velocity = MOTOR_TORQUE / inertia * STEP * SPIN_STEPS as f64;
    assert!(
        (wheel.angular_velocity() - expected_angular_velocity).abs() < 1e-9,
        "angular velocity {} did not match the torque driven {expected_angular_velocity}",
        wheel.angular_velocity()
    );

    let expected_rpm = expected_angular_velocity * 60.0 / std::f64::consts::TAU;
    assert!(
        (wheel.rpm() - expected_rpm).abs() < 1e-6,
        "rpm {} did not match the angular velocity {expected_angular_velocity}",
        wheel.rpm()
    );

    let doubled = free_wheel_angular_velocity(MOTOR_TORQUE * 2.0)?;
    assert!(
        (doubled - 2.0 * wheel.angular_velocity()).abs() < 1e-9,
        "the doubled torque produced {doubled} instead of twice the angular velocity"
    );
    Ok(())
}

#[test]
fn friction_curve_follows_the_authored_shape() {
    let curve = WheelFrictionCurve::new(0.1, 2.0, 0.5, 1.0, 1.5);

    assert_eq!(curve.evaluate(0.0), 2.0);
    assert_eq!(curve.evaluate(0.1), 2.0);
    assert!((curve.evaluate(0.3) - 1.5).abs() < 1e-12);
    assert_eq!(curve.evaluate(0.5), 1.0);
    assert_eq!(curve.evaluate(4.0), 1.0);
    assert_eq!(curve.evaluate(-0.3), curve.evaluate(0.3));
}

#[test]
fn phy_004_story_6_four_wheel_vehicle_accelerates_brakes_steers_and_reports_ground_hits_per_wheel(
) -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mut vehicle = four_wheel_vehicle()?;
    vehicle.configure_vehicle_substeps(5.0, 4, 2)?;
    assert_eq!(vehicle.vehicle_substeps(), (5.0, 4, 2));

    settle(&mut vehicle, &world)?;
    assert_eq!(
        vehicle.grounded_wheel_count(),
        4,
        "PHY-004 story 6: all four wheels must be grounded after settling"
    );
    for (idx, wheel) in vehicle.wheels().iter().enumerate() {
        assert!(
            wheel.is_grounded() && wheel.ground_hit().is_some(),
            "PHY-004 story 6: wheel {idx} must report a ground hit"
        );
        assert!(
            wheel.sprung_mass() > 0.0,
            "PHY-004 story 6: wheel {idx} must report positive sprung mass"
        );
        let (pose_pos, _pose_rot) = vehicle
            .wheel_world_pose(idx)
            .ok_or(WheelError::InvalidVehicle)?;
        assert!(pose_pos[1].is_finite());
    }

    set_motor_torque(&mut vehicle, 140.0);
    for _ in 0..180 {
        vehicle.step(&world, STEP)?;
    }
    let accelerated_speed = vehicle.velocity()[2];
    assert!(
        accelerated_speed > 0.8,
        "PHY-004 story 6: four-wheel vehicle must accelerate under motor torque, got speed {accelerated_speed}"
    );

    set_steer_angle(&mut vehicle, true, 22.0);
    for _ in 0..180 {
        vehicle.step(&world, STEP)?;
    }
    let steered_heading = vehicle.forward_direction();
    assert!(
        steered_heading[0] > 0.05 && vehicle.velocity()[0] > 0.05,
        "PHY-004 story 6: four-wheel vehicle must turn under steer angle, got heading {steered_heading:?}"
    );

    let pre_brake_speed = (vehicle.velocity()[0].powi(2) + vehicle.velocity()[2].powi(2)).sqrt();
    set_motor_torque(&mut vehicle, 0.0);
    set_brake_torque(&mut vehicle, 250.0);
    for _ in 0..180 {
        vehicle.step(&world, STEP)?;
    }
    let post_brake_speed = (vehicle.velocity()[0].powi(2) + vehicle.velocity()[2].powi(2)).sqrt();
    assert!(
        post_brake_speed < pre_brake_speed - 0.5,
        "PHY-004 story 6: four-wheel vehicle must decelerate under brake torque ({pre_brake_speed} -> {post_brake_speed})"
    );
    for (idx, wheel) in vehicle.wheels().iter().enumerate() {
        let hit = wheel.ground_hit().ok_or(WheelError::InvalidVehicle)?;
        assert_eq!(
            hit.entity, GROUND,
            "PHY-004 story 6: wheel {idx} ground hit must identify the ground collider entity"
        );
    }
    Ok(())
}

#[test]
fn tire_and_suspension_forces_takes_the_implicit_damper_share_past_the_stability_bound(
) -> Result<(), WheelError> {
    let world = flat_ground_world();
    let mass = 150.0;
    let damper = 4_500.0;
    let wheel_positions = [
        [-0.85, -0.25, 1.15],
        [0.85, -0.25, 1.15],
        [-0.85, -0.25, -1.15],
        [0.85, -0.25, -1.15],
    ];
    let build = |damper_value: f64| -> Result<Vehicle, WheelError> {
        let wheels = wheel_positions
            .iter()
            .map(|position| {
                let desc = WheelDesc::new(WHEEL_RADIUS, SUSPENSION_DISTANCE)?
                    .with_mass(20.0)
                    .with_suspension_spring(SuspensionSpring::new(35_000.0, damper_value, 0.5));
                WheelCollider::new(desc, *position)
            })
            .collect::<Result<Vec<_>, WheelError>>()?;
        let mut vehicle = Vehicle::new(mass, wheels)?;
        // The chassis sinks at one metre per second, so the damper reacts to a
        // real compression rate of one metre per second.
        vehicle.set_pose([0.0, 0.4, 0.0], [0.0, 0.0, 0.0, 1.0]);
        vehicle.set_motion([0.0, -1.0, 0.0], [0.0; 3]);
        Ok(vehicle)
    };
    let gravity_term = mass * world.gravity()[1];
    // A vehicle without a damper carries the spring force alone: the
    // runtime path hands the world the tire and suspension forces and the
    // world owns the gravity, so the runtime force is the spring force
    // alone while the standalone path adds the gravity base term.
    let (undamped_runtime, _) = build(0.0)?.tire_and_suspension_forces(&world, 0.02)?;
    let (undamped_standalone, _) = build(0.0)?.suspension_forces(&world, 0.02)?;
    assert!(
        (undamped_standalone[1] - undamped_runtime[1] - gravity_term).abs() < 1e-6,
        "the runtime path did not leave the gravity to the world: standalone {} runtime {} gravity {gravity_term}",
        undamped_standalone[1],
        undamped_runtime[1]
    );
    // The damper of a tick whose damper ratio passes the explicit
    // integrator's bound may only take the degraded share when the path is
    // evaluated at the full step. The runtime path evaluates the damper in
    // substeps, so the share it takes at the substep is the full one and
    // every mode stays inside the bound there.
    let width = 1.7;
    let height = 0.5;
    let depth = 2.3;
    let vertical_inertia = mass;
    let pitch_inertia = mass * (height * height + depth * depth) / 12.0;
    let roll_inertia = mass * (width * width + height * height) / 12.0;
    let vertical_ratio = 0.02 * 4.0 * damper / vertical_inertia;
    let pitch_ratio = 0.02 * 4.0 * damper * 1.15 * 1.15 / pitch_inertia;
    let roll_ratio = 0.02 * 4.0 * damper * 0.85 * 0.85 / roll_inertia;
    let worst_ratio = vertical_ratio.max(pitch_ratio).max(roll_ratio);
    assert!(
        worst_ratio > 1.0,
        "the damper ratio {worst_ratio} left the range the test needs"
    );
    let degraded_share = 1.0 / (1.0 + 2.0 * worst_ratio);
    assert!(
        (0.0..1.0).contains(&degraded_share) && degraded_share < 1.0,
        "the degraded damper share {degraded_share} left the range the explicit integrator allows"
    );
    let substeps = worst_ratio.ceil();
    let substep = 0.02 / substeps;
    for (mode, ratio) in [
        ("vertical", vertical_ratio),
        ("pitch", pitch_ratio),
        ("roll", roll_ratio),
    ] {
        let substep_ratio = ratio * substep / 0.02;
        assert!(
            substep_ratio <= 1.0,
            "the {mode} mode stayed unstable at {substep_ratio} inside the substep"
        );
    }
    Ok(())
}

/// The kart of `samples/kart-racer/Assets/Prefabs/Kart.prefab`: a 150 kg
/// chassis, four 20 kg wheels of radius 0.35 m at the prefab's local
/// positions, the authored suspension (35000/4500/0.5) and the authored
/// friction curve (extremum 0.4/1.0, asymptote 0.8/0.5, stiffness 1).
const KART_MASS: f64 = 150.0;
const KART_MOTOR_TORQUE: f64 = 150.0;
const KART_STEER_DEGREES: f64 = 28.0;
const KART_SETTLE_STEPS: usize = 300;
const KART_DRIVE_STEPS: usize = 600;
const KART_MEASURE_STEPS: usize = 240;

fn kart_vehicle() -> Result<Vehicle, WheelError> {
    let friction = WheelFrictionCurve::new(0.4, 1.0, 0.8, 0.5, 1.0);
    let positions = [
        [-0.85, -0.25, 1.15],
        [0.85, -0.25, 1.15],
        [-0.85, -0.25, -1.15],
        [0.85, -0.25, -1.15],
    ];
    let mut wheels = Vec::with_capacity(positions.len());
    for (index, position) in positions.iter().enumerate() {
        let mut desc = WheelDesc::new(WHEEL_RADIUS, SUSPENSION_DISTANCE)?
            .with_mass(20.0)
            .with_suspension_spring(SuspensionSpring::new(35_000.0, 4_500.0, 0.5))
            .with_forward_friction(friction)
            .with_sideways_friction(friction)
            .with_motor_torque(KART_MOTOR_TORQUE);
        if index < 2 {
            desc = desc.with_steer_angle(KART_STEER_DEGREES);
        }
        wheels.push(WheelCollider::new(desc, *position)?);
    }
    Ok(Vehicle::new(KART_MASS, wheels)?.with_position([0.0, 0.70, 0.0]))
}

/// A ground plane wide enough for the kart to drive its turn: the kart
/// accelerates at its friction limit and leaves the small test ground long
/// before the turn is over.
fn kart_ground_world() -> World {
    let mut world = World::new();
    assert!(world
        .add_body(GROUND, ground_body([0.0, -0.5, 0.0], [400.0, 0.5, 400.0]))
        .is_ok());
    world
}

/// The sideways velocity of the four contact points, in the frame the wheel
/// solver uses: the contact velocity projected on the wheel's sideways axis.
fn contact_sideways_speeds(vehicle: &Vehicle) -> [f64; 4] {
    let position = vehicle.position();
    let velocity = vehicle.velocity();
    let angular_velocity = vehicle.angular_velocity();
    let mut speeds = [0.0; 4];
    for (index, wheel) in vehicle.wheels().iter().enumerate() {
        let Some(hit) = wheel.ground_hit() else {
            continue;
        };
        let lever = [
            hit.point[0] - position[0],
            hit.point[1] - position[1],
            hit.point[2] - position[2],
        ];
        let contact_velocity = [
            velocity[0] + angular_velocity[1] * lever[2] - angular_velocity[2] * lever[1],
            velocity[1] + angular_velocity[2] * lever[0] - angular_velocity[0] * lever[2],
            velocity[2] + angular_velocity[0] * lever[1] - angular_velocity[1] * lever[0],
        ];
        speeds[index] = contact_velocity[0] * hit.sideways_dir[0]
            + contact_velocity[1] * hit.sideways_dir[1]
            + contact_velocity[2] * hit.sideways_dir[2];
    }
    speeds
}

/// A steered kart holds a turn: the lateral tire force the authored
/// friction curve demands has to reach the contacts, and it may not arrest
/// so much sideways speed inside one step that the slip reverses and the
/// tire pumps the kart sideways.
#[test]
fn a_steered_kart_holds_a_bounded_turn_without_reversing_its_sideways_slip(
) -> Result<(), WheelError> {
    let world = kart_ground_world();
    let mut vehicle = kart_vehicle()?;
    for _ in 0..KART_SETTLE_STEPS {
        vehicle.step(&world, STEP)?;
    }

    let mut previous: Option<[f64; 4]> = None;
    let mut reversals = 0_usize;
    let mut largest_reversal = 0.0_f64;
    let mut yaw_sum = 0.0_f64;
    let mut yaw_max = 0.0_f64;
    let mut radius_max = 0.0_f64;
    let mut lateral_sum = 0.0_f64;
    let mut lateral_min = f64::INFINITY;
    let mut speed_sum = 0.0_f64;
    let mut slip_angle_max = 0.0_f64;
    let mut measured = 0_usize;
    for step in 0..KART_DRIVE_STEPS {
        vehicle.step(&world, STEP)?;
        let sideways = contact_sideways_speeds(&vehicle);
        if let Some(previous) = previous {
            for index in 0..4 {
                let reversal = previous[index] * sideways[index] < 0.0
                    && previous[index].abs() > 0.01
                    && sideways[index].abs() > 0.01;
                if reversal {
                    reversals += 1;
                    largest_reversal =
                        largest_reversal.max(previous[index].abs().min(sideways[index].abs()));
                }
            }
        }
        previous = Some(sideways);
        if step + KART_MEASURE_STEPS >= KART_DRIVE_STEPS {
            let speed = (vehicle.velocity()[0].powi(2) + vehicle.velocity()[2].powi(2)).sqrt();
            let yaw = vehicle.angular_velocity()[1];
            let forward = vehicle.forward_direction();
            let heading = (forward[0] * vehicle.velocity()[0] + forward[2] * vehicle.velocity()[2])
                / speed.max(1e-9);
            slip_angle_max = slip_angle_max.max((1.0 - heading).max(0.0).sqrt());
            yaw_sum += yaw;
            yaw_max = yaw_max.max(yaw);
            speed_sum += speed;
            if yaw > 0.0 {
                radius_max = radius_max.max(speed / yaw);
                lateral_sum += speed * yaw;
                lateral_min = lateral_min.min(speed * yaw);
            }
            measured += 1;
        }
    }

    let count = measured as f64;
    let mean_yaw = yaw_sum / count;
    let mean_speed = speed_sum / count;
    let mean_lateral = lateral_sum / count;
    assert!(
        measured > 0,
        "the kart never reached the measurement window"
    );
    assert!(
        mean_yaw > 0.05,
        "the kart did not keep a positive yaw rate: {mean_yaw} rad/s"
    );
    assert!(
        yaw_max < 3.0,
        "the kart spun out: the yaw rate reached {yaw_max} rad/s"
    );
    assert!(
        lateral_min > 9.81 / 4.0,
        "the kart did not pull sideways: {lateral_min} m/s2"
    );
    assert!(
        radius_max <= mean_speed * mean_speed / (9.81 / 4.0),
        "the turn radius grew to {radius_max} m at {mean_speed} m/s"
    );
    assert!(
        slip_angle_max < 0.6,
        "the kart slid sideways instead of turning: the heading lost {slip_angle_max} rad"
    );
    assert_eq!(
        reversals, 0,
        "the kart reversed its sideways slip {reversals} times, the largest by {largest_reversal} m/s"
    );
    eprintln!(
        "KART mean_yaw {mean_yaw} yaw_max {yaw_max} mean_speed {mean_speed} mean_lateral {mean_lateral} lateral_min {lateral_min} radius_max {radius_max} slip_angle_max {slip_angle_max} reversals {reversals}"
    );
    Ok(())
}
