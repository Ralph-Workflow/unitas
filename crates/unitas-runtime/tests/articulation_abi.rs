use std::error::Error;
use std::f64::consts::PI;

use unitas_runtime::{
    test_read_path_buffer, test_write_path_buffer, unitas_runtime_articulation_configure,
    unitas_runtime_articulation_create, unitas_runtime_articulation_destroy,
    unitas_runtime_articulation_state, unitas_runtime_destroy, unitas_runtime_new,
    unitas_runtime_object_create, unitas_runtime_object_create_body,
    unitas_runtime_object_set_transform, unitas_runtime_path_buffer, unitas_runtime_tick,
};

const ARTICULATION_STATE_COUNT: usize = 3;
const TICK_SECONDS: f64 = 0.02;
const TICK_COUNT: usize = 60;

fn create_entity_at(handle: u64, x: f64, y: f64, z: f64) -> Result<u64, Box<dyn Error>> {
    let entity = unitas_runtime_object_create(handle, 0, 0);
    assert_ne!(entity, 0);
    assert_eq!(
        unitas_runtime_object_set_transform(
            handle, entity, x, y, z, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0,
        ),
        0
    );
    assert_eq!(
        unitas_runtime_object_create_body(handle, entity, 0, 0.5, 0.0, 0.0, 0.0, 0.0, 0),
        0
    );
    Ok(entity)
}

fn write_params(handle: u64, values: &[f64]) -> Result<u64, Box<dyn Error>> {
    let buffer = u64::try_from(unitas_runtime_path_buffer(
        handle,
        (values.len() * 8) as u64,
    ))?;
    assert_ne!(buffer, 0);
    let mut bytes = Vec::with_capacity(values.len() * 8);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    test_write_path_buffer(handle, &bytes)?;
    Ok(buffer)
}

fn state_buffer(handle: u64) -> Result<u64, Box<dyn Error>> {
    let buffer = u64::try_from(unitas_runtime_path_buffer(
        handle,
        (ARTICULATION_STATE_COUNT * 8) as u64,
    ))?;
    assert_ne!(buffer, 0);
    Ok(buffer)
}

fn read_state(handle: u64, entity: u64) -> Result<[f64; 3], Box<dyn Error>> {
    let buffer = state_buffer(handle)?;
    assert_eq!(unitas_runtime_articulation_state(handle, entity, buffer), 0);
    let mut raw = [0u8; ARTICULATION_STATE_COUNT * 8];
    test_read_path_buffer(handle, &mut raw)?;
    let mut values = [0.0f64; ARTICULATION_STATE_COUNT];
    for (index, value) in values.iter_mut().enumerate() {
        let start = index * 8;
        let bytes: [u8; 8] = raw[start..start + 8]
            .try_into()
            .map_err(|_| "the state buffer holds fewer than three values")?;
        *value = f64::from_le_bytes(bytes);
    }
    Ok(values)
}

fn create_params(parent: u64, kind: f64, axis: [f64; 3], target: f64) -> [f64; 13] {
    [
        parent as f64,
        kind,
        0.0,
        0.0,
        0.0,
        axis[0],
        axis[1],
        axis[2],
        -PI,
        PI,
        target,
        100.0,
        10.0,
    ]
}

fn configure_params(target: f64) -> [f64; 5] {
    [target, 100.0, 10.0, -PI, PI]
}

#[test]
fn revolute_articulation_is_created_configured_stepped_and_destroyed() -> Result<(), Box<dyn Error>>
{
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let parent = create_entity_at(handle, 0.0, 0.0, 0.0)?;
    let child = create_entity_at(handle, 1.0, 0.0, 0.0)?;

    let params = create_params(parent, 1.0, [0.0, 1.0, 0.0], 0.5);
    let buffer = write_params(handle, &params)?;
    assert_eq!(unitas_runtime_articulation_create(handle, child, buffer), 0);

    let config = configure_params(0.5);
    let buffer = write_params(handle, &config)?;
    assert_eq!(
        unitas_runtime_articulation_configure(handle, child, buffer),
        0
    );

    let initial = read_state(handle, child)?;
    assert_eq!(initial[2], 1.0);
    assert_eq!(initial[0], 0.0);

    for _ in 0..TICK_COUNT {
        assert_eq!(unitas_runtime_tick(handle, TICK_SECONDS), 0);
    }

    let state = read_state(handle, child)?;
    assert_eq!(state[2], 1.0);
    assert!(
        state[0] > 0.01,
        "the revolute joint value did not advance: {}",
        state[0]
    );
    assert!(state[1].is_finite());

    assert_eq!(unitas_runtime_articulation_destroy(handle, child), 0);

    let buffer = state_buffer(handle)?;
    assert_eq!(unitas_runtime_articulation_state(handle, child, buffer), -4);
    assert_eq!(unitas_runtime_articulation_destroy(handle, child), -4);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn prismatic_articulation_is_created_and_destroyed() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let parent = create_entity_at(handle, 0.0, 0.0, 0.0)?;
    let child = create_entity_at(handle, 1.0, 0.0, 0.0)?;

    let params = create_params(parent, 2.0, [1.0, 0.0, 0.0], 0.5);
    let buffer = write_params(handle, &params)?;
    assert_eq!(unitas_runtime_articulation_create(handle, child, buffer), 0);

    let config = configure_params(0.5);
    let buffer = write_params(handle, &config)?;
    assert_eq!(
        unitas_runtime_articulation_configure(handle, child, buffer),
        0
    );

    let state = read_state(handle, child)?;
    assert_eq!(state[2], 1.0);

    for _ in 0..TICK_COUNT {
        assert_eq!(unitas_runtime_tick(handle, TICK_SECONDS), 0);
    }

    let state = read_state(handle, child)?;
    assert_eq!(state[2], 1.0);
    assert!(
        state[0] > 0.01,
        "the prismatic joint value did not advance: {}",
        state[0]
    );
    assert!(state[1].is_finite());

    assert_eq!(unitas_runtime_articulation_destroy(handle, child), 0);

    let buffer = state_buffer(handle)?;
    assert_eq!(unitas_runtime_articulation_state(handle, child, buffer), -4);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn create_rejects_a_missing_parent_entity() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let child = create_entity_at(handle, 1.0, 0.0, 0.0)?;

    let params = create_params(0, 1.0, [0.0, 1.0, 0.0], 0.5);
    let buffer = write_params(handle, &params)?;
    assert_eq!(
        unitas_runtime_articulation_create(handle, child, buffer),
        -4
    );

    let buffer = state_buffer(handle)?;
    assert_eq!(unitas_runtime_articulation_state(handle, child, buffer), -4);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn destroy_rejects_a_zero_entity() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    assert_eq!(unitas_runtime_articulation_destroy(handle, 0), -2);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn destroy_rejects_an_entity_without_an_articulation() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let entity = create_entity_at(handle, 0.0, 0.0, 0.0)?;

    assert_eq!(unitas_runtime_articulation_destroy(handle, entity), -4);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn destroy_rejects_an_invalid_runtime_handle() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let entity = create_entity_at(handle, 0.0, 0.0, 0.0)?;

    assert_eq!(unitas_runtime_articulation_destroy(0, entity), -1);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn create_rejects_a_fixed_joint_kind() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let parent = create_entity_at(handle, 0.0, 0.0, 0.0)?;
    let child = create_entity_at(handle, 1.0, 0.0, 0.0)?;

    let params = create_params(parent, 0.0, [0.0, 1.0, 0.0], 0.5);
    let buffer = write_params(handle, &params)?;
    assert_eq!(
        unitas_runtime_articulation_create(handle, child, buffer),
        -4
    );

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}
