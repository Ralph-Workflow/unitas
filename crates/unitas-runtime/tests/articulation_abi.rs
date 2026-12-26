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
const SETTLE_TICK_COUNT: usize = 10;
const CONFIGURED_TARGET: f64 = 0.5;
const TARGET_BAND_LOW: f64 = 0.45;
const TARGET_BAND_HIGH: f64 = 0.55;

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

fn tick(handle: u64, count: usize) {
    for _ in 0..count {
        assert_eq!(unitas_runtime_tick(handle, TICK_SECONDS), 0);
    }
}

fn create_articulation(handle: u64, entity: u64, params: &[f64]) -> Result<i32, Box<dyn Error>> {
    let buffer = write_params(handle, params)?;
    Ok(unitas_runtime_articulation_create(handle, entity, buffer))
}

fn configure(handle: u64, entity: u64, config: &[f64]) -> Result<i32, Box<dyn Error>> {
    let buffer = write_params(handle, config)?;
    Ok(unitas_runtime_articulation_configure(
        handle, entity, buffer,
    ))
}

fn assert_the_joint_stays_at_its_rest_coordinate(
    handle: u64,
    child: u64,
) -> Result<(), Box<dyn Error>> {
    tick(handle, SETTLE_TICK_COUNT);
    let state = read_state(handle, child)?;
    assert_eq!(state[2], 1.0);
    assert_eq!(
        state[0], 0.0,
        "the rejected configuration changed the joint drive: {}",
        state[0]
    );
    assert!(state[1].is_finite());
    Ok(())
}

fn assert_the_joint_reaches_the_configured_target(
    handle: u64,
    child: u64,
) -> Result<(), Box<dyn Error>> {
    let config = configure_params(CONFIGURED_TARGET);
    assert_eq!(configure(handle, child, &config)?, 0);
    tick(handle, TICK_COUNT);
    let state = read_state(handle, child)?;
    assert!(
        state[0] > TARGET_BAND_LOW && state[0] < TARGET_BAND_HIGH,
        "the joint did not reach the configured target: {}",
        state[0]
    );
    assert!(state[1].is_finite());
    Ok(())
}

#[test]
fn revolute_articulation_moves_toward_the_configured_target() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let parent = create_entity_at(handle, 0.0, 0.0, 0.0)?;
    let child = create_entity_at(handle, 1.0, 0.0, 0.0)?;

    let params = create_params(parent, 1.0, [0.0, 1.0, 0.0], 0.0);
    assert_eq!(create_articulation(handle, child, &params)?, 0);

    tick(handle, SETTLE_TICK_COUNT);
    let before = read_state(handle, child)?;
    assert_eq!(before[2], 1.0);
    assert_eq!(
        before[0], 0.0,
        "the revolute joint moved before it was configured: {}",
        before[0]
    );

    let config = configure_params(CONFIGURED_TARGET);
    assert_eq!(configure(handle, child, &config)?, 0);

    tick(handle, TICK_COUNT);
    let after = read_state(handle, child)?;
    assert_eq!(after[2], 1.0);
    assert!(
        after[0] > TARGET_BAND_LOW && after[0] < TARGET_BAND_HIGH,
        "the revolute joint did not reach the configured target: {}",
        after[0]
    );
    assert!(after[1].is_finite());

    assert_eq!(unitas_runtime_articulation_destroy(handle, child), 0);

    let buffer = state_buffer(handle)?;
    assert_eq!(unitas_runtime_articulation_state(handle, child, buffer), -4);
    assert_eq!(unitas_runtime_articulation_destroy(handle, child), -4);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn prismatic_articulation_advances_from_its_initial_coordinate() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let parent = create_entity_at(handle, 0.0, 0.0, 0.0)?;
    let child = create_entity_at(handle, 1.0, 0.0, 0.0)?;

    let params = create_params(parent, 2.0, [1.0, 0.0, 0.0], 0.0);
    assert_eq!(create_articulation(handle, child, &params)?, 0);

    tick(handle, SETTLE_TICK_COUNT);
    let before = read_state(handle, child)?;
    assert_eq!(before[2], 1.0);
    assert!(
        before[0] > 0.0 && before[0] < 0.9,
        "the prismatic joint left its initial coordinate of 1.0: {}",
        before[0]
    );

    let config = configure_params(CONFIGURED_TARGET);
    assert_eq!(configure(handle, child, &config)?, 0);

    tick(handle, TICK_COUNT);
    let after = read_state(handle, child)?;
    assert_eq!(after[2], 1.0);
    assert!(
        after[0] > TARGET_BAND_LOW && after[0] < TARGET_BAND_HIGH,
        "the prismatic joint did not reach the configured target: {}",
        after[0]
    );
    assert!(after[1].is_finite());

    assert_eq!(unitas_runtime_articulation_destroy(handle, child), 0);

    let buffer = state_buffer(handle)?;
    assert_eq!(unitas_runtime_articulation_state(handle, child, buffer), -4);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn configure_rejects_a_non_finite_configuration() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let parent = create_entity_at(handle, 0.0, 0.0, 0.0)?;
    let child = create_entity_at(handle, 1.0, 0.0, 0.0)?;

    let params = create_params(parent, 1.0, [0.0, 1.0, 0.0], 0.0);
    assert_eq!(create_articulation(handle, child, &params)?, 0);

    for slot in 0..5 {
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut config = configure_params(CONFIGURED_TARGET);
            config[slot] = invalid;
            assert_eq!(configure(handle, child, &config)?, -4);
            assert_the_joint_stays_at_its_rest_coordinate(handle, child)?;
        }
    }

    assert_the_joint_reaches_the_configured_target(handle, child)?;

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn configure_rejects_inverted_limits() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let parent = create_entity_at(handle, 0.0, 0.0, 0.0)?;
    let child = create_entity_at(handle, 1.0, 0.0, 0.0)?;

    let params = create_params(parent, 1.0, [0.0, 1.0, 0.0], 0.0);
    assert_eq!(create_articulation(handle, child, &params)?, 0);

    let config = [CONFIGURED_TARGET, 100.0, 10.0, 1.0, -1.0];
    assert_eq!(configure(handle, child, &config)?, -4);
    assert_the_joint_stays_at_its_rest_coordinate(handle, child)?;

    assert_the_joint_reaches_the_configured_target(handle, child)?;

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn configure_rejects_an_entity_without_an_articulation() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let entity = create_entity_at(handle, 0.0, 0.0, 0.0)?;

    let config = configure_params(CONFIGURED_TARGET);
    assert_eq!(configure(handle, entity, &config)?, -4);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn configure_rejects_a_zero_entity() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let config = configure_params(CONFIGURED_TARGET);
    let buffer = write_params(handle, &config)?;
    assert_eq!(unitas_runtime_articulation_configure(handle, 0, buffer), -2);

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
