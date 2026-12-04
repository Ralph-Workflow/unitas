use unitas_core::EntityId;
use unitas_physics::wheel::{
    SuspensionSpring, Vehicle, WheelCollider, WheelDesc, WheelFrictionCurve,
};

use crate::abi::abi_joints::read_f64_slice;
use crate::error::RuntimeError;

const WHEEL_STATE_COUNT: usize = 17;
const WHEEL_POSE_COUNT: usize = 7;
const WHEEL_COUNT_VALUES: usize = 1;

/// The description of a wheel: radius, mass, suspension distance, spring,
/// damper, target position, motor torque, brake torque, steer angle, the
/// forward friction curve and the sideways friction curve. The friction curve
/// carries the slip and the value of the extremum, the slip and the value of
/// the asymptote and the stiffness.
const WHEEL_DESC_COUNT: usize = 19;

/// The parameter buffer of a wheel: the description, the mass of the vehicle
/// and the place of the wheel.
const WHEEL_PARAM_COUNT: usize = WHEEL_DESC_COUNT + 4;

/// The mass of the vehicle follows the description of the wheel, and the place
/// of the wheel follows the mass of the vehicle.
const WHEEL_VEHICLE_MASS: usize = WHEEL_DESC_COUNT;
const WHEEL_CENTER: usize = WHEEL_VEHICLE_MASS + 1;

fn write_values(state: &mut crate::abi::RuntimeState, values: &[f64]) {
    for (index, value) in values.iter().enumerate() {
        let start = index * 8;
        state.path_buffer[start..start + 8].copy_from_slice(&value.to_le_bytes());
    }
}

/// The friction curve a wheel description carries. A curve of zeros names no
/// curve, so the wheel keeps the curve the native world defaults to.
fn friction_curve(values: &[f64]) -> WheelFrictionCurve {
    if values.iter().all(|value| *value == 0.0) {
        return WheelFrictionCurve::default();
    }
    WheelFrictionCurve::new(values[0], values[1], values[2], values[3], values[4])
}

/// The description the parameter buffer carries, starting at the radius.
fn desc_from_values(values: &[f64]) -> Option<WheelDesc> {
    let mut desc = WheelDesc::new(values[0], values[2]).ok()?;
    desc = desc
        .with_mass(values[1])
        .with_suspension_spring(SuspensionSpring::new(values[3], values[4], values[5]))
        .with_forward_friction(friction_curve(&values[9..14]))
        .with_sideways_friction(friction_curve(&values[14..19]));
    if values[6] != 0.0 {
        desc = desc.with_motor_torque(values[6]);
    }
    if values[7] != 0.0 {
        desc = desc.with_brake_torque(values[7]);
    }
    if values[8] != 0.0 {
        desc = desc.with_steer_angle(values[8]);
    }
    desc.validate().ok()?;
    Some(desc)
}

/// The description of the wheel after the configuration, or none when the
/// configuration names an invalid description.
fn configured_desc(desc: &WheelDesc, values: &[f64]) -> Option<WheelDesc> {
    let mut configured = *desc;
    configured.radius = values[0];
    configured.mass = values[1];
    configured.suspension_distance = values[2];
    configured.suspension_spring = SuspensionSpring::new(values[3], values[4], values[5]);
    configured = configured
        .with_motor_torque(values[6])
        .with_brake_torque(values[7])
        .with_steer_angle(values[8])
        .with_forward_friction(friction_curve(&values[9..14]))
        .with_sideways_friction(friction_curve(&values[14..19]));
    configured.validate().ok()?;
    Some(configured)
}

/// The description of the wheel the native vehicle holds.
fn desc_values(desc: &WheelDesc) -> [f64; WHEEL_DESC_COUNT] {
    [
        desc.radius,
        desc.mass,
        desc.suspension_distance,
        desc.suspension_spring.spring,
        desc.suspension_spring.damper,
        desc.suspension_spring.target_position,
        desc.motor_torque,
        desc.brake_torque,
        desc.steer_angle_deg,
        desc.forward_friction.extremum_slip,
        desc.forward_friction.extremum_value,
        desc.forward_friction.asymptote_slip,
        desc.forward_friction.asymptote_value,
        desc.forward_friction.stiffness,
        desc.sideways_friction.extremum_slip,
        desc.sideways_friction.extremum_value,
        desc.sideways_friction.asymptote_slip,
        desc.sideways_friction.asymptote_value,
        desc.sideways_friction.stiffness,
    ]
}

fn wheel_from_params(values: &[f64]) -> Option<WheelCollider> {
    let desc = desc_from_values(&values[..WHEEL_DESC_COUNT])?;
    WheelCollider::new(
        desc,
        [
            values[WHEEL_CENTER],
            values[WHEEL_CENTER + 1],
            values[WHEEL_CENTER + 2],
        ],
    )
    .ok()
}

fn vehicle_from_params(values: &[f64]) -> Option<Vehicle> {
    let collider = wheel_from_params(values)?;
    Vehicle::new(values[WHEEL_VEHICLE_MASS], vec![collider]).ok()
}

/// The vehicle an entity already owns, so an appended wheel keeps the wheels,
/// the mass and the pose of the vehicle it joins.
struct ExistingVehicle {
    mass: f64,
    wheels: Vec<WheelCollider>,
    position: [f64; 3],
    rotation: [f64; 4],
    velocity: [f64; 3],
    angular_velocity: [f64; 3],
}

/// The vehicle of an entity with one more wheel. An entity without a vehicle
/// gets one, an entity with a vehicle keeps its wheels.
fn appended_vehicle(
    existing: Option<ExistingVehicle>,
    wheel: &WheelCollider,
    mass: f64,
) -> Option<Vehicle> {
    match existing {
        Some(existing) => {
            let mut wheels = existing.wheels;
            wheels.push(*wheel);
            let mut vehicle = Vehicle::new(existing.mass, wheels).ok()?;
            vehicle.set_pose(existing.position, existing.rotation);
            vehicle.set_motion(existing.velocity, existing.angular_velocity);
            Some(vehicle)
        }
        None => Vehicle::new(mass, vec![*wheel]).ok(),
    }
}

ffi_export! {
pub extern "C" fn unitas_runtime_wheel_create(handle: u64, entity: u64, in_buffer: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    let Some(values) = read_f64_slice(handle, in_buffer, WHEEL_PARAM_COUNT) else {
        return -2;
    };
    super::with_runtime_state(handle, |state| {
        let Some(vehicle) = vehicle_from_params(&values) else {
            state.set_error("the wheel description is invalid");
            return -4;
        };
        state.runtime.physics_mut().set_vehicle(EntityId::new(entity), vehicle);
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_wheel_append_at(handle: u64, entity: u64, in_buffer: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    let Some(values) = read_f64_slice(handle, in_buffer, WHEEL_PARAM_COUNT) else {
        return -2;
    };
    super::with_runtime_state(handle, |state| {
        let Some(wheel) = wheel_from_params(&values) else {
            state.set_error("the wheel description is invalid");
            return -4;
        };
        let entity = EntityId::new(entity);
        let existing = state.runtime.physics_mut().vehicle_mut(entity).map(|vehicle| {
            ExistingVehicle {
                mass: vehicle.mass(),
                wheels: vehicle.wheels().to_vec(),
                position: vehicle.position(),
                rotation: vehicle.rotation(),
                velocity: vehicle.velocity(),
                angular_velocity: vehicle.angular_velocity(),
            }
        });
        let Some(vehicle) = appended_vehicle(existing, &wheel, values[WHEEL_VEHICLE_MASS]) else {
            state.set_error("the wheel description is invalid");
            return -4;
        };
        state.runtime.physics_mut().set_vehicle(entity, vehicle);
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_wheel_configure_at(
    handle: u64,
    entity: u64,
    index: usize,
    in_buffer: u64,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    let Some(values) = read_f64_slice(handle, in_buffer, WHEEL_DESC_COUNT) else {
        return -2;
    };
    super::with_runtime_state(handle, |state| {
        let Some(vehicle) = state.runtime.physics_mut().vehicle_mut(EntityId::new(entity))
        else {
            state.set_error("the entity has no wheel vehicle");
            return -4;
        };
        let Some(wheel) = vehicle.wheels_mut().get_mut(index) else {
            state.set_error("the wheel index is out of range");
            return -2;
        };
        let Some(desc) = configured_desc(wheel.desc(), &values) else {
            state.set_error("the wheel description is invalid");
            return -4;
        };
        *wheel.desc_mut() = desc;
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_wheel_desc_at(
    handle: u64,
    entity: u64,
    index: usize,
    out_buffer: u64,
) -> i32 {
    let expected = crate::unitas_runtime_path_buffer(handle, (WHEEL_DESC_COUNT * 8) as u64);
    if entity == 0 || expected == 0 || out_buffer as usize != expected {
        return -2;
    }
    super::with_runtime_state(handle, |state| {
        let Some(vehicle) = state.runtime.physics.vehicle(EntityId::new(entity)) else {
            state.set_error("the entity has no wheel vehicle");
            return -4;
        };
        let Some(wheel) = vehicle.wheel(index) else {
            state.set_error("the wheel index is out of range");
            return -2;
        };
        write_values(state, &desc_values(wheel.desc()));
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}

/// The motor torque, brake torque and steer angle the wheel of the entity carries.
pub fn test_read_wheel_desc(
    handle: u64,
    entity: u64,
    index: usize,
) -> Result<[f64; 3], RuntimeError> {
    super::with_runtime_state_err(handle, |state| {
        let vehicle = state
            .runtime
            .physics_mut()
            .vehicle(EntityId::new(entity))
            .ok_or(RuntimeError::NotFound)?;
        let wheel = vehicle.wheel(index).ok_or(RuntimeError::NotFound)?;
        let desc = wheel.desc();
        Ok([desc.motor_torque, desc.brake_torque, desc.steer_angle_deg])
    })?
}

/// The description of the wheel and the mass of the vehicle it belongs to.
pub fn test_read_wheel_configuration(
    handle: u64,
    entity: u64,
    index: usize,
) -> Result<([f64; WHEEL_DESC_COUNT], f64), RuntimeError> {
    super::with_runtime_state_err(handle, |state| {
        let vehicle = state
            .runtime
            .physics
            .vehicle(EntityId::new(entity))
            .ok_or(RuntimeError::NotFound)?;
        let wheel = vehicle.wheel(index).ok_or(RuntimeError::NotFound)?;
        Ok((desc_values(wheel.desc()), vehicle.mass()))
    })?
}

ffi_export! {
pub extern "C" fn unitas_runtime_wheel_state_at(
    handle: u64,
    entity: u64,
    index: usize,
    out_buffer: u64,
) -> i32 {
    let expected = crate::unitas_runtime_path_buffer(handle, (WHEEL_STATE_COUNT * 8) as u64);
    if entity == 0 || expected == 0 || out_buffer as usize != expected {
        return -2;
    }
    super::with_runtime_state(handle, |state| {
        let Some(vehicle) = state.runtime.physics.vehicle(EntityId::new(entity)) else {
            state.set_error("the entity has no wheel vehicle");
            return -4;
        };
        let Some(wheel) = vehicle.wheel(index) else {
            state.set_error("the wheel index is out of range");
            return -2;
        };
        let grounded = wheel.is_grounded();
        let hit = if grounded { wheel.ground_hit() } else { None };
        let values = [
            if grounded { 1.0 } else { 0.0 },
            wheel.compression(),
            wheel.rpm(),
            hit.map_or(0.0, |hit| hit.forward_slip),
            hit.map_or(0.0, |hit| hit.sideways_slip),
            hit.map_or(0.0, |hit| hit.point[0]),
            hit.map_or(0.0, |hit| hit.point[1]),
            hit.map_or(0.0, |hit| hit.point[2]),
            hit.map_or(0.0, |hit| hit.normal[0]),
            hit.map_or(0.0, |hit| hit.normal[1]),
            hit.map_or(0.0, |hit| hit.normal[2]),
            hit.map_or(0.0, |hit| hit.forward_dir[0]),
            hit.map_or(0.0, |hit| hit.forward_dir[1]),
            hit.map_or(0.0, |hit| hit.forward_dir[2]),
            hit.map_or(0.0, |hit| hit.sideways_dir[0]),
            hit.map_or(0.0, |hit| hit.sideways_dir[1]),
            hit.map_or(0.0, |hit| hit.sideways_dir[2]),
        ];
        write_values(state, &values);
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_wheel_pose_at(
    handle: u64,
    entity: u64,
    index: usize,
    out_buffer: u64,
) -> i32 {
    let expected = crate::unitas_runtime_path_buffer(handle, (WHEEL_POSE_COUNT * 8) as u64);
    if entity == 0 || expected == 0 || out_buffer as usize != expected {
        return -2;
    }
    super::with_runtime_state(handle, |state| {
        let Some(vehicle) = state.runtime.physics.vehicle(EntityId::new(entity)) else {
            state.set_error("the entity has no wheel vehicle");
            return -4;
        };
        let Some((position, rotation)) = vehicle.wheel_world_pose(index) else {
            state.set_error("the wheel index is out of range");
            return -2;
        };
        let values = [
            position[0],
            position[1],
            position[2],
            rotation[0],
            rotation[1],
            rotation[2],
            rotation[3],
        ];
        write_values(state, &values);
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_wheel_count(handle: u64, entity: u64, out_buffer: u64) -> i32 {
    let expected = crate::unitas_runtime_path_buffer(handle, (WHEEL_COUNT_VALUES * 8) as u64);
    if entity == 0 || expected == 0 || out_buffer as usize != expected {
        return -2;
    }
    super::with_runtime_state(handle, |state| {
        let Some(vehicle) = state.runtime.physics.vehicle(EntityId::new(entity)) else {
            state.set_error("the entity has no wheel vehicle");
            return -4;
        };
        write_values(state, &[vehicle.wheels().len() as f64]);
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}
