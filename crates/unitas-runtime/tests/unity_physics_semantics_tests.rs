use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use unitas_core::EntityId;
use unitas_runtime::{Callbacks, Runtime};

type TestResult = Result<(), Box<dyn Error>>;

const FIXED_STEP: f64 = 0.02;
const IMPULSE: [f64; 3] = [2.0, 0.0, 0.0];
const DRAG_SPEED: [f64; 3] = [10.0, 0.0, 0.0];
const SPIN_SPEED: [f64; 3] = [0.0, 10.0, 0.0];
const MASS_EXPECTED_VELOCITY: f64 = 0.5;
const VELOCITY_TOLERANCE: f64 = 1e-6;
const PROJECT_MAX_ANGULAR_SPEED: f64 = 7.0;

static LAYER_COLLISIONS: Mutex<Vec<(u64, u64, u32)>> = Mutex::new(Vec::new());
static PAYLOAD_COLLISIONS: Mutex<Vec<(u64, u64, u32)>> = Mutex::new(Vec::new());
static TRIGGER_EVENTS: Mutex<Vec<(u64, u64, u32)>> = Mutex::new(Vec::new());
static KINEMATIC_COLLISIONS: Mutex<Vec<(u64, u64, u32)>> = Mutex::new(Vec::new());

extern "C" fn record_layer_collision(first: u64, second: u64, phase: u32) {
    if let Ok(mut events) = LAYER_COLLISIONS.lock() {
        events.push((first, second, phase));
    }
}

extern "C" fn record_kinematic_collision(first: u64, second: u64, phase: u32) {
    if let Ok(mut events) = KINEMATIC_COLLISIONS.lock() {
        events.push((first, second, phase));
    }
}

extern "C" fn record_payload_collision(first: u64, second: u64, phase: u32) {
    if let Ok(mut events) = PAYLOAD_COLLISIONS.lock() {
        events.push((first, second, phase));
    }
}

extern "C" fn record_trigger(first: u64, second: u64, phase: u32) {
    if let Ok(mut events) = TRIGGER_EVENTS.lock() {
        events.push((first, second, phase));
    }
}

extern "C" fn noop_create_script(_entity: u64, _guid_hi: u64, _guid_lo: u64) -> u64 {
    1
}

extern "C" fn noop_handle(_handle: u64) {}

extern "C" fn noop_handle_delta(_handle: u64, _delta: f64) {}

fn callbacks(
    collision: extern "C" fn(u64, u64, u32),
    trigger: extern "C" fn(u64, u64, u32),
) -> Callbacks {
    Callbacks {
        create_script: noop_create_script,
        awake: noop_handle,
        on_enable: noop_handle,
        start: noop_handle,
        fixed_update: noop_handle_delta,
        update: noop_handle_delta,
        late_update: noop_handle_delta,
        on_disable: noop_handle,
        destroy: noop_handle,
        collision,
        trigger,
        ..Callbacks::default()
    }
}

struct Rigidbody {
    mass: f64,
    drag: f64,
    angular_drag: f64,
    use_gravity: bool,
    is_kinematic: bool,
    interpolate: u32,
    collision_detection: u32,
}

enum Collider {
    Sphere { radius: f32, is_trigger: bool },
    Cube { size: [f32; 3], is_trigger: bool },
}

struct Object {
    name: &'static str,
    layer: u32,
    position: [f32; 3],
    rigidbody: Option<Rigidbody>,
    collider: Collider,
}

fn dynamic(mass: f64, drag: f64, angular_drag: f64, interpolate: u32, detection: u32) -> Rigidbody {
    Rigidbody {
        mass,
        drag,
        angular_drag,
        use_gravity: false,
        is_kinematic: false,
        interpolate,
        collision_detection: detection,
    }
}

fn write_scene(path: &Path, objects: &[Object]) -> TestResult {
    let mut yaml = String::from("%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n");
    let mut next_id = 1_000_000_u64;
    for object in objects {
        let game_object_id = next_id;
        let transform_id = next_id + 1;
        let rigidbody_id = next_id + 2;
        let collider_id = next_id + 3;
        next_id += 4;
        let name = object.name;
        let layer = object.layer;
        let position = object.position;
        yaml.push_str(&format!("--- !u!1 &{game_object_id}\n"));
        yaml.push_str("GameObject:\n");
        yaml.push_str("  m_ObjectHideFlags: 0\n");
        yaml.push_str("  m_CorrespondingSourceObject: {fileID: 0}\n");
        yaml.push_str("  m_PrefabInstance: {fileID: 0}\n");
        yaml.push_str("  m_PrefabAsset: {fileID: 0}\n");
        yaml.push_str("  serializedVersion: 6\n");
        yaml.push_str("  m_Component:\n");
        yaml.push_str(&format!("  - component: {{fileID: {transform_id}}}\n"));
        if object.rigidbody.is_some() {
            yaml.push_str(&format!("  - component: {{fileID: {rigidbody_id}}}\n"));
        }
        yaml.push_str(&format!("  - component: {{fileID: {collider_id}}}\n"));
        yaml.push_str(&format!("  m_Layer: {layer}\n"));
        yaml.push_str(&format!("  m_Name: {name}\n"));
        yaml.push_str("  m_TagString: Untagged\n");
        yaml.push_str("  m_Icon: {fileID: 0}\n");
        yaml.push_str("  m_NavMeshLayer: 0\n");
        yaml.push_str("  m_StaticEditorFlags: 0\n");
        yaml.push_str("  m_IsActive: 1\n");
        yaml.push_str(&format!("--- !u!4 &{transform_id}\n"));
        yaml.push_str("Transform:\n");
        yaml.push_str("  m_ObjectHideFlags: 0\n");
        yaml.push_str("  m_CorrespondingSourceObject: {fileID: 0}\n");
        yaml.push_str("  m_PrefabInstance: {fileID: 0}\n");
        yaml.push_str("  m_PrefabAsset: {fileID: 0}\n");
        yaml.push_str(&format!("  m_GameObject: {{fileID: {game_object_id}}}\n"));
        yaml.push_str("  serializedVersion: 2\n");
        yaml.push_str("  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n");
        yaml.push_str(&format!(
            "  m_LocalPosition: {{x: {}, y: {}, z: {}}}\n",
            position[0], position[1], position[2]
        ));
        yaml.push_str("  m_LocalScale: {x: 1, y: 1, z: 1}\n");
        yaml.push_str("  m_Children: []\n");
        yaml.push_str("  m_Father: {fileID: 0}\n");
        if let Some(rigidbody) = &object.rigidbody {
            let mass = rigidbody.mass;
            let drag = rigidbody.drag;
            let angular_drag = rigidbody.angular_drag;
            let use_gravity = u8::from(rigidbody.use_gravity);
            let is_kinematic = u8::from(rigidbody.is_kinematic);
            let interpolate = rigidbody.interpolate;
            let collision_detection = rigidbody.collision_detection;
            yaml.push_str(&format!("--- !u!54 &{rigidbody_id}\n"));
            yaml.push_str("Rigidbody:\n");
            yaml.push_str("  m_ObjectHideFlags: 0\n");
            yaml.push_str("  m_CorrespondingSourceObject: {fileID: 0}\n");
            yaml.push_str("  m_PrefabInstance: {fileID: 0}\n");
            yaml.push_str("  m_PrefabAsset: {fileID: 0}\n");
            yaml.push_str(&format!("  m_GameObject: {{fileID: {game_object_id}}}\n"));
            yaml.push_str(&format!("  m_Mass: {mass}\n"));
            yaml.push_str(&format!("  m_Drag: {drag}\n"));
            yaml.push_str(&format!("  m_AngularDrag: {angular_drag}\n"));
            yaml.push_str(&format!("  m_UseGravity: {use_gravity}\n"));
            yaml.push_str(&format!("  m_IsKinematic: {is_kinematic}\n"));
            yaml.push_str(&format!("  m_Interpolate: {interpolate}\n"));
            yaml.push_str(&format!("  m_CollisionDetection: {collision_detection}\n"));
        }
        yaml.push_str(&format!(
            "--- !u!{class} &{collider_id}\n",
            class = collider_class(&object.collider)
        ));
        yaml.push_str(&format!(
            "{}:\n",
            match &object.collider {
                Collider::Sphere { .. } => "SphereCollider",
                Collider::Cube { .. } => "BoxCollider",
            }
        ));
        yaml.push_str("  m_ObjectHideFlags: 0\n");
        yaml.push_str("  m_CorrespondingSourceObject: {fileID: 0}\n");
        yaml.push_str("  m_PrefabInstance: {fileID: 0}\n");
        yaml.push_str("  m_PrefabAsset: {fileID: 0}\n");
        yaml.push_str(&format!("  m_GameObject: {{fileID: {game_object_id}}}\n"));
        match &object.collider {
            Collider::Sphere { radius, is_trigger } => {
                let radius = *radius;
                let is_trigger = u8::from(*is_trigger);
                yaml.push_str(&format!("  m_IsTrigger: {is_trigger}\n"));
                yaml.push_str(&format!("  m_Radius: {radius}\n"));
                yaml.push_str("  m_Center: {x: 0, y: 0, z: 0}\n");
            }
            Collider::Cube { size, is_trigger } => {
                let size = *size;
                let is_trigger = u8::from(*is_trigger);
                yaml.push_str(&format!("  m_IsTrigger: {is_trigger}\n"));
                yaml.push_str(&format!(
                    "  m_Size: {{x: {}, y: {}, z: {}}}\n",
                    size[0], size[1], size[2]
                ));
                yaml.push_str("  m_Center: {x: 0, y: 0, z: 0}\n");
            }
        }
    }
    fs::write(path, yaml)?;
    Ok(())
}

fn collider_class(collider: &Collider) -> u32 {
    match collider {
        Collider::Sphere { .. } => 135,
        Collider::Cube { .. } => 65,
    }
}

fn layer_collision_matrix_hex_for(disabled_pairs: &[(u32, u32)]) -> String {
    let mut masks = [u32::MAX; 32];
    for &(a, b) in disabled_pairs {
        masks[a as usize] &= !(1u32 << b);
        masks[b as usize] &= !(1u32 << a);
    }
    let mut text = String::with_capacity(256);
    for mask in masks {
        text.push_str(&format!("{:08x}", mask.swap_bytes()));
    }
    text
}

fn write_physics_settings(dir: &Path) -> TestResult {
    write_physics_settings_with_matrix(dir, &[(0, 1)])
}

fn write_physics_settings_with_matrix(dir: &Path, disabled_pairs: &[(u32, u32)]) -> TestResult {
    let mut yaml = String::from("%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!55 &1\n");
    yaml.push_str("PhysicsManager:\n");
    yaml.push_str("  m_ObjectHideFlags: 0\n");
    yaml.push_str("  serializedVersion: 13\n");
    yaml.push_str("  m_Gravity: {x: 0, y: 0, z: 0}\n");
    yaml.push_str(&format!(
        "  m_DefaultMaxAngularSpeed: {PROJECT_MAX_ANGULAR_SPEED}\n"
    ));
    yaml.push_str(&format!(
        "  m_LayerCollisionMatrix: {}\n",
        layer_collision_matrix_hex_for(disabled_pairs)
    ));
    fs::write(
        dir.join("ProjectSettings").join("DynamicsManager.asset"),
        yaml,
    )?;
    Ok(())
}

fn project_dir(label: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("unitas-u7-{}-{label}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("Assets").join("Scenes"))?;
    fs::create_dir_all(dir.join("ProjectSettings"))?;
    Ok(dir)
}

fn load_scene(dir: &Path, scene: &str, objects: &[Object]) -> Result<Runtime, Box<dyn Error>> {
    let path = dir.join("Assets").join("Scenes").join(scene);
    write_scene(&path, objects)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&path)?;
    Ok(runtime)
}

fn entity_id(runtime: &Runtime, name: &str) -> Result<EntityId, Box<dyn Error>> {
    let graph = match runtime.scene_graph() {
        Some(graph) => graph,
        None => return Err(String::from("runtime exposes no scene graph").into()),
    };
    graph
        .iter_breadth_first()
        .find(|id| graph.entity(*id).is_some_and(|entity| entity.name == name))
        .ok_or_else(|| format!("scene has no entity named {name}").into())
}

fn tick(runtime: &mut Runtime, count: usize) -> TestResult {
    for _ in 0..count {
        runtime.tick(FIXED_STEP)?;
    }
    Ok(())
}

fn recorded(events: &Mutex<Vec<(u64, u64, u32)>>) -> Vec<(u64, u64, u32)> {
    match events.lock() {
        Ok(events) => events.clone(),
        Err(_) => Vec::new(),
    }
}

fn collides(first: u64, second: u64, events: &[(u64, u64, u32)]) -> bool {
    events.iter().any(|(left, right, _)| {
        (*left == first && *right == second) || (*left == second && *right == first)
    })
}

#[test]
fn scene_authored_rigidbody_reaches_the_world_with_its_physics_settings() -> TestResult {
    let dir = project_dir("authored")?;
    write_physics_settings(&dir)?;
    let mut runtime = load_scene(
        &dir,
        "Authored.unity",
        &[
            Object {
                name: "Authored",
                layer: 0,
                position: [0.0, 0.0, 0.0],
                rigidbody: Some(dynamic(4.0, 0.0, 0.0, 1, 1)),
                collider: Collider::Sphere {
                    radius: 0.5,
                    is_trigger: false,
                },
            },
            Object {
                name: "Damped",
                layer: 0,
                position: [0.0, 0.0, 50.0],
                rigidbody: Some(dynamic(4.0, 2.0, 2.0, 0, 0)),
                collider: Collider::Sphere {
                    radius: 0.5,
                    is_trigger: false,
                },
            },
        ],
    )?;
    let authored = entity_id(&runtime, "Authored")?;
    let damped = entity_id(&runtime, "Damped")?;

    let mode = runtime
        .physics_mut()
        .world_3d()
        .collision_detection_mode(authored)
        .map(|mode| format!("{mode:?}"));
    assert_eq!(mode.as_deref(), Some("Continuous"));

    runtime
        .physics_mut()
        .world_3d_mut()
        .add_impulse(authored, IMPULSE)?;
    tick(&mut runtime, 2)?;
    let velocity = runtime
        .body_velocity(authored)
        .ok_or_else(|| String::from("authored body has no velocity"))?;
    assert!(
        (velocity[0] - MASS_EXPECTED_VELOCITY).abs() < VELOCITY_TOLERANCE,
        "expected the authored mass of 4 to scale the impulse to {MASS_EXPECTED_VELOCITY}, got {velocity:?}"
    );

    runtime.set_body_velocity(authored, DRAG_SPEED)?;
    runtime.set_body_velocity(damped, DRAG_SPEED)?;
    runtime
        .physics_mut()
        .world_3d_mut()
        .set_angular_velocity(authored, SPIN_SPEED)?;
    runtime
        .physics_mut()
        .world_3d_mut()
        .set_angular_velocity(damped, SPIN_SPEED)?;
    tick(&mut runtime, 2)?;

    let authored_position = runtime
        .body_position(authored)
        .ok_or_else(|| String::from("authored body has no position"))?;
    let damped_position = runtime
        .body_position(damped)
        .ok_or_else(|| String::from("damped body has no position"))?;
    let authored_pose = runtime
        .physics_mut()
        .presented_pose_3d(authored)
        .ok_or_else(|| String::from("authored body has no presented pose"))?;
    let damped_pose = runtime
        .physics_mut()
        .presented_pose_3d(damped)
        .ok_or_else(|| String::from("damped body has no presented pose"))?;
    assert_ne!(
        authored_pose.0, authored_position,
        "expected the authored interpolation to present a pose between the previous and current transform"
    );
    assert_eq!(
        damped_pose.0, damped_position,
        "expected the body without interpolation to present its current transform"
    );

    tick(&mut runtime, 60)?;
    let authored_velocity = runtime
        .body_velocity(authored)
        .ok_or_else(|| String::from("authored body has no velocity"))?;
    let damped_velocity = runtime
        .body_velocity(damped)
        .ok_or_else(|| String::from("damped body has no velocity"))?;
    assert!(
        authored_velocity[0] > 9.9,
        "expected the body without drag to keep its speed, got {authored_velocity:?}"
    );
    assert!(
        damped_velocity[0] < 9.0,
        "expected the authored drag to slow the body, got {damped_velocity:?}"
    );
    let authored_spin = runtime
        .physics_mut()
        .world_3d()
        .angular_velocity(authored)
        .ok_or_else(|| String::from("authored body has no angular velocity"))?;
    let damped_spin = runtime
        .physics_mut()
        .world_3d()
        .angular_velocity(damped)
        .ok_or_else(|| String::from("damped body has no angular velocity"))?;
    assert!(
        (authored_spin[1] - PROJECT_MAX_ANGULAR_SPEED).abs() < VELOCITY_TOLERANCE,
        "expected the body without angular drag to hold the project max angular speed of {PROJECT_MAX_ANGULAR_SPEED}, got {authored_spin:?}"
    );
    assert!(
        damped_spin[1] < PROJECT_MAX_ANGULAR_SPEED * 0.9,
        "expected the authored angular drag to slow the spin below {PROJECT_MAX_ANGULAR_SPEED}, got {damped_spin:?}"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn layer_pair_separated_by_the_project_collision_matrix_does_not_collide() -> TestResult {
    let dir = project_dir("layers")?;
    write_physics_settings(&dir)?;
    let mut runtime = load_scene(
        &dir,
        "Layers.unity",
        &[
            Object {
                name: "LayerZero",
                layer: 0,
                position: [0.0, 0.0, 0.0],
                rigidbody: Some(dynamic(1.0, 0.0, 0.0, 0, 0)),
                collider: Collider::Sphere {
                    radius: 0.5,
                    is_trigger: false,
                },
            },
            Object {
                name: "LayerOne",
                layer: 1,
                position: [2.0, 0.0, 0.0],
                rigidbody: None,
                collider: Collider::Cube {
                    size: [1.0, 1.0, 1.0],
                    is_trigger: false,
                },
            },
            Object {
                name: "LayerZeroControl",
                layer: 0,
                position: [0.0, 0.0, 10.0],
                rigidbody: Some(dynamic(1.0, 0.0, 0.0, 0, 0)),
                collider: Collider::Sphere {
                    radius: 0.5,
                    is_trigger: false,
                },
            },
            Object {
                name: "LayerTwo",
                layer: 2,
                position: [2.0, 0.0, 10.0],
                rigidbody: None,
                collider: Collider::Cube {
                    size: [1.0, 1.0, 1.0],
                    is_trigger: false,
                },
            },
        ],
    )?;
    runtime.set_callbacks(callbacks(record_layer_collision, record_trigger));
    let layer_zero = entity_id(&runtime, "LayerZero")?;
    let layer_one = entity_id(&runtime, "LayerOne")?;
    let control = entity_id(&runtime, "LayerZeroControl")?;
    let layer_two = entity_id(&runtime, "LayerTwo")?;
    runtime.set_body_velocity(layer_zero, [5.0, 0.0, 0.0])?;
    runtime.set_body_velocity(control, [5.0, 0.0, 0.0])?;
    tick(&mut runtime, 40)?;
    let events = recorded(&LAYER_COLLISIONS);
    assert!(
        !collides(layer_zero.as_u64(), layer_one.as_u64(), &events),
        "expected the collision matrix to separate layers 0 and 1, got {events:?}"
    );
    assert!(
        collides(control.as_u64(), layer_two.as_u64(), &events),
        "expected the collision matrix to keep layers 0 and 2 colliding, got {events:?}"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn collision_callback_receives_a_payload_with_impulse_and_contacts() -> TestResult {
    let dir = project_dir("payload")?;
    write_physics_settings(&dir)?;
    let mut runtime = load_scene(
        &dir,
        "Payload.unity",
        &[
            Object {
                name: "PayloadBall",
                layer: 0,
                position: [0.0, 0.0, 0.0],
                rigidbody: Some(dynamic(1.0, 0.0, 0.0, 0, 0)),
                collider: Collider::Sphere {
                    radius: 0.5,
                    is_trigger: false,
                },
            },
            Object {
                name: "PayloadWall",
                layer: 0,
                position: [2.0, 0.0, 0.0],
                rigidbody: None,
                collider: Collider::Cube {
                    size: [1.0, 1.0, 1.0],
                    is_trigger: false,
                },
            },
        ],
    )?;
    runtime.set_callbacks(callbacks(record_payload_collision, record_trigger));
    let ball = entity_id(&runtime, "PayloadBall")?;
    runtime.set_body_velocity(ball, [5.0, 0.0, 0.0])?;
    let mut hit = None;
    let mut payload_impulse = 0.0;
    let mut payload_contacts = 0_usize;
    let mut contact_impulse = 0.0;
    for _ in 0..40 {
        runtime.tick(FIXED_STEP)?;
        let events = recorded(&PAYLOAD_COLLISIONS);
        if let Some(event) = events.first() {
            hit = Some((event.0, event.1));
        }
        let Some((first, second)) = hit else {
            continue;
        };
        let Some(payload) = runtime.collision_payload(first, second) else {
            continue;
        };
        payload_impulse = payload.total_impulse;
        payload_contacts = payload.contacts.len();
        contact_impulse = payload
            .contacts
            .iter()
            .map(|contact| contact.impulse)
            .fold(0.0, f64::max);
        if payload_impulse > 0.0 {
            break;
        }
    }
    assert!(
        hit.is_some(),
        "expected the ball to collide with the wall it was aimed at"
    );
    assert!(
        payload_impulse > 0.0,
        "expected a non-zero collision impulse, got {payload_impulse}"
    );
    assert!(
        payload_contacts >= 1,
        "expected at least one contact point in the collision payload, got {payload_contacts}"
    );
    assert!(
        contact_impulse > 0.0,
        "expected a contact point with a non-zero impulse, got {contact_impulse}"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn move_position_on_a_kinematic_body_pushes_a_dynamic_body() -> TestResult {
    let dir = project_dir("move")?;
    write_physics_settings(&dir)?;
    let mut runtime = load_scene(
        &dir,
        "Move.unity",
        &[
            Object {
                name: "Mover",
                layer: 0,
                position: [0.0, 0.0, 0.0],
                rigidbody: Some(Rigidbody {
                    mass: 1.0,
                    drag: 0.0,
                    angular_drag: 0.0,
                    use_gravity: false,
                    is_kinematic: true,
                    interpolate: 0,
                    collision_detection: 0,
                }),
                collider: Collider::Cube {
                    size: [1.0, 1.0, 1.0],
                    is_trigger: false,
                },
            },
            Object {
                name: "Pushed",
                layer: 0,
                position: [2.4, 0.0, 0.0],
                rigidbody: Some(dynamic(1.0, 0.0, 0.0, 0, 0)),
                collider: Collider::Sphere {
                    radius: 0.5,
                    is_trigger: false,
                },
            },
        ],
    )?;
    let mover = entity_id(&runtime, "Mover")?;
    let pushed = entity_id(&runtime, "Pushed")?;
    let before = runtime
        .body_position(pushed)
        .ok_or_else(|| String::from("the pushed body has no position"))?;
    // The mover reaches the sphere before it drives into it, so the contact
    // exists when the second move starts and the kinematic velocity reaches
    // the pushed body.
    runtime.move_body_position(mover, [1.4, 0.0, 0.0])?;
    tick(&mut runtime, 2)?;
    runtime.move_body_position(mover, [2.0, 0.0, 0.0])?;
    tick(&mut runtime, 4)?;
    let after = runtime
        .body_position(pushed)
        .ok_or_else(|| String::from("the pushed body has no position"))?;
    let velocity = runtime
        .body_velocity(pushed)
        .ok_or_else(|| String::from("the pushed body has no velocity"))?;
    let moved =
        (after[0] - before[0]).abs() + (after[1] - before[1]).abs() + (after[2] - before[2]).abs();
    let speed =
        (velocity[0] * velocity[0] + velocity[1] * velocity[1] + velocity[2] * velocity[2]).sqrt();
    println!("MOVE before {before:?} after {after:?} velocity {velocity:?}");
    assert!(
        speed > 0.0,
        "expected the kinematic move to push the dynamic body, got velocity {velocity:?}"
    );
    assert!(
        moved > 0.0,
        "expected the kinematic move to displace the dynamic body, got {before:?} then {after:?}"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn trigger_pair_without_a_rigidbody_produces_no_trigger_event() -> TestResult {
    let dir = project_dir("trigger")?;
    write_physics_settings(&dir)?;
    let mut runtime = load_scene(
        &dir,
        "Trigger.unity",
        &[
            Object {
                name: "TriggerBox",
                layer: 0,
                position: [0.0, 0.0, 0.0],
                rigidbody: None,
                collider: Collider::Cube {
                    size: [1.0, 1.0, 1.0],
                    is_trigger: true,
                },
            },
            Object {
                name: "TriggerSphere",
                layer: 0,
                position: [0.5, 0.0, 0.0],
                rigidbody: None,
                collider: Collider::Sphere {
                    radius: 0.5,
                    is_trigger: true,
                },
            },
            Object {
                name: "TriggerBody",
                layer: 0,
                position: [10.0, 0.0, 0.0],
                rigidbody: Some(dynamic(1.0, 0.0, 0.0, 0, 0)),
                collider: Collider::Sphere {
                    radius: 0.5,
                    is_trigger: true,
                },
            },
            Object {
                name: "TriggerTarget",
                layer: 0,
                position: [10.5, 0.0, 0.0],
                rigidbody: None,
                collider: Collider::Cube {
                    size: [1.0, 1.0, 1.0],
                    is_trigger: true,
                },
            },
        ],
    )?;
    runtime.set_callbacks(callbacks(record_payload_collision, record_trigger));
    let trigger_box = entity_id(&runtime, "TriggerBox")?;
    let trigger_sphere = entity_id(&runtime, "TriggerSphere")?;
    let trigger_body = entity_id(&runtime, "TriggerBody")?;
    let trigger_target = entity_id(&runtime, "TriggerTarget")?;
    tick(&mut runtime, 10)?;
    let events = recorded(&TRIGGER_EVENTS);
    assert!(
        !collides(trigger_box.as_u64(), trigger_sphere.as_u64(), &events),
        "expected no trigger event without a rigidbody, got {events:?}"
    );
    assert!(
        collides(trigger_body.as_u64(), trigger_target.as_u64(), &events),
        "expected a trigger event once one of the pair carries a rigidbody, got {events:?}"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
#[test]
fn kinematic_move_position_delivers_contacts_and_impulse() -> TestResult {
    let dir = project_dir("kinematic-payload")?;
    write_physics_settings(&dir)?;
    let mut runtime = load_scene(
        &dir,
        "KinematicPayload.unity",
        &[
            Object {
                name: "KinematicFloor",
                layer: 0,
                position: [0.8, -0.5, 0.0],
                rigidbody: None,
                collider: Collider::Cube {
                    size: [6.0, 1.0, 6.0],
                    is_trigger: false,
                },
            },
            Object {
                name: "KinematicMover",
                layer: 0,
                position: [0.0, 0.5, 0.0],
                rigidbody: Some(Rigidbody {
                    mass: 1.0,
                    drag: 0.0,
                    angular_drag: 0.0,
                    use_gravity: false,
                    is_kinematic: true,
                    interpolate: 0,
                    collision_detection: 0,
                }),
                collider: Collider::Cube {
                    size: [1.0, 1.0, 1.0],
                    is_trigger: false,
                },
            },
            Object {
                name: "KinematicTarget",
                layer: 0,
                position: [1.6, 0.5, 0.0],
                rigidbody: Some(Rigidbody {
                    mass: 1.0,
                    drag: 0.0,
                    angular_drag: 0.0,
                    use_gravity: true,
                    is_kinematic: false,
                    interpolate: 0,
                    collision_detection: 0,
                }),
                collider: Collider::Sphere {
                    radius: 0.5,
                    is_trigger: false,
                },
            },
        ],
    )?;
    runtime.set_callbacks(callbacks(record_kinematic_collision, record_trigger));
    let mover = entity_id(&runtime, "KinematicMover")?;
    let target = entity_id(&runtime, "KinematicTarget")?;
    let mut destination = [0.0f64, 0.5, 0.0];
    let mut payload = None;
    for _ in 0..30 {
        destination[0] += 0.04;
        runtime.move_body_position(mover, destination)?;
        runtime.tick(FIXED_STEP)?;
        let events = recorded(&KINEMATIC_COLLISIONS);
        if !collides(mover.as_u64(), target.as_u64(), &events) {
            continue;
        }
        payload = runtime
            .collision_payload(mover.as_u64(), target.as_u64())
            .cloned();
        break;
    }
    let payload = payload.ok_or_else(|| {
        String::from("the kinematic move delivered no collision payload to the pushed body")
    })?;
    assert!(
        !payload.contacts.is_empty(),
        "expected the kinematic move to deliver a contact point"
    );
    assert!(
        payload.total_impulse > 0.0,
        "expected a non-zero total impulse, got {}",
        payload.total_impulse
    );
    assert!(
        payload
            .relative_velocity
            .iter()
            .any(|value| value.abs() > 0.0),
        "expected a non-zero relative velocity, got {:?}",
        payload.relative_velocity
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
#[test]
fn kinematic_move_position_reports_its_move_velocity() -> TestResult {
    let dir = project_dir("kinematic-velocity")?;
    write_physics_settings(&dir)?;
    let mut runtime = load_scene(
        &dir,
        "KinematicVelocity.unity",
        &[
            Object {
                name: "KinematicMover",
                layer: 0,
                position: [0.0, 0.0, 0.0],
                rigidbody: Some(Rigidbody {
                    mass: 1.0,
                    drag: 0.0,
                    angular_drag: 0.0,
                    use_gravity: false,
                    is_kinematic: true,
                    interpolate: 0,
                    collision_detection: 0,
                }),
                collider: Collider::Cube {
                    size: [1.0, 1.0, 1.0],
                    is_trigger: false,
                },
            },
            Object {
                name: "KinematicTarget",
                layer: 0,
                position: [1.02, 0.0, 0.0],
                rigidbody: Some(dynamic(1.0, 0.0, 0.0, 0, 0)),
                collider: Collider::Sphere {
                    radius: 0.5,
                    is_trigger: false,
                },
            },
        ],
    )?;
    runtime.set_callbacks(callbacks(record_kinematic_collision, record_trigger));
    let mover = entity_id(&runtime, "KinematicMover")?;
    let target = entity_id(&runtime, "KinematicTarget")?;
    runtime.move_body_position(mover, [0.04, 0.0, 0.0])?;
    let mut payload = None;
    for _ in 0..10 {
        runtime.tick(FIXED_STEP)?;
        let events = recorded(&KINEMATIC_COLLISIONS);
        if !collides(mover.as_u64(), target.as_u64(), &events) {
            continue;
        }
        payload = runtime
            .collision_payload(mover.as_u64(), target.as_u64())
            .cloned();
        break;
    }
    let payload = payload.ok_or_else(|| {
        String::from("the kinematic move delivered no collision payload to the pushed body")
    })?;
    assert!(
        payload
            .relative_velocity
            .iter()
            .any(|value| value.abs() > 0.0),
        "expected the move velocity as the relative velocity, got {:?}",
        payload.relative_velocity
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

macro_rules! high_layer_recorders {
    ($collisions:ident, $triggers:ident, $on_collision:ident, $on_trigger:ident) => {
        static $collisions: Mutex<Vec<(u64, u64, u32)>> = Mutex::new(Vec::new());
        static $triggers: Mutex<Vec<(u64, u64, u32)>> = Mutex::new(Vec::new());
        extern "C" fn $on_collision(first: u64, second: u64, phase: u32) {
            if let Ok(mut events) = $collisions.lock() {
                events.push((first, second, phase));
            }
        }
        extern "C" fn $on_trigger(first: u64, second: u64, phase: u32) {
            if let Ok(mut events) = $triggers.lock() {
                events.push((first, second, phase));
            }
        }
    };
}
// one recorder pair per test: the statics are process-global and the test
// harness runs tests concurrently, so sharing a pair cross-pollutes results
high_layer_recorders!(
    DEFAULT_LAYER_COLLISIONS,
    DEFAULT_LAYER_TRIGGERS,
    record_default_layer_collision,
    record_default_layer_trigger
);
high_layer_recorders!(
    MATRIX_LAYER_COLLISIONS,
    MATRIX_LAYER_TRIGGERS,
    record_matrix_layer_collision,
    record_matrix_layer_trigger
);
high_layer_recorders!(
    TRIGGER31_COLLISIONS,
    TRIGGER31_EVENTS,
    record_trigger31_collision,
    record_trigger31_events
);
fn high_layer_ball(name: &'static str, layer: u32, position: [f32; 3]) -> Object {
    Object {
        name,
        layer,
        position,
        rigidbody: Some(dynamic(1.0, 0.0, 0.0, 0, 0)),
        collider: Collider::Sphere {
            radius: 0.5,
            is_trigger: false,
        },
    }
}

fn high_layer_wall(name: &'static str, layer: u32, position: [f32; 3]) -> Object {
    Object {
        name,
        layer,
        position,
        rigidbody: None,
        collider: Collider::Cube {
            size: [1.0, 1.0, 1.0],
            is_trigger: false,
        },
    }
}

#[test]
fn authored_high_layers_collide_by_default_and_report_callbacks() -> TestResult {
    let dir = project_dir("high-layers")?;
    write_physics_settings_with_matrix(&dir, &[])?;
    let mut runtime = load_scene(
        &dir,
        "HighLayers.unity",
        &[
            high_layer_ball("BallLayer5", 5, [0.0, 0.0, 0.0]),
            high_layer_wall("WallLayer8", 8, [2.0, 0.0, 0.0]),
            high_layer_ball("ControlLayer0", 0, [20.0, 0.0, 0.0]),
            high_layer_wall("WallLayer31", 31, [22.0, 0.0, 0.0]),
        ],
    )?;
    runtime.set_callbacks(callbacks(
        record_default_layer_collision,
        record_default_layer_trigger,
    ));
    let ball5 = entity_id(&runtime, "BallLayer5")?;
    let wall8 = entity_id(&runtime, "WallLayer8")?;
    let control0 = entity_id(&runtime, "ControlLayer0")?;
    let wall31 = entity_id(&runtime, "WallLayer31")?;
    runtime.set_body_velocity(ball5, [5.0, 0.0, 0.0])?;
    runtime.set_body_velocity(control0, [5.0, 0.0, 0.0])?;
    tick(&mut runtime, 40)?;
    let events = recorded(&DEFAULT_LAYER_COLLISIONS);
    assert!(
        collides(ball5.as_u64(), wall8.as_u64(), &events),
        "a ball authored on layer 5 must collide with a wall on layer 8 by default, got {events:?}"
    );
    assert!(
        collides(control0.as_u64(), wall31.as_u64(), &events),
        "a control ball on layer 0 must collide with a wall authored on layer 31 by default, got {events:?}"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn authored_high_layer_pair_follows_the_project_collision_matrix() -> TestResult {
    let dir = project_dir("high-layer-matrix")?;
    write_physics_settings_with_matrix(&dir, &[(5, 8)])?;
    let mut runtime = load_scene(
        &dir,
        "HighLayerMatrix.unity",
        &[
            high_layer_ball("BallLayer5", 5, [0.0, 0.0, 0.0]),
            high_layer_wall("WallLayer8", 8, [2.0, 0.0, 0.0]),
            high_layer_ball("ControlLayer5", 5, [20.0, 0.0, 0.0]),
            high_layer_wall("WallLayer31", 31, [22.0, 0.0, 0.0]),
        ],
    )?;
    runtime.set_callbacks(callbacks(
        record_matrix_layer_collision,
        record_matrix_layer_trigger,
    ));
    let ball5 = entity_id(&runtime, "BallLayer5")?;
    let wall8 = entity_id(&runtime, "WallLayer8")?;
    let control5 = entity_id(&runtime, "ControlLayer5")?;
    let wall31 = entity_id(&runtime, "WallLayer31")?;
    runtime.set_body_velocity(ball5, [5.0, 0.0, 0.0])?;
    runtime.set_body_velocity(control5, [5.0, 0.0, 0.0])?;
    tick(&mut runtime, 40)?;
    let events = recorded(&MATRIX_LAYER_COLLISIONS);
    assert!(
        !collides(ball5.as_u64(), wall8.as_u64(), &events),
        "the project matrix must separate layers 5 and 8, got {events:?}"
    );
    assert!(
        collides(control5.as_u64(), wall31.as_u64(), &events),
        "layers 5 and 31 must still collide while 5-8 is disabled, got {events:?}"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn authored_trigger_on_layer_31_delivers_trigger_callbacks() -> TestResult {
    let dir = project_dir("high-layer-trigger")?;
    write_physics_settings_with_matrix(&dir, &[])?;
    let mut runtime = load_scene(
        &dir,
        "HighLayerTrigger.unity",
        &[
            high_layer_ball("MoverLayer31", 31, [0.0, 0.0, 0.0]),
            Object {
                name: "TriggerLayer31",
                layer: 31,
                position: [2.0, 0.0, 0.0],
                rigidbody: None,
                collider: Collider::Cube {
                    size: [1.0, 1.0, 1.0],
                    is_trigger: true,
                },
            },
        ],
    )?;
    runtime.set_callbacks(callbacks(
        record_trigger31_collision,
        record_trigger31_events,
    ));
    let mover = entity_id(&runtime, "MoverLayer31")?;
    runtime.set_body_velocity(mover, [5.0, 0.0, 0.0])?;
    tick(&mut runtime, 40)?;
    let triggers = recorded(&TRIGGER31_EVENTS);
    let mover_u64 = mover.as_u64();
    assert!(
        triggers
            .iter()
            .any(|(a, b, _)| *a == mover_u64 || *b == mover_u64),
        "a body authored on layer 31 must receive trigger callbacks from a layer-31 trigger, got {triggers:?}"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn authored_layer_31_raycast_mask_selects_only_layer_31_objects() -> TestResult {
    let dir = project_dir("high-layer-query")?;
    write_physics_settings_with_matrix(&dir, &[])?;
    let mut runtime = load_scene(
        &dir,
        "HighLayerQuery.unity",
        &[
            high_layer_wall("WallLayer31", 31, [0.0, 0.0, 0.0]),
            high_layer_wall("WallLayer5", 5, [10.0, 0.0, 0.0]),
        ],
    )?;
    let mask31: u32 = 1u32 << 31;
    let hits31 = runtime
        .physics_mut()
        .raycast_3d([0.0, 5.0, 0.0], [0.0, -1.0, 0.0], 100.0, mask31);
    assert_eq!(
        hits31.len(),
        1,
        "a Unity mask with bit 31 must select the wall authored on layer 31, got {hits31:?}"
    );
    let hits5 = runtime
        .physics_mut()
        .raycast_3d([10.0, 5.0, 0.0], [0.0, -1.0, 0.0], 100.0, 1 << 5);
    assert_eq!(
        hits5.len(),
        1,
        "mask bit 5 must select the wall authored on layer 5, got {hits5:?}"
    );
    let hits_cross =
        runtime
            .physics_mut()
            .raycast_3d([10.0, 5.0, 0.0], [0.0, -1.0, 0.0], 100.0, mask31);
    assert!(
        hits_cross.is_empty(),
        "mask bit 31 must not select the wall authored on layer 5, got {hits_cross:?}"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
