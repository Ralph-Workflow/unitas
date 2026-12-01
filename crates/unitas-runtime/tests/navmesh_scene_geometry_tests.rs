use std::error::Error;
use std::path::PathBuf;

use unitas_core::EntityId;
use unitas_physics::navigation::{NavMeshBuildSettings, NavMeshQueryFilter, PathQueryStatus};
use unitas_runtime::Runtime;

const SCENE_RELATIVE: &str = "tests/fixtures/project_nav_terrain/Assets/Scenes/NavPrimitives.unity";
const SURFACE_NAME: &str = "WalkSurface";
const FLOOR_A: &str = "FloorA";
const FLOOR_B: &str = "FloorB";
const FLOOR_IGNORED: &str = "FloorIgnored";
const BUMP_SPHERE: &str = "BumpSphere";
const PILLAR_CAPSULE: &str = "PillarCapsule";

/// Authored PillarCapsule values in the fixture scene: CapsuleCollider
/// m_Radius 0.35, m_Height 1.0, m_Direction 1, m_Center (0, 0, 0), on a
/// transform at (0, 0.5, -2).
const CAPSULE_RADIUS: f64 = 0.35;
const CAPSULE_HEIGHT: f64 = 1.0;
const CAPSULE_POSITION: [f64; 3] = [0.0, 0.5, -2.0];
const CAPSULE_TOLERANCE: f64 = 1e-6;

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
fn navmesh_capsule_tessellation_spans_the_authored_unity_height() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&fixture_scene_path())?;

    let surface_entity = entity_by_name(&runtime, SURFACE_NAME)?;
    let source = runtime
        .navigation_mut()
        .navmesh_surfaces()
        .iter()
        .find(|surface| surface.entity == surface_entity)
        .ok_or("WalkSurface was not registered")?
        .source
        .clone();

    // Only the capsule sits inside its authored footprint; the floors and the
    // sphere are authored elsewhere.
    let capsule: Vec<[[f64; 3]; 3]> = source
        .iter()
        .copied()
        .filter(|triangle| {
            triangle.iter().all(|vertex| {
                (vertex[0] - CAPSULE_POSITION[0]).abs() <= CAPSULE_RADIUS + CAPSULE_TOLERANCE
                    && (vertex[2] - CAPSULE_POSITION[2]).abs()
                        <= CAPSULE_RADIUS + CAPSULE_TOLERANCE
            })
        })
        .collect();
    assert!(
        capsule.len() >= 16,
        "the capsule must contribute its tessellation, got {} triangles",
        capsule.len()
    );

    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for triangle in &capsule {
        for vertex in triangle {
            min_y = min_y.min(vertex[1]);
            max_y = max_y.max(vertex[1]);
        }
    }
    assert!(
        (max_y - min_y - CAPSULE_HEIGHT).abs() < CAPSULE_TOLERANCE,
        "the tessellated capsule must span the authored m_Height {CAPSULE_HEIGHT}, got {} (min {min_y}, max {max_y})",
        max_y - min_y
    );
    assert!(
        (min_y - (CAPSULE_POSITION[1] - CAPSULE_HEIGHT * 0.5)).abs() < CAPSULE_TOLERANCE,
        "the capsule must sit on the authored collider base, got min {min_y}"
    );
    assert!(
        (max_y - (CAPSULE_POSITION[1] + CAPSULE_HEIGHT * 0.5)).abs() < CAPSULE_TOLERANCE,
        "the capsule must stop at the authored collider top, got max {max_y}"
    );
    Ok(())
}

#[test]
fn navmesh_recollect_filters_the_shared_scene_source_per_surface() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&fixture_scene_path())?;

    let surface_entity = entity_by_name(&runtime, SURFACE_NAME)?;
    let floor_a = entity_by_name(&runtime, FLOOR_A)?;
    let floor_ignored = entity_by_name(&runtime, FLOOR_IGNORED)?;
    // Two more surfaces join the collection pass: one collects the same layer
    // mask as the authored surface, one collects nothing.
    let twin = EntityId::new(u64::MAX - 1);
    let masked_out = EntityId::new(u64::MAX - 2);
    {
        let navigation = runtime.navigation_mut();
        navigation.register_navmesh_surface_with_geometry_and_mask(
            twin,
            Vec::new(),
            NavMeshBuildSettings::default(),
            0,
            1,
        );
        navigation.register_navmesh_surface_with_geometry_and_mask(
            masked_out,
            Vec::new(),
            NavMeshBuildSettings::default(),
            0,
            2,
        );
    }

    assert!(
        runtime.set_navmesh_entity_layer(floor_ignored, 0),
        "recording a new authored layer must report the change"
    );

    let (authored_contributors, authored_triangles) = surface_state(&mut runtime, surface_entity)?;
    let (twin_contributors, twin_triangles) = surface_state(&mut runtime, twin)?;
    let (masked_contributors, masked_triangles) = surface_state(&mut runtime, masked_out)?;

    assert_eq!(
        twin_contributors, authored_contributors,
        "a surface with the same mask must collect the same contributors"
    );
    assert_eq!(
        twin_triangles, authored_triangles,
        "a surface with the same mask must collect the same triangles"
    );
    assert!(
        masked_contributors.is_empty() && masked_triangles == 0,
        "a surface whose mask excludes the Default layer must collect nothing, got {masked_contributors:?} and {masked_triangles} triangles"
    );
    assert!(
        authored_contributors.contains(&floor_a),
        "the authored surface must still collect the contributor it collects today"
    );
    Ok(())
}

fn surface_state(
    runtime: &mut Runtime,
    entity: EntityId,
) -> Result<(Vec<EntityId>, usize), Box<dyn Error>> {
    let surface = runtime
        .navigation_mut()
        .navmesh_surfaces()
        .iter()
        .find(|surface| surface.entity == entity)
        .ok_or_else(|| format!("surface {entity} was not registered"))?;
    Ok((surface.contributors.clone(), surface.source.len()))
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

#[test]
fn navmesh_tick_reports_stale_after_a_contributor_transform_change() -> Result<(), Box<dyn Error>> {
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

    runtime.tick(0.0)?;
    runtime.tick(0.0)?;

    assert!(
        runtime
            .navigation_mut()
            .stale_navmesh_surfaces()
            .contains(&surface_entity),
        "an ordinary tick must report the touched surface stale"
    );
    assert_eq!(
        runtime.navigation_mut().surface_triangles().len(),
        triangles_before,
        "a tick must not silently rebake the navmesh"
    );
    Ok(())
}

#[test]
fn navmesh_refresh_recollects_the_source_after_a_second_edit() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&fixture_scene_path())?;

    let surface_entity = entity_by_name(&runtime, SURFACE_NAME)?;
    let floor_a = entity_by_name(&runtime, FLOOR_A)?;

    {
        let graph = runtime
            .scene_graph_mut()
            .ok_or_else(|| String::from("no mutable scene graph"))?;
        let transform = graph
            .transform_mut(floor_a)
            .ok_or_else(|| String::from("FloorA has no transform"))?;
        transform.translation[1] += 0.25;
    }
    assert_eq!(
        runtime.refresh_navmesh_surfaces(),
        1,
        "the first edit reports one newly stale surface"
    );
    assert!(
        (floor_a_top(&mut runtime, surface_entity)? - 0.25).abs() < 1e-4,
        "the retained source follows the first edit"
    );

    {
        let graph = runtime
            .scene_graph_mut()
            .ok_or_else(|| String::from("no mutable scene graph"))?;
        let transform = graph
            .transform_mut(floor_a)
            .ok_or_else(|| String::from("FloorA has no transform"))?;
        transform.translation[1] += 0.5;
    }
    assert_eq!(
        runtime.refresh_navmesh_surfaces(),
        0,
        "the second edit of an already stale surface reports no newly stale surface"
    );
    assert!(
        (floor_a_top(&mut runtime, surface_entity)? - 0.75).abs() < 1e-4,
        "the retained source must follow the second edit, not the first"
    );
    Ok(())
}

fn floor_a_top(runtime: &mut Runtime, surface_entity: EntityId) -> Result<f64, Box<dyn Error>> {
    let surface = runtime
        .navigation_mut()
        .navmesh_surfaces()
        .iter()
        .find(|surface| surface.entity == surface_entity)
        .ok_or("WalkSurface was not registered")?;
    let mut top = f64::NEG_INFINITY;
    for triangle in &surface.source {
        if triangle.iter().all(|vertex| vertex[0] < -1.0) {
            for vertex in triangle {
                top = top.max(vertex[1]);
            }
        }
    }
    Ok(top)
}

#[test]
fn navmesh_layer_mask_honors_the_authored_layer_of_a_collected_entity() -> Result<(), Box<dyn Error>>
{
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&fixture_scene_path())?;
    let surface_entity = entity_by_name(&runtime, SURFACE_NAME)?;
    let floor_ignored = entity_by_name(&runtime, FLOOR_IGNORED)?;

    let contributors = |runtime: &mut Runtime| -> Vec<EntityId> {
        runtime
            .navigation_mut()
            .navmesh_surfaces()
            .iter()
            .find(|surface| surface.entity == surface_entity)
            .map(|surface| surface.contributors.clone())
            .unwrap_or_default()
    };

    assert!(
        !contributors(&mut runtime).contains(&floor_ignored),
        "FloorIgnored is authored on layer 8 and the surface mask is 1, so it must not contribute"
    );

    assert!(
        runtime.set_navmesh_entity_layer(floor_ignored, 0),
        "recording a new authored layer must report the change"
    );
    assert!(
        contributors(&mut runtime).contains(&floor_ignored),
        "an authored layer inside the surface mask must make the entity contribute"
    );

    assert!(
        runtime.set_navmesh_entity_layer(floor_ignored, 8),
        "recording a new authored layer must report the change"
    );
    assert!(
        !contributors(&mut runtime).contains(&floor_ignored),
        "an authored layer outside the surface mask must stop the entity from contributing"
    );
    Ok(())
}
