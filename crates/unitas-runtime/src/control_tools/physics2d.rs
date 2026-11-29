use serde_json::{Map, Value, json};

use super::{ToolContext, ToolError, ToolSpec};
use unitas_physics::two_d::ContactFilter2D;

const RAYCAST: &str = "physics2d.raycast";
const WORLD_STATE: &str = "physics2d.world_state";
const SIMULATE: &str = "physics2d.simulate";

pub(crate) fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: RAYCAST,
            description: "Cast a ray against the running 2D physics world",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "origin": {
                        "type": "array",
                        "items": { "type": "number" },
                        "minItems": 2,
                        "maxItems": 2,
                        "description": "World-space ray origin [x, y]",
                    },
                    "direction": {
                        "type": "array",
                        "items": { "type": "number" },
                        "minItems": 2,
                        "maxItems": 2,
                        "description": "World-space ray direction [x, y]",
                    },
                    "max_distance": { "type": "number" },
                    "layer_mask": { "type": "integer" },
                },
                "required": ["origin", "direction"],
            }),
        },
        ToolSpec {
            name: WORLD_STATE,
            description: "Report the running 2D physics world gravity and its dynamic bodies",
            input_schema: json!({
                "type": "object",
                "properties": {},
            }),
        },
        ToolSpec {
            name: SIMULATE,
            description: "Advance the running 2D physics world by a number of fixed steps",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "steps": { "type": "integer", "minimum": 1 },
                    "delta_seconds": { "type": "number", "exclusiveMinimum": 0.0 },
                },
            }),
        },
    ]
}

pub(crate) fn invoke(
    name: &str,
    context: &mut ToolContext<'_>,
    arguments: &Value,
) -> Option<Result<Value, ToolError>> {
    match name {
        RAYCAST => Some(raycast(context, arguments)),
        WORLD_STATE => Some(world_state(context, arguments)),
        SIMULATE => Some(simulate(context, arguments)),
        _ => None,
    }
}

fn arguments_object(arguments: &Value) -> Result<Map<String, Value>, ToolError> {
    arguments
        .as_object()
        .cloned()
        .ok_or_else(|| ToolError::InvalidArgument(String::from("arguments must be a JSON object")))
}

fn vector2(object: &Map<String, Value>, key: &str) -> Result<[f32; 2], ToolError> {
    let values = object.get(key).ok_or_else(|| {
        ToolError::InvalidArgument(format!("{key} is required as a numeric array of 2"))
    })?;
    let items = values
        .as_array()
        .ok_or_else(|| ToolError::InvalidArgument(format!("{key} must be a numeric array of 2")))?;
    if items.len() != 2 {
        return Err(ToolError::InvalidArgument(format!(
            "{key} must hold exactly 2 numbers, got {}",
            items.len()
        )));
    }
    let mut parsed = [0.0f32; 2];
    for (index, item) in items.iter().enumerate() {
        let number = item.as_f64().ok_or_else(|| {
            ToolError::InvalidArgument(format!("{key}[{index}] must be a number"))
        })?;
        parsed[index] = number as f32;
    }
    Ok(parsed)
}

fn optional_number(object: &Map<String, Value>, key: &str, default: f32) -> Result<f32, ToolError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value
            .as_f64()
            .map(|number| number as f32)
            .ok_or_else(|| ToolError::InvalidArgument(format!("{key} must be a number"))),
    }
}

fn optional_integer(
    object: &Map<String, Value>,
    key: &str,
    default: u32,
) -> Result<u32, ToolError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(default),
        // A layer mask is Unity's 32-bit bitmask: -1 (all layers) must parse
        // to u32::MAX, matching the editor tool's forwarded sentinel.
        Some(value) => i32::try_from(value.as_i64().ok_or_else(|| {
            ToolError::InvalidArgument(format!("{key} must be an integer layer mask"))
        })?)
        .map(|mask| mask as u32)
        .map_err(|_| ToolError::InvalidArgument(format!("{key} must be an integer layer mask"))),
    }
}

fn world_state(context: &mut ToolContext<'_>, _arguments: &Value) -> Result<Value, ToolError> {
    let physics = &context.runtime.physics;
    let summary = physics.summary();
    let mut bodies = Vec::new();
    for entity in physics.registered_bodies_2d() {
        let Some(id) = physics.body_id_2d(entity) else {
            continue;
        };
        let Some(snapshot) = physics.inspect_body_2d(id) else {
            continue;
        };
        bodies.push(json!({
            "entity": entity.value(),
            "body_type": format!("{:?}", snapshot.body_type),
            "position": [snapshot.position[0], snapshot.position[1]],
            "rotation": snapshot.rotation,
            "linear_velocity": [
                snapshot.linear_velocity[0],
                snapshot.linear_velocity[1],
            ],
            "simulated": snapshot.simulated,
            "sleeping": snapshot.sleeping,
        }));
    }
    Ok(json!({
        "gravity": [summary.gravity_2d[0], summary.gravity_2d[1]],
        "bodies": bodies,
    }))
}

fn raycast(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    let origin = vector2(&object, "origin")?;
    let direction = vector2(&object, "direction")?;
    let max_distance = optional_number(&object, "max_distance", f32::INFINITY)?;
    let layer_mask = optional_integer(&object, "layer_mask", u32::MAX)?;

    let filter = if layer_mask == u32::MAX {
        ContactFilter2D::no_filter()
    } else {
        ContactFilter2D::no_filter().with_layer_mask(layer_mask)
    };
    let hits = context
        .runtime
        .physics
        .raycast_2d(origin, direction, max_distance, filter);
    let hits: Vec<Value> = hits
        .iter()
        .map(|hit| {
            json!({
                "game_object": hit.game_object.value(),
                "collider": hit.collider.as_u64(),
                "point": [hit.point[0], hit.point[1]],
                "normal": [hit.normal[0], hit.normal[1]],
                "distance": hit.distance,
                "fraction": hit.fraction,
            })
        })
        .collect();
    Ok(json!({ "hits": hits }))
}

fn simulate(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    let steps = match object.get("steps") {
        None | Some(Value::Null) => 1u64,
        Some(value) => value.as_u64().filter(|steps| *steps >= 1).ok_or_else(|| {
            ToolError::InvalidArgument(String::from("steps must be a positive integer"))
        })?,
    };
    let delta_seconds = match object.get("delta_seconds") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let delta = value.as_f64().filter(|delta| *delta > 0.0).ok_or_else(|| {
                ToolError::InvalidArgument(String::from("delta_seconds must be a positive number"))
            })?;
            Some(delta as f32)
        }
    };

    let mut stepped = 0u64;
    for _ in 0..steps {
        let step_delta = delta_seconds.unwrap_or(context.runtime.fixed_timestep() as f32);
        context.runtime.physics_mut().step_2d(step_delta);
        stepped += 1;
    }
    Ok(json!({ "steps": stepped }))
}
