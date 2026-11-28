use serde_json::{Map, Value, json};
use unitas_core::EntityId;
use unitas_physics::particles::StopAction;

use super::{ToolContext, ToolError, ToolSpec};

const STATISTICS: &str = "particles.statistics";
const SET_EMISSION: &str = "particles.set_emission";

pub(crate) fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: STATISTICS,
            description: "Report the alive particle count, emission enabled flag, and seed for a particle system",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "entity": {
                        "type": "integer",
                        "minimum": 0,
                        "description": "Entity id; omit to report every system in the active scene",
                    },
                },
            }),
        },
        ToolSpec {
            name: SET_EMISSION,
            description: "Enable or disable particle emission for a particle system",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "entity": { "type": "integer", "minimum": 0 },
                    "enabled": { "type": "boolean" },
                },
                "required": ["entity", "enabled"],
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
        STATISTICS => Some(statistics(context, arguments)),
        SET_EMISSION => Some(set_emission(context, arguments)),
        _ => None,
    }
}

fn statistics(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    let world = &context.runtime.particles;
    match object.get("entity") {
        None | Some(Value::Null) => {
            let entities = scene_particle_entities(&context.runtime);
            let systems: Vec<Value> = entities
                .iter()
                .filter_map(|entity| system_report(world, *entity).ok())
                .collect();
            Ok(json!({ "systems": systems }))
        }
        Some(value) => {
            let entity = entity_argument(value)?;
            system_report(world, entity)
        }
    }
}

fn system_report(
    world: &crate::particles::ParticleRuntimeWorld,
    entity: EntityId,
) -> Result<Value, ToolError> {
    let Some(system) = world.system(entity) else {
        return Err(ToolError::InvalidArgument(format!(
            "entity {} has no particle system",
            entity.as_u64()
        )));
    };
    Ok(json!({
        "entity": entity.as_u64(),
        "alive_count": system.get_particles().len(),
        "emission_enabled": system.is_emitting(),
        "seed": system.seed(),
    }))
}

fn set_emission(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    let entity = entity_argument(
        object
            .get("entity")
            .ok_or_else(|| ToolError::InvalidArgument("entity is required".to_string()))?,
    )?;
    let enabled = object
        .get("enabled")
        .and_then(Value::as_bool)
        .ok_or_else(|| ToolError::InvalidArgument("enabled is required".to_string()))?;
    let world = &mut context.runtime.particles;
    if world.system(entity).is_none() {
        return Err(ToolError::InvalidArgument(format!(
            "entity {} has no particle system",
            entity.as_u64()
        )));
    }
    if enabled {
        world.play(entity);
    } else {
        world.stop(entity, StopAction::None);
    }
    system_report(world, entity)
}

fn scene_particle_entities(runtime: &crate::Runtime) -> Vec<EntityId> {
    let Some(index) = runtime.active_scene else {
        return Vec::new();
    };
    runtime
        .scenes
        .get(index)
        .map(|scene| scene.particles.clone())
        .unwrap_or_default()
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

    const ENTITY: u64 = 42;
    const SEED: u64 = 0x5EED;
    const STEP: f32 = 0.1;
    const STEADY_STEPS: usize = 30;

    fn runtime_with_particles(seed: u64) -> Result<Runtime, String> {
        let mut runtime = Runtime::new().map_err(|error| error.to_string())?;
        let system = runtime
            .particles_mut()
            .register_system(EntityId::new(ENTITY), seed);
        system.set_looping(true);
        system.set_emission_rate(10.0);
        Ok(runtime)
    }

    fn step(runtime: &mut Runtime, steps: usize) {
        for _ in 0..steps {
            runtime.particles_mut().step_all(STEP, None);
        }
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

    fn alive_count(value: &Value) -> i64 {
        value
            .get("alive_count")
            .and_then(Value::as_i64)
            .unwrap_or(-1)
    }

    fn describe(result: &Result<Value, ToolError>) -> String {
        match result {
            Ok(value) => format!("ok {value}"),
            Err(error) => error.message(),
        }
    }

    #[test]
    fn statistics_reports_deterministic_alive_count_for_fixed_seed() -> Result<(), String> {
        let mut first = runtime_with_particles(SEED)?;
        let mut second = runtime_with_particles(SEED)?;
        step(&mut first, STEADY_STEPS);
        step(&mut second, STEADY_STEPS);

        let report = call(&mut first, STATISTICS, &json!({ "entity": ENTITY }));
        let report = match report {
            Ok(report) => report,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(report.get("entity").and_then(Value::as_u64), Some(ENTITY));
        assert_eq!(report.get("seed").and_then(Value::as_u64), Some(SEED));
        assert_eq!(
            report.get("emission_enabled").and_then(Value::as_bool),
            Some(true)
        );
        let alive = alive_count(&report);
        assert!(alive > 0, "expected live particles, got {report}");
        assert!(
            alive <= 10,
            "steady-state alive count exceeded emission window: {report}"
        );

        let other = call(&mut second, STATISTICS, &json!({ "entity": ENTITY }));
        let other = match other {
            Ok(other) => other,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(
            alive_count(&other),
            alive,
            "same seed must give the same alive count: {other}"
        );
        Ok(())
    }

    #[test]
    fn set_emission_disable_stops_new_particles_and_reenable_resumes() -> Result<(), String> {
        let mut runtime = runtime_with_particles(SEED)?;
        step(&mut runtime, STEADY_STEPS);
        let steady = call(&mut runtime, STATISTICS, &json!({ "entity": ENTITY }));
        let steady = match steady {
            Ok(steady) => steady,
            Err(error) => return Err(error.message()),
        };
        let steady_alive = alive_count(&steady);
        assert!(steady_alive > 0, "expected live particles, got {steady}");

        let disabled = call(
            &mut runtime,
            SET_EMISSION,
            &json!({ "entity": ENTITY, "enabled": false }),
        );
        let disabled = match disabled {
            Ok(disabled) => disabled,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(
            disabled.get("emission_enabled").and_then(Value::as_bool),
            Some(false)
        );

        step(&mut runtime, 20);
        let drained = call(&mut runtime, STATISTICS, &json!({ "entity": ENTITY }));
        let drained = match drained {
            Ok(drained) => drained,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(
            alive_count(&drained),
            0,
            "emission off must drain all particles: {drained}"
        );

        let reenabled = call(
            &mut runtime,
            SET_EMISSION,
            &json!({ "entity": ENTITY, "enabled": true }),
        );
        let reenabled = match reenabled {
            Ok(reenabled) => reenabled,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(
            reenabled.get("emission_enabled").and_then(Value::as_bool),
            Some(true)
        );
        step(&mut runtime, STEADY_STEPS);
        let resumed = call(&mut runtime, STATISTICS, &json!({ "entity": ENTITY }));
        let resumed = match resumed {
            Ok(resumed) => resumed,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(
            alive_count(&resumed),
            steady_alive,
            "re-enable must resume the deterministic steady state: {resumed}"
        );
        Ok(())
    }

    #[test]
    fn statistics_and_set_emission_reject_invalid_arguments() -> Result<(), String> {
        let mut runtime = runtime_with_particles(SEED)?;

        let unknown = call(&mut runtime, STATISTICS, &json!({ "entity": 9999 }));
        assert!(
            matches!(unknown, Err(ToolError::InvalidArgument(_))),
            "unknown entity: {}",
            describe(&unknown)
        );

        let no_arguments = call(&mut runtime, STATISTICS, &Value::Null);
        assert!(
            matches!(no_arguments, Err(ToolError::InvalidArgument(_))),
            "null arguments: {}",
            describe(&no_arguments)
        );

        let missing_enabled = call(&mut runtime, SET_EMISSION, &json!({ "entity": ENTITY }));
        assert!(
            matches!(missing_enabled, Err(ToolError::InvalidArgument(_))),
            "missing enabled: {}",
            describe(&missing_enabled)
        );

        let missing_entity = call(&mut runtime, SET_EMISSION, &json!({ "enabled": true }));
        assert!(
            matches!(missing_entity, Err(ToolError::InvalidArgument(_))),
            "missing entity: {}",
            describe(&missing_entity)
        );

        let unknown_entity = call(
            &mut runtime,
            SET_EMISSION,
            &json!({ "entity": 9999, "enabled": true }),
        );
        assert!(
            matches!(unknown_entity, Err(ToolError::InvalidArgument(_))),
            "unknown entity: {}",
            describe(&unknown_entity)
        );
        Ok(())
    }

    #[test]
    fn statistics_without_entity_lists_scene_systems() -> Result<(), String> {
        let mut runtime = runtime_with_particles(SEED)?;

        let list = call(&mut runtime, STATISTICS, &json!({}));
        let list = match list {
            Ok(list) => list,
            Err(error) => return Err(error.message()),
        };
        let systems = match list.get("systems").and_then(Value::as_array) {
            Some(systems) => systems,
            None => return Err("systems missing from report".to_string()),
        };
        assert!(
            systems.is_empty(),
            "no active scene means no listed systems: {list}"
        );
        Ok(())
    }
}
