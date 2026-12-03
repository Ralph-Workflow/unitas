//! Unity `Rigidbody2D` components travel from a `.unity` scene into the
//! cooked scene payload: the parser reads every body property, and the
//! payload carries the bodies under the top-level `rigidbodies_2d` array.

use std::path::PathBuf;

use unitas_asset::cooked_scene::{cook_scene_file, CookedScene};
use unitas_asset::json::JsonValue;
use unitas_asset::scene::scene_physics::parse_scene_physics_2d;
use unitas_asset::unity_yaml;

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rigidbody_2d.unity")
}

fn payload_json(encoded: &[u8]) -> Result<JsonValue, Box<dyn std::error::Error>> {
    let header = 4 + 4 + 8 + 32;
    let length = u64::from_le_bytes(
        encoded[8..16]
            .try_into()
            .map_err(|_| "the cooked payload header is truncated")?,
    ) as usize;
    let payload = encoded
        .get(header..header + length)
        .ok_or("the cooked payload body is truncated")?;
    Ok(unitas_asset::json::parse_bytes(payload)?)
}

#[test]
fn parses_rigidbody_2d_bodies_with_their_unity_properties() -> Result<(), Box<dyn std::error::Error>>
{
    let stream = unity_yaml::parse_file(&fixture_path())?;
    let physics_2d = parse_scene_physics_2d(&stream);
    assert_eq!(physics_2d.rigidbodies.len(), 2);

    let dynamic = &physics_2d.rigidbodies[0];
    assert_eq!(dynamic.entity.as_u64(), 0);
    assert_eq!(dynamic.layer, 8);
    assert_eq!(dynamic.body_type, 0);
    assert!(dynamic.simulated);
    assert_eq!(dynamic.mass, 2.0);
    assert_eq!(dynamic.gravity_scale, 3.0);
    assert_eq!(dynamic.linear_drag, 0.5);
    assert_eq!(dynamic.angular_drag, 0.25);
    assert_eq!(dynamic.interpolation, 1);
    assert_eq!(dynamic.collision_detection, 1);
    assert_eq!(dynamic.sleep_mode, 2);
    assert_eq!(dynamic.constraints, 4);

    // The static body leaves every optional property out and takes the
    // Unity defaults.
    let statik = &physics_2d.rigidbodies[1];
    assert_eq!(statik.entity.as_u64(), 1);
    assert_eq!(statik.layer, 0);
    assert_eq!(statik.body_type, 2);
    assert!(statik.simulated);
    assert_eq!(statik.mass, 1.0);
    assert_eq!(statik.gravity_scale, 1.0);
    assert_eq!(statik.linear_drag, 0.0);
    assert_eq!(statik.angular_drag, 0.0);
    assert_eq!(statik.interpolation, 0);
    assert_eq!(statik.collision_detection, 0);
    assert_eq!(statik.sleep_mode, 1);
    assert_eq!(statik.constraints, 0);

    // The body and its collider name the same entity: both come from the
    // scene's GameObject map.
    assert_eq!(physics_2d.colliders.len(), 1);
    assert_eq!(
        physics_2d.colliders[0].entity.as_u64(),
        dynamic.entity.as_u64()
    );
    Ok(())
}

#[test]
fn cooks_rigidbody_2d_bodies_into_the_payload_and_round_trips(
) -> Result<(), Box<dyn std::error::Error>> {
    let cooked = cook_scene_file(&fixture_path(), None)?;
    assert_eq!(cooked.rigidbodies_2d.len(), 2);

    let dynamic = &cooked.rigidbodies_2d[0];
    assert_eq!(dynamic.body_type, 0);
    assert!(dynamic.simulated);
    assert_eq!(dynamic.mass, 2.0);
    assert_eq!(dynamic.gravity_scale, 3.0);
    assert_eq!(dynamic.linear_drag, 0.5);
    assert_eq!(dynamic.angular_drag, 0.25);
    assert_eq!(dynamic.interpolation, 1);
    assert_eq!(dynamic.collision_detection, 1);
    assert_eq!(dynamic.sleep_mode, 2);
    assert_eq!(dynamic.constraints, 4);

    let statik = &cooked.rigidbodies_2d[1];
    assert_eq!(statik.body_type, 2);
    assert!(statik.simulated);
    assert_eq!(statik.mass, 1.0);
    assert_eq!(statik.gravity_scale, 1.0);
    assert_eq!(statik.sleep_mode, 1);
    assert_eq!(statik.constraints, 0);

    // Every body names the entity of its own GameObject.
    let dynamic_node = cooked
        .nodes
        .iter()
        .find(|node| node.name == "Dynamic")
        .ok_or("the cooked scene carries no Dynamic node")?;
    assert_eq!(dynamic.entity, dynamic_node.id);
    let static_node = cooked
        .nodes
        .iter()
        .find(|node| node.name == "Static")
        .ok_or("the cooked scene carries no Static node")?;
    assert_eq!(statik.entity, static_node.id);

    let encoded = cooked.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded.rigidbodies_2d, cooked.rigidbodies_2d);
    assert_eq!(decoded, cooked);

    // The payload exposes the bodies as a top-level `rigidbodies_2d` array
    // whose records carry exactly the agreed field names.
    let json = payload_json(&encoded)?;
    let bodies = json
        .get("rigidbodies_2d")
        .and_then(JsonValue::as_array)
        .ok_or("the cooked payload carries no rigidbodies_2d array")?;
    assert_eq!(bodies.len(), 2);
    let fields = bodies[0]
        .as_object()
        .ok_or("a cooked rigidbody is not a JSON object")?;
    let mut names: Vec<&str> = fields.iter().map(|(key, _)| key.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec![
            "angular_drag",
            "body_type",
            "collision_detection",
            "constraints",
            "entity",
            "gravity_scale",
            "interpolation",
            "linear_drag",
            "mass",
            "simulated",
            "sleep_mode",
        ]
    );
    assert_eq!(bodies[0].get("mass").and_then(JsonValue::as_f64), Some(2.0));
    assert_eq!(
        bodies[0].get("constraints").and_then(JsonValue::as_i64),
        Some(4)
    );
    assert_eq!(
        bodies[0].get("simulated").and_then(JsonValue::as_bool),
        Some(true)
    );
    Ok(())
}
