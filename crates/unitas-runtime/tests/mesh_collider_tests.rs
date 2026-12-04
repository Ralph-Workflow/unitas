use std::error::Error;
use std::sync::Mutex;

use unitas_core::EntityId;
use unitas_physics::{BodyDesc, BodyRole, ColliderShape, CollisionDetectionMode3D, Shape};
use unitas_render::Vec3;
use unitas_runtime::{Callbacks, Runtime};

type TestResult = Result<(), Box<dyn Error>>;

const FIXED_STEP: f64 = 0.02;
const SPHERE_RADIUS: f64 = 0.5;
const SPHERE_START: [f64; 3] = [-0.6, 0.0, 0.0];
const SPHERE_SPEED: f64 = 10.0;

static WALL_COLLISIONS: Mutex<Vec<(u64, u64, u32)>> = Mutex::new(Vec::new());

extern "C" fn record_wall_collision(first: u64, second: u64, phase: u32) {
    if let Ok(mut events) = WALL_COLLISIONS.lock() {
        events.push((first, second, phase));
    }
}

fn take_wall_collisions() -> Vec<(u64, u64, u32)> {
    match WALL_COLLISIONS.lock() {
        Ok(mut events) => std::mem::take(&mut *events),
        Err(_) => Vec::new(),
    }
}

fn slab_mesh(offset_x: f32) -> (Vec<Vec3>, Vec<Vec3>, Vec<u32>) {
    let positions = vec![
        Vec3::new(offset_x - 0.1, -2.0, -2.0),
        Vec3::new(offset_x - 0.1, -2.0, 2.0),
        Vec3::new(offset_x - 0.1, 2.0, 2.0),
        Vec3::new(offset_x - 0.1, 2.0, -2.0),
        Vec3::new(offset_x + 0.1, -2.0, -2.0),
        Vec3::new(offset_x + 0.1, -2.0, 2.0),
        Vec3::new(offset_x + 0.1, 2.0, 2.0),
        Vec3::new(offset_x + 0.1, 2.0, -2.0),
    ];
    let normals = vec![Vec3::new(0.0, 1.0, 0.0); positions.len()];
    let indices = vec![
        0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 4, 5, 0, 5, 1, 3, 2, 6, 3, 6, 7, 0, 3, 7, 0, 7, 4,
        1, 5, 6, 1, 6, 2,
    ];
    (positions, normals, indices)
}

fn sphere_desc() -> BodyDesc {
    BodyDesc {
        position: SPHERE_START,
        rotation: [0.0, 0.0, 0.0, 1.0],
        mass: 1.0,
        velocity: [SPHERE_SPEED, 0.0, 0.0],
        use_gravity: false,
        is_trigger: false,
        collider_shape: ColliderShape::Primitive(Shape::Sphere {
            radius: SPHERE_RADIUS,
        }),
        layer: 1,
        role: BodyRole::Dynamic,
        friction: 0.6,
        restitution: 0.0,
        collision_detection_mode: CollisionDetectionMode3D::Discrete,
    }
}

fn reports_collision(events: &[(u64, u64, u32)], first: EntityId, second: EntityId) -> bool {
    events.iter().any(|&(a, b, _)| {
        (a == first.as_u64() && b == second.as_u64())
            || (a == second.as_u64() && b == first.as_u64())
    })
}

fn add_sphere(runtime: &mut Runtime, name: &str) -> Result<EntityId, Box<dyn Error>> {
    let sphere = runtime.create_runtime_object(name)?;
    runtime
        .physics_mut()
        .world_3d_mut()
        .add_body(sphere, sphere_desc())?;
    Ok(sphere)
}

#[test]
fn runtime_mesh_collider_body_blocks_a_dynamic_sphere_in_the_same_frame() -> TestResult {
    let _ = take_wall_collisions();
    let mut runtime = Runtime::new()?;
    runtime.set_callbacks(Callbacks {
        collision: record_wall_collision,
        ..Callbacks::default()
    });
    runtime.tick(FIXED_STEP)?;

    let wall = runtime.create_runtime_object("RuntimeMeshWall")?;
    let (positions, normals, indices) = slab_mesh(0.0);
    let mesh = runtime.register_render_mesh(positions, normals, indices);
    runtime.create_runtime_mesh_body(wall, mesh, false, false)?;

    let sphere = add_sphere(&mut runtime, "RuntimeMeshSphere")?;

    runtime.tick(FIXED_STEP)?;

    let position = runtime
        .body_position(sphere)
        .ok_or("the sphere has no physics body")?;
    assert!(
        position[0] < -0.55,
        "the runtime mesh wall must stop the sphere on the frame it is assigned: {position:?}"
    );
    let events = take_wall_collisions();
    assert!(
        reports_collision(&events, wall, sphere),
        "the runtime mesh wall must report the contact with the sphere: {events:?}"
    );
    Ok(())
}

#[test]
fn runtime_mesh_collider_body_replaces_the_body_when_the_mesh_is_reassigned() -> TestResult {
    let mut runtime = Runtime::new()?;
    runtime.tick(FIXED_STEP)?;

    let wall = runtime.create_runtime_object("RuntimeMeshWall")?;
    let (positions, normals, indices) = slab_mesh(0.0);
    let near_mesh = runtime.register_render_mesh(positions, normals, indices);
    runtime.create_runtime_mesh_body(wall, near_mesh, false, false)?;

    let blocked = add_sphere(&mut runtime, "RuntimeMeshBlockedSphere")?;
    runtime.tick(FIXED_STEP)?;
    let blocked_position = runtime
        .body_position(blocked)
        .ok_or("the sphere has no physics body")?;
    assert!(
        blocked_position[0] < -0.55,
        "the assigned runtime mesh must stop the sphere: {blocked_position:?}"
    );

    let (positions, normals, indices) = slab_mesh(3.0);
    let far_mesh = runtime.register_render_mesh(positions, normals, indices);
    runtime.create_runtime_mesh_body(wall, far_mesh, false, false)?;

    let free = add_sphere(&mut runtime, "RuntimeMeshFreeSphere")?;
    runtime.tick(FIXED_STEP)?;
    let free_position = runtime
        .body_position(free)
        .ok_or("the sphere has no physics body")?;
    assert!(
        free_position[0] > -0.55,
        "the reassigned runtime mesh must replace the wall that blocked the sphere: {free_position:?}"
    );
    Ok(())
}

#[test]
fn runtime_mesh_collider_body_rejects_an_unknown_mesh_handle() -> TestResult {
    let mut runtime = Runtime::new()?;
    runtime.tick(FIXED_STEP)?;

    let wall = runtime.create_runtime_object("RuntimeMeshWall")?;
    let error = match runtime.create_runtime_mesh_body(wall, 4242, false, false) {
        Ok(()) => return Err("an unknown mesh handle must be refused".into()),
        Err(error) => error,
    };
    assert!(
        error.to_string().contains("not found"),
        "the refusal must name the missing mesh: {error}"
    );
    assert_eq!(
        runtime.body_position(wall),
        None,
        "a refused mesh body must leave the entity without a body"
    );
    Ok(())
}
