use std::error::Error;

use unitas_core::EntityId;
use unitas_render::cube;
use unitas_runtime::{
    Runtime, test_write_path_buffer, unitas_runtime_destroy, unitas_runtime_new,
    unitas_runtime_path_buffer, unitas_runtime_render_material_create,
    unitas_runtime_render_material_set_color, unitas_runtime_render_mesh_create,
    unitas_runtime_render_renderer_create, unitas_runtime_render_renderer_set_property_block_color,
};

fn cube_mesh_bytes() -> (Vec<u8>, u32, u32, u32) {
    let mesh = cube(1.0);
    let mut bytes = Vec::new();
    for vertex in &mesh.positions {
        for value in [vertex.x, vertex.y, vertex.z] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    let position_bytes = bytes.len() as u32;
    for normal in &mesh.normals {
        for value in [normal.x, normal.y, normal.z] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    let normal_bytes = bytes.len() as u32 - position_bytes;
    for index in &mesh.indices {
        bytes.extend_from_slice(&index.to_le_bytes());
    }
    let index_bytes = bytes.len() as u32 - position_bytes - normal_bytes;
    (bytes, position_bytes / 4, normal_bytes / 4, index_bytes / 4)
}

#[test]
fn property_block_color_diverges_two_renderers_on_one_material() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    let mesh = cube(1.0);
    let mesh_handle = runtime.register_render_mesh(
        mesh.positions.clone(),
        mesh.normals.clone(),
        mesh.indices.clone(),
    );
    let material = runtime.register_render_material([1.0, 0.0, 0.0, 1.0]);
    let first = EntityId::new(101);
    let second = EntityId::new(102);
    let first_renderer =
        runtime.register_render_renderer(Some(first), Some(mesh_handle), Some(material));
    let second_renderer =
        runtime.register_render_renderer(Some(second), Some(mesh_handle), Some(material));

    assert!(
        runtime.update_render_renderer_property_block_color(
            first_renderer,
            Some([0.0, 1.0, 0.0, 1.0])
        )
    );
    assert!(
        runtime.update_render_renderer_property_block_color(second_renderer, None),
        "clearing an unset property block must succeed"
    );

    let renderables = runtime.scene_renderables();
    assert_eq!(renderables.len(), 2);
    let first_color = renderables
        .iter()
        .find(|entry| entry.entity == first)
        .map(|entry| entry.color)
        .ok_or("first renderer missing")?;
    let second_color = renderables
        .iter()
        .find(|entry| entry.entity == second)
        .map(|entry| entry.color)
        .ok_or("second renderer missing")?;
    assert_eq!(first_color, [0.0, 1.0, 0.0]);
    assert_eq!(second_color, [1.0, 0.0, 0.0]);

    let shared = runtime
        .render_material(material)
        .ok_or("shared material missing")?;
    assert_eq!(shared.color, [1.0, 0.0, 0.0, 1.0]);

    assert!(runtime.update_render_renderer_property_block_color(first_renderer, None));
    let cleared = runtime
        .scene_renderables()
        .iter()
        .find(|entry| entry.entity == first)
        .map(|entry| entry.color)
        .ok_or("first renderer missing after clear")?;
    assert_eq!(cleared, [1.0, 0.0, 0.0]);
    let shared_after = runtime
        .render_material(material)
        .ok_or("shared material missing after clear")?;
    assert_eq!(shared_after.color, [1.0, 0.0, 0.0, 1.0]);
    Ok(())
}

#[test]
fn abi_property_block_color_overrides_without_mutating_material() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    let (bytes, position_count, normal_count, index_count) = cube_mesh_bytes();
    let base = unitas_runtime_path_buffer(handle, bytes.len() as u64);
    assert_ne!(base, 0);
    test_write_path_buffer(handle, &bytes)?;
    let mesh = unitas_runtime_render_mesh_create(
        handle,
        base as *const f32,
        position_count,
        (base + usize::try_from(position_count * 4)?) as *const f32,
        normal_count,
        (base + usize::try_from((position_count + normal_count) * 4)?) as *const u32,
        index_count,
    );
    assert_ne!(mesh, 0);
    let material = unitas_runtime_render_material_create(handle);
    assert_ne!(material, 0);
    assert_eq!(
        unitas_runtime_render_material_set_color(handle, material, 1.0, 0.0, 0.0, 1.0),
        0
    );
    let first = unitas_runtime_render_renderer_create(handle, 201, mesh, material);
    let second = unitas_runtime_render_renderer_create(handle, 202, mesh, material);
    assert_ne!(first, 0);
    assert_ne!(second, 0);
    assert_eq!(
        unitas_runtime_render_renderer_set_property_block_color(
            handle, first, 0.0, 1.0, 0.0, 1.0, 1
        ),
        0
    );
    assert_eq!(
        unitas_runtime_render_renderer_set_property_block_color(
            handle, second, 0.0, 0.0, 0.0, 0.0, 0
        ),
        0
    );
    assert_eq!(
        unitas_runtime_render_renderer_set_property_block_color(handle, 0, 0.0, 1.0, 0.0, 1.0, 1),
        -1
    );
    unitas_runtime_destroy(handle);
    Ok(())
}
