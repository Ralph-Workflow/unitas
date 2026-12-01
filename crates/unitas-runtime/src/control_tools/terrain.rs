use serde_json::{Map, Value, json};
use unitas_core::EntityId;

use super::{ToolContext, ToolError, ToolSpec};

const GET_HEIGHTS: &str = "terrain.get_heights";
const SET_HEIGHTS: &str = "terrain.set_heights";
const INFO: &str = "terrain.info";
const RENDER_INFO: &str = "terrain.render_info";

pub(crate) fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: GET_HEIGHTS,
            description: "Report the normalized height grid (or a sampled region) of a terrain",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "entity": { "type": "integer", "minimum": 0 },
                    "x_base": { "type": "integer", "minimum": 0 },
                    "y_base": { "type": "integer", "minimum": 0 },
                    "width": { "type": "integer", "minimum": 0 },
                    "height": { "type": "integer", "minimum": 0 },
                },
                "required": ["entity"],
            }),
        },
        ToolSpec {
            name: SET_HEIGHTS,
            description: "Set a rectangular block of normalized terrain heights",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "entity": { "type": "integer", "minimum": 0 },
                    "x_base": { "type": "integer", "minimum": 0 },
                    "y_base": { "type": "integer", "minimum": 0 },
                    "heights": {
                        "type": "array",
                        "items": { "type": "array", "items": { "type": "number" } },
                    },
                },
                "required": ["entity", "x_base", "y_base", "heights"],
            }),
        },
        ToolSpec {
            name: INFO,
            description: "Report a terrain's size, heightmap resolution, and terrain layers",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "entity": { "type": "integer", "minimum": 0 },
                },
                "required": ["entity"],
            }),
        },
        ToolSpec {
            name: RENDER_INFO,
            description: "Report a terrain's render mesh stats: resolution, size, revision, vertices, indices, and rendered flag",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "entity": { "type": "integer", "minimum": 0 },
                },
                "required": ["entity"],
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
        GET_HEIGHTS => Some(get_heights(context, arguments)),
        SET_HEIGHTS => Some(set_heights(context, arguments)),
        INFO => Some(info(context, arguments)),
        RENDER_INFO => Some(render_info(context, arguments)),
        _ => None,
    }
}

fn get_heights(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    let entity = required_entity(object, "entity")?;
    let resolution = terrain_resolution(context, entity)?;
    let x_base = usize_argument(object, "x_base")?.unwrap_or(0);
    let y_base = usize_argument(object, "y_base")?.unwrap_or(0);
    let width = usize_argument(object, "width")?.unwrap_or(resolution - x_base.min(resolution));
    let height = usize_argument(object, "height")?.unwrap_or(resolution - y_base.min(resolution));
    let Some(samples) = context
        .runtime
        .terrain()
        .get_heights(entity, x_base, y_base, width, height)
    else {
        return Err(ToolError::InvalidArgument(format!(
            "region x_base {x_base} y_base {y_base} width {width} height {height} is outside the {} heightmap of entity {}",
            resolution,
            entity.as_u64()
        )));
    };
    let grid: Vec<Value> = samples
        .chunks(width.max(1))
        .map(|row| Value::Array(row.iter().map(|sample| Value::from(*sample)).collect()))
        .collect();
    Ok(json!({
        "entity": entity.as_u64(),
        "x_base": x_base,
        "y_base": y_base,
        "width": width,
        "height": height,
        "resolution": [resolution, resolution],
        "heights": grid,
    }))
}

fn set_heights(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    let entity = required_entity(object, "entity")?;
    if !context.runtime.terrain().has_terrain(entity) {
        return Err(ToolError::InvalidArgument(format!(
            "entity {} has no terrain",
            entity.as_u64()
        )));
    }
    let x_base = usize_argument(object, "x_base")?.unwrap_or(0);
    let y_base = usize_argument(object, "y_base")?.unwrap_or(0);
    let grid = object
        .get("heights")
        .ok_or_else(|| ToolError::InvalidArgument("heights is required".to_string()))?;
    let (width, height, samples) = height_grid(grid)?;
    if !context
        .runtime
        .terrain()
        .set_heights_block(entity, x_base, y_base, width, height, &samples)
    {
        return Err(ToolError::InvalidArgument(format!(
            "region x_base {x_base} y_base {y_base} width {width} height {height} does not fit the heightmap of entity {}",
            entity.as_u64()
        )));
    }
    context.runtime.terrain_mut().mark_heightfields_dirty();
    Ok(json!({
        "entity": entity.as_u64(),
        "x_base": x_base,
        "y_base": y_base,
        "width": width,
        "height": height,
    }))
}

fn info(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    let entity = required_entity(object, "entity")?;
    let Some(terrain) = context.runtime.terrain().terrain(entity) else {
        return Err(ToolError::InvalidArgument(format!(
            "entity {} has no terrain",
            entity.as_u64()
        )));
    };
    let resolution = terrain.data().heightmap_resolution();
    let layers: Vec<Value> = terrain
        .data()
        .terrain_layers()
        .iter()
        .map(|layer| {
            json!({
                "name": layer.name,
                "tile_size": layer.tile_size,
            })
        })
        .collect();
    Ok(json!({
        "entity": entity.as_u64(),
        "size": terrain.size(),
        "resolution": [resolution, resolution],
        "layers": layers,
    }))
}

fn render_info(context: &mut ToolContext<'_>, arguments: &Value) -> Result<Value, ToolError> {
    let object = arguments_object(arguments)?;
    let entity = required_entity(object, "entity")?;
    let Some(stats) = context.runtime.terrain_render_stats(entity) else {
        return Err(ToolError::InvalidArgument(format!(
            "entity {} has no terrain",
            entity.as_u64()
        )));
    };
    Ok(json!({
        "entity": stats.entity.as_u64(),
        "resolution": stats.resolution,
        "size": stats.size,
        "revision": stats.revision,
        "vertices": stats.vertices,
        "indices": stats.indices,
        "rendered": stats.rendered,
    }))
}

fn height_grid(value: &Value) -> Result<(usize, usize, Vec<f32>), ToolError> {
    let rows = value.as_array().ok_or_else(|| {
        ToolError::InvalidArgument("heights must be an array of numeric rows".to_string())
    })?;
    if rows.is_empty() {
        return Err(ToolError::InvalidArgument(
            "heights must contain at least one row".to_string(),
        ));
    }
    let height = rows.len();
    let width = rows.first().and_then(Value::as_array).map_or(0, Vec::len);
    if width == 0 {
        return Err(ToolError::InvalidArgument(
            "heights rows must not be empty".to_string(),
        ));
    }
    let Some(count) = width.checked_mul(height) else {
        return Err(ToolError::InvalidArgument(
            "heights grid is too large".to_string(),
        ));
    };
    let mut samples = Vec::with_capacity(count);
    for row in rows {
        let cells = row.as_array().ok_or_else(|| {
            ToolError::InvalidArgument("each heights entry must be an array".to_string())
        })?;
        if cells.len() != width {
            return Err(ToolError::InvalidArgument(
                "heights rows must all have the same length".to_string(),
            ));
        }
        for cell in cells {
            let sample = cell.as_f64().ok_or_else(|| {
                ToolError::InvalidArgument("heights entries must be numbers".to_string())
            })?;
            if !sample.is_finite() {
                return Err(ToolError::InvalidArgument(
                    "heights entries must be finite".to_string(),
                ));
            }
            samples.push(sample as f32);
        }
    }
    Ok((width, height, samples))
}

fn terrain_resolution(context: &ToolContext<'_>, entity: EntityId) -> Result<usize, ToolError> {
    let Some(resolution) = context.runtime.terrain().resolution(entity) else {
        return Err(ToolError::InvalidArgument(format!(
            "entity {} has no terrain",
            entity.as_u64()
        )));
    };
    Ok(resolution[0])
}

fn arguments_object(arguments: &Value) -> Result<&Map<String, Value>, ToolError> {
    arguments
        .as_object()
        .ok_or_else(|| ToolError::InvalidArgument("arguments must be an object".to_string()))
}

fn required_entity(object: &Map<String, Value>, key: &str) -> Result<EntityId, ToolError> {
    entity_argument(
        object
            .get(key)
            .ok_or_else(|| ToolError::InvalidArgument(format!("{key} is required")))?,
    )
}

fn entity_argument(value: &Value) -> Result<EntityId, ToolError> {
    let raw = value.as_u64().ok_or_else(|| {
        ToolError::InvalidArgument("entity must be an unsigned 64-bit integer".to_string())
    })?;
    Ok(EntityId::new(raw))
}

fn usize_argument(object: &Map<String, Value>, key: &str) -> Result<Option<usize>, ToolError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let raw = value.as_u64().ok_or_else(|| {
                ToolError::InvalidArgument(format!("{key} must be an unsigned integer"))
            })?;
            let narrowed = usize::try_from(raw)
                .map_err(|_| ToolError::InvalidArgument(format!("{key} is too large")))?;
            Ok(Some(narrowed))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Runtime;
    use unitas_physics::Shape;
    use unitas_physics::terrain::{TerrainBody, TerrainData, TerrainLayer};

    const ENTITY: u64 = 42;
    const SHARED: u64 = 43;
    const TERRAIN_SIZE: [f64; 3] = [30.0, 10.0, 30.0];
    const RESOLUTION: usize = 3;

    fn terrain_data() -> Result<TerrainData, String> {
        let data = TerrainData::new(RESOLUTION, TERRAIN_SIZE).map_err(|error| error.to_string())?;
        data.add_terrain_layer(TerrainLayer::new("Grass", [2.0, 2.0]));
        Ok(data)
    }

    fn runtime_with_terrain() -> Result<(Runtime, TerrainData), String> {
        let mut runtime = Runtime::new().map_err(|error| error.to_string())?;
        let data = terrain_data()?;
        runtime
            .terrain_mut()
            .register_terrain(EntityId::new(ENTITY), &data, [0.0, 0.0, 0.0])
            .map_err(|error| error.to_string())?;
        Ok((runtime, data))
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

    fn grid(report: &Value) -> Vec<Vec<f64>> {
        report
            .get("heights")
            .and_then(Value::as_array)
            .map(|rows| {
                rows.iter()
                    .map(|row| {
                        row.as_array()
                            .map(|cells| cells.iter().filter_map(Value::as_f64).collect())
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn info_reports_size_resolution_and_layers() -> Result<(), String> {
        let (mut runtime, _) = runtime_with_terrain()?;
        let report = call(&mut runtime, INFO, &json!({ "entity": ENTITY }));
        let report = match report {
            Ok(report) => report,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(report.get("entity").and_then(Value::as_u64), Some(ENTITY));
        assert_eq!(
            report.get("size").and_then(Value::as_array).map(Vec::len),
            Some(3)
        );
        let size = report
            .get("size")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert!((size[0].as_f64().unwrap_or_default() - 30.0).abs() < 1e-9);
        assert!((size[1].as_f64().unwrap_or_default() - 10.0).abs() < 1e-9);
        assert_eq!(
            report
                .get("resolution")
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(2)
        );
        let layers = report
            .get("layers")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert_eq!(layers.len(), 1);
        assert_eq!(
            layers
                .first()
                .and_then(|layer| layer.get("name"))
                .and_then(Value::as_str),
            Some("Grass")
        );
        Ok(())
    }

    #[test]
    fn render_info_reports_render_stats_fields() -> Result<(), String> {
        let (mut runtime, data) = runtime_with_terrain()?;
        runtime.apply_terrain_render_meshes();
        let report = call(&mut runtime, RENDER_INFO, &json!({ "entity": ENTITY }));
        let report = match report {
            Ok(report) => report,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(report.get("entity").and_then(Value::as_u64), Some(ENTITY));
        assert_eq!(
            report.get("resolution").and_then(Value::as_u64),
            Some(RESOLUTION as u64)
        );
        let size = report
            .get("size")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert_eq!(size.len(), 3);
        assert!((size[0].as_f64().unwrap_or_default() - TERRAIN_SIZE[0]).abs() < 1e-9);
        assert!((size[1].as_f64().unwrap_or_default() - TERRAIN_SIZE[1]).abs() < 1e-9);
        assert!((size[2].as_f64().unwrap_or_default() - TERRAIN_SIZE[2]).abs() < 1e-9);
        assert_eq!(
            report.get("revision").and_then(Value::as_u64),
            Some(data.revision())
        );
        assert_eq!(report.get("vertices").and_then(Value::as_u64), Some(9));
        assert_eq!(report.get("indices").and_then(Value::as_u64), Some(24));
        assert_eq!(report.get("rendered").and_then(Value::as_bool), Some(true));
        Ok(())
    }

    #[test]
    fn set_heights_then_get_heights_round_trip_reflects_values() -> Result<(), String> {
        let (mut runtime, data) = runtime_with_terrain()?;
        runtime
            .terrain_mut()
            .register_terrain(EntityId::new(SHARED), &data, [100.0, 0.0, 100.0])
            .map_err(|error| error.to_string())?;

        let set = call(
            &mut runtime,
            SET_HEIGHTS,
            &json!({
                "entity": ENTITY,
                "x_base": 0,
                "y_base": 0,
                "heights": [[0.1, 0.2, 0.3], [0.4, 0.5, 0.6], [0.7, 0.8, 0.9]],
            }),
        );
        let set = match set {
            Ok(set) => set,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(set.get("width").and_then(Value::as_u64), Some(3));
        assert_eq!(set.get("height").and_then(Value::as_u64), Some(3));

        let report = call(&mut runtime, GET_HEIGHTS, &json!({ "entity": ENTITY }));
        let report = match report {
            Ok(report) => report,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(
            report
                .get("resolution")
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(2)
        );
        let main_grid = grid(&report);
        assert_eq!(main_grid.len(), RESOLUTION);
        let expected = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9];
        for (row_idx, row) in main_grid.iter().enumerate() {
            assert_eq!(row.len(), RESOLUTION);
            for (col_idx, sample) in row.iter().enumerate() {
                assert!(
                    (sample - expected[row_idx * RESOLUTION + col_idx]).abs() < 1e-5,
                    "grid {main_grid:?}"
                );
            }
        }

        let shared = call(&mut runtime, GET_HEIGHTS, &json!({ "entity": SHARED }));
        let shared = match shared {
            Ok(shared) => shared,
            Err(error) => return Err(error.message()),
        };
        let shared_grid = grid(&shared);
        assert_eq!(
            shared_grid.first().and_then(|row| row.first()).copied(),
            main_grid.first().and_then(|row| row.first()).copied(),
            "shared TerrainData must observe the same mutation"
        );
        Ok(())
    }

    #[test]
    fn get_heights_samples_a_sub_region() -> Result<(), String> {
        let (mut runtime, _) = runtime_with_terrain()?;
        let set = call(
            &mut runtime,
            SET_HEIGHTS,
            &json!({
                "entity": ENTITY,
                "x_base": 0,
                "y_base": 0,
                "heights": [[0.1, 0.2, 0.3], [0.4, 0.5, 0.6], [0.7, 0.8, 0.9]],
            }),
        );
        assert!(
            set.is_ok(),
            "set failed: {:?}",
            set.err().map(|e| e.message())
        );

        let report = call(
            &mut runtime,
            GET_HEIGHTS,
            &json!({ "entity": ENTITY, "x_base": 1, "y_base": 1, "width": 2, "height": 2 }),
        );
        let report = match report {
            Ok(report) => report,
            Err(error) => return Err(error.message()),
        };
        assert_eq!(report.get("width").and_then(Value::as_u64), Some(2));
        assert_eq!(report.get("height").and_then(Value::as_u64), Some(2));
        let grid = grid(&report);
        let rounded = |value: f32| value as f64;
        assert_eq!(
            grid,
            vec![
                vec![rounded(0.5), rounded(0.6)],
                vec![rounded(0.8), rounded(0.9)],
            ]
        );
        Ok(())
    }

    #[test]
    fn set_heights_marks_heightfields_dirty() -> Result<(), String> {
        let (mut runtime, _) = runtime_with_terrain()?;
        let body_entity = EntityId::new(9);
        runtime
            .physics_mut()
            .world_3d_mut()
            .add_body(
                body_entity,
                unitas_physics::BodyDesc {
                    position: [0.0, 1.0, 0.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    mass: 1.0,
                    velocity: [0.0; 3],
                    use_gravity: false,
                    is_trigger: false,
                    collider_shape: unitas_physics::ColliderShape::Primitive(Shape::Sphere {
                        radius: 0.5,
                    }),
                    layer: 0,
                    role: unitas_physics::BodyRole::Dynamic,
                    friction: 0.6,
                    restitution: 0.0,
                    collision_detection_mode: unitas_physics::CollisionDetectionMode3D::Discrete,
                },
            )
            .map_err(|error| error.to_string())?;
        runtime
            .terrain_mut()
            .register_heightfield(
                EntityId::new(ENTITY),
                TerrainBody::new(body_entity, Shape::Sphere { radius: 0.5 }),
            )
            .map_err(|error| error.to_string())?;
        runtime.tick(0.0).map_err(|error| error.to_string())?;
        runtime
            .tick(1.0 / 60.0)
            .map_err(|error| error.to_string())?;
        assert!(
            !runtime.terrain().needs_heightfield_apply(),
            "heightfield apply should be settled after a tick"
        );

        let set = call(
            &mut runtime,
            SET_HEIGHTS,
            &json!({
                "entity": ENTITY,
                "x_base": 0,
                "y_base": 0,
                "heights": [[0.5, 0.5, 0.5], [0.5, 0.5, 0.5], [0.5, 0.5, 0.5]],
            }),
        );
        assert!(
            set.is_ok(),
            "set failed: {:?}",
            set.err().map(|e| e.message())
        );
        assert!(
            runtime.terrain().needs_heightfield_apply(),
            "set_heights must mark heightfields dirty"
        );
        Ok(())
    }

    #[test]
    fn invalid_arguments_are_rejected() -> Result<(), String> {
        let (mut runtime, _) = runtime_with_terrain()?;

        let unknown = call(&mut runtime, GET_HEIGHTS, &json!({ "entity": 9999 }));
        assert!(
            matches!(unknown, Err(ToolError::InvalidArgument(_))),
            "unknown entity: {:?}",
            unknown.err().map(|error| error.message())
        );

        let out_of_bounds = call(
            &mut runtime,
            GET_HEIGHTS,
            &json!({ "entity": ENTITY, "x_base": 2, "width": 2 }),
        );
        assert!(
            matches!(out_of_bounds, Err(ToolError::InvalidArgument(_))),
            "out of bounds: {:?}",
            out_of_bounds.err().map(|error| error.message())
        );

        let ragged = call(
            &mut runtime,
            SET_HEIGHTS,
            &json!({ "entity": ENTITY, "x_base": 0, "y_base": 0, "heights": [[0.1, 0.2], [0.3]] }),
        );
        assert!(
            matches!(ragged, Err(ToolError::InvalidArgument(_))),
            "ragged grid: {:?}",
            ragged.err().map(|error| error.message())
        );

        let missing_grid = call(
            &mut runtime,
            SET_HEIGHTS,
            &json!({ "entity": ENTITY, "x_base": 0, "y_base": 0 }),
        );
        assert!(
            matches!(missing_grid, Err(ToolError::InvalidArgument(_))),
            "missing heights: {:?}",
            missing_grid.err().map(|error| error.message())
        );

        let unknown_info = call(&mut runtime, INFO, &json!({ "entity": 9999 }));
        assert!(
            matches!(unknown_info, Err(ToolError::InvalidArgument(_))),
            "unknown info entity: {:?}",
            unknown_info.err().map(|error| error.message())
        );

        let unknown_render = call(&mut runtime, RENDER_INFO, &json!({ "entity": 9999 }));
        assert!(
            matches!(unknown_render, Err(ToolError::InvalidArgument(_))),
            "unknown render_info entity: {:?}",
            unknown_render.err().map(|error| error.message())
        );
        Ok(())
    }
}
