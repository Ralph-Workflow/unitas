use serde_json::{Map, Value, json};
use unitas_animation::{AnimatorController, ParameterValue};
use unitas_core::EntityId;

use super::{ToolContext, ToolError, ToolSpec};
use crate::animation::AnimationWorld;

const GET_STATE: &str = "animator.get_state";
const SET_PARAMETER: &str = "animator.set_parameter";

pub(crate) fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: GET_STATE,
            description: "Report the animator controller, current state, and parameter values for an entity",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "entity": {
                        "type": "integer",
                        "minimum": 0,
                        "description": "Entity id; omit to report every animator",
                    },
                },
            }),
        },
        ToolSpec {
            name: SET_PARAMETER,
            description: "Set a float, int, bool, or trigger parameter on an animator controller",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "entity": { "type": "integer", "minimum": 0 },
                    "name": { "type": "string", "minLength": 1 },
                    "type": { "type": "string", "enum": ["float", "int", "bool", "trigger"] },
                    "value": { "type": ["number", "integer", "boolean"] },
                },
                "required": ["entity", "name", "type"],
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
        GET_STATE => Some(get_state(context, arguments)),
        SET_PARAMETER => Some(set_parameter(context, arguments)),
        _ => None,
    }
}

fn get_state(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    match object.get("entity") {
        None | Some(Value::Null) => {
            let world = &context.runtime.animation;
            let animators: Vec<Value> = world
                .entities()
                .iter()
                .filter_map(|entity| animator_report(world, *entity).ok())
                .collect();
            Ok(json!({ "animators": animators }))
        }
        Some(value) => {
            let entity = entity_argument(value)?;
            animator_report(&context.runtime.animation, entity)
        }
    }
}

fn animator_report(world: &AnimationWorld, entity: EntityId) -> Result<Value, ToolError> {
    let Some(entry) = world.entry(entity) else {
        return Err(ToolError::InvalidArgument(format!(
            "entity {} has no animator",
            entity.as_u64()
        )));
    };
    let controller_handle = entry.controller_handle;
    let info = world.state_info(entity).map_err(ToolError::Runtime)?;
    let controller = world.controller(controller_handle).ok_or_else(|| {
        ToolError::Runtime(format!(
            "animator controller {controller_handle} not found for entity {}",
            entity.as_u64()
        ))
    })?;
    Ok(json!({
        "entity": entity.as_u64(),
        "controller": controller.name,
        "state": info.state_name,
        "normalized_time": info.normalized_time,
        "parameters": parameter_snapshot(world, entity, controller),
    }))
}

fn parameter_snapshot(
    world: &AnimationWorld,
    entity: EntityId,
    controller: &AnimatorController,
) -> Value {
    let mut parameters = Map::new();
    for parameter in &controller.parameters {
        let current = match parameter.default_value {
            ParameterValue::Float(_) => world
                .get_float(entity, &parameter.name)
                .ok()
                .map(ParameterValue::Float),
            ParameterValue::Int(_) => {
                world.get_int(entity, &parameter.name).ok().map(ParameterValue::Int)
            }
            ParameterValue::Bool(_) => world
                .get_bool(entity, &parameter.name)
                .ok()
                .map(ParameterValue::Bool),
            ParameterValue::Trigger(_) => trigger_value(world, entity, &parameter.name),
        };
        let value = match current {
            Some(current) => parameter_value(&current),
            None => parameter_value(&parameter.default_value),
        };
        parameters.insert(parameter.name.clone(), value);
    }
    Value::Object(parameters)
}

fn parameter_value(value: &ParameterValue) -> Value {
    match value {
        ParameterValue::Float(value) => Value::from(*value),
        ParameterValue::Int(value) => Value::from(*value),
        ParameterValue::Bool(value) => Value::from(*value),
        ParameterValue::Trigger(value) => Value::from(*value),
    }
}

fn trigger_value(world: &AnimationWorld, entity: EntityId, name: &str) -> Option<ParameterValue> {
    world
        .entry(entity)
        .and_then(|entry| entry.animator.as_ref())
        .and_then(|animator| animator.is_trigger_set(name))
        .map(ParameterValue::Trigger)
}

fn set_parameter(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    let entity = entity_argument(
        object
            .get("entity")
            .ok_or_else(|| ToolError::InvalidArgument("entity is required".to_string()))?,
    )?;
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::InvalidArgument("name is required".to_string()))?;
    if name.trim().is_empty() {
        return Err(ToolError::InvalidArgument(
            "name must not be empty".to_string(),
        ));
    }
    let parameter_type = object
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::InvalidArgument("type is required".to_string()))?;
    let world = &mut context.runtime.animation;
    match parameter_type {
        "float" => {
            let value = object
                .get("value")
                .and_then(Value::as_f64)
                .ok_or_else(|| {
                    ToolError::InvalidArgument(
                        "value must be a number for a float parameter".to_string(),
                    )
                })?;
            world
                .set_float(entity, name, value as f32)
                .map_err(ToolError::InvalidArgument)?;
            let current = world.get_float(entity, name).map_err(ToolError::Runtime)?;
            Ok(json!({
                "entity": entity.as_u64(),
                "name": name,
                "type": "float",
                "value": current,
            }))
        }
        "int" => {
            let value = object
                .get("value")
                .and_then(Value::as_i64)
                .ok_or_else(|| {
                    ToolError::InvalidArgument(
                        "value must be an integer for an int parameter".to_string(),
                    )
                })?;
            let narrowed = i32::try_from(value).map_err(|_| {
                ToolError::InvalidArgument(
                    "int parameter value must fit in a 32-bit integer".to_string(),
                )
            })?;
            world
                .set_int(entity, name, narrowed)
                .map_err(ToolError::InvalidArgument)?;
            let current = world.get_int(entity, name).map_err(ToolError::Runtime)?;
            Ok(json!({
                "entity": entity.as_u64(),
                "name": name,
                "type": "int",
                "value": current,
            }))
        }
        "bool" => {
            let value = object
                .get("value")
                .and_then(Value::as_bool)
                .ok_or_else(|| {
                    ToolError::InvalidArgument(
                        "value must be a boolean for a bool parameter".to_string(),
                    )
                })?;
            world
                .set_bool(entity, name, value)
                .map_err(ToolError::InvalidArgument)?;
            let current = world.get_bool(entity, name).map_err(ToolError::Runtime)?;
            Ok(json!({
                "entity": entity.as_u64(),
                "name": name,
                "type": "bool",
                "value": current,
            }))
        }
        "trigger" => {
            if object.contains_key("value") {
                return Err(ToolError::InvalidArgument(
                    "value must not be supplied for a trigger parameter".to_string(),
                ));
            }
            world
                .set_trigger(entity, name)
                .map_err(ToolError::InvalidArgument)?;
            Ok(json!({
                "entity": entity.as_u64(),
                "name": name,
                "type": "trigger",
                "value": true,
            }))
        }
        other => Err(ToolError::InvalidArgument(format!(
            "unknown parameter type '{other}'"
        ))),
    }
}

fn arguments_object(arguments: &Value) -> Result<&Map<String, Value>, ToolError> {
    arguments
        .as_object()
        .ok_or_else(|| ToolError::InvalidArgument("arguments must be an object".to_string()))
}

fn entity_argument(value: &Value) -> Result<EntityId, ToolError> {
    let raw = value.as_u64().ok_or_else(|| {
        ToolError::InvalidArgument("entity must be an unsigned 64-bit integer".to_string())
    })?;
    Ok(EntityId::new(raw))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Runtime;
    use unitas_animation::{AnimationClip, AnimatorState, ParameterDef, StateMotion, WrapMode};

    const ENTITY: u64 = 42;

    fn controller() -> AnimatorController {
        let clip = AnimationClip::new(
            "Idle",
            1.0,
            60.0,
            WrapMode::Loop,
            Vec::new(),
            Vec::new(),
        );
        AnimatorController::new(
            "Base Layer",
            vec![
                ParameterDef::float("Speed", 1.0),
                ParameterDef::int("Count", 0),
                ParameterDef::bool("Jump", false),
                ParameterDef::trigger("Fire"),
            ],
            vec![AnimatorState::new("Idle", StateMotion::Clip(clip))],
            0,
            Vec::new(),
        )
    }

    fn runtime_with_animator() -> Result<Runtime, String> {
        let mut runtime = Runtime::new().map_err(|error| error.to_string())?;
        let entity = runtime.ensure_animator(ENTITY);
        let handle = runtime.animation_mut().register_controller(controller());
        runtime.set_animator_controller(entity, handle)?;
        Ok(runtime)
    }

    fn call(runtime: &mut Runtime, name: &str, arguments: &Value) -> Result<Value, ToolError> {
        let mut context = ToolContext {
            runtime,
            session: None,
        };
        match super::invoke(name, &mut context, arguments) {
            Some(result) => result,
            None => Err(ToolError::UnknownTool(name.to_string())),
        }
    }

    fn describe(result: &Result<Value, ToolError>) -> String {
        match result {
            Ok(value) => format!("ok {value}"),
            Err(error) => format!("{} {}", error_kind(error), error.message()),
        }
    }

    fn error_kind(error: &ToolError) -> &'static str {
        match error {
            ToolError::InvalidArgument(_) => "invalid_argument",
            ToolError::UnknownTool(_) => "unknown_tool",
            ToolError::Unsupported(_) => "unsupported",
            ToolError::Runtime(_) => "runtime",
        }
    }

    fn parameters(report: &Value) -> Map<String, Value> {
        match report.get("parameters").and_then(Value::as_object) {
            Some(parameters) => parameters.clone(),
            None => Map::new(),
        }
    }

    #[test]
    fn get_state_reports_controller_state_and_parameters() -> Result<(), String> {
        let mut runtime = runtime_with_animator()?;
        runtime.animation_mut().tick(0.5);

        let report = call(&mut runtime, GET_STATE, &json!({ "entity": ENTITY }));
        assert!(report.is_ok(), "get_state failed: {}", describe(&report));
        let report = match report {
            Ok(report) => report,
            Err(error) => return Err(error.message()),
        };

        assert_eq!(report.get("entity").and_then(Value::as_u64), Some(ENTITY));
        assert_eq!(
            report.get("controller").and_then(Value::as_str),
            Some("Base Layer")
        );
        assert_eq!(report.get("state").and_then(Value::as_str), Some("Idle"));
        let normalized = report
            .get("normalized_time")
            .and_then(Value::as_f64)
            .unwrap_or_default();
        assert!(normalized > 0.0, "normalized time: {normalized}");
        assert!(normalized <= 1.0, "normalized time: {normalized}");

        let parameters = parameters(&report);
        assert_eq!(
            parameters.get("Speed").and_then(Value::as_f64),
            Some(1.0),
            "parameters {parameters:?}"
        );
        assert_eq!(parameters.get("Count").and_then(Value::as_i64), Some(0));
        assert_eq!(parameters.get("Jump").and_then(Value::as_bool), Some(false));
        assert_eq!(parameters.get("Fire").and_then(Value::as_bool), Some(false));
        Ok(())
    }

    #[test]
    fn set_parameter_updates_values_reported_by_get_state() -> Result<(), String> {
        let mut runtime = runtime_with_animator()?;

        let float = call(
            &mut runtime,
            SET_PARAMETER,
            &json!({ "entity": ENTITY, "name": "Speed", "type": "float", "value": 2.5 }),
        );
        assert!(float.is_ok(), "set float failed: {}", describe(&float));
        let float = match float {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(float.get("entity").and_then(Value::as_u64), Some(ENTITY));
        assert_eq!(float.get("name").and_then(Value::as_str), Some("Speed"));
        assert_eq!(float.get("type").and_then(Value::as_str), Some("float"));
        assert_eq!(float.get("value").and_then(Value::as_f64), Some(2.5));

        let count = call(
            &mut runtime,
            SET_PARAMETER,
            &json!({ "entity": ENTITY, "name": "Count", "type": "int", "value": 7 }),
        );
        assert!(count.is_ok(), "set int failed: {}", describe(&count));

        let jump = call(
            &mut runtime,
            SET_PARAMETER,
            &json!({ "entity": ENTITY, "name": "Jump", "type": "bool", "value": true }),
        );
        assert!(jump.is_ok(), "set bool failed: {}", describe(&jump));

        let fire = call(
            &mut runtime,
            SET_PARAMETER,
            &json!({ "entity": ENTITY, "name": "Fire", "type": "trigger" }),
        );
        assert!(fire.is_ok(), "set trigger failed: {}", describe(&fire));
        let fire = match fire {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(fire.get("type").and_then(Value::as_str), Some("trigger"));
        assert_eq!(fire.get("value").and_then(Value::as_bool), Some(true));

        let report = call(&mut runtime, GET_STATE, &json!({ "entity": ENTITY }));
        assert!(report.is_ok(), "get_state failed: {}", describe(&report));
        let report = match report {
            Ok(report) => report,
            Err(error) => return Err(error.message()),
        };
        let parameters = parameters(&report);
        assert_eq!(
            parameters.get("Speed").and_then(Value::as_f64),
            Some(2.5),
            "parameters {parameters:?}"
        );
        assert_eq!(parameters.get("Count").and_then(Value::as_i64), Some(7));
        assert_eq!(parameters.get("Jump").and_then(Value::as_bool), Some(true));
        assert_eq!(parameters.get("Fire").and_then(Value::as_bool), Some(true));
        Ok(())
    }

    #[test]
    fn set_parameter_rejects_invalid_arguments() -> Result<(), String> {
        let mut runtime = runtime_with_animator()?;

        let wrong_type = call(
            &mut runtime,
            SET_PARAMETER,
            &json!({ "entity": ENTITY, "name": "Count", "type": "float", "value": 1.0 }),
        );
        assert!(
            matches!(wrong_type, Err(ToolError::InvalidArgument(_))),
            "wrong type: {}",
            describe(&wrong_type)
        );

        let missing_name = call(
            &mut runtime,
            SET_PARAMETER,
            &json!({ "entity": ENTITY, "type": "float", "value": 1.0 }),
        );
        assert!(
            matches!(missing_name, Err(ToolError::InvalidArgument(_))),
            "missing name: {}",
            describe(&missing_name)
        );

        let missing_entity = call(
            &mut runtime,
            SET_PARAMETER,
            &json!({ "name": "Speed", "type": "float", "value": 1.0 }),
        );
        assert!(
            matches!(missing_entity, Err(ToolError::InvalidArgument(_))),
            "missing entity: {}",
            describe(&missing_entity)
        );

        let unknown_type = call(
            &mut runtime,
            SET_PARAMETER,
            &json!({ "entity": ENTITY, "name": "Speed", "type": "quaternion", "value": 1.0 }),
        );
        assert!(
            matches!(unknown_type, Err(ToolError::InvalidArgument(_))),
            "unknown type: {}",
            describe(&unknown_type)
        );

        let trigger_value = call(
            &mut runtime,
            SET_PARAMETER,
            &json!({ "entity": ENTITY, "name": "Fire", "type": "trigger", "value": true }),
        );
        assert!(
            matches!(trigger_value, Err(ToolError::InvalidArgument(_))),
            "trigger value: {}",
            describe(&trigger_value)
        );
        Ok(())
    }

    #[test]
    fn get_state_rejects_unknown_entities_and_lists_animators() -> Result<(), String> {
        let mut runtime = runtime_with_animator()?;

        let unknown = call(&mut runtime, GET_STATE, &json!({ "entity": 9999 }));
        assert!(
            matches!(unknown, Err(ToolError::InvalidArgument(_))),
            "unknown entity: {}",
            describe(&unknown)
        );

        let list = call(&mut runtime, GET_STATE, &json!({}));
        assert!(list.is_ok(), "list failed: {}", describe(&list));
        let list = match list {
            Ok(list) => list,
            Err(error) => return Err(error.message()),
        };
        let animators = match list.get("animators").and_then(Value::as_array) {
            Some(animators) => animators.clone(),
            None => Vec::new(),
        };
        assert_eq!(animators.len(), 1, "animators {animators:?}");
        let first = animators.first().cloned().unwrap_or(Value::Null);
        assert_eq!(first.get("entity").and_then(Value::as_u64), Some(ENTITY));
        assert_eq!(
            first.get("controller").and_then(Value::as_str),
            Some("Base Layer")
        );
        assert_eq!(first.get("state").and_then(Value::as_str), Some("Idle"));
        Ok(())
    }
}
