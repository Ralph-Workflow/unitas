use serde_json::{Map, Value, json};
use unitas_asset::scene::CollectObjects;
use unitas_core::EntityId;
use unitas_physics::navigation::{
    NavMeshBuildSettings, PathQueryResult, PathQueryStatus, UnreachableReason,
};

use crate::navigation::RuntimeNavMeshSurface;

use super::{ToolContext, ToolError, ToolSpec};

const FIND_PATH: &str = "navigation.find_path";
const AGENT_STATE: &str = "navigation.agent_state";
const SURFACE_INFO: &str = "navigation.surface_info";

pub(crate) fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: FIND_PATH,
            description: "Find a navmesh path between two points, reporting complete, partial, or invalid status with waypoints",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "start": {
                        "type": "array",
                        "items": { "type": "number" },
                        "minItems": 3,
                        "maxItems": 3,
                        "description": "Start position [x, y, z]",
                    },
                    "goal": {
                        "type": "array",
                        "items": { "type": "number" },
                        "minItems": 3,
                        "maxItems": 3,
                        "description": "Goal position [x, y, z]",
                    },
                },
                "required": ["start", "goal"],
            }),
        },
        ToolSpec {
            name: AGENT_STATE,
            description: "Report a navmesh agent's position, on-navmesh state, destination, and next position",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "entity": { "type": "integer", "minimum": 0 },
                },
                "required": ["entity"],
            }),
        },
        ToolSpec {
            name: SURFACE_INFO,
            description: "Report the baked navmesh surfaces: geometry source, build settings, retained baked triangle count, contributor entities, and staleness",
            input_schema: json!({
                "type": "object",
                "properties": {},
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
        FIND_PATH => Some(find_path(context, arguments)),
        AGENT_STATE => Some(agent_state(context, arguments)),
        SURFACE_INFO => Some(surface_info(context, arguments)),
        _ => None,
    }
}

fn find_path(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    let start = vec3_argument(object, "start")?;
    let goal = vec3_argument(object, "goal")?;
    let result = context.runtime.navigation.navmesh().find_path(start, goal);
    let waypoints: Vec<Value> = result.corners.iter().copied().map(vec3_json).collect();
    let status = status_name(result.status);
    let explanation = explanation(&result, waypoints.len());
    Ok(json!({
        "status": status,
        "waypoints": waypoints,
        "explanation": explanation,
    }))
}

fn agent_state(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    let entity = entity_argument(
        object
            .get("entity")
            .ok_or_else(|| ToolError::InvalidArgument("entity is required".to_string()))?,
    )?;
    let world = &context.runtime.navigation;
    let Some(agent) = world.agent(entity) else {
        return Err(ToolError::InvalidArgument(format!(
            "entity {} has no navmesh agent",
            entity.as_u64()
        )));
    };
    Ok(json!({
        "position": vec3_json(agent.position()),
        "is_on_nav_mesh": world.is_on_navmesh(entity),
        "destination": agent.destination().map_or(Value::Null, vec3_json),
        "next_position": vec3_json(agent.next_position()),
    }))
}

fn surface_info(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let _arguments = arguments_object(arguments)?;
    let world = &context.runtime.navigation;
    let stale = world.stale_navmesh_surfaces();
    let world_baked = world.surface_triangles().len();
    let surfaces: Vec<Value> = world
        .navmesh_surfaces()
        .iter()
        .map(|surface| {
            json!({
                "entity": surface.entity.as_u64(),
                "geometry_source": geometry_source_json(surface),
                "settings": settings_json(&surface.settings),
                "baked_triangles": surface.baked_triangles,
                "contributors": surface
                    .contributors
                    .iter()
                    .map(|entity| entity.as_u64())
                    .collect::<Vec<u64>>(),
                "stale": stale.contains(&surface.entity),
            })
        })
        .collect();
    Ok(json!({
        "surfaces": surfaces,
        "navmesh_triangles": world_baked,
    }))
}

fn geometry_source_json(surface: &RuntimeNavMeshSurface) -> Value {
    json!({
        "collect_objects": collect_objects_name(surface.collect_objects),
        "use_geometry": surface.use_geometry,
        "layer_mask": surface.layer_mask,
        "source_triangles": surface.source.len(),
    })
}

fn collect_objects_name(collect_objects: CollectObjects) -> &'static str {
    match collect_objects {
        CollectObjects::All => "all",
        CollectObjects::Volume => "volume",
        CollectObjects::Children => "children",
    }
}

fn settings_json(settings: &NavMeshBuildSettings) -> Value {
    json!({
        "agent_radius": settings.agent_radius,
        "agent_height": settings.agent_height,
        "max_slope": settings.max_slope,
        "cell_size": settings.cell_size,
        "min_region_area": settings.min_region_area,
        "walkable_area": settings.walkable_area,
    })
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

fn vec3_argument(object: &Map<String, Value>, name: &str) -> Result<[f64; 3], ToolError> {
    let value = object
        .get(name)
        .ok_or_else(|| ToolError::InvalidArgument(format!("{name} is required")))?;
    let components = value.as_array().ok_or_else(|| {
        ToolError::InvalidArgument(format!("{name} must be an array of three numbers"))
    })?;
    if components.len() != 3 {
        return Err(ToolError::InvalidArgument(format!(
            "{name} must be an array of three numbers"
        )));
    }
    let mut parsed = [0.0_f64; 3];
    for (index, component) in components.iter().enumerate() {
        let number = component
            .as_f64()
            .filter(|number| number.is_finite())
            .ok_or_else(|| {
                ToolError::InvalidArgument(format!("{name} must be an array of three numbers"))
            })?;
        parsed[index] = number;
    }
    Ok(parsed)
}

fn vec3_json(position: [f64; 3]) -> Value {
    json!([position[0], position[1], position[2]])
}

fn status_name(status: PathQueryStatus) -> &'static str {
    match status {
        PathQueryStatus::Complete => "complete",
        PathQueryStatus::Partial => "partial",
        PathQueryStatus::Invalid => "invalid",
    }
}

fn explanation(result: &PathQueryResult, waypoint_count: usize) -> String {
    match result.status {
        PathQueryStatus::Complete => {
            format!("path complete with {waypoint_count} waypoints")
        }
        PathQueryStatus::Partial => {
            format!("no route to goal; returned partial path with {waypoint_count} waypoints")
        }
        PathQueryStatus::Invalid => match result.unreachable_reason {
            Some(UnreachableReason::StartNotOnNavMesh) => {
                "start position is not on the navmesh".to_string()
            }
            Some(UnreachableReason::GoalNotOnNavMesh) => {
                "goal position is not on the navmesh".to_string()
            }
            Some(UnreachableReason::NoRouteToGoal) => "no route to goal".to_string(),
            None => "path query failed".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Runtime;
    use unitas_core::{ChangeKind, SceneChange};
    use unitas_physics::navigation::{
        NavMesh, NavMeshBuildSettings, NavMeshObstacle, NavMeshTriangle,
    };

    const ENTITY: u64 = 7;
    const SURFACE_ENTITY: u64 = 11;
    const CONTRIBUTOR: u64 = 12;
    const OTHER_CONTRIBUTOR: u64 = 13;
    const SECOND_SURFACE_ENTITY: u64 = 21;

    fn cell(origin: [f64; 3], size: f64, area: u32) -> Vec<NavMeshTriangle> {
        let (x, y, z) = (origin[0], origin[1], origin[2]);
        vec![
            NavMeshTriangle::new([[x, y, z], [x, y, z + size], [x + size, y, z]], area),
            NavMeshTriangle::new(
                [[x + size, y, z], [x, y, z + size], [x + size, y, z + size]],
                area,
            ),
        ]
    }

    fn row(origin: [f64; 3], cells: usize, size: f64, area: u32) -> Vec<NavMeshTriangle> {
        let mut triangles = Vec::new();
        for index in 0..cells {
            let x = origin[0] + index as f64 * size;
            triangles.extend(cell([x, origin[1], origin[2]], size, area));
        }
        triangles
    }

    fn two_strip_layout() -> Vec<NavMeshTriangle> {
        let mut triangles = row([0.0, 0.0, 0.0], 4, 1.0, 1);
        triangles.extend(row([0.0, 0.0, 2.0], 4, 1.0, 0));
        triangles.extend(cell([0.0, 0.0, 1.0], 1.0, 0));
        triangles.extend(cell([3.0, 0.0, 1.0], 1.0, 0));
        triangles
    }

    fn runtime_with_navmesh(triangles: &[NavMeshTriangle]) -> Result<Runtime, String> {
        let mut runtime = Runtime::new().map_err(|error| error.to_string())?;
        let navmesh = NavMesh::build(triangles, &[]).map_err(|error| error.to_string())?;
        runtime.navigation_mut().set_navmesh(navmesh);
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
            Err(error) => error.message(),
        }
    }

    fn status_of(result: Result<Value, ToolError>) -> Result<String, String> {
        match result {
            Ok(value) => value
                .get("status")
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| "missing status".to_string()),
            Err(error) => Err(error.message()),
        }
    }

    #[test]
    fn find_path_reports_complete_status_with_waypoints() -> Result<(), String> {
        let mut runtime = runtime_with_navmesh(&row([0.0, 0.0, 0.0], 4, 1.0, 0))?;

        let result = call(
            &mut runtime,
            FIND_PATH,
            &json!({ "start": [0.5, 0.0, 0.5], "goal": [3.5, 0.0, 0.5] }),
        );
        assert!(result.is_ok(), "find_path failed: {}", describe(&result));
        let result = match result {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };

        assert_eq!(
            result.get("status").and_then(Value::as_str),
            Some("complete")
        );
        let waypoints = match result.get("waypoints").and_then(Value::as_array) {
            Some(waypoints) => waypoints,
            None => return Err("missing waypoints".to_string()),
        };
        assert!(waypoints.len() >= 2, "waypoints {waypoints:?}");
        let first = waypoints
            .first()
            .and_then(Value::as_array)
            .and_then(|components| components.first())
            .and_then(Value::as_f64);
        assert_eq!(first, Some(0.5));
        let last = waypoints
            .last()
            .and_then(Value::as_array)
            .and_then(|components| components.first())
            .and_then(Value::as_f64);
        assert_eq!(last, Some(3.5));
        let explanation = result.get("explanation").and_then(Value::as_str);
        assert!(explanation.is_some_and(|text| !text.is_empty()));
        Ok(())
    }

    #[test]
    fn find_path_reports_partial_status_when_route_is_blocked() -> Result<(), String> {
        let mut runtime = runtime_with_navmesh(&two_strip_layout())?;
        runtime
            .navigation_mut()
            .add_obstacle(NavMeshObstacle::carving_box(
                [2.0, 0.0, 1.5],
                [2.0, 1.0, 0.6],
            ))
            .map_err(|error| error.to_string())?;

        let result = call(
            &mut runtime,
            FIND_PATH,
            &json!({ "start": [0.5, 0.0, 0.5], "goal": [0.5, 0.0, 2.5] }),
        );
        assert!(result.is_ok(), "find_path failed: {}", describe(&result));
        let result = match result {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };

        assert_eq!(
            result.get("status").and_then(Value::as_str),
            Some("partial")
        );
        let waypoints = match result.get("waypoints").and_then(Value::as_array) {
            Some(waypoints) => waypoints,
            None => return Err("missing waypoints".to_string()),
        };
        assert!(!waypoints.is_empty(), "partial path has no waypoints");
        let explanation = result
            .get("explanation")
            .and_then(Value::as_str)
            .ok_or_else(|| "missing explanation".to_string())?;
        assert!(
            explanation.contains("no route"),
            "explanation {explanation}"
        );
        Ok(())
    }

    #[test]
    fn find_path_reports_invalid_status_when_start_is_off_navmesh() -> Result<(), String> {
        let mut runtime = runtime_with_navmesh(&row([0.0, 0.0, 0.0], 4, 1.0, 0))?;

        let result = call(
            &mut runtime,
            FIND_PATH,
            &json!({ "start": [0.5, 5.0, 0.5], "goal": [3.5, 0.0, 0.5] }),
        );
        assert!(result.is_ok(), "find_path failed: {}", describe(&result));
        let result = match result {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };

        assert_eq!(
            result.get("status").and_then(Value::as_str),
            Some("invalid")
        );
        let waypoints = match result.get("waypoints").and_then(Value::as_array) {
            Some(waypoints) => waypoints,
            None => return Err("missing waypoints".to_string()),
        };
        assert!(waypoints.is_empty(), "waypoints {waypoints:?}");
        let explanation = result
            .get("explanation")
            .and_then(Value::as_str)
            .ok_or_else(|| "missing explanation".to_string())?;
        assert!(explanation.contains("start"), "explanation {explanation}");
        Ok(())
    }

    #[test]
    fn find_path_statuses_are_pairwise_distinct() -> Result<(), String> {
        let mut runtime = runtime_with_navmesh(&two_strip_layout())?;
        runtime
            .navigation_mut()
            .add_obstacle(NavMeshObstacle::carving_box(
                [2.0, 0.0, 1.5],
                [2.0, 1.0, 0.6],
            ))
            .map_err(|error| error.to_string())?;

        let complete_call = call(
            &mut runtime,
            FIND_PATH,
            &json!({ "start": [0.5, 0.0, 0.5], "goal": [3.5, 0.0, 0.5] }),
        );
        let complete = status_of(complete_call)?;
        let partial_call = call(
            &mut runtime,
            FIND_PATH,
            &json!({ "start": [0.5, 0.0, 0.5], "goal": [0.5, 0.0, 2.5] }),
        );
        let partial = status_of(partial_call)?;
        let invalid_call = call(
            &mut runtime,
            FIND_PATH,
            &json!({ "start": [0.5, 5.0, 0.5], "goal": [0.5, 0.0, 0.5] }),
        );
        let invalid = status_of(invalid_call)?;

        assert_eq!(complete, "complete");
        assert_eq!(partial, "partial");
        assert_eq!(invalid, "invalid");
        assert_ne!(complete, partial);
        assert_ne!(complete, invalid);
        assert_ne!(partial, invalid);
        Ok(())
    }

    #[test]
    fn find_path_rejects_malformed_arguments() -> Result<(), String> {
        let mut runtime = runtime_with_navmesh(&row([0.0, 0.0, 0.0], 2, 1.0, 0))?;

        let missing_goal = call(
            &mut runtime,
            FIND_PATH,
            &json!({ "start": [0.5, 0.0, 0.5] }),
        );
        assert!(
            matches!(missing_goal, Err(ToolError::InvalidArgument(_))),
            "missing goal: {}",
            describe(&missing_goal)
        );

        let wrong_length = call(
            &mut runtime,
            FIND_PATH,
            &json!({ "start": [0.5, 0.0], "goal": [1.5, 0.0, 0.5] }),
        );
        assert!(
            matches!(wrong_length, Err(ToolError::InvalidArgument(_))),
            "wrong length: {}",
            describe(&wrong_length)
        );

        let non_number = call(
            &mut runtime,
            FIND_PATH,
            &json!({ "start": [0.5, "0", 0.5], "goal": [1.5, 0.0, 0.5] }),
        );
        assert!(
            matches!(non_number, Err(ToolError::InvalidArgument(_))),
            "non number: {}",
            describe(&non_number)
        );

        let not_an_object = call(&mut runtime, FIND_PATH, &json!([]));
        assert!(
            matches!(not_an_object, Err(ToolError::InvalidArgument(_))),
            "not an object: {}",
            describe(&not_an_object)
        );
        Ok(())
    }

    #[test]
    fn agent_state_reports_position_destination_and_next_position() -> Result<(), String> {
        let mut runtime = runtime_with_navmesh(&row([0.0, 0.0, 0.0], 4, 1.0, 0))?;
        let entity = EntityId::new(ENTITY);
        runtime
            .navigation_mut()
            .add_agent(entity, "Agent", [0.5, 0.0, 0.5])
            .map_err(|error| error.to_string())?;
        runtime
            .navigation_mut()
            .set_destination(entity, [3.5, 0.0, 0.5])
            .map_err(|error| error.to_string())?;

        let report = call(&mut runtime, AGENT_STATE, &json!({ "entity": ENTITY }));
        assert!(report.is_ok(), "agent_state failed: {}", describe(&report));
        let report = match report {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };

        assert_eq!(
            report.get("position").cloned(),
            Some(json!([0.5, 0.0, 0.5]))
        );
        assert_eq!(
            report.get("is_on_nav_mesh").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            report.get("destination").cloned(),
            Some(json!([3.5, 0.0, 0.5]))
        );
        let next_position = report
            .get("next_position")
            .and_then(Value::as_array)
            .ok_or_else(|| "missing next_position".to_string())?;
        assert_eq!(next_position.len(), 3, "next_position {next_position:?}");
        Ok(())
    }

    #[test]
    fn agent_state_reports_null_destination_and_rejects_unknown_entities() -> Result<(), String> {
        let mut runtime = runtime_with_navmesh(&row([0.0, 0.0, 0.0], 2, 1.0, 0))?;
        runtime
            .navigation_mut()
            .add_agent(EntityId::new(ENTITY), "Agent", [0.5, 0.0, 0.5])
            .map_err(|error| error.to_string())?;

        let report = call(&mut runtime, AGENT_STATE, &json!({ "entity": ENTITY }));
        assert!(report.is_ok(), "agent_state failed: {}", describe(&report));
        let report = match report {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(report.get("destination"), Some(&Value::Null));
        assert_eq!(
            report.get("is_on_nav_mesh").and_then(Value::as_bool),
            Some(true)
        );

        let unknown = call(&mut runtime, AGENT_STATE, &json!({ "entity": 9999 }));
        assert!(
            matches!(unknown, Err(ToolError::InvalidArgument(_))),
            "unknown entity: {}",
            describe(&unknown)
        );
        Ok(())
    }

    fn floor_source() -> Vec<[[f64; 3]; 3]> {
        vec![
            [[0.0, 0.0, 0.0], [0.0, 0.0, 4.0], [4.0, 0.0, 0.0]],
            [[4.0, 0.0, 0.0], [0.0, 0.0, 4.0], [4.0, 0.0, 4.0]],
        ]
    }

    fn large_floor_source() -> Vec<[[f64; 3]; 3]> {
        vec![
            [[100.0, 0.0, 0.0], [100.0, 0.0, 8.0], [108.0, 0.0, 0.0]],
            [[108.0, 0.0, 0.0], [100.0, 0.0, 8.0], [108.0, 0.0, 8.0]],
        ]
    }

    fn runtime_with_surface() -> Result<Runtime, String> {
        let mut runtime = Runtime::new().map_err(|error| error.to_string())?;
        let entity = EntityId::new(SURFACE_ENTITY);
        let source = floor_source();
        runtime.navigation_mut().register_navmesh_surface(
            entity,
            source.clone(),
            NavMeshBuildSettings::default(),
        );
        runtime.navigation_mut().set_navmesh_surface_source(
            entity,
            source,
            vec![EntityId::new(CONTRIBUTOR), EntityId::new(OTHER_CONTRIBUTOR)],
        );
        runtime
            .navigation_mut()
            .bake_navmesh_surfaces()
            .map_err(|error| error.to_string())?;
        Ok(runtime)
    }

    fn runtime_with_two_surfaces() -> Result<Runtime, String> {
        let mut runtime = Runtime::new().map_err(|error| error.to_string())?;
        let first = EntityId::new(SURFACE_ENTITY);
        let second = EntityId::new(SECOND_SURFACE_ENTITY);
        runtime.navigation_mut().register_navmesh_surface(
            first,
            floor_source(),
            NavMeshBuildSettings::default(),
        );
        runtime.navigation_mut().set_navmesh_surface_source(
            first,
            floor_source(),
            vec![EntityId::new(CONTRIBUTOR)],
        );
        runtime.navigation_mut().register_navmesh_surface(
            second,
            large_floor_source(),
            NavMeshBuildSettings::default(),
        );
        runtime.navigation_mut().set_navmesh_surface_source(
            second,
            large_floor_source(),
            vec![EntityId::new(OTHER_CONTRIBUTOR)],
        );
        runtime
            .navigation_mut()
            .bake_navmesh_surfaces()
            .map_err(|error| error.to_string())?;
        Ok(runtime)
    }

    fn surface_of(report: &Value) -> Result<Value, String> {
        let surfaces = report
            .get("surfaces")
            .and_then(Value::as_array)
            .ok_or_else(|| "missing surfaces".to_string())?;
        surfaces
            .first()
            .cloned()
            .ok_or_else(|| "missing surface entry".to_string())
    }

    fn surface_entry(report: &Value, entity: u64) -> Result<Value, String> {
        let surfaces = report
            .get("surfaces")
            .and_then(Value::as_array)
            .ok_or_else(|| "missing surfaces".to_string())?;
        for surface in surfaces {
            if surface.get("entity").and_then(Value::as_u64) == Some(entity) {
                return Ok(surface.clone());
            }
        }
        Err(format!("missing surface entry for entity {entity}"))
    }

    fn baked_triangles_of(surface: &Value) -> Result<u64, String> {
        surface
            .get("baked_triangles")
            .and_then(Value::as_u64)
            .ok_or_else(|| "missing baked_triangles".to_string())
    }

    fn world_triangles_of(report: &Value) -> Result<u64, String> {
        report
            .get("navmesh_triangles")
            .and_then(Value::as_u64)
            .ok_or_else(|| "missing navmesh_triangles".to_string())
    }

    #[test]
    fn surface_info_reports_surface_geometry_settings_and_contributors() -> Result<(), String> {
        let mut runtime = runtime_with_surface()?;

        let report = call(&mut runtime, SURFACE_INFO, &json!({}));
        assert!(report.is_ok(), "surface_info failed: {}", describe(&report));
        let report = match report {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };

        let surfaces = report
            .get("surfaces")
            .and_then(Value::as_array)
            .ok_or_else(|| "missing surfaces".to_string())?;
        assert_eq!(surfaces.len(), 1, "surfaces {surfaces:?}");

        let surface = surface_of(&report)?;
        assert_eq!(
            surface.get("entity").and_then(Value::as_u64),
            Some(SURFACE_ENTITY)
        );
        let geometry = surface
            .get("geometry_source")
            .ok_or_else(|| "missing geometry_source".to_string())?;
        assert_eq!(
            geometry.get("collect_objects").and_then(Value::as_str),
            Some("all")
        );
        assert_eq!(
            geometry.get("source_triangles").and_then(Value::as_u64),
            Some(2)
        );
        let settings = surface
            .get("settings")
            .ok_or_else(|| "missing settings".to_string())?;
        assert_eq!(
            settings.get("agent_radius").and_then(Value::as_f64),
            Some(0.5)
        );
        assert_eq!(
            settings.get("cell_size").and_then(Value::as_f64),
            Some(0.25)
        );
        assert_eq!(
            settings.get("walkable_area").and_then(Value::as_u64),
            Some(0)
        );
        let baked = surface
            .get("baked_triangles")
            .and_then(Value::as_u64)
            .ok_or_else(|| "missing baked_triangles".to_string())?;
        assert!(baked > 0, "baked triangles {baked}");
        assert_eq!(
            report.get("navmesh_triangles").and_then(Value::as_u64),
            Some(baked)
        );
        assert_eq!(
            surface.get("contributors").cloned(),
            Some(json!([CONTRIBUTOR, OTHER_CONTRIBUTOR]))
        );
        assert_eq!(surface.get("stale").and_then(Value::as_bool), Some(false));
        Ok(())
    }

    #[test]
    fn surface_info_reports_stale_surfaces() -> Result<(), String> {
        let mut runtime = runtime_with_surface()?;

        let report = call(&mut runtime, SURFACE_INFO, &json!({}));
        assert!(report.is_ok(), "surface_info failed: {}", describe(&report));
        let report = match report {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };
        let retained = baked_triangles_of(&surface_of(&report)?)?;
        let world_triangles = world_triangles_of(&report)?;

        let change = SceneChange {
            entity: EntityId::new(CONTRIBUTOR),
            kind: ChangeKind::TransformChanged,
            version: 1,
            parent: None,
        };
        let affected = runtime.navigation_mut().apply_scene_changes(&[change]);
        assert_eq!(affected, 1, "affected surfaces {affected}");

        let report = call(&mut runtime, SURFACE_INFO, &json!({}));
        assert!(report.is_ok(), "surface_info failed: {}", describe(&report));
        let report = match report {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };

        let surface = surface_of(&report)?;
        assert_eq!(surface.get("stale").and_then(Value::as_bool), Some(true));
        assert_eq!(baked_triangles_of(&surface)?, retained);
        assert_eq!(world_triangles_of(&report)?, world_triangles);
        Ok(())
    }

    #[test]
    fn surface_info_reports_retained_baked_triangles_after_source_replacement() -> Result<(), String>
    {
        let mut runtime = runtime_with_surface()?;

        let report = call(&mut runtime, SURFACE_INFO, &json!({}));
        assert!(report.is_ok(), "surface_info failed: {}", describe(&report));
        let report = match report {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };
        let baked = baked_triangles_of(&surface_of(&report)?)?;
        assert!(baked > 0, "baked triangles {baked}");

        runtime.navigation_mut().set_navmesh_surface_source(
            EntityId::new(SURFACE_ENTITY),
            floor_source(),
            vec![EntityId::new(CONTRIBUTOR), EntityId::new(OTHER_CONTRIBUTOR)],
        );

        let report = call(&mut runtime, SURFACE_INFO, &json!({}));
        assert!(report.is_ok(), "surface_info failed: {}", describe(&report));
        let report = match report {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };

        let surface = surface_of(&report)?;
        assert_eq!(baked_triangles_of(&surface)?, baked);
        Ok(())
    }

    #[test]
    fn surface_info_reports_each_surface_own_retained_triangle_count() -> Result<(), String> {
        let mut runtime = runtime_with_two_surfaces()?;

        let report = call(&mut runtime, SURFACE_INFO, &json!({}));
        assert!(report.is_ok(), "surface_info failed: {}", describe(&report));
        let report = match report {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };
        let first_baked = baked_triangles_of(&surface_entry(&report, SURFACE_ENTITY)?)?;
        let second_baked = baked_triangles_of(&surface_entry(&report, SECOND_SURFACE_ENTITY)?)?;
        let world_triangles = world_triangles_of(&report)?;
        assert!(first_baked > 0, "first baked triangles {first_baked}");
        assert!(second_baked > 0, "second baked triangles {second_baked}");
        assert_ne!(
            first_baked, second_baked,
            "surface counts {first_baked} {second_baked}"
        );
        assert_eq!(world_triangles, first_baked + second_baked);

        runtime.navigation_mut().set_navmesh_surface_source(
            EntityId::new(SECOND_SURFACE_ENTITY),
            large_floor_source(),
            vec![EntityId::new(OTHER_CONTRIBUTOR)],
        );

        let report = call(&mut runtime, SURFACE_INFO, &json!({}));
        assert!(report.is_ok(), "surface_info failed: {}", describe(&report));
        let report = match report {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };
        let first = surface_entry(&report, SURFACE_ENTITY)?;
        let second = surface_entry(&report, SECOND_SURFACE_ENTITY)?;
        assert_eq!(baked_triangles_of(&first)?, first_baked);
        assert_eq!(baked_triangles_of(&second)?, second_baked);
        assert_eq!(world_triangles_of(&report)?, world_triangles);
        assert_ne!(first_baked, world_triangles);
        Ok(())
    }

    #[test]
    fn surface_info_reports_no_surfaces_without_registered_surfaces() -> Result<(), String> {
        let mut runtime = Runtime::new().map_err(|error| error.to_string())?;

        let report = call(&mut runtime, SURFACE_INFO, &json!({}));
        assert!(report.is_ok(), "surface_info failed: {}", describe(&report));
        let report = match report {
            Ok(value) => value,
            Err(error) => return Err(error.message()),
        };

        let surfaces = report
            .get("surfaces")
            .and_then(Value::as_array)
            .ok_or_else(|| "missing surfaces".to_string())?;
        assert!(surfaces.is_empty(), "surfaces {surfaces:?}");
        assert_eq!(
            report.get("navmesh_triangles").and_then(Value::as_u64),
            Some(0)
        );
        Ok(())
    }
}
