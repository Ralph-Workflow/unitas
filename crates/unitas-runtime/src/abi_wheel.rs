use unitas_core::EntityId;
use unitas_physics::wheel::{SuspensionSpring, Vehicle, WheelCollider, WheelDesc};

use crate::abi::abi_joints::read_f64_slice;
use crate::error::RuntimeError;

const WHEEL_PARAM_COUNT: usize = 12;
const WHEEL_CONFIG_COUNT: usize = 3;
const WHEEL_STATE_COUNT: usize = 17;
const WHEEL_POSE_COUNT: usize = 7;
const WHEEL_COUNT_VALUES: usize = 1;

fn write_state(state: &mut crate::abi::RuntimeState, values: &[f64]) {
    for (index, value) in values.iter().enumerate() {
        let start = index * 8;
        state.path_buffer[start..start + 8].copy_from_slice(&value.to_le_bytes());
    }
}

fn wheel_from_params(values: &[f64]) -> Option<WheelCollider> {
    let desc = WheelDesc::new(values[1], values[2]).ok()?;
    let mut desc = desc
        .with_mass(values[0])
        .with_suspension_spring(SuspensionSpring::new(values[3], values[4], values[5]));
    if values[6] != 0.0 {
        desc = desc.with_motor_torque(values[6]);
    }
    if values[7] != 0.0 {
        desc = desc.with_brake_torque(values[7]);
    }
    if values[8] != 0.0 {
        desc = desc.with_steer_angle(values[8]);
    }
    WheelCollider::new(desc, [values[9], values[10], values[11]]).ok()
}

fn vehicle_from_params(values: &[f64]) -> Option<Vehicle> {
    let collider = wheel_from_params(values)?;
    Vehicle::new(values[0], vec![collider]).ok()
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
        let Some(vehicle) = appended_vehicle(existing, &wheel, values[0]) else {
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
    let Some(values) = read_f64_slice(handle, in_buffer, WHEEL_CONFIG_COUNT) else {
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
        let desc = wheel.desc_mut();
        *desc = desc
            .with_motor_torque(values[0])
            .with_brake_torque(values[1])
            .with_steer_angle(values[2]);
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
        write_state(state, &values);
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
        write_state(state, &values);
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
        write_state(state, &[vehicle.wheels().len() as f64]);
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}
