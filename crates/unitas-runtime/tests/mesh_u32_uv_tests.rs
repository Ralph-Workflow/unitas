//! The 32-bit index mesh path: a mesh with more than 65,535 vertices, 32-bit
//! indices and UVs registers in the render store with the attributes and the
//! bounds the store computed, and the 16-bit index format refuses that mesh.

use std::error::Error;

use unitas_runtime::{
    test_read_error_message, test_read_render_meshes, test_write_path_buffer,
    unitas_runtime_destroy, unitas_runtime_new, unitas_runtime_path_buffer,
    unitas_runtime_render_material_create, unitas_runtime_render_mesh_create_with_uvs,
    unitas_runtime_render_renderer_create,
};

const VERTEX_COUNT: usize = 70_000;
const INDEX_COUNT: usize = 69_999;
const POSITION_FLOATS: u32 = (VERTEX_COUNT * 3) as u32;
const UV_FLOATS: u32 = (VERTEX_COUNT * 2) as u32;
const INDEX_FORMAT_UINT16: u32 = 0;
const INDEX_FORMAT_UINT32: u32 = 1;

fn vertex_position(index: usize) -> [f32; 3] {
    [index as f32, (index % 97) as f32, -(index as f32)]
}

fn vertex_uv(index: usize) -> [f32; 2] {
    let u = index as f32 / VERTEX_COUNT as f32;
    [u, 1.0 - u]
}

/// The position, normal, index and UV buffers of the mesh, laid out the way
/// the mesh ABI reads them.
fn mesh_bytes() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(VERTEX_COUNT * 24 + INDEX_COUNT * 4);
    for index in 0..VERTEX_COUNT {
        for value in vertex_position(index) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    for _ in 0..VERTEX_COUNT {
        for value in [0.0f32, 1.0, 0.0] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    for index in 0..INDEX_COUNT {
        bytes.extend_from_slice(&(index as u32).to_le_bytes());
    }
    for index in 0..VERTEX_COUNT {
        for value in vertex_uv(index) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

/// The address of every buffer of the mesh inside the runtime path buffer.
fn mesh_buffers(handle: u64, bytes: &[u8]) -> Result<(usize, usize, usize, usize), Box<dyn Error>> {
    let base = unitas_runtime_path_buffer(handle, bytes.len() as u64);
    if base == 0 {
        return Err("the runtime path buffer was not allocated".into());
    }
    test_write_path_buffer(handle, bytes)?;
    let position_bytes = (VERTEX_COUNT * 12) as usize;
    let normal_bytes = position_bytes;
    let index_bytes = INDEX_COUNT * 4;
    Ok((
        base,
        base + position_bytes,
        base + position_bytes + normal_bytes,
        base + position_bytes + normal_bytes + index_bytes,
    ))
}

#[test]
fn mesh_with_more_than_65535_vertices_registers_with_its_attributes_and_bounds()
-> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    let bytes = mesh_bytes();
    let (positions, normals, indices, uvs) = mesh_buffers(handle, &bytes)?;

    let mesh = unitas_runtime_render_mesh_create_with_uvs(
        handle,
        positions as *const f32,
        POSITION_FLOATS,
        normals as *const f32,
        POSITION_FLOATS,
        indices as *const u32,
        INDEX_COUNT as u32,
        uvs as *const f32,
        UV_FLOATS,
        INDEX_FORMAT_UINT32,
    );
    assert_ne!(mesh, 0, "the 32-bit mesh must register in the render store");

    let material = unitas_runtime_render_material_create(handle);
    assert_ne!(material, 0);
    let renderer = unitas_runtime_render_renderer_create(handle, 1, mesh, material);
    assert_ne!(renderer, 0, "the renderer must draw the registered mesh");

    let records = test_read_render_meshes(handle);
    assert_eq!(records.len(), 1, "the store must hold the registered mesh");
    let record = &records[0];
    assert_eq!(record.positions.len(), VERTEX_COUNT);
    assert_eq!(record.normals.len(), VERTEX_COUNT);
    assert_eq!(record.indices.len(), INDEX_COUNT);
    assert_eq!(
        record.indices[INDEX_COUNT - 1],
        (INDEX_COUNT - 1) as u32,
        "the store must keep the 32-bit index buffer"
    );
    assert_eq!(
        record.uvs.len(),
        VERTEX_COUNT,
        "the store must keep the UV attribute"
    );
    assert_eq!(record.uvs[0], vertex_uv(0));
    assert_eq!(record.uvs[VERTEX_COUNT - 1], vertex_uv(VERTEX_COUNT - 1));

    let mut min = [f32::MAX; 3];
    let mut max = [f32::MIN; 3];
    for index in 0..VERTEX_COUNT {
        let position = vertex_position(index);
        for axis in 0..3 {
            min[axis] = min[axis].min(position[axis]);
            max[axis] = max[axis].max(position[axis]);
        }
    }
    let bounds = record
        .bounds
        .ok_or("the store must compute the mesh bounds")?;
    assert_eq!(bounds.0, min, "the bounds must start at the lowest vertex");
    assert_eq!(bounds.1, max, "the bounds must end at the highest vertex");

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn the_16_bit_index_format_refuses_a_mesh_with_more_than_65535_vertices()
-> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    let bytes = mesh_bytes();
    let (positions, normals, indices, uvs) = mesh_buffers(handle, &bytes)?;

    let mesh = unitas_runtime_render_mesh_create_with_uvs(
        handle,
        positions as *const f32,
        POSITION_FLOATS,
        normals as *const f32,
        POSITION_FLOATS,
        indices as *const u32,
        INDEX_COUNT as u32,
        uvs as *const f32,
        UV_FLOATS,
        INDEX_FORMAT_UINT16,
    );
    assert_eq!(mesh, 0, "a 16-bit mesh cannot address 70,000 vertices");
    let error = test_read_error_message(handle)?;
    assert!(
        error.contains("16-bit"),
        "the refusal must name the index format: {error}"
    );

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}
