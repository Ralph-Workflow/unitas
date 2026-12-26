use crate::abi::{with_runtime_state, with_runtime_state_mut};
use unitas_core::EntityId;

/// The status an export that applied a change returns: zero when the change
/// reached the runtime, minus four when the entity carries no skinned mesh.
fn applied(changed: bool) -> i32 {
    if !changed {
        return -4;
    }
    0
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_create(handle: u64, entity: u64) -> u64 {
    with_runtime_state_mut(handle, |state| {
        state
            .runtime
            .create_empty_skinned_mesh(EntityId::new(entity))
    })
    .unwrap_or(0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_destroy(handle: u64, entity: u64) -> i32 {
    with_runtime_state_mut(handle, |state| {
        applied(state.runtime.destroy_skinned_mesh(EntityId::new(entity)))
    })
    .unwrap_or(-1)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_get_shared_mesh(handle: u64, entity: u64) -> u64 {
    with_runtime_state(handle, |state| {
        state
            .runtime
            .skinned_mesh_for_entity(EntityId::new(entity))
            .map_or(0, |m| m.shared_mesh_handle)
    })
    .unwrap_or(0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_set_shared_mesh(
    handle: u64,
    entity: u64,
    mesh_handle: u64,
) -> i32 {
    with_runtime_state_mut(handle, |state| {
        applied(
            state
                .runtime
                .set_skinned_mesh_shared_mesh(EntityId::new(entity), mesh_handle),
        )
    })
    .unwrap_or(-1)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_get_root_bone(handle: u64, entity: u64) -> u64 {
    with_runtime_state(handle, |state| {
        state
            .runtime
            .skinned_mesh_for_entity(EntityId::new(entity))
            .and_then(|m| m.root_bone)
            .map_or(0, |e| e.as_u64())
    })
    .unwrap_or(0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_set_root_bone(
    handle: u64,
    entity: u64,
    root_bone: u64,
) -> i32 {
    let bone = (root_bone != 0).then(|| EntityId::new(root_bone));
    with_runtime_state_mut(handle, |state| {
        applied(
            state
                .runtime
                .set_skinned_mesh_root_bone(EntityId::new(entity), bone),
        )
    })
    .unwrap_or(-1)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_get_bone_count(handle: u64, entity: u64) -> i32 {
    with_runtime_state(handle, |state| {
        state
            .runtime
            .skinned_mesh_for_entity(EntityId::new(entity))
            .and_then(|m| i32::try_from(m.bones.len()).ok())
            .unwrap_or(0)
    })
    .unwrap_or(0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_get_bone(
    handle: u64,
    entity: u64,
    index: i32,
) -> u64 {
    let Ok(idx) = usize::try_from(index) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        state
            .runtime
            .skinned_mesh_for_entity(EntityId::new(entity))
            .and_then(|m| m.bones.get(idx).copied().flatten())
            .map_or(0, |e| e.as_u64())
    })
    .unwrap_or(0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_set_bones(
    handle: u64,
    entity: u64,
    bones_address: usize,
    count: i32,
) -> i32 {
    let Ok(len) = usize::try_from(count) else {
        return -2;
    };
    if len > 0 && bones_address == 0 {
        return -2;
    }
    let mut bones: Vec<Option<EntityId>> = Vec::with_capacity(len);
    if len > 0 {
        // SAFETY: the caller passed a buffer address that holds one u64 bone
        // handle per counted bone.
        let raw = unsafe { std::slice::from_raw_parts(bones_address as *const u64, len) };
        bones.extend(raw.iter().map(|id| (*id != 0).then(|| EntityId::new(*id))));
    }
    with_runtime_state_mut(handle, |state| {
        applied(
            state
                .runtime
                .set_skinned_mesh_bones(EntityId::new(entity), bones),
        )
    })
    .unwrap_or(-1)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_get_update_when_offscreen(
    handle: u64,
    entity: u64,
) -> i32 {
    with_runtime_state(handle, |state| {
        state
            .runtime
            .skinned_mesh_for_entity(EntityId::new(entity))
            .map_or(0, |m| i32::from(m.update_when_offscreen))
    })
    .unwrap_or(0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_set_update_when_offscreen(
    handle: u64,
    entity: u64,
    value: i32,
) -> i32 {
    with_runtime_state_mut(handle, |state| {
        applied(state.runtime.set_skinned_mesh_update_when_offscreen(
            EntityId::new(entity),
            value != 0,
        ))
    })
    .unwrap_or(-1)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_get_blend_shape_weight(
    handle: u64,
    entity: u64,
    index: i32,
) -> f32 {
    let Ok(idx) = usize::try_from(index) else {
        return 0.0;
    };
    with_runtime_state(handle, |state| {
        state
            .runtime
            .skinned_mesh_for_entity(EntityId::new(entity))
            .and_then(|m| m.blend_shape_weights.get(idx).copied())
            .unwrap_or(0.0)
    })
    .unwrap_or(0.0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_skinned_mesh_set_blend_shape_weight(
    handle: u64,
    entity: u64,
    index: i32,
    weight: f32,
) -> i32 {
    let Ok(idx) = usize::try_from(index) else {
        return -2;
    };
    with_runtime_state_mut(handle, |state| {
        applied(state.runtime.set_skinned_mesh_blend_shape_weight(
            EntityId::new(entity),
            idx,
            weight,
        ))
    })
    .unwrap_or(-1)
}
}
