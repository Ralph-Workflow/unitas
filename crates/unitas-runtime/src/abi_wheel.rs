use unitas_core::EntityId;
use unitas_physics::wheel::{SuspensionSpring, Vehicle, WheelCollider, WheelDesc};

use crate::abi::abi_joints::read_f64_slice;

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

fn vehicle_from_params(values: &[f64]) -> Option<Vehicle> {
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
    let collider = WheelCollider::new(desc, [values[9], values[10], values[11]]).ok()?;
    Vehicle::new(values[0], vec![collider]).ok()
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
        if values[0] != 0.0 {
            *desc = desc.with_motor_torque(values[0]);
        }
        if values[1] != 0.0 {
            *desc = desc.with_brake_torque(values[1]);
        }
        if values[2] != 0.0 {
            *desc = desc.with_steer_angle(values[2]);
        }
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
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
