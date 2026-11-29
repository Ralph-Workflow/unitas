use unitas_core::EntityId;
use unitas_physics::wheel::{SuspensionSpring, Vehicle, WheelCollider, WheelDesc};

use crate::abi::abi_joints::read_f64_slice;

const WHEEL_PARAM_COUNT: usize = 12;
const WHEEL_CONFIG_COUNT: usize = 3;
const WHEEL_STATE_COUNT: usize = 4;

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
pub extern "C" fn unitas_runtime_wheel_configure(handle: u64, entity: u64, in_buffer: u64) -> i32 {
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
        for wheel in vehicle.wheels_mut() {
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
        }
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_wheel_state(handle: u64, entity: u64, out_buffer: u64) -> i32 {
    let expected = crate::unitas_runtime_path_buffer(handle, (WHEEL_STATE_COUNT * 8) as u64);
    if entity == 0 || expected == 0 || out_buffer as usize != expected {
        return -2;
    }
    super::with_runtime_state(handle, |state| {
        let Some(vehicle) = state.runtime.physics.vehicle(EntityId::new(entity)) else {
            state.set_error("the entity has no wheel vehicle");
            return -4;
        };
        let wheel = vehicle.wheel(0);
        let values = [
            if wheel.is_some_and(|wheel| wheel.is_grounded()) {
                1.0
            } else {
                0.0
            },
            wheel.map_or(0.0, |wheel| wheel.compression()),
            wheel.map_or(0.0, |wheel| wheel.rpm()),
            vehicle.wheels().len() as f64,
        ];
        write_state(state, &values);
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}
