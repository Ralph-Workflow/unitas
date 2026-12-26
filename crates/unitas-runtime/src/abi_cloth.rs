use unitas_core::EntityId;
use super::{RuntimeState, with_runtime_state};
use crate::runtime::runtime_cloth::CLOTH_PARAM_COUNT;

/// The bytes one particle needs in the output buffer.
const PARTICLE_BYTES: usize = 24;

/// Reads the cloth parameters out of the runtime's path buffer.
fn read_params(state: &RuntimeState, address: usize, length: usize) -> Option<Vec<f64>> {
    if address == 0 || length != CLOTH_PARAM_COUNT * 8 {
        return None;
    }
    let base = state.path_buffer.as_ptr() as usize;
    let offset = address.checked_sub(base)?;
    let end = offset.checked_add(length)?;
    if end > state.path_buffer.len() {
        return None;
    }
    let mut values = Vec::with_capacity(CLOTH_PARAM_COUNT);
    for index in 0..CLOTH_PARAM_COUNT {
        let start = offset + index * 8;
        let bytes: [u8; 8] = state.path_buffer.get(start..start + 8)?.try_into().ok()?;
        values.push(f64::from_le_bytes(bytes));
    }
    Some(values)
}

ffi_export! {
pub extern "C" fn unitas_runtime_cloth_create(
    handle: u64,
    entity: u64,
    params_address: u64,
    params_length: u64,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    let Ok(address) = usize::try_from(params_address) else {
        return -2;
    };
    let Ok(length) = usize::try_from(params_length) else {
        return -2;
    };
    with_runtime_state(handle, |state| {
        let Some(params) = read_params(state, address, length) else {
            state.set_error("buffer address mismatch");
            return -2;
        };
        if !state.runtime.create_cloth(EntityId::new(entity), &params) {
            state.set_error("the cloth description is invalid");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_cloth_set_damping(
    handle: u64,
    entity: u64,
    damping: f64,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    with_runtime_state(handle, |state| {
        let Some(cloth) = state.runtime.physics_mut().cloth_mut(EntityId::new(entity)) else {
            state.set_error("the entity has no cloth");
            return -4;
        };
        if cloth.set_damping(damping).is_err() {
            state.set_error("the damping value is outside the unit interval");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_cloth_assign_capsule_collider(
    handle: u64,
    entity: u64,
    collider_entity: u64,
    radius: f64,
    height: f64,
    direction: u32,
) -> i32 {
    if entity == 0 || collider_entity == 0 {
        return -2;
    }
    let Ok(direction) = u8::try_from(direction) else {
        return -2;
    };
    with_runtime_state(handle, |state| {
        if !state.runtime.assign_cloth_capsule_collider(
            EntityId::new(entity),
            EntityId::new(collider_entity),
            radius,
            height,
            direction,
        ) {
            state.set_error("the capsule collider is invalid");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_cloth_clear_colliders(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    with_runtime_state(handle, |state| {
        let Some(cloth) = state.runtime.physics_mut().cloth_mut(EntityId::new(entity)) else {
            state.set_error("the entity has no cloth");
            return -4;
        };
        cloth.clear_colliders();
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_cloth_clear_transform_motion(
    handle: u64,
    entity: u64,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    with_runtime_state(handle, |state| {
        let Some(cloth) = state.runtime.physics_mut().cloth_mut(EntityId::new(entity)) else {
            state.set_error("the entity has no cloth");
            return -4;
        };
        cloth.clear_transform_motion();
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_cloth_particle_count(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    with_runtime_state(handle, |state| {
        let particle_count = state
            .runtime
            .physics_mut()
            .cloth(EntityId::new(entity))
            .map(|cloth| cloth.particle_count());
        let Some(particle_count) = particle_count else {
            state.set_error("the entity has no cloth");
            return -4;
        };
        state.clear_error();
        match i32::try_from(particle_count) {
            Ok(count) => count,
            Err(_) => -2,
        }
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_cloth_get_particles(
    handle: u64,
    entity: u64,
    out_buffer: u64,
    max_particles: u32,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    with_runtime_state(handle, |state| {
        state.clear_error();
        let out = out_buffer as usize;
        if out == 0 || out != state.path_buffer.as_ptr() as usize {
            state.set_error("the output buffer does not match the runtime buffer");
            return -2;
        }
        let needed = match (max_particles as usize).checked_mul(PARTICLE_BYTES) {
            Some(needed) => needed,
            None => return -2,
        };
        if state.path_buffer.len() < needed {
            state.set_error("the output buffer is too small for the particles");
            return -2;
        }
        let particle_count = state
            .runtime
            .physics_mut()
            .cloth(EntityId::new(entity))
            .map(|cloth| cloth.particle_count());
        let Some(particle_count) = particle_count else {
            state.set_error("the entity has no cloth");
            return -4;
        };
        let cloth = state.runtime.physics_mut().cloth(EntityId::new(entity));
        let Some(cloth) = cloth else {
            return -4;
        };
        let count = particle_count.min(max_particles as usize);
        for (index, particle) in cloth.particles().iter().take(count).enumerate() {
            let base = index * PARTICLE_BYTES;
            for (axis, value) in particle.position.iter().enumerate() {
                let start = base + axis * 8;
                state.path_buffer[start..start + 8].copy_from_slice(&value.to_le_bytes());
            }
        }
        match i32::try_from(count) {
            Ok(count) => count,
            Err(_) => -2,
        }
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_cloth_contact_count(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    with_runtime_state(handle, |state| {
        let contact_count = state
            .runtime
            .physics_mut()
            .cloth(EntityId::new(entity))
            .map(|cloth| cloth.contacts().len());
        let Some(contact_count) = contact_count else {
            state.set_error("the entity has no cloth");
            return -4;
        };
        state.clear_error();
        match i32::try_from(contact_count) {
            Ok(count) => count,
            Err(_) => -2,
        }
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_cloth_destroy(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    with_runtime_state(handle, |state| {
        if !state.runtime.physics_mut().remove_cloth(EntityId::new(entity)) {
            state.set_error("the entity has no cloth");
            return -4;
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
