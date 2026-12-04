use std::error::Error;
use std::path::{Path, PathBuf};

use unitas_runtime::{
    Runtime, test_read_path_buffer, test_read_wheel_configuration, test_read_wheel_desc,
    test_write_path_buffer, unitas_runtime_body_position, unitas_runtime_body_rotation,
    unitas_runtime_destroy, unitas_runtime_load_cooked_scene_file, unitas_runtime_new,
    unitas_runtime_path_buffer, unitas_runtime_tick, unitas_runtime_wheel_append_at,
    unitas_runtime_wheel_configure_at, unitas_runtime_wheel_count, unitas_runtime_wheel_create,
    unitas_runtime_wheel_desc_at, unitas_runtime_wheel_pose_at, unitas_runtime_wheel_state_at,
};

const VEHICLE_NAME: &str = "Vehicle";
const GROUND_NAME: &str = "Ground";
const TICK_DELTA: f64 = 0.02;
const TICK_COUNT: usize = 4;
const VEHICLE_BODY_Y: f64 = 0.9;
const WHEEL_LOCAL_Y: f64 = -0.35;
const WHEEL_LOCAL_Z: f64 = 0.75;
const WHEEL_RADIUS: f64 = 0.35;
const SUSPENSION_DISTANCE: f64 = 0.3;
const GROUND_TOP: f64 = 0.0;
const EXPECTED_COMPRESSION: f64 =
    SUSPENSION_DISTANCE - (VEHICLE_BODY_Y + WHEEL_LOCAL_Y - WHEEL_RADIUS);
const EXPECTED_WHEEL_Y: f64 =
    VEHICLE_BODY_Y + WHEEL_LOCAL_Y - (SUSPENSION_DISTANCE - EXPECTED_COMPRESSION);
const STEER_DEGREES: f64 = 30.0;
const MOTOR_TORQUE: f64 = 120.0;
const BRAKE_TORQUE: f64 = 40.0;
const WHEEL_COUNT: usize = 2;
const STATE_VALUES: usize = 17;
const POSE_VALUES: usize = 7;
const COUNT_VALUES: usize = 1;
const PARAM_VALUES: usize = 23;
const CONFIG_VALUES: usize = 19;
const DESC_VALUES: usize = 19;
const CREATED_ENTITY: u64 = 42;
const UNKNOWN_ENTITY: u64 = 4242;
const TOLERANCE: f64 = 1e-6;
const CONTACT_TOLERANCE: f64 = 1e-2;
const VEHICLE_MASS: f64 = 100.0;
const WHEEL_MASS: f64 = 20.0;

const WHEEL_SCENE: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Component:
  - component: {fileID: 101}
  - component: {fileID: 102}
  m_Layer: 0
  m_Name: Ground
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: -0.5, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!65 &102
BoxCollider:
  m_GameObject: {fileID: 100}
  m_Size: {x: 20, y: 1, z: 20}
  m_Center: {x: 0, y: 0, z: 0}
--- !u!1 &200
GameObject:
  m_Component:
  - component: {fileID: 201}
  - component: {fileID: 202}
  - component: {fileID: 203}
  m_Layer: 0
  m_Name: Vehicle
--- !u!4 &201
Transform:
  m_GameObject: {fileID: 200}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0.9, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children:
  - {fileID: 301}
  - {fileID: 401}
  m_Father: {fileID: 0}
--- !u!54 &202
Rigidbody:
  m_GameObject: {fileID: 200}
  m_Mass: 100
  m_UseGravity: 1
  m_IsKinematic: 1
--- !u!65 &203
BoxCollider:
  m_GameObject: {fileID: 200}
  m_Size: {x: 0.4, y: 0.4, z: 0.4}
  m_Center: {x: 0, y: 0, z: 0}
--- !u!1 &300
GameObject:
  m_Component:
  - component: {fileID: 301}
  - component: {fileID: 302}
  m_Layer: 0
  m_Name: WheelFront
--- !u!4 &301
Transform:
  m_GameObject: {fileID: 300}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: -0.35, z: 0.75}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 201}
--- !u!140 &302
WheelCollider:
  m_GameObject: {fileID: 300}
  m_Mass: 20
  m_Radius: 0.35
  m_Damping: 0.25
  m_SuspensionDistance: 0.3
  m_SuspensionSpring: {m_Spring: 35000, m_Damper: 4500, m_TargetPosition: 0.5}
  m_ForwardFriction: {m_ExtremumSlip: 0.4, m_ExtremumValue: 1, m_AsymptoteSlip: 0.8, m_AsymptoteValue: 0.5, m_Stiffness: 1}
  m_SidewaysFriction: {m_ExtremumSlip: 0.4, m_ExtremumValue: 1, m_AsymptoteSlip: 0.8, m_AsymptoteValue: 0.5, m_Stiffness: 1}
  m_MotorTorque: 0
  m_BrakeTorque: 0
  m_SteerAngle: 0
  m_Center: {x: 0, y: 0, z: 0}
--- !u!1 &400
GameObject:
  m_Component:
  - component: {fileID: 401}
  - component: {fileID: 402}
  m_Layer: 0
  m_Name: WheelRear
--- !u!4 &401
Transform:
  m_GameObject: {fileID: 400}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: -0.35, z: -0.75}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 201}
--- !u!140 &402
WheelCollider:
  m_GameObject: {fileID: 400}
  m_Mass: 20
  m_Radius: 0.35
  m_Damping: 0.25
  m_SuspensionDistance: 0.3
  m_SuspensionSpring: {m_Spring: 35000, m_Damper: 4500, m_TargetPosition: 0.5}
  m_ForwardFriction: {m_ExtremumSlip: 0.4, m_ExtremumValue: 1, m_AsymptoteSlip: 0.8, m_AsymptoteValue: 0.5, m_Stiffness: 1}
  m_SidewaysFriction: {m_ExtremumSlip: 0.4, m_ExtremumValue: 1, m_AsymptoteSlip: 0.8, m_AsymptoteValue: 0.5, m_Stiffness: 1}
  m_MotorTorque: 0
  m_BrakeTorque: 0
  m_SteerAngle: 0
  m_Center: {x: 0, y: 0, z: 0}
";

fn scene_path(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let path = std::env::temp_dir().join(format!(
        "unitas_wheel_abi_{name}_{}.unity",
        std::process::id()
    ));
    std::fs::write(&path, WHEEL_SCENE)?;
    Ok(path)
}

fn entity_id_for(path: &Path, name: &str) -> Result<u64, Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(path)?;
    let graph = runtime
        .scene_graph()
        .ok_or("the cooked scene has no scene graph")?;
    for id in graph.breadth_first_order() {
        if let Some(entity) = graph.entity(id)
            && entity.name == name
        {
            return Ok(id.as_u64());
        }
    }
    Err(format!("no entity named {name}").into())
}

fn path_address(handle: u64, bytes: usize) -> Result<usize, Box<dyn Error>> {
    let address = unitas_runtime_path_buffer(handle, bytes as u64);
    if address == 0 {
        return Err(String::from("the path buffer allocation failed").into());
    }
    Ok(address)
}

fn wheel_address(handle: u64, bytes: usize) -> Result<u64, Box<dyn Error>> {
    Ok(u64::try_from(path_address(handle, bytes)?)?)
}

fn write_values(handle: u64, values: &[f64]) -> Result<(), Box<dyn Error>> {
    let bytes: Vec<u8> = values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    test_write_path_buffer(handle, &bytes)?;
    Ok(())
}

fn read_values(handle: u64, count: usize) -> Result<Vec<f64>, Box<dyn Error>> {
    let mut bytes = vec![0u8; count * 8];
    test_read_path_buffer(handle, &mut bytes)?;
    let mut values = Vec::with_capacity(count);
    for chunk in bytes.chunks_exact(8) {
        values.push(f64::from_le_bytes(chunk.try_into()?));
    }
    Ok(values)
}

fn load_scene(handle: u64, path: &Path) -> Result<(), Box<dyn Error>> {
    let text = path.to_string_lossy().into_owned();
    let address = path_address(handle, text.len() + 1)?;
    test_write_path_buffer(handle, text.as_bytes())?;
    let code = unitas_runtime_load_cooked_scene_file(handle, address, u64::try_from(text.len())?);
    if code != 0 {
        return Err(format!("the scene load failed with {code}").into());
    }
    Ok(())
}

fn tick(handle: u64) -> Result<(), Box<dyn Error>> {
    if unitas_runtime_tick(handle, TICK_DELTA) != 0 {
        return Err(String::from("the runtime tick failed").into());
    }
    Ok(())
}

fn body_transform(handle: u64, entity: u64) -> Result<([f64; 3], [f64; 4]), Box<dyn Error>> {
    let address = path_address(handle, 32)?;
    if unitas_runtime_body_position(handle, entity, address) != 0 {
        return Err(String::from("the body position read failed").into());
    }
    let position = read_values(handle, 3)?;
    if unitas_runtime_body_rotation(handle, entity, u64::try_from(address)?) != 0 {
        return Err(String::from("the body rotation read failed").into());
    }
    let rotation = read_values(handle, 4)?;
    Ok((
        [position[0], position[1], position[2]],
        [rotation[0], rotation[1], rotation[2], rotation[3]],
    ))
}

fn wheel_state(handle: u64, entity: u64, index: usize) -> Result<(i32, Vec<f64>), Box<dyn Error>> {
    let address = wheel_address(handle, STATE_VALUES * 8)?;
    let code = unitas_runtime_wheel_state_at(handle, entity, index, address);
    let values = if code == 0 {
        read_values(handle, STATE_VALUES)?
    } else {
        Vec::new()
    };
    Ok((code, values))
}

fn wheel_pose(handle: u64, entity: u64, index: usize) -> Result<(i32, Vec<f64>), Box<dyn Error>> {
    let address = wheel_address(handle, POSE_VALUES * 8)?;
    let code = unitas_runtime_wheel_pose_at(handle, entity, index, address);
    let values = if code == 0 {
        read_values(handle, POSE_VALUES)?
    } else {
        Vec::new()
    };
    Ok((code, values))
}

fn wheel_count(handle: u64, entity: u64) -> Result<(i32, Vec<f64>), Box<dyn Error>> {
    let address = wheel_address(handle, COUNT_VALUES * 8)?;
    let code = unitas_runtime_wheel_count(handle, entity, address);
    let values = if code == 0 {
        read_values(handle, COUNT_VALUES)?
    } else {
        Vec::new()
    };
    Ok((code, values))
}

fn wheel_create(handle: u64, entity: u64, params: &[f64]) -> Result<i32, Box<dyn Error>> {
    let address = wheel_address(handle, PARAM_VALUES * 8)?;
    write_values(handle, params)?;
    Ok(unitas_runtime_wheel_create(handle, entity, address))
}

fn wheel_configure(
    handle: u64,
    entity: u64,
    index: usize,
    config: &[f64],
) -> Result<i32, Box<dyn Error>> {
    let address = wheel_address(handle, CONFIG_VALUES * 8)?;
    write_values(handle, config)?;
    Ok(unitas_runtime_wheel_configure_at(
        handle, entity, index, address,
    ))
}

fn wheel_append(handle: u64, entity: u64, params: &[f64]) -> Result<i32, Box<dyn Error>> {
    let address = wheel_address(handle, PARAM_VALUES * 8)?;
    write_values(handle, params)?;
    Ok(unitas_runtime_wheel_append_at(handle, entity, address))
}

fn wheel_desc(handle: u64, entity: u64, index: usize) -> Result<(i32, Vec<f64>), Box<dyn Error>> {
    let address = wheel_address(handle, DESC_VALUES * 8)?;
    let code = unitas_runtime_wheel_desc_at(handle, entity, index, address);
    let values = if code == 0 {
        read_values(handle, DESC_VALUES)?
    } else {
        Vec::new()
    };
    Ok((code, values))
}

/// The description of the wheel of the cooked scene with the three controls
/// the caller names. The description carries the friction curves of the wheel
/// after the steer angle: the forward curve first, the sideways curve second.
fn wheel_config(motor: f64, brake: f64, steer: f64) -> [f64; CONFIG_VALUES] {
    [
        WHEEL_RADIUS,
        WHEEL_MASS,
        SUSPENSION_DISTANCE,
        35_000.0,
        4_500.0,
        0.5,
        motor,
        brake,
        steer,
        0.4,
        1.0,
        0.8,
        0.5,
        1.0,
        0.6,
        0.8,
        0.9,
        0.4,
        2.0,
    ]
}

/// The description of the wheel, the mass of the vehicle and the place of the
/// wheel, in the order the parameter buffer carries them.
const WHEEL_PARAMS: [f64; PARAM_VALUES] = [
    WHEEL_RADIUS,
    WHEEL_MASS,
    SUSPENSION_DISTANCE,
    35_000.0,
    4_500.0,
    0.5,
    0.0,
    0.0,
    0.0,
    0.4,
    1.0,
    0.8,
    0.5,
    1.0,
    0.6,
    0.8,
    0.9,
    0.4,
    2.0,
    VEHICLE_MASS,
    0.0,
    -0.35,
    0.75,
];

fn add(first: [f64; 3], second: [f64; 3]) -> [f64; 3] {
    [
        first[0] + second[0],
        first[1] + second[1],
        first[2] + second[2],
    ]
}

fn subtract(first: [f64; 3], second: [f64; 3]) -> [f64; 3] {
    [
        first[0] - second[0],
        first[1] - second[1],
        first[2] - second[2],
    ]
}

fn scale(vector: [f64; 3], factor: f64) -> [f64; 3] {
    [vector[0] * factor, vector[1] * factor, vector[2] * factor]
}

fn dot(first: [f64; 3], second: [f64; 3]) -> f64 {
    first[0] * second[0] + first[1] * second[1] + first[2] * second[2]
}

fn cross(first: [f64; 3], second: [f64; 3]) -> [f64; 3] {
    [
        first[1] * second[2] - first[2] * second[1],
        first[2] * second[0] - first[0] * second[2],
        first[0] * second[1] - first[1] * second[0],
    ]
}

fn normalize(vector: [f64; 3]) -> [f64; 3] {
    let length = dot(vector, vector).sqrt();
    if length <= 0.0 {
        return vector;
    }
    scale(vector, 1.0 / length)
}

fn multiply_rotation(first: [f64; 4], second: [f64; 4]) -> [f64; 4] {
    [
        first[3] * second[0] + first[0] * second[3] + first[1] * second[2] - first[2] * second[1],
        first[3] * second[1] - first[0] * second[2] + first[1] * second[3] + first[2] * second[0],
        first[3] * second[2] + first[0] * second[1] - first[1] * second[0] + first[2] * second[3],
        first[3] * second[3] - first[0] * second[0] - first[1] * second[1] - first[2] * second[2],
    ]
}

fn rotate_vector(rotation: [f64; 4], vector: [f64; 3]) -> [f64; 3] {
    let rotated = multiply_rotation(
        multiply_rotation(rotation, [vector[0], vector[1], vector[2], 0.0]),
        [-rotation[0], -rotation[1], -rotation[2], rotation[3]],
    );
    [rotated[0], rotated[1], rotated[2]]
}

fn steer_rotation(steer_degrees: f64) -> [f64; 4] {
    let half = steer_degrees.to_radians() * 0.5;
    [0.0, half.sin(), 0.0, half.cos()]
}

fn expected_wheel_position(
    body_position: [f64; 3],
    body_rotation: [f64; 4],
    local_position: [f64; 3],
    compression: f64,
) -> [f64; 3] {
    let attachment = add(body_position, rotate_vector(body_rotation, local_position));
    let down = rotate_vector(body_rotation, [0.0, -1.0, 0.0]);
    let extension = (SUSPENSION_DISTANCE - compression).max(0.0);
    add(attachment, scale(down, extension))
}

fn assert_close(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= TOLERANCE,
        "{label}: expected {expected}, got {actual}"
    );
}

fn assert_contact_close(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= CONTACT_TOLERANCE,
        "{label}: expected {expected}, got {actual}"
    );
}

fn assert_contact_vector_close(actual: [f64; 3], expected: [f64; 3], label: &str) {
    for index in 0..3 {
        assert_contact_close(actual[index], expected[index], label);
    }
}

fn assert_vector_close(actual: [f64; 3], expected: [f64; 3], label: &str) {
    for index in 0..3 {
        assert_close(actual[index], expected[index], label);
    }
}

fn assert_rotation_close(actual: [f64; 4], expected: [f64; 4], label: &str) {
    for index in 0..4 {
        assert_close(actual[index], expected[index], label);
    }
}

fn loaded_vehicle(name: &str) -> Result<(u64, u64, PathBuf), Box<dyn Error>> {
    let path = scene_path(name)?;
    let vehicle = entity_id_for(&path, VEHICLE_NAME)?;
    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("the runtime handle creation failed").into());
    }
    load_scene(handle, &path)?;
    for _ in 0..TICK_COUNT {
        tick(handle)?;
    }
    Ok((handle, vehicle, path))
}

#[test]
fn wheel_state_at_reports_the_grounded_wheel_and_its_pose() -> Result<(), Box<dyn Error>> {
    let (handle, vehicle, path) = loaded_vehicle("grounded")?;
    let (body_position, body_rotation) = body_transform(handle, vehicle)?;
    assert_close(body_position[1], VEHICLE_BODY_Y, "the vehicle body height");
    let (code, state) = wheel_state(handle, vehicle, 0)?;
    assert_eq!(code, 0, "the wheel state call failed");
    assert_eq!(state[0], 1.0, "the wheel is not grounded");
    assert_contact_close(state[1], EXPECTED_COMPRESSION, "the wheel compression");
    assert_close(state[2], 0.0, "the wheel rpm");
    assert_close(state[3], 0.0, "the forward slip");
    assert_close(state[4], 0.0, "the sideways slip");
    assert_contact_close(state[5], body_position[0], "the hit point x");
    assert_contact_close(state[6], GROUND_TOP, "the hit point y");
    assert_contact_close(
        (state[7] - body_position[2]).abs(),
        WHEEL_LOCAL_Z,
        "the hit point z",
    );
    let normal = [state[8], state[9], state[10]];
    assert_contact_vector_close(normal, [0.0, 1.0, 0.0], "the hit normal");
    let forward = [state[11], state[12], state[13]];
    assert_contact_vector_close(forward, [0.0, 0.0, 1.0], "the forward direction");
    let sideways = [state[14], state[15], state[16]];
    assert_contact_vector_close(
        sideways,
        normalize(cross(normal, forward)),
        "the sideways direction",
    );
    let (pose_code, pose) = wheel_pose(handle, vehicle, 0)?;
    assert_eq!(pose_code, 0, "the wheel pose call failed");
    let side = if state[7] >= body_position[2] {
        1.0
    } else {
        -1.0
    };
    let local_position = [0.0, WHEEL_LOCAL_Y, side * WHEEL_LOCAL_Z];
    let expected = expected_wheel_position(body_position, body_rotation, local_position, state[1]);
    assert_vector_close([pose[0], pose[1], pose[2]], expected, "the wheel position");
    assert_contact_close(pose[1], EXPECTED_WHEEL_Y, "the wheel height");
    assert_rotation_close(
        [pose[3], pose[4], pose[5], pose[6]],
        body_rotation,
        "the wheel rotation",
    );
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_configure_at_reaches_only_the_indexed_wheel() -> Result<(), Box<dyn Error>> {
    let (handle, vehicle, path) = loaded_vehicle("configure")?;
    let (_, body_rotation) = body_transform(handle, vehicle)?;
    assert_eq!(
        wheel_configure(handle, vehicle, 0, &wheel_config(0.0, 0.0, STEER_DEGREES))?,
        0,
        "the wheel configuration failed"
    );
    tick(handle)?;
    let (steered_code, steered) = wheel_state(handle, vehicle, 0)?;
    assert_eq!(steered_code, 0, "the wheel state call failed");
    let (other_code, other) = wheel_state(handle, vehicle, 1)?;
    assert_eq!(other_code, 0, "the wheel state call failed");
    let radians = STEER_DEGREES.to_radians();
    assert_contact_vector_close(
        [steered[11], steered[12], steered[13]],
        normalize(subtract(
            rotate_vector(body_rotation, [radians.sin(), 0.0, radians.cos()]),
            scale(
                [steered[8], steered[9], steered[10]],
                dot(
                    rotate_vector(body_rotation, [radians.sin(), 0.0, radians.cos()]),
                    [steered[8], steered[9], steered[10]],
                ),
            ),
        )),
        "the steered forward direction",
    );
    assert_contact_vector_close(
        [other[11], other[12], other[13]],
        rotate_vector(body_rotation, [0.0, 0.0, 1.0]),
        "the unconfigured forward direction",
    );
    let (steered_pose_code, steered_pose) = wheel_pose(handle, vehicle, 0)?;
    assert_eq!(steered_pose_code, 0, "the wheel pose call failed");
    let (other_pose_code, other_pose) = wheel_pose(handle, vehicle, 1)?;
    assert_eq!(other_pose_code, 0, "the wheel pose call failed");
    assert_rotation_close(
        [
            steered_pose[3],
            steered_pose[4],
            steered_pose[5],
            steered_pose[6],
        ],
        multiply_rotation(body_rotation, steer_rotation(STEER_DEGREES)),
        "the steered wheel rotation",
    );
    assert_rotation_close(
        [other_pose[3], other_pose[4], other_pose[5], other_pose[6]],
        body_rotation,
        "the unconfigured wheel rotation",
    );
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_configure_at_releases_the_control_of_the_indexed_wheel() -> Result<(), Box<dyn Error>> {
    let (handle, vehicle, path) = loaded_vehicle("release")?;
    assert_eq!(
        wheel_configure(
            handle,
            vehicle,
            0,
            &wheel_config(MOTOR_TORQUE, BRAKE_TORQUE, STEER_DEGREES)
        )?,
        0,
        "the wheel configuration failed"
    );
    assert_eq!(
        test_read_wheel_desc(handle, vehicle, 0)?,
        [MOTOR_TORQUE, BRAKE_TORQUE, STEER_DEGREES],
        "the wheel did not take the configured control"
    );
    assert_eq!(
        test_read_wheel_desc(handle, vehicle, 1)?,
        [0.0, 0.0, 0.0],
        "the configuration reached the other wheel"
    );
    assert_eq!(
        wheel_configure(handle, vehicle, 0, &wheel_config(0.0, 0.0, 0.0))?,
        0,
        "the wheel release failed"
    );
    assert_eq!(
        test_read_wheel_desc(handle, vehicle, 0)?,
        [0.0, 0.0, 0.0],
        "the wheel kept the control of the previous configuration"
    );
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_configure_at_clears_each_control_on_its_own() -> Result<(), Box<dyn Error>> {
    let (handle, vehicle, path) = loaded_vehicle("clear")?;
    let configured = wheel_config(MOTOR_TORQUE, BRAKE_TORQUE, STEER_DEGREES);
    assert_eq!(
        wheel_configure(handle, vehicle, 0, &configured)?,
        0,
        "the wheel configuration failed"
    );
    assert_eq!(
        wheel_configure(
            handle,
            vehicle,
            0,
            &wheel_config(0.0, BRAKE_TORQUE, STEER_DEGREES)
        )?,
        0,
        "the wheel configuration failed"
    );
    assert_eq!(
        test_read_wheel_desc(handle, vehicle, 0)?,
        [0.0, BRAKE_TORQUE, STEER_DEGREES],
        "the motor torque was not cleared"
    );
    assert_eq!(
        wheel_configure(handle, vehicle, 0, &configured)?,
        0,
        "the wheel configuration failed"
    );
    assert_eq!(
        wheel_configure(
            handle,
            vehicle,
            0,
            &wheel_config(MOTOR_TORQUE, 0.0, STEER_DEGREES)
        )?,
        0,
        "the wheel configuration failed"
    );
    assert_eq!(
        test_read_wheel_desc(handle, vehicle, 0)?,
        [MOTOR_TORQUE, 0.0, STEER_DEGREES],
        "the brake torque was not cleared"
    );
    assert_eq!(
        wheel_configure(handle, vehicle, 0, &configured)?,
        0,
        "the wheel configuration failed"
    );
    assert_eq!(
        wheel_configure(
            handle,
            vehicle,
            0,
            &wheel_config(MOTOR_TORQUE, BRAKE_TORQUE, 0.0)
        )?,
        0,
        "the wheel configuration failed"
    );
    assert_eq!(
        test_read_wheel_desc(handle, vehicle, 0)?,
        [MOTOR_TORQUE, BRAKE_TORQUE, 0.0],
        "the steer angle was not cleared"
    );
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_count_reports_the_wheel_count_of_every_vehicle() -> Result<(), Box<dyn Error>> {
    let (handle, vehicle, path) = loaded_vehicle("count")?;
    let (code, count) = wheel_count(handle, vehicle)?;
    assert_eq!(code, 0, "the wheel count call failed");
    assert_eq!(count[0], WHEEL_COUNT as f64, "the wheel count is wrong");
    assert_eq!(
        wheel_create(handle, CREATED_ENTITY, &WHEEL_PARAMS)?,
        0,
        "the wheel creation failed"
    );
    let (created_code, created_count) = wheel_count(handle, CREATED_ENTITY)?;
    assert_eq!(created_code, 0, "the wheel count call failed");
    assert_eq!(created_count[0], 1.0, "the created vehicle has one wheel");
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_append_at_grows_the_vehicle_of_the_entity() -> Result<(), Box<dyn Error>> {
    let (handle, vehicle, path) = loaded_vehicle("append")?;
    let (code, count) = wheel_count(handle, vehicle)?;
    assert_eq!(code, 0, "the wheel count call failed");
    assert_eq!(count[0], WHEEL_COUNT as f64, "the wheel count is wrong");
    assert_eq!(
        wheel_append(handle, vehicle, &WHEEL_PARAMS)?,
        0,
        "the wheel append failed"
    );
    let (appended_code, appended_count) = wheel_count(handle, vehicle)?;
    assert_eq!(appended_code, 0, "the wheel count call failed");
    assert_eq!(
        appended_count[0],
        (WHEEL_COUNT + 1) as f64,
        "the appended wheel did not grow the vehicle"
    );
    tick(handle)?;
    let (state_code, state) = wheel_state(handle, vehicle, WHEEL_COUNT)?;
    assert_eq!(state_code, 0, "the appended wheel state call failed");
    assert_eq!(state[0], 1.0, "the appended wheel is not grounded");
    let (pose_code, pose) = wheel_pose(handle, vehicle, WHEEL_COUNT)?;
    assert_eq!(pose_code, 0, "the appended wheel pose call failed");
    assert_contact_close(pose[1], EXPECTED_WHEEL_Y, "the appended wheel height");
    let (kept_code, kept) = wheel_state(handle, vehicle, 0)?;
    assert_eq!(kept_code, 0, "the kept wheel state call failed");
    assert_eq!(kept[0], 1.0, "the kept wheel lost its ground contact");
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_append_at_creates_the_vehicle_of_an_entity_without_one() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("the runtime handle creation failed").into());
    }
    assert_eq!(
        wheel_append(handle, CREATED_ENTITY, &WHEEL_PARAMS)?,
        0,
        "the wheel append failed"
    );
    let (code, count) = wheel_count(handle, CREATED_ENTITY)?;
    assert_eq!(code, 0, "the wheel count call failed");
    assert_eq!(count[0], 1.0, "the appended vehicle has one wheel");
    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn wheel_append_at_rejects_an_invalid_entity_buffer_and_description() -> Result<(), Box<dyn Error>>
{
    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("the runtime handle creation failed").into());
    }
    let address = wheel_address(handle, PARAM_VALUES * 8)?;
    write_values(handle, &WHEEL_PARAMS)?;
    assert_eq!(
        unitas_runtime_wheel_append_at(handle, 0, address),
        -2,
        "the append call accepted an entity of zero"
    );
    assert_eq!(
        unitas_runtime_wheel_append_at(handle, CREATED_ENTITY, address + 8),
        -2,
        "the foreign append buffer was accepted"
    );
    let invalid = [
        0.0, 20.0, 0.3, 35_000.0, 4_500.0, 0.5, 0.0, 0.0, 0.0, 100.0, 0.0, -0.35, 0.75,
    ];
    assert_eq!(
        wheel_append(handle, CREATED_ENTITY, &invalid)?,
        -4,
        "the invalid wheel description was accepted"
    );
    let (code, _) = wheel_count(handle, CREATED_ENTITY)?;
    assert_eq!(code, -4, "the rejected append created a vehicle");
    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn wheel_state_at_reports_zero_hit_fields_for_an_airborne_wheel() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("the runtime handle creation failed").into());
    }
    assert_eq!(
        wheel_create(handle, CREATED_ENTITY, &WHEEL_PARAMS)?,
        0,
        "the wheel creation failed"
    );
    for _ in 0..TICK_COUNT {
        tick(handle)?;
    }
    let (code, state) = wheel_state(handle, CREATED_ENTITY, 0)?;
    assert_eq!(code, 0, "the wheel state call failed");
    assert_eq!(state[0], 0.0, "the airborne wheel reported ground contact");
    for value in &state {
        assert_close(*value, 0.0, "the airborne wheel state");
    }
    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn wheel_calls_reject_an_out_of_range_wheel_index() -> Result<(), Box<dyn Error>> {
    let (handle, vehicle, path) = loaded_vehicle("index")?;
    let (state_code, _) = wheel_state(handle, vehicle, WHEEL_COUNT)?;
    assert_eq!(state_code, -2, "the out of range state call was accepted");
    let (pose_code, _) = wheel_pose(handle, vehicle, WHEEL_COUNT)?;
    assert_eq!(pose_code, -2, "the out of range pose call was accepted");
    let configure_code = wheel_configure(
        handle,
        vehicle,
        WHEEL_COUNT,
        &wheel_config(120.0, 0.0, 15.0),
    )?;
    assert_eq!(
        configure_code, -2,
        "the out of range configuration call was accepted"
    );
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_calls_reject_a_buffer_that_is_not_the_path_buffer() -> Result<(), Box<dyn Error>> {
    let (handle, vehicle, path) = loaded_vehicle("buffer")?;
    let address = wheel_address(handle, STATE_VALUES * 8)?;
    let foreign = address + 8;
    assert_eq!(
        unitas_runtime_wheel_state_at(handle, vehicle, 0, foreign),
        -2,
        "the foreign state buffer was accepted"
    );
    assert_eq!(
        unitas_runtime_wheel_pose_at(handle, vehicle, 0, foreign),
        -2,
        "the foreign pose buffer was accepted"
    );
    assert_eq!(
        unitas_runtime_wheel_count(handle, vehicle, foreign),
        -2,
        "the foreign count buffer was accepted"
    );
    let desc_address = wheel_address(handle, DESC_VALUES * 8)?;
    assert_eq!(
        unitas_runtime_wheel_desc_at(handle, vehicle, 0, desc_address + 8),
        -2,
        "the foreign desc buffer was accepted"
    );
    let config_address = wheel_address(handle, CONFIG_VALUES * 8)?;
    write_values(handle, &wheel_config(120.0, 0.0, 15.0))?;
    assert_eq!(
        unitas_runtime_wheel_configure_at(handle, vehicle, 0, config_address + 8),
        -2,
        "the foreign configuration buffer was accepted"
    );
    let param_address = wheel_address(handle, PARAM_VALUES * 8)?;
    write_values(handle, &WHEEL_PARAMS)?;
    assert_eq!(
        unitas_runtime_wheel_create(handle, CREATED_ENTITY, param_address + 8),
        -2,
        "the foreign creation buffer was accepted"
    );
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_calls_report_an_entity_without_a_wheel_vehicle() -> Result<(), Box<dyn Error>> {
    let path = scene_path("no_vehicle")?;
    let ground = entity_id_for(&path, GROUND_NAME)?;
    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("the runtime handle creation failed").into());
    }
    load_scene(handle, &path)?;
    tick(handle)?;
    let (desc_code, _) = wheel_desc(handle, ground, 0)?;
    assert_eq!(
        desc_code, -4,
        "the desc call accepted an entity without a vehicle"
    );
    let (state_code, _) = wheel_state(handle, ground, 0)?;
    assert_eq!(
        state_code, -4,
        "the state call accepted an entity without a vehicle"
    );
    let (pose_code, _) = wheel_pose(handle, ground, 0)?;
    assert_eq!(
        pose_code, -4,
        "the pose call accepted an entity without a vehicle"
    );
    let (count_code, _) = wheel_count(handle, ground)?;
    assert_eq!(
        count_code, -4,
        "the count call accepted an entity without a vehicle"
    );
    let configure_code = wheel_configure(handle, ground, 0, &wheel_config(120.0, 0.0, 15.0))?;
    assert_eq!(
        configure_code, -4,
        "the configuration call accepted an entity without a vehicle"
    );
    let (unknown_code, _) = wheel_state(handle, UNKNOWN_ENTITY, 0)?;
    assert_eq!(
        unknown_code, -4,
        "the state call accepted an unknown entity"
    );
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_create_keeps_the_wheel_mass_apart_from_the_vehicle_mass() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("the runtime handle creation failed").into());
    }
    assert_eq!(
        wheel_create(handle, CREATED_ENTITY, &WHEEL_PARAMS)?,
        0,
        "the wheel creation failed"
    );
    let (desc, vehicle_mass) = test_read_wheel_configuration(handle, CREATED_ENTITY, 0)?;
    assert_close(desc[1], WHEEL_MASS, "the wheel desc mass");
    assert_close(vehicle_mass, VEHICLE_MASS, "the vehicle mass");
    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn wheel_append_at_keeps_the_vehicle_mass_of_the_vehicle_it_joins() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("the runtime handle creation failed").into());
    }
    assert_eq!(
        wheel_create(handle, CREATED_ENTITY, &WHEEL_PARAMS)?,
        0,
        "the wheel creation failed"
    );
    let mut params = WHEEL_PARAMS;
    params[19] = 999.0;
    params[1] = 5.0;
    assert_eq!(
        wheel_append(handle, CREATED_ENTITY, &params)?,
        0,
        "the wheel append failed"
    );
    let (desc, vehicle_mass) = test_read_wheel_configuration(handle, CREATED_ENTITY, 1)?;
    assert_close(desc[1], 5.0, "the appended wheel desc mass");
    assert_close(
        vehicle_mass,
        VEHICLE_MASS,
        "the vehicle mass of the joined vehicle",
    );
    let (first, _) = test_read_wheel_configuration(handle, CREATED_ENTITY, 0)?;
    assert_close(first[1], WHEEL_MASS, "the first wheel desc mass");
    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn wheel_desc_at_reports_the_description_of_the_wheel() -> Result<(), Box<dyn Error>> {
    let (handle, vehicle, path) = loaded_vehicle("desc")?;
    let (code, desc) = wheel_desc(handle, vehicle, 0)?;
    assert_eq!(code, 0, "the wheel desc call failed");
    assert_close(desc[0], WHEEL_RADIUS, "the wheel radius");
    assert_close(desc[1], WHEEL_MASS, "the wheel mass");
    assert_close(desc[2], SUSPENSION_DISTANCE, "the suspension distance");
    assert_close(desc[3], 35_000.0, "the wheel spring");
    assert_close(desc[4], 4_500.0, "the wheel damper");
    assert_close(desc[5], 0.5, "the wheel target position");
    assert_close(desc[6], 0.0, "the wheel motor torque");
    assert_close(desc[7], 0.0, "the wheel brake torque");
    assert_close(desc[8], 0.0, "the wheel steer angle");
    assert_close(desc[9], 0.4, "the forward extremum slip");
    assert_close(desc[10], 1.0, "the forward extremum value");
    assert_close(desc[11], 0.8, "the forward asymptote slip");
    assert_close(desc[12], 0.5, "the forward asymptote value");
    assert_close(desc[13], 1.0, "the forward stiffness");
    assert_close(desc[14], 0.4, "the sideways extremum slip");
    assert_close(desc[15], 1.0, "the sideways extremum value");
    assert_close(desc[16], 0.8, "the sideways asymptote slip");
    assert_close(desc[17], 0.5, "the sideways asymptote value");
    assert_close(desc[18], 1.0, "the sideways stiffness");
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_configure_at_carries_the_friction_curve_of_the_description() -> Result<(), Box<dyn Error>>
{
    let (handle, vehicle, path) = loaded_vehicle("friction_config")?;
    let configured = wheel_config(MOTOR_TORQUE, BRAKE_TORQUE, STEER_DEGREES);
    assert_eq!(
        wheel_configure(handle, vehicle, 0, &configured)?,
        0,
        "the wheel configuration failed"
    );
    let (desc, _) = test_read_wheel_configuration(handle, vehicle, 0)?;
    assert_close(desc[9], 0.4, "the forward extremum slip");
    assert_close(desc[10], 1.0, "the forward extremum value");
    assert_close(desc[11], 0.8, "the forward asymptote slip");
    assert_close(desc[12], 0.5, "the forward asymptote value");
    assert_close(desc[13], 1.0, "the forward stiffness");
    assert_close(desc[14], 0.6, "the sideways extremum slip");
    assert_close(desc[15], 0.8, "the sideways extremum value");
    assert_close(desc[16], 0.9, "the sideways asymptote slip");
    assert_close(desc[17], 0.4, "the sideways asymptote value");
    assert_close(desc[18], 2.0, "the sideways stiffness");
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_configure_at_writes_the_whole_description_of_the_indexed_wheel()
-> Result<(), Box<dyn Error>> {
    let (handle, vehicle, path) = loaded_vehicle("configure_desc")?;
    let configured = [
        0.5,
        12.0,
        0.4,
        30_000.0,
        3_000.0,
        0.25,
        MOTOR_TORQUE,
        BRAKE_TORQUE,
        STEER_DEGREES,
        0.4,
        1.0,
        0.8,
        0.5,
        1.0,
        0.6,
        0.8,
        0.9,
        0.4,
        2.0,
    ];
    assert_eq!(
        wheel_configure(handle, vehicle, 0, &configured)?,
        0,
        "the wheel configuration failed"
    );
    let (desc, _) = test_read_wheel_configuration(handle, vehicle, 0)?;
    assert_close(desc[0], 0.5, "the configured radius");
    assert_close(desc[1], 12.0, "the configured mass");
    assert_close(desc[2], 0.4, "the configured suspension distance");
    assert_close(desc[3], 30_000.0, "the configured spring");
    assert_close(desc[4], 3_000.0, "the configured damper");
    assert_close(desc[5], 0.25, "the configured target position");
    assert_close(desc[6], MOTOR_TORQUE, "the configured motor torque");
    assert_close(desc[7], BRAKE_TORQUE, "the configured brake torque");
    assert_close(desc[8], STEER_DEGREES, "the configured steer angle");
    assert_close(desc[9], 0.4, "the configured forward extremum slip");
    assert_close(desc[13], 1.0, "the configured forward stiffness");
    assert_close(desc[14], 0.6, "the configured sideways extremum slip");
    assert_close(desc[18], 2.0, "the configured sideways stiffness");
    let (other, _) = test_read_wheel_configuration(handle, vehicle, 1)?;
    assert_close(other[0], WHEEL_RADIUS, "the radius of the other wheel");
    assert_close(other[1], WHEEL_MASS, "the mass of the other wheel");
    assert_close(other[8], 0.0, "the steer angle of the other wheel");
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_desc_at_rejects_an_out_of_range_index_and_an_unknown_entity() -> Result<(), Box<dyn Error>>
{
    let (handle, vehicle, path) = loaded_vehicle("desc_index")?;
    let (code, _) = wheel_desc(handle, vehicle, WHEEL_COUNT)?;
    assert_eq!(code, -2, "the out of range desc call was accepted");
    let (unknown_code, _) = wheel_desc(handle, UNKNOWN_ENTITY, 0)?;
    assert_eq!(unknown_code, -4, "the desc call accepted an unknown entity");
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn wheel_configure_at_rejects_an_invalid_description() -> Result<(), Box<dyn Error>> {
    let (handle, vehicle, path) = loaded_vehicle("configure_invalid")?;
    let mut invalid = wheel_config(MOTOR_TORQUE, BRAKE_TORQUE, STEER_DEGREES);
    invalid[0] = 0.0;
    assert_eq!(
        wheel_configure(handle, vehicle, 0, &invalid)?,
        -4,
        "the invalid wheel description was accepted"
    );
    let (desc, _) = test_read_wheel_configuration(handle, vehicle, 0)?;
    assert_close(
        desc[0],
        WHEEL_RADIUS,
        "the rejected description changed the wheel",
    );
    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_file(path);
    Ok(())
}
