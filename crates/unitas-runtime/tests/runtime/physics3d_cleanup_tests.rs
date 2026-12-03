use std::error::Error;
use std::path::Path;

use unitas_runtime::{
    Runtime, test_write_path_buffer, unitas_runtime_body_get_constraints,
    unitas_runtime_body_get_interpolation, unitas_runtime_body_set_constraints,
    unitas_runtime_body_set_interpolation, unitas_runtime_destroy,
    unitas_runtime_load_cooked_scene_file, unitas_runtime_new, unitas_runtime_object_create_body,
    unitas_runtime_path_buffer, unitas_runtime_unload_scene,
};

const SCENE_PATH: &str = "tests/fixtures/scene_physics_collision.unity";
const BALL_NAME: &str = "Ball";
const CONSTRAINTS: u32 = 0b1010;
const INTERPOLATION: u32 = 2;

/// The entity id a cooked scene hands to its named object.
fn entity_id_for(path: &str, name: &str) -> Result<u64, Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(Path::new(path))?;
    let graph = match runtime.scene_graph() {
        Some(graph) => graph,
        None => return Err(String::from("no scene graph found").into()),
    };
    for id in graph.breadth_first_order() {
        if let Some(entity) = graph.entity(id)
            && entity.name == name
        {
            return Ok(id.as_u64());
        }
    }
    Err(String::from("entity not found").into())
}

fn write_path(handle: u64, text: &str) -> Result<(usize, u64), Box<dyn Error>> {
    let bytes = text.as_bytes();
    let address = unitas_runtime_path_buffer(handle, 256);
    if address == 0 {
        return Err(String::from("path buffer allocation failed").into());
    }
    test_write_path_buffer(handle, bytes)?;
    Ok((address, u64::try_from(bytes.len())?))
}

#[test]
fn physics3d_bindings_are_dropped_when_the_scene_bodies_are_destroyed() -> Result<(), Box<dyn Error>>
{
    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("runtime handle creation failed").into());
    }
    let (address, length) = write_path(handle, SCENE_PATH)?;
    assert_eq!(
        unitas_runtime_load_cooked_scene_file(handle, address, length),
        0
    );
    let ball = entity_id_for(SCENE_PATH, BALL_NAME)?;
    assert_eq!(
        unitas_runtime_body_set_constraints(handle, ball, CONSTRAINTS),
        0
    );
    assert_eq!(
        unitas_runtime_body_set_interpolation(handle, ball, INTERPOLATION),
        0
    );
    assert_eq!(
        unitas_runtime_body_get_constraints(handle, ball),
        CONSTRAINTS as i32
    );
    assert_eq!(
        unitas_runtime_body_get_interpolation(handle, ball),
        INTERPOLATION as i32
    );

    // Unloading the scene destroys its bodies.
    assert_eq!(unitas_runtime_unload_scene(handle, address, length), 0);
    // Reloading binds the same entity id to a fresh body.
    assert_eq!(
        unitas_runtime_load_cooked_scene_file(handle, address, length),
        0
    );
    assert_eq!(unitas_runtime_body_get_constraints(handle, ball), 0);
    assert_eq!(unitas_runtime_body_get_interpolation(handle, ball), 0);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn physics3d_bindings_are_dropped_when_a_body_is_replaced() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("runtime handle creation failed").into());
    }
    let (address, length) = write_path(handle, SCENE_PATH)?;
    assert_eq!(
        unitas_runtime_load_cooked_scene_file(handle, address, length),
        0
    );
    let ball = entity_id_for(SCENE_PATH, BALL_NAME)?;
    assert_eq!(
        unitas_runtime_body_set_constraints(handle, ball, CONSTRAINTS),
        0
    );
    assert_eq!(
        unitas_runtime_body_set_interpolation(handle, ball, INTERPOLATION),
        0
    );

    // Creating a body for the entity destroys the body it had before.
    assert_eq!(
        unitas_runtime_object_create_body(handle, ball, 0, 0.5, 0.0, 0.0, 0.0, 0.0, 0),
        0
    );
    assert_eq!(unitas_runtime_body_get_constraints(handle, ball), 0);
    assert_eq!(unitas_runtime_body_get_interpolation(handle, ball), 0);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}
