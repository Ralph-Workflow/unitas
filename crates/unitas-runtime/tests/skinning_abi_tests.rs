use unitas_runtime::{
    unitas_runtime_destroy, unitas_runtime_new, unitas_runtime_object_create,
    unitas_runtime_path_buffer, unitas_runtime_skinned_mesh_create,
    unitas_runtime_skinned_mesh_destroy, unitas_runtime_skinned_mesh_get_blend_shape_weight,
    unitas_runtime_skinned_mesh_get_bone, unitas_runtime_skinned_mesh_get_bone_count,
    unitas_runtime_skinned_mesh_get_root_bone, unitas_runtime_skinned_mesh_get_shared_mesh,
    unitas_runtime_skinned_mesh_get_update_when_offscreen,
    unitas_runtime_skinned_mesh_set_blend_shape_weight, unitas_runtime_skinned_mesh_set_bones,
    unitas_runtime_skinned_mesh_set_root_bone, unitas_runtime_skinned_mesh_set_shared_mesh,
    unitas_runtime_skinned_mesh_set_update_when_offscreen,
};

/// The bytes the bone handles occupy in the runtime's own path buffer.
const BONE_BYTES: usize = 16;

#[test]
fn skinned_mesh_abi_lifecycle_and_properties() {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let entity = unitas_runtime_object_create(handle, 0, 0);
    assert_ne!(entity, 0);

    let mesh_handle = unitas_runtime_skinned_mesh_create(handle, entity);
    assert_ne!(mesh_handle, 0);

    assert_eq!(
        unitas_runtime_skinned_mesh_get_shared_mesh(handle, entity),
        mesh_handle
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_set_shared_mesh(handle, entity, 42),
        0
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_get_shared_mesh(handle, entity),
        42
    );

    let root_bone = unitas_runtime_object_create(handle, 0, 0);
    assert_eq!(unitas_runtime_skinned_mesh_get_root_bone(handle, entity), 0);
    assert_eq!(
        unitas_runtime_skinned_mesh_set_root_bone(handle, entity, root_bone),
        0
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_get_root_bone(handle, entity),
        root_bone
    );

    assert_eq!(
        unitas_runtime_skinned_mesh_get_update_when_offscreen(handle, entity),
        0
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_set_update_when_offscreen(handle, entity, 1),
        0
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_get_update_when_offscreen(handle, entity),
        1
    );

    assert_eq!(
        unitas_runtime_skinned_mesh_set_blend_shape_weight(handle, entity, 1, 75.5),
        0
    );
    assert!(
        (unitas_runtime_skinned_mesh_get_blend_shape_weight(handle, entity, 1) - 75.5).abs() < 1e-6
    );
    assert!(unitas_runtime_skinned_mesh_get_blend_shape_weight(handle, entity, 0).abs() < 1e-6);

    let bone_a = unitas_runtime_object_create(handle, 0, 0);
    let bone_b = unitas_runtime_object_create(handle, 0, 0);
    let buffer = unitas_runtime_path_buffer(handle, 4096);
    assert_ne!(buffer, 0);
    let bones = [bone_a, bone_b];
    // SAFETY: the runtime reserved the 4096 bytes the path buffer pointer
    // points at, and the test writes two u64 bone handles into them.
    unsafe {
        let mut bytes = [0u8; BONE_BYTES];
        bytes[0..8].copy_from_slice(&bones[0].to_le_bytes());
        bytes[8..16].copy_from_slice(&bones[1].to_le_bytes());
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buffer as *mut u8, BONE_BYTES);
    }
    assert_eq!(
        unitas_runtime_skinned_mesh_set_bones(handle, entity, buffer, 2),
        0
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_get_bone_count(handle, entity),
        2
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_get_bone(handle, entity, 0),
        bone_a
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_get_bone(handle, entity, 1),
        bone_b
    );

    assert_eq!(unitas_runtime_skinned_mesh_destroy(handle, entity), 0);
    assert_eq!(unitas_runtime_skinned_mesh_destroy(handle, entity), -4);

    assert_eq!(unitas_runtime_destroy(handle), 0);
}
