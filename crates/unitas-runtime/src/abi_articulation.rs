use unitas_core::EntityId;
use unitas_physics::articulation::{ArticulationBody, ArticulationJoint, JointKind};

use crate::abi::abi_joints::read_f64_slice;

const ARTICULATION_PARAM_COUNT: usize = 13;
const ARTICULATION_CONFIG_COUNT: usize = 5;
const ARTICULATION_STATE_COUNT: usize = 3;

fn write_state(state: &mut crate::abi::RuntimeState, values: &[f64]) {
    for (index, value) in values.iter().enumerate() {
        let start = index * 8;
        state.path_buffer[start..start + 8].copy_from_slice(&value.to_le_bytes());
    }
}

fn articulation_from_params(entity: EntityId, values: &[f64]) -> Option<ArticulationBody> {
    let parent = EntityId::new(values[0] as u64);
    let kind = match values[1] as i64 {
        1 => JointKind::Revolute,
        2 => JointKind::Prismatic,
        _ => return None,
    };
    let joint = match kind {
        JointKind::Revolute => ArticulationJoint::revolute(parent, entity),
        JointKind::Prismatic => ArticulationJoint::prismatic(parent, entity),
    }
    .with_anchor([values[2], values[3], values[4]])
    .with_axis([values[5], values[6], values[7]])
    .with_limits(values[8], values[9])
    .with_target(values[10])
    .with_drive(values[11], values[12]);
    ArticulationBody::new(vec![joint]).ok()
}

ffi_export! {
pub extern "C" fn unitas_runtime_articulation_create(
    handle: u64,
    entity: u64,
    in_buffer: u64,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    let Some(values) = read_f64_slice(handle, in_buffer, ARTICULATION_PARAM_COUNT) else {
        return -2;
    };
    super::with_runtime_state(handle, |state| {
        if values[0] as u64 == 0 {
            state.set_error("the articulation parent entity is missing");
            return -4;
        }
        let Some(articulation) = articulation_from_params(EntityId::new(entity), &values) else {
            state.set_error("the articulation joint description is invalid");
            return -4;
        };
        state
            .runtime
            .physics_mut()
            .set_articulation(EntityId::new(entity), articulation);
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_articulation_configure(
    handle: u64,
    entity: u64,
    in_buffer: u64,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    let Some(values) = read_f64_slice(handle, in_buffer, ARTICULATION_CONFIG_COUNT) else {
        return -2;
    };
    super::with_runtime_state(handle, |state| {
        let Some(articulation) = state
            .runtime
            .physics_mut()
            .articulation_mut(EntityId::new(entity))
        else {
            state.set_error("the entity has no articulation");
            return -4;
        };
        let Some(joints) = articulation.joints_mut().first_mut() else {
            state.set_error("the articulation has no joint");
            return -4;
        };
        if !values.iter().all(|value| value.is_finite()) || values[3] > values[4] {
            state.set_error("the articulation configuration is invalid");
            return -4;
        }
        joints.drive.target = values[0];
        joints.drive.stiffness = values[1];
        joints.drive.damping = values[2];
        joints.limits.lower = values[3];
        joints.limits.upper = values[4];
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_articulation_state(
    handle: u64,
    entity: u64,
    out_buffer: u64,
) -> i32 {
    let expected = crate::unitas_runtime_path_buffer(handle, (ARTICULATION_STATE_COUNT * 8) as u64);
    if entity == 0 || expected == 0 || out_buffer as usize != expected {
        return -2;
    }
    super::with_runtime_state(handle, |state| {
        let Some(articulation) = state.runtime.physics.articulation(EntityId::new(entity)) else {
            state.set_error("the entity has no articulation");
            return -4;
        };
        let joint = articulation.joint_state(0);
        let values = [
            joint.map_or(0.0, |joint| joint.value),
            joint.map_or(0.0, |joint| joint.velocity),
            articulation.joints().len() as f64,
        ];
        write_state(state, &values);
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_articulation_destroy(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    super::with_runtime_state(handle, |state| {
        if !state
            .runtime
            .physics_mut()
            .remove_articulation(EntityId::new(entity))
        {
            state.set_error("the entity has no articulation");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
