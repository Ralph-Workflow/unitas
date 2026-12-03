use std::error::Error;
use std::path::PathBuf;

use unitas_core::EntityId;
use unitas_runtime::Runtime;

const TICK_DELTA: f64 = 0.02;
const TICK_COUNT: usize = 20;
const MOTOR_TORQUE: f64 = 500.0;

fn number(value: f64) -> String {
    format!("{value:.6}")
}

fn node(id: u64, name: &str, x: f64, y: f64, z: f64, parent: Option<u64>) -> String {
    let parent = match parent {
        Some(parent) => parent.to_string(),
        None => "null".to_string(),
    };
    format!(
        "{{\"id\":{id},\"name\":\"{name}\",\"translation\":[{},{},{}],\"rotation\":[0.0,0.0,0.0,1.0],\"scale\":[1.0,1.0,1.0],\"parent\":{parent}}}",
        number(x),
        number(y),
        number(z)
    )
}

fn body(
    entity: u64,
    rigidbody: Option<String>,
    colliders: Option<String>,
    wheels: Option<String>,
) -> String {
    format!(
        "{{\"entity\":{entity},\"layer\":0,\"rigidbody\":{},\"colliders\":{},\"wheels\":{}}}",
        rigidbody.unwrap_or_else(|| "null".to_string()),
        colliders.unwrap_or_else(|| "[]".to_string()),
        wheels.unwrap_or_else(|| "[]".to_string())
    )
}

fn rigidbody(mass: f64) -> String {
    format!(
        "{{\"mass\":{},\"drag\":0.0,\"angular_drag\":0.05,\"use_gravity\":true,\"is_trigger\":false,\"is_kinematic\":true,\"interpolation\":0,\"collision_detection\":0,\"sleep_threshold\":0.005,\"sleep_angular_threshold\":0.025,\"solver_iterations\":null,\"solver_velocity_iterations\":null,\"max_angular_velocity\":7.0,\"max_depenetration_velocity\":10.0,\"include_layers\":null,\"exclude_layers\":null,\"layer_override_priority\":0}}",
        number(mass)
    )
}

fn box_collider(x: f64, y: f64, z: f64, cx: f64, cy: f64, cz: f64) -> String {
    format!(
        "[{{\"kind\":{{\"Box\":{{\"size\":[{},{},{}],\"center\":[{},{},{}]}}}},\"is_trigger\":false,\"material\":null,\"material_diagnostic\":null,\"geometry_diagnostic\":null}}]",
        number(x),
        number(y),
        number(z),
        number(cx),
        number(cy),
        number(cz)
    )
}

fn friction() -> String {
    "{\"extremum_slip\":0.2,\"extremum_value\":1.0,\"asymptote_slip\":0.8,\"asymptote_value\":0.75,\"stiffness\":1.5}".to_string()
}

fn wheel() -> String {
    format!(
        "[{{\"center\":[0.0,0.0,0.0],\"radius\":0.35,\"mass\":20.0,\"damping\":0.2,\"suspension_distance\":0.3,\"spring\":35000.0,\"damper\":4500.0,\"target_position\":0.5,\"motor_torque\":0.0,\"brake_torque\":0.0,\"steer_angle\":0.0,\"forward_friction\":{},\"sideways_friction\":{}}}]",
        friction(),
        friction()
    )
}

fn tail() -> String {
    "],\"colliders_2d\":[],\"effectors_2d\":[],\"audio\":[],\"cameras\":[],\"mesh_renderers\":[],\"lights\":[],\"environment\":null,\"sprites\":[],\"particles\":[],\"trails\":[],\"animators\":[],\"nav_agents\":[],\"nav_obstacles\":[],\"nav_links\":[],\"nav_surfaces\":[],\"terrains\":[],\"canvases\":[],\"rect_transforms\":[],\"ui_elements\":[],\"layout_groups\":[],\"content_size_fitters\":[],\"tilemaps\":[],\"project_settings\":{\"fixed_timestep\":0.02,\"gravity\":[0.0,-9.81,0.0],\"axes\":[],\"identity\":{\"company_name\":null,\"product_name\":null,\"bundle_version\":null,\"active_color_space\":0},\"physics\":null,\"physics_2d\":null,\"quality\":{\"current_quality\":0,\"levels\":[],\"per_platform_default_quality\":[]},\"graphics\":null,\"pipeline_assets\":[]}}".to_string()
}

fn scene_json(twin: bool) -> String {
    let mut json = String::from("{\"scene_name\":\"WheelScene\",\"digest\":0,\"nodes\":[");
    json.push_str(&node(0, "Ground", 0.0, 0.0, 0.0, None));
    json.push(',');
    if twin {
        json.push_str(&node(1, "Kart", 0.0, 0.9, 6.0, None));
        for index in 0..4 {
            json.push(',');
            json.push_str(&node(
                index + 2,
                &format!("Wheel{index}"),
                0.0,
                -0.35,
                0.0,
                Some(1),
            ));
        }
    } else {
        json.push_str(&node(1, "Kart", 0.0, 0.9, 0.0, None));
        json.push(',');
        json.push_str(&node(2, "Wheel0", -0.8, -0.35, 0.6, Some(1)));
        json.push(',');
        json.push_str(&node(3, "Wheel1", 0.8, -0.35, 0.6, Some(1)));
        json.push(',');
        json.push_str(&node(4, "Wheel2", -0.8, -0.35, -0.6, Some(1)));
        json.push(',');
        json.push_str(&node(5, "Wheel3", 0.8, -0.35, -0.6, Some(1)));
    }
    json.push_str("],\"scripts\":[],\"bodies\":[");
    json.push_str(&body(
        0,
        None,
        Some(box_collider(20.0, 1.0, 20.0, 0.0, -0.5, 0.0)),
        None,
    ));
    json.push(',');
    json.push_str(&body(
        1,
        Some(rigidbody(100.0)),
        Some(box_collider(0.4, 0.4, 0.4, 0.0, 0.0, 0.0)),
        None,
    ));
    for index in 0..4 {
        json.push(',');
        json.push_str(&body(index + 2, None, None, Some(wheel())));
    }
    json.push_str(&tail());
    json
}

fn checksum(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn cooked_bytes(json: &str) -> Vec<u8> {
    let payload = json.as_bytes();
    let mut bytes = vec![0u8; 48 + payload.len()];
    bytes[0] = b'U';
    bytes[1] = b'C';
    bytes[2] = b'S';
    bytes[3] = b'N';
    bytes[4] = 5;
    bytes[8..16].copy_from_slice(&(payload.len() as u64).to_le_bytes());
    bytes[16..24].copy_from_slice(&checksum(payload).to_le_bytes());
    bytes[48..].copy_from_slice(payload);
    bytes
}

fn write_scene(name: &str, json: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("unitas_twin_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{name}.ucsn"));
    std::fs::write(&path, cooked_bytes(json))?;
    Ok(path)
}

fn entity_by_name(runtime: &Runtime, name: &str) -> Result<EntityId, Box<dyn Error>> {
    let graph = runtime
        .scene_graph()
        .ok_or("the cooked scene has no scene graph")?;
    for id in graph.breadth_first_order() {
        if let Some(entity) = graph.entity(id)
            && entity.name == name
        {
            return Ok(id);
        }
    }
    Err(format!("no entity named {name}").into())
}

fn driven_kart(twin: bool) -> Result<(Runtime, EntityId), Box<dyn Error>> {
    let path = write_scene(if twin { "twin" } else { "spread" }, &scene_json(twin))?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&path)?;
    let kart = entity_by_name(&runtime, "Kart")?;
    Ok((runtime, kart))
}

fn drive_second_wheel(runtime: &mut Runtime, kart: EntityId) -> Result<(), Box<dyn Error>> {
    let physics = runtime.physics_mut();
    let vehicle = physics
        .vehicle_mut(kart)
        .ok_or("the kart was not cooked into a wheel vehicle")?;
    if vehicle.wheels().len() != 4 {
        return Err(format!("the kart owns {} wheels", vehicle.wheels().len()).into());
    }
    let wheel = vehicle
        .wheel_mut(1)
        .ok_or("the kart vehicle has no second wheel")?;
    let desc = wheel.desc_mut();
    *desc = desc.with_motor_torque(MOTOR_TORQUE);
    for _ in 0..TICK_COUNT {
        runtime.tick(TICK_DELTA)?;
    }
    Ok(())
}

#[test]
fn coincident_wheels_drive_only_their_own_native_wheel() -> Result<(), Box<dyn Error>> {
    let (mut runtime, kart) = driven_kart(true)?;
    drive_second_wheel(&mut runtime, kart)?;
    let physics = runtime.physics_mut();
    let vehicle = physics
        .vehicle(kart)
        .ok_or("the kart vehicle was dropped")?;
    for (index, wheel) in vehicle.wheels().iter().enumerate() {
        if index == 1 {
            assert!(
                wheel.rpm() > 0.0,
                "the driven wheel of the coincident kart did not spin: rpm {}",
                wheel.rpm()
            );
        } else {
            assert_eq!(
                wheel.rpm(),
                0.0,
                "the undriven wheel {index} of the coincident kart spun: rpm {}",
                wheel.rpm()
            );
        }
    }
    Ok(())
}

#[test]
fn a_spread_wheelbase_drives_the_wheel_that_carries_the_torque() -> Result<(), Box<dyn Error>> {
    let (mut runtime, kart) = driven_kart(false)?;
    drive_second_wheel(&mut runtime, kart)?;
    let physics = runtime.physics_mut();
    let vehicle = physics
        .vehicle(kart)
        .ok_or("the kart vehicle was dropped")?;
    assert!(
        vehicle
            .wheel(1)
            .ok_or("the kart vehicle has no second wheel")?
            .rpm()
            > 0.0,
        "the driven wheel of the spread kart did not spin"
    );
    for index in [0, 2, 3] {
        assert_eq!(
            vehicle
                .wheel(index)
                .ok_or("the kart vehicle lost a wheel")?
                .rpm(),
            0.0,
            "the undriven wheel {index} of the spread kart spun"
        );
    }
    Ok(())
}
