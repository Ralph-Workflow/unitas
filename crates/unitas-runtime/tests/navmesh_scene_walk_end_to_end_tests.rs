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
//!
//! Vertical grounding: MeadowData is a 3×3 heightmap over a 30×40×30 m
//! terrain, so one authored cell spans 30 m / 2 cells = 15 m in X and Z, and
//! the cell that holds the goal has corner heights 0, 10, 10, 20 m. Those
//! corners satisfy h11 = h10 + h01 - h00, so the authored bilinear surface of
//! that cell is exactly the plane y = (10/15)·x + (10/15)·z = (2/3)(x + z),
//! and the goal's authored height is exactly 8/3. The navmesh bake is a
//! heightfield rasterization: it keeps one flat height per bake cell, taken
//! as the largest source-plane height inside that cell, so a baked cell can
//! stand above the authored plane by at most one cell of rise per axis,
//! 2 · 0.25 m · (2/3) = 1/3 m. GROUNDING_TOLERANCE carries that bound: an
//! agent whose Y differs from the authored height by more than it is floating
//! or sunk instead of standing on the heightfield. The tolerance is not tuned
//! to the observed number - it is the quantization the authored slope forces.
//!
//! Lifecycle: a scene edit must never silently rebuild the navmesh. The tick
//! reports the touched surface stale, the retained baked geometry keeps
//! serving agents until an explicit rebuild, and the explicit rebuild
//! (`unitas_runtime_navmesh_refresh_surfaces`) clears the stale flag and
//! bakes the newest source.

use std::error::Error;
use std::path::PathBuf;

use unitas_core::EntityId;
use unitas_physics::navigation::{NavMeshQueryFilter, PathQueryStatus};
use unitas_runtime::{
    Runtime, test_write_path_buffer, unitas_runtime_destroy, unitas_runtime_load_cooked_scene_file,
    unitas_runtime_navmesh_refresh_surfaces, unitas_runtime_navmesh_sample_position,
    unitas_runtime_new, unitas_runtime_object_set_transform, unitas_runtime_path_buffer,
    unitas_runtime_tick,
};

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

/// Authored edge of the MeadowData goal cell: 30 m footprint over 2 cells.
const TERRAIN_CELL_SIZE: f64 = 15.0;
/// Authored rise of the MeadowData goal cell corners: 10 m world metres.
const TERRAIN_CELL_RISE: f64 = 10.0;
/// Authored slope of the MeadowData goal cell in X and in Z.
const TERRAIN_SLOPE: f64 = TERRAIN_CELL_RISE / TERRAIN_CELL_SIZE;
/// Navmesh bake cell: the default heightfield rasterization cell size.
const NAVMESH_CELL_SIZE: f64 = 0.25;
/// Largest gap between a baked cell height and the authored plane height:
/// one bake cell of rise per horizontal axis.
const GROUNDING_TOLERANCE: f64 = 2.0 * NAVMESH_CELL_SIZE * TERRAIN_SLOPE;
/// Top centre of the authored FloorBox, the floor the agent starts on.
const FLOOR_HOME: [f64; 3] = [-1.5, 0.0, 2.5];
/// First scene edit: the FloorBox moves 10 m along +Z.
const FLOOR_EDIT_ONE: [f64; 3] = [-1.5, 0.0, 12.5];
/// Second scene edit: the FloorBox moves 20 m along +Z.
const FLOOR_EDIT_TWO: [f64; 3] = [-1.5, 0.0, 22.5];
/// Navmesh probe radius; the floor patch is 5 m wide and the terrain starts
/// 1.5 m east of the probe point, so 0.75 m only ever finds the floor.
const FLOOR_PROBE_DISTANCE: f64 = 0.75;
/// Cooked-scene entity id of the FloorBox: the first GameObject of
/// `NavWalk.unity`.
const FLOOR_BOX_ENTITY: u64 = 1;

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

/// Authored MeadowData height of the goal cell at a world (x, z).
fn authored_terrain_height(x: f64, z: f64) -> f64 {
    TERRAIN_SLOPE * (x + z)
}

/// Whether the baked navmesh carries walkable geometry under `point`.
fn floor_on_navmesh(runtime: &mut Runtime, point: [f64; 3]) -> bool {
    runtime
        .navigation_mut()
        .sample_position(point, FLOOR_PROBE_DISTANCE, u32::MAX)
        .is_some()
}

/// Move the authored FloorBox along Z through the public runtime API.
fn move_floor(
    runtime: &mut Runtime,
    floor_box: EntityId,
    target: [f64; 3],
) -> Result<(), Box<dyn Error>> {
    runtime.set_runtime_object_transform(
        floor_box,
        target,
        [0.0, 0.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
    )?;
    Ok(())
}

/// Walk the authored agent from the box floor onto the terrain heightfield.
fn walk_agent_to_goal(runtime: &mut Runtime, agent: EntityId) -> Result<usize, Box<dyn Error>> {
    runtime.navigation_mut().set_destination(agent, PATH_GOAL)?;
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
    Ok(ticks)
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

    let final_x = final_position[0];
    let final_z = final_position[2];
    assert!(
        final_x <= TERRAIN_CELL_SIZE && final_z <= TERRAIN_CELL_SIZE,
        "agent must finish inside the authored MeadowData goal cell (0..{TERRAIN_CELL_SIZE} m); got {final_position:?}"
    );
    let authored_at_agent = authored_terrain_height(final_x, final_z);
    assert!(
        (final_position[1] - authored_at_agent).abs() <= GROUNDING_TOLERANCE,
        "agent must stand on the authored heightfield: y={} vs authored {authored_at_agent} at ({final_x}, {final_z}); quantization tolerance {GROUNDING_TOLERANCE}",
        final_position[1]
    );
    assert!(
        (final_position[1] - PATH_GOAL[1]).abs() <= GROUNDING_TOLERANCE,
        "agent must reach the authored goal height {} (bilinear MeadowData height at XZ=(2,2)); got {}",
        PATH_GOAL[1],
        final_position[1]
    );
    assert_eq!(
        PATH_GOAL[1],
        authored_terrain_height(PATH_GOAL[0], PATH_GOAL[2]),
        "the goal height must be the authored bilinear MeadowData height"
    );
    Ok(())
}

#[test]
fn scene_edit_reports_stale_navmesh_until_explicit_rebuild() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&fixture_scene_path())?;

    let surface_entity = entity_by_name(&runtime, SURFACE_NAME)?;
    let floor_box = entity_by_name(&runtime, FLOOR_BOX)?;
    let agent = entity_by_name(&runtime, RUNNER_NAME)?;

    let ticks = walk_agent_to_goal(&mut runtime, agent)?;
    assert!(
        ticks > 0,
        "the agent must have walked before the scene edit"
    );

    let baked_before = runtime.navigation_mut().surface_triangles().len();
    assert!(
        baked_before > 0,
        "the loaded scene must bake a navmesh before the edit"
    );
    assert!(
        floor_on_navmesh(&mut runtime, FLOOR_HOME),
        "the authored floor must be on the baked navmesh before the edit"
    );

    move_floor(&mut runtime, floor_box, FLOOR_EDIT_ONE)?;
    runtime.tick(TICK_DELTA)?;

    let stale = runtime.navigation_mut().stale_navmesh_surfaces();
    assert!(
        stale.contains(&surface_entity),
        "the tick must report the edited surface stale; stale={stale:?}"
    );
    assert_eq!(
        runtime.navigation_mut().surface_triangles().len(),
        baked_before,
        "the tick must not silently rebuild the navmesh"
    );
    assert!(
        floor_on_navmesh(&mut runtime, FLOOR_HOME),
        "the pre-edit floor must keep serving agents until the explicit rebuild"
    );
    assert!(
        !floor_on_navmesh(&mut runtime, FLOOR_EDIT_ONE),
        "the edited floor must not be on the navmesh before the explicit rebuild"
    );
    let path_before = runtime.navigation_mut().calculate_path(
        FLOOR_EDIT_TWO,
        [
            FLOOR_EDIT_TWO[0],
            FLOOR_EDIT_TWO[1],
            FLOOR_EDIT_TWO[2] + 1.0,
        ],
        &NavMeshQueryFilter::default(),
    );
    assert_ne!(
        path_before.status,
        PathQueryStatus::Complete,
        "the path to the second edit must not be walkable before the rebuild"
    );

    move_floor(&mut runtime, floor_box, FLOOR_EDIT_TWO)?;
    runtime.tick(TICK_DELTA)?;

    let stale = runtime.navigation_mut().stale_navmesh_surfaces();
    assert!(
        stale.contains(&surface_entity),
        "the second edit must keep the surface stale; stale={stale:?}"
    );
    assert_eq!(
        runtime.navigation_mut().surface_triangles().len(),
        baked_before,
        "the tick must not silently rebuild the navmesh"
    );
    assert!(
        !floor_on_navmesh(&mut runtime, FLOOR_EDIT_ONE),
        "the first edit must not be baked by the tick"
    );

    runtime.refresh_navmesh_surfaces();
    runtime.navigation_mut().bake_navmesh_surfaces()?;

    let stale = runtime.navigation_mut().stale_navmesh_surfaces();
    assert!(
        stale.is_empty(),
        "the explicit rebuild must clear the stale flag; stale={stale:?}"
    );
    assert!(
        floor_on_navmesh(&mut runtime, FLOOR_EDIT_TWO),
        "the explicit rebuild must bake the newest edit"
    );
    assert!(
        !floor_on_navmesh(&mut runtime, FLOOR_EDIT_ONE),
        "the explicit rebuild must not bake the first edit"
    );
    assert!(
        !floor_on_navmesh(&mut runtime, FLOOR_HOME),
        "the explicit rebuild must drop the pre-edit floor"
    );
    let path_after = runtime.navigation_mut().calculate_path(
        FLOOR_EDIT_TWO,
        [
            FLOOR_EDIT_TWO[0],
            FLOOR_EDIT_TWO[1],
            FLOOR_EDIT_TWO[2] + 1.0,
        ],
        &NavMeshQueryFilter::default(),
    );
    assert_eq!(
        path_after.status,
        PathQueryStatus::Complete,
        "the rebuilt navmesh must carry a walkable path across the newest edit"
    );
    Ok(())
}

#[test]
fn runtime_abi_navmesh_refresh_surfaces_rebuilds_the_newest_scene_edit()
-> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let path_bytes = fixture_scene_path()
        .to_string_lossy()
        .into_owned()
        .into_bytes();
    let path_buffer = unitas_runtime_path_buffer(handle, path_bytes.len() as u64);
    assert_ne!(path_buffer, 0);
    test_write_path_buffer(handle, &path_bytes)?;
    assert_eq!(
        unitas_runtime_load_cooked_scene_file(handle, path_buffer, path_bytes.len() as u64),
        0
    );

    let probe_buffer = unitas_runtime_path_buffer(handle, 64);
    assert_ne!(probe_buffer, 0);

    assert!(
        abi_floor_on_navmesh(handle, probe_buffer, FLOOR_HOME),
        "the authored floor must be on the baked navmesh before the edit"
    );

    assert_eq!(
        unitas_runtime_object_set_transform(
            handle,
            FLOOR_BOX_ENTITY,
            FLOOR_EDIT_ONE[0],
            -0.1,
            FLOOR_EDIT_ONE[2],
            0.0,
            0.0,
            0.0,
            1.0,
            1.0,
            1.0,
            1.0,
        ),
        0
    );
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    assert!(
        abi_floor_on_navmesh(handle, probe_buffer, FLOOR_HOME),
        "the tick must not silently rebuild the navmesh"
    );
    assert!(
        !abi_floor_on_navmesh(handle, probe_buffer, FLOOR_EDIT_ONE),
        "the edited floor must not be on the navmesh before the explicit rebuild"
    );

    assert_eq!(
        unitas_runtime_object_set_transform(
            handle,
            FLOOR_BOX_ENTITY,
            FLOOR_EDIT_TWO[0],
            -0.1,
            FLOOR_EDIT_TWO[2],
            0.0,
            0.0,
            0.0,
            1.0,
            1.0,
            1.0,
            1.0,
        ),
        0
    );
    assert_eq!(unitas_runtime_tick(handle, TICK_DELTA), 0);
    assert!(
        !abi_floor_on_navmesh(handle, probe_buffer, FLOOR_EDIT_ONE),
        "the first edit must not be baked by the tick"
    );

    unitas_runtime_navmesh_refresh_surfaces(handle);

    assert!(
        abi_floor_on_navmesh(handle, probe_buffer, FLOOR_EDIT_TWO),
        "the explicit rebuild must bake the newest edit"
    );
    assert!(
        !abi_floor_on_navmesh(handle, probe_buffer, FLOOR_EDIT_ONE),
        "the explicit rebuild must not bake the first edit"
    );
    assert!(
        !abi_floor_on_navmesh(handle, probe_buffer, FLOOR_HOME),
        "the explicit rebuild must drop the pre-edit floor"
    );

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

/// Whether the ABI navmesh carries walkable geometry under `point`.
fn abi_floor_on_navmesh(handle: u64, out_buffer: usize, point: [f64; 3]) -> bool {
    unitas_runtime_navmesh_sample_position(
        handle,
        point[0],
        point[1],
        point[2],
        FLOOR_PROBE_DISTANCE,
        -1,
        out_buffer,
    ) == 1
}
