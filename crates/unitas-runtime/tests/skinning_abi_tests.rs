use std::error::Error;

use unitas_runtime::{
    test_read_render_meshes, test_skinned_mesh_renderer_mesh, test_write_path_buffer,
    unitas_runtime_destroy, unitas_runtime_new, unitas_runtime_object_create,
    unitas_runtime_path_buffer, unitas_runtime_render_material_create,
    unitas_runtime_render_mesh_create_with_uvs, unitas_runtime_render_renderer_create,
    unitas_runtime_skinned_mesh_create, unitas_runtime_skinned_mesh_destroy,
    unitas_runtime_skinned_mesh_get_blend_shape_weight, unitas_runtime_skinned_mesh_get_bone,
    unitas_runtime_skinned_mesh_get_bone_count, unitas_runtime_skinned_mesh_get_root_bone,
    unitas_runtime_skinned_mesh_get_shared_mesh,
    unitas_runtime_skinned_mesh_get_update_when_offscreen,
    unitas_runtime_skinned_mesh_set_blend_shape_weight, unitas_runtime_skinned_mesh_set_bones,
    unitas_runtime_skinned_mesh_set_root_bone, unitas_runtime_skinned_mesh_set_shared_mesh,
    unitas_runtime_skinned_mesh_set_update_when_offscreen, unitas_runtime_tick,
};

/// The bytes the bone handles occupy in the runtime's own path buffer.
const BONE_BYTES: usize = 16;

/// The vertex count of the triangle the caller names as the shared mesh.
const SHARED_VERTICES: u32 = 3;

/// The index format the mesh ABI reads the shared mesh with.
const INDEX_FORMAT_UINT32: u32 = 1;

#[test]
fn skinned_mesh_abi_lifecycle_and_properties() -> Result<(), Box<dyn Error>> {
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
    let mut bytes = [0u8; BONE_BYTES];
    bytes[0..8].copy_from_slice(&bones[0].to_le_bytes());
    bytes[8..16].copy_from_slice(&bones[1].to_le_bytes());
    test_write_path_buffer(handle, &bytes)?;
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
    Ok(())
}

/// The positions, normals, indices and uvs of the triangle the caller names
/// as the shared mesh, laid out the way the mesh ABI reads them.
fn shared_mesh_bytes() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(SHARED_VERTICES as usize * 36);
    for position in [[2.0f32, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0]] {
        for value in position {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    for _ in 0..SHARED_VERTICES {
        for value in [0.0f32, 0.0, 1.0] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    for index in 0..SHARED_VERTICES {
        bytes.extend_from_slice(&index.to_le_bytes());
    }
    for uv in [[0.0f32, 0.0], [1.0, 0.0], [0.0, 1.0]] {
        for value in uv {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

/// The address of every buffer of the shared mesh inside the runtime path
/// buffer.
fn shared_mesh_buffers(
    handle: u64,
    bytes: &[u8],
) -> Result<(usize, usize, usize, usize), Box<dyn Error>> {
    let base = unitas_runtime_path_buffer(handle, bytes.len() as u64);
    if base == 0 {
        return Err("the runtime path buffer was not allocated".into());
    }
    test_write_path_buffer(handle, bytes)?;
    let position_bytes = SHARED_VERTICES as usize * 12;
    let normal_bytes = position_bytes;
    let index_bytes = SHARED_VERTICES as usize * 4;
    Ok((
        base,
        base + position_bytes,
        base + position_bytes + normal_bytes,
        base + position_bytes + normal_bytes + index_bytes,
    ))
}

#[test]
fn a_cleared_shared_mesh_leaves_the_renderer_drawing_nothing() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let entity = unitas_runtime_object_create(handle, 0, 0);
    assert_ne!(entity, 0);
    assert_ne!(unitas_runtime_skinned_mesh_create(handle, entity), 0);

    assert_eq!(
        unitas_runtime_skinned_mesh_set_shared_mesh(handle, entity, 0),
        0
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_get_shared_mesh(handle, entity),
        0
    );
    assert_eq!(
        test_skinned_mesh_renderer_mesh(handle, entity)?,
        None,
        "a cleared shared mesh leaves the renderer with no mesh"
    );
    assert!(
        test_read_render_meshes(handle).is_empty(),
        "a cleared shared mesh leaves the renderer drawing nothing"
    );

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn a_swapped_shared_mesh_updates_the_drawn_vertices() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let entity = unitas_runtime_object_create(handle, 0, 0);
    assert_ne!(entity, 0);
    let owned = unitas_runtime_skinned_mesh_create(handle, entity);
    assert_ne!(owned, 0);

    let bytes = shared_mesh_bytes();
    let (positions, normals, indices, uvs) = shared_mesh_buffers(handle, &bytes)?;
    let shared = unitas_runtime_render_mesh_create_with_uvs(
        handle,
        positions as *const f32,
        SHARED_VERTICES * 3,
        normals as *const f32,
        SHARED_VERTICES * 3,
        indices as *const u32,
        SHARED_VERTICES,
        uvs as *const f32,
        SHARED_VERTICES * 2,
        INDEX_FORMAT_UINT32,
    );
    assert_ne!(shared, 0, "the shared mesh registers in the render store");

    assert_eq!(
        unitas_runtime_skinned_mesh_set_shared_mesh(handle, entity, shared),
        0
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_get_shared_mesh(handle, entity),
        shared
    );

    // A renderer on the mesh the skinned mesh owns, so the test sees the
    // geometry the skinned mesh adopted.
    let other = unitas_runtime_object_create(handle, 0, 0);
    let material = unitas_runtime_render_material_create(handle);
    assert_ne!(material, 0);
    assert_ne!(
        unitas_runtime_render_renderer_create(handle, other, owned, material),
        0
    );

    // A bone and a blend shape make the runtime skin the mesh on the next
    // tick.
    let bone = unitas_runtime_object_create(handle, 0, 0);
    let buffer = unitas_runtime_path_buffer(handle, 4096);
    let mut bone_bytes = [0u8; 8];
    bone_bytes[0..8].copy_from_slice(&bone.to_le_bytes());
    test_write_path_buffer(handle, &bone_bytes)?;
    assert_eq!(
        unitas_runtime_skinned_mesh_set_bones(handle, entity, buffer, 1),
        0
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_set_blend_shape_weight(handle, entity, 0, 100.0),
        0
    );
    assert_eq!(unitas_runtime_tick(handle, 0.016), 0);

    let drawn = test_read_render_meshes(handle);
    assert_eq!(
        drawn.len(),
        2,
        "the skinned mesh and the mesh it owns are drawn"
    );
    for mesh in &drawn {
        assert_eq!(
            mesh.positions,
            vec![[2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0]],
            "the drawn mesh carries the geometry the caller named"
        );
        assert_eq!(
            mesh.indices,
            vec![0, 1, 2],
            "the drawn mesh carries the topology the caller named"
        );
        assert_eq!(
            mesh.uvs,
            vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            "the drawn mesh carries the uvs the caller named"
        );
    }

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn the_bone_setter_rejects_a_bogus_handle_and_a_buffer_outside_the_runtime() {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let entity = unitas_runtime_object_create(handle, 0, 0);
    assert_ne!(entity, 0);
    assert_ne!(unitas_runtime_skinned_mesh_create(handle, entity), 0);

    let buffer = unitas_runtime_path_buffer(handle, 4096);
    assert_ne!(buffer, 0);

    assert_eq!(
        unitas_runtime_skinned_mesh_set_bones(u64::MAX, entity, buffer, 2),
        -1,
        "a handle the runtime does not know is refused before the buffer is read"
    );
    assert_eq!(
        unitas_runtime_skinned_mesh_set_bones(handle, entity, 1, 2),
        -2,
        "a buffer outside the runtime is refused instead of read"
    );

    assert_eq!(unitas_runtime_destroy(handle), 0);
}

#[test]
fn the_blend_shape_weight_rejects_a_non_finite_weight_and_an_absurd_index() {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let entity = unitas_runtime_object_create(handle, 0, 0);
    assert_ne!(entity, 0);
    assert_ne!(unitas_runtime_skinned_mesh_create(handle, entity), 0);

    assert_eq!(
        unitas_runtime_skinned_mesh_set_blend_shape_weight(handle, entity, 0, f32::NAN),
        -2,
        "a weight that is not a number never reaches the mesh"
    );
    assert!(
        unitas_runtime_skinned_mesh_get_blend_shape_weight(handle, entity, 0).abs() < 1e-6,
        "the mesh keeps no weight for a weight that is not a number"
    );

    assert_eq!(
        unitas_runtime_skinned_mesh_set_blend_shape_weight(handle, entity, 1_000_000, 1.0),
        -3,
        "an index beyond the blend shapes of the mesh is refused"
    );
    assert!(
        unitas_runtime_skinned_mesh_get_blend_shape_weight(handle, entity, 1_000_000).abs() < 1e-6,
        "the mesh keeps no weight for an index beyond its blend shapes"
    );

    assert_eq!(unitas_runtime_destroy(handle), 0);
}
