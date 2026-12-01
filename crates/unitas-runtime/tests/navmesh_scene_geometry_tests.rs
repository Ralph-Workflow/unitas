use std::error::Error;
use std::path::PathBuf;

use unitas_core::EntityId;
use unitas_physics::navigation::{NavMeshQueryFilter, PathQueryStatus};
use unitas_runtime::Runtime;

const SCENE_RELATIVE: &str = "tests/fixtures/project_nav_terrain/Assets/Scenes/NavPrimitives.unity";
const SURFACE_NAME: &str = "WalkSurface";
const FLOOR_A: &str = "FloorA";
const FLOOR_B: &str = "FloorB";
const FLOOR_IGNORED: &str = "FloorIgnored";
const BUMP_SPHERE: &str = "BumpSphere";
const PILLAR_CAPSULE: &str = "PillarCapsule";

const PATH_START: [f64; 3] = [-3.0, 0.0, 0.0];
const PATH_GOAL: [f64; 3] = [3.0, 0.0, 0.0];

fn fixture_scene_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(SCENE_RELATIVE)
}

fn entity_by_name(runtime: &Runtime, name: &str) -> Result<EntityId, Box<dyn Error>> {
    let graph = runtime
        .scene_graph()
        .ok_or_else(|| String::from("no scene graph loaded"))?;
    for id in graph.breadth_first_order() {
        if let Some(entity) = graph.entity(id)
            && entity.name == name
        {
            return Ok(id);
        }
    }
    Err(format!("entity {name} not found in scene graph").into())
}

#[test]
fn navmesh_surface_paths_across_box_floor_immediately_after_load() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&fixture_scene_path())?;

    let path = runtime.navigation_mut().calculate_path(
        PATH_START,
        PATH_GOAL,
        &NavMeshQueryFilter::default(),
    );
    assert_eq!(
        path.status,
        PathQueryStatus::Complete,
        "box-collider floor must bake at load so a path across it completes before any tick or rebuild"
    );
    let first = path
        .corners
        .first()
        .copied()
        .ok_or("path missing start corner")?;
    let last = path
        .corners
        .last()
        .copied()
        .ok_or("path missing goal corner")?;
    assert!(
        (first[0] - PATH_START[0]).abs() < 1.0,
        "path should start near {PATH_START:?}, got {first:?}"
    );
    assert!(
        (last[0] - PATH_GOAL[0]).abs() < 1.0,
        "path should end near {PATH_GOAL:?}, got {last:?}"
    );
    Ok(())
}

#[test]
fn navmesh_surface_source_lists_primitive_contributors_and_tessellated_triangles()
-> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&fixture_scene_path())?;

    let surface_entity = entity_by_name(&runtime, SURFACE_NAME)?;
    let floor_a = entity_by_name(&runtime, FLOOR_A)?;
    let floor_b = entity_by_name(&runtime, FLOOR_B)?;
    let sphere = entity_by_name(&runtime, BUMP_SPHERE)?;
    let capsule = entity_by_name(&runtime, PILLAR_CAPSULE)?;
    let ignored = entity_by_name(&runtime, FLOOR_IGNORED)?;

    let surface = runtime
        .navigation_mut()
        .navmesh_surfaces()
        .iter()
        .find(|surface| surface.entity == surface_entity)
        .ok_or("WalkSurface was not registered")?;

    assert_eq!(surface.use_geometry, 0, "fixture authors physics colliders");
    assert_eq!(surface.layer_mask, 1, "fixture authors Default layer only");
    for expected in [floor_a, floor_b, sphere, capsule] {
        assert!(
            surface.contributors.contains(&expected),
            "contributors {:?} must include {:?}",
            surface.contributors,
            expected
        );
    }
    assert!(
        !surface.contributors.contains(&ignored),
        "layer 8 FloorIgnored must be excluded by layer_mask 1, contributors {:?}",
        surface.contributors
    );

    assert!(
        surface.source.len() >= 12 * 2 + 8,
        "two boxes contribute 12 triangles each and sphere/capsule add coarse tessellation, got {}",
        surface.source.len()
    );
    Ok(())
}

#[test]
fn navmesh_refresh_marks_stale_without_baking() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&fixture_scene_path())?;

    let surface_entity = entity_by_name(&runtime, SURFACE_NAME)?;
    let floor_a = entity_by_name(&runtime, FLOOR_A)?;
    let triangles_before = runtime.navigation_mut().surface_triangles().len();
    assert!(triangles_before > 0);

    {
        let graph = runtime
            .scene_graph_mut()
            .ok_or_else(|| String::from("no mutable scene graph"))?;
        let transform = graph
            .transform_mut(floor_a)
            .ok_or_else(|| String::from("FloorA has no transform"))?;
        transform.translation[1] += 0.25;
    }

    let stale_count = runtime.refresh_navmesh_surfaces();
    assert!(
        stale_count > 0,
        "a contributor transform change must report a positive stale count"
    );
    assert!(
        runtime
            .navigation_mut()
            .stale_navmesh_surfaces()
            .contains(&surface_entity),
        "the touching surface must stay stale until an explicit bake"
    );
    assert_eq!(
        runtime.navigation_mut().surface_triangles().len(),
        triangles_before,
        "play refresh must not silently rebake the navmesh"
    );
    Ok(())
}
