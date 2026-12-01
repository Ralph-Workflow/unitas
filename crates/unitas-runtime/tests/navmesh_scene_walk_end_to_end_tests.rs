//! Plan U-5: load a fixture with a box-collider floor + MeadowData terrain,
//! bake physics-geometry NavMeshSurface contributors, path from the box onto
//! the terrain heightfield, and tick the authored agent until it reaches goal.
//!
//! Fixture: `tests/fixtures/project_nav_terrain/Assets/Scenes/NavWalk.unity`
//! - FloorBox: BoxCollider size (5, 0.2, 5) at (-1.5, -0.1, 2.5) → top at y=0,
//!   X in [-4, 1], Z in [0, 5] (overlaps the MeadowData origin corner).
//! - WalkSurface: NavMeshSurface CollectObjects=All, UseGeometry=Physics,
//!   LayerMask Default (1).
//! - GroundTerrain: Terrain referencing MeadowData.asset (size 30×40×30,
//!   resolution 3) at the origin → world footprint X/Z in [0, 30].
//! - Runner: NavMeshAgent at (-3, 0, 2.5), speed 3.5, radius 0.3,
//!   stoppingDistance 0.2.
//!
//! Goal (2, 8/3, 2) is the bilinear MeadowData height at XZ=(2,2):
//! cell corners (0,0)=0, (15,0)=10, (0,15)=10, (15,15)=20 (world metres),
//! u=v=2/15 → y = 10u + 10v = 8/3.

use std::error::Error;
use std::path::PathBuf;

use unitas_core::EntityId;
use unitas_physics::navigation::{NavMeshQueryFilter, PathQueryStatus};
use unitas_runtime::Runtime;

const SCENE_RELATIVE: &str = "tests/fixtures/project_nav_terrain/Assets/Scenes/NavWalk.unity";
const SURFACE_NAME: &str = "WalkSurface";
const FLOOR_BOX: &str = "FloorBox";
const TERRAIN_NAME: &str = "GroundTerrain";
const RUNNER_NAME: &str = "Runner";

const PATH_START: [f64; 3] = [-3.0, 0.0, 2.5];
const PATH_GOAL: [f64; 3] = [2.0, 8.0 / 3.0, 2.0];
const STOPPING_DISTANCE: f64 = 0.2;
const TICK_DELTA: f64 = 0.1;
const MAX_TICKS: usize = 200;
const REACH_TOLERANCE: f64 = 0.35;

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

fn horizontal_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    (dx * dx + dz * dz).sqrt()
}

#[test]
fn agent_walks_from_box_floor_onto_terrain_heightfield() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&fixture_scene_path())?;

    let surface_entity = entity_by_name(&runtime, SURFACE_NAME)?;
    let floor_box = entity_by_name(&runtime, FLOOR_BOX)?;
    let terrain = entity_by_name(&runtime, TERRAIN_NAME)?;
    let agent = entity_by_name(&runtime, RUNNER_NAME)?;

    {
        let surface = runtime
            .navigation_mut()
            .navmesh_surfaces()
            .iter()
            .find(|surface| surface.entity == surface_entity)
            .ok_or("WalkSurface was not registered")?;
        assert_eq!(surface.use_geometry, 0, "fixture authors physics colliders");
        assert!(
            surface.contributors.contains(&floor_box),
            "contributors {:?} must include FloorBox {:?}",
            surface.contributors,
            floor_box
        );
        assert!(
            surface.contributors.contains(&terrain),
            "contributors {:?} must include GroundTerrain {:?}",
            surface.contributors,
            terrain
        );
    }

    let path = runtime.navigation_mut().calculate_path(
        PATH_START,
        PATH_GOAL,
        &NavMeshQueryFilter::default(),
    );
    assert_eq!(
        path.status,
        PathQueryStatus::Complete,
        "path from box floor onto terrain must complete after load bake; corners={:?}",
        path.corners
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
        horizontal_distance(first, PATH_START) < 1.0,
        "path should start near {PATH_START:?}, got {first:?}"
    );
    assert!(
        horizontal_distance(last, PATH_GOAL) < 1.0,
        "path should end near {PATH_GOAL:?}, got {last:?}"
    );

    let set_path = runtime.navigation_mut().set_destination(agent, PATH_GOAL)?;
    assert_eq!(
        set_path.status,
        PathQueryStatus::Complete,
        "set_destination must find a complete path onto the terrain"
    );
    assert!(
        runtime
            .navigation_mut()
            .agent(agent)
            .is_some_and(|agent| agent.has_path()),
        "agent must hold a path after set_destination"
    );

    let mut ticks = 0usize;
    loop {
        let position = runtime
            .navigation_mut()
            .position(agent)
            .ok_or("missing navmesh agent position")?;
        let remaining = runtime
            .navigation_mut()
            .agent(agent)
            .map(|agent| agent.remaining_distance())
            .unwrap_or(f64::INFINITY);
        if remaining <= STOPPING_DISTANCE
            || horizontal_distance(position, PATH_GOAL) <= REACH_TOLERANCE
        {
            break;
        }
        if ticks >= MAX_TICKS {
            return Err(format!(
                "agent failed to reach goal in {MAX_TICKS} ticks; position={position:?} remaining={remaining}"
            )
            .into());
        }
        runtime.tick(TICK_DELTA)?;
        ticks += 1;
    }

    let final_position = runtime
        .navigation_mut()
        .position(agent)
        .ok_or("missing final agent position")?;
    assert!(
        horizontal_distance(final_position, PATH_GOAL) <= REACH_TOLERANCE,
        "agent should finish near {PATH_GOAL:?} after {ticks} ticks, got {final_position:?}"
    );
    assert!(
        final_position[0] > 0.0,
        "goal lies on the terrain footprint x>0; got {final_position:?}"
    );
    assert!(
        ticks > 0,
        "agent must consume at least one tick to walk onto the terrain"
    );
    Ok(())
}
