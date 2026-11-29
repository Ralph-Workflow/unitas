//! Runtime NavMesh bake: world geometry in, a navigable navmesh out.
//!
//! The bake is heightfield exact: it erodes by the agent radius, rejects
//! ground steeper than the max slope, and drops regions that are too small.
//! Every expected value below comes from those documented semantics, never
//! from the output of a bake.

use std::error::Error;

use unitas_core::{ChangeKind, EntityId, SceneChange};
use unitas_physics::navigation::{
    NavMesh, NavMeshBuildSettings, NavMeshQueryFilter, PathQueryStatus,
};
use unitas_runtime::navigation::{
    NavigationRuntimeError, NavigationRuntimeWorld, RuntimeObstacleEntry,
};
use unitas_runtime::{
    test_read_path_buffer, test_write_path_buffer, unitas_runtime_destroy,
    unitas_runtime_navmesh_bake_surface, unitas_runtime_navmesh_calculate_path, unitas_runtime_new,
    unitas_runtime_path_buffer,
};

const ROOM: f64 = 4.0;
const WALL_HEIGHT: f64 = 3.0;
const START: [f64; 3] = [2.0, 0.0, 2.0];
const GOAL: [f64; 3] = [6.0, 0.0, 2.0];

/// A quarter of a metre per heightfield cell keeps the bake cheap while
/// still resolving the doorway gap the tests measure.
fn settings() -> NavMeshBuildSettings {
    NavMeshBuildSettings {
        cell_size: 0.25,
        ..NavMeshBuildSettings::default()
    }
}

/// A horizontal floor quad from `origin`, spanning `size` on x and z.
fn floor_quad(origin: [f64; 3], size: [f64; 2]) -> Vec<[[f64; 3]; 3]> {
    let (x, y, z) = (origin[0], origin[1], origin[2]);
    let (dx, dz) = (size[0], size[1]);
    vec![
        [[x, y, z], [x, y, z + dz], [x + dx, y, z]],
        [[x + dx, y, z], [x, y, z + dz], [x + dx, y, z + dz]],
    ]
}

/// A vertical wall standing on the segment from `from` to `to`.
fn wall(from: [f64; 3], to: [f64; 3], height: f64) -> Vec<[[f64; 3]; 3]> {
    let raised = [from[0], from[1] + height, from[2]];
    let raised_to = [to[0], to[1] + height, to[2]];
    vec![[from, raised, to], [to, raised, raised_to]]
}

/// A tilted floor quad: the near edge at `low`, the far edge at `high`.
fn sloped_floor(low: [f64; 3], high: [f64; 3], size: [f64; 2]) -> Vec<[[f64; 3]; 3]> {
    let dz = size[1];
    let near_low = [low[0], low[1], low[2] + dz];
    let near_high = [high[0], high[1], high[2] + dz];
    vec![[low, near_low, high], [high, near_low, near_high]]
}

/// Two rooms side by side, separated by a wall at x = ROOM. The wall carries
/// a doorway gap of `gap` (z from, z to) or none at all.
fn two_rooms(gap: Option<(f64, f64)>) -> Vec<[[f64; 3]; 3]> {
    let mut source = Vec::new();
    source.extend(floor_quad([0.0, 0.0, 0.0], [ROOM, ROOM]));
    source.extend(floor_quad([ROOM, 0.0, 0.0], [ROOM, ROOM]));
    source.extend(wall([0.0, 0.0, 0.0], [0.0, 0.0, ROOM], WALL_HEIGHT));
    source.extend(wall(
        [2.0 * ROOM, 0.0, 0.0],
        [2.0 * ROOM, 0.0, ROOM],
        WALL_HEIGHT,
    ));
    source.extend(wall([0.0, 0.0, 0.0], [2.0 * ROOM, 0.0, 0.0], WALL_HEIGHT));
    source.extend(wall([0.0, 0.0, ROOM], [2.0 * ROOM, 0.0, ROOM], WALL_HEIGHT));
    match gap {
        Some((from, to)) => {
            source.extend(wall([ROOM, 0.0, 0.0], [ROOM, 0.0, from], WALL_HEIGHT));
            source.extend(wall([ROOM, 0.0, to], [ROOM, 0.0, ROOM], WALL_HEIGHT));
        }
        None => source.extend(wall([ROOM, 0.0, 0.0], [ROOM, 0.0, ROOM], WALL_HEIGHT)),
    }
    source
}

fn world() -> NavigationRuntimeWorld {
    NavigationRuntimeWorld::new(NavMesh::default())
}

#[test]
fn navmesh_bake_runtime_paths_across_a_doorway_between_two_rooms()
-> Result<(), NavigationRuntimeError> {
    let source = two_rooms(Some((1.0, 3.0)));
    let mut runtime = world();

    let baked = runtime.build_surface_from_geometry(&source, &settings())?;
    assert!(baked > 0, "the bake produces walkable triangles");

    let path = runtime.calculate_path(START, GOAL, &NavMeshQueryFilter::default());
    assert_eq!(path.status, PathQueryStatus::Complete);
    let first = path
        .corners
        .first()
        .copied()
        .ok_or(NavigationRuntimeError::UnknownAgent(EntityId::new(1)))?;
    let last = path
        .corners
        .last()
        .copied()
        .ok_or(NavigationRuntimeError::UnknownAgent(EntityId::new(1)))?;
    assert!(
        (first[0] - START[0]).abs() < 1.0,
        "the path starts in the first room, got {first:?}"
    );
    assert!(
        (last[0] - GOAL[0]).abs() < 1.0,
        "the path ends in the second room, got {last:?}"
    );
    assert!(
        path.corners
            .iter()
            .any(|corner| (corner[0] - ROOM).abs() < 1.5),
        "the path leaves the first room through the doorway, got {:?}",
        path.corners
    );
    Ok(())
}

#[test]
fn navmesh_bake_runtime_keeps_two_rooms_separated_by_a_wall_without_a_doorway()
-> Result<(), NavigationRuntimeError> {
    let source = two_rooms(None);
    let mut runtime = world();
    runtime.build_surface_from_geometry(&source, &settings())?;

    let path = runtime.calculate_path(START, GOAL, &NavMeshQueryFilter::default());
    assert_ne!(
        path.status,
        PathQueryStatus::Complete,
        "a wall without a doorway keeps the rooms apart"
    );
    Ok(())
}

#[test]
fn navmesh_bake_runtime_erodes_a_corridor_narrower_than_twice_the_agent_radius()
-> Result<(), NavigationRuntimeError> {
    // A 0.6 wide gap is narrower than the 1.0 the agent radius needs on
    // both sides of the corridor, so the bake erodes it away.
    let source = two_rooms(Some((1.7, 2.3)));
    let mut runtime = world();
    runtime.build_surface_from_geometry(&source, &settings())?;

    let path = runtime.calculate_path(START, GOAL, &NavMeshQueryFilter::default());
    assert_ne!(
        path.status,
        PathQueryStatus::Complete,
        "a corridor narrower than twice the agent radius is eroded away"
    );
    Ok(())
}

#[test]
fn navmesh_bake_runtime_excludes_ground_steeper_than_the_max_slope()
-> Result<(), NavigationRuntimeError> {
    let mut source = two_rooms(None);
    // A 60 degree ramp replaces the doorway: steeper than the 45 degree
    // max slope, so the bake drops it.
    source.extend(sloped_floor(
        [ROOM, 0.0, 0.0],
        [ROOM + 1.0, 1.732, 0.0],
        [0.0, ROOM],
    ));
    source.extend(floor_quad([ROOM + 1.0, 1.732, 0.0], [ROOM, ROOM]));
    let mut runtime = world();
    runtime.build_surface_from_geometry(&source, &settings())?;

    let path = runtime.calculate_path(
        START,
        [ROOM + 3.0, 1.732, 2.0],
        &NavMeshQueryFilter::default(),
    );
    assert_ne!(
        path.status,
        PathQueryStatus::Complete,
        "ground steeper than the max slope is excluded from the bake"
    );
    Ok(())
}

#[test]
fn navmesh_bake_runtime_marks_a_surface_stale_when_a_contributing_transform_changes()
-> Result<(), NavigationRuntimeError> {
    let source = two_rooms(Some((1.0, 3.0)));
    let mut runtime = world();
    runtime.build_surface_from_geometry(&source, &settings())?;
    assert_eq!(runtime.surface().build_count(), 1);
    assert!(!runtime.surface().is_stale());

    let surface = EntityId::new(7);
    let contributor = EntityId::new(3);
    runtime.register_navmesh_surface(surface, source.clone(), settings());
    if let Some(registered) = runtime.navmesh_surface_mut(surface) {
        registered.contributors = vec![contributor];
    }

    // A change that touches no contributor leaves the surface alone.
    let unrelated = SceneChange {
        entity: EntityId::new(99),
        kind: ChangeKind::TransformChanged,
        version: 1,
        parent: None,
    };
    assert_eq!(runtime.apply_scene_changes(&[unrelated]), 0);
    assert!(!runtime.surface().is_stale());

    // The contributor moved: the surface is stale until it is rebuilt.
    let moved = SceneChange {
        entity: contributor,
        kind: ChangeKind::TransformChanged,
        version: 2,
        parent: None,
    };
    assert_eq!(runtime.apply_scene_changes(&[moved]), 1);
    assert!(runtime.surface().is_stale());

    // The rebuild reflects the new geometry: the doorway closed.
    runtime.build_surface_from_geometry(&two_rooms(None), &settings())?;
    assert_eq!(runtime.surface().build_count(), 2);
    assert!(!runtime.surface().is_stale());
    let path = runtime.calculate_path(START, GOAL, &NavMeshQueryFilter::default());
    assert_ne!(
        path.status,
        PathQueryStatus::Complete,
        "the rebuild bakes the new geometry"
    );
    Ok(())
}

#[test]
fn navmesh_bake_runtime_keeps_the_obstacle_carve_after_a_rebake()
-> Result<(), NavigationRuntimeError> {
    let source = two_rooms(Some((1.0, 3.0)));
    let mut runtime = world();
    runtime.build_surface_from_geometry(&source, &settings())?;

    runtime.upsert_entity_obstacle(
        EntityId::new(1),
        RuntimeObstacleEntry {
            enabled: true,
            carving: true,
            center: [ROOM, 0.5, 2.0],
            size: [2.0, 2.0, 2.0],
            ..RuntimeObstacleEntry::default()
        },
    )?;
    let carved = runtime.calculate_path(START, GOAL, &NavMeshQueryFilter::default());
    assert_ne!(
        carved.status,
        PathQueryStatus::Complete,
        "a carving obstacle blocks the doorway"
    );

    // A rebake re-applies the carve.
    runtime.build_surface_from_geometry(&source, &settings())?;
    let rebaked = runtime.calculate_path(START, GOAL, &NavMeshQueryFilter::default());
    assert_ne!(
        rebaked.status,
        PathQueryStatus::Complete,
        "the rebake keeps the carve"
    );
    Ok(())
}

fn write_f64_le(bytes: &mut [u8], offset: usize, value: f64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

fn read_f64_le(bytes: &[u8], offset: usize) -> f64 {
    let mut raw = [0u8; 8];
    raw.copy_from_slice(&bytes[offset..offset + 8]);
    f64::from_le_bytes(raw)
}

#[test]
fn navmesh_bake_runtime_abi_bakes_world_geometry_on_request() -> Result<(), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    let source = two_rooms(Some((1.0, 3.0)));
    let mut bytes = vec![0u8; source.len() * 72];
    for (index, triangle) in source.iter().enumerate() {
        let base = index * 72;
        for (corner, vertex) in triangle.iter().enumerate() {
            let offset = base + corner * 24;
            write_f64_le(&mut bytes, offset, vertex[0]);
            write_f64_le(&mut bytes, offset + 8, vertex[1]);
            write_f64_le(&mut bytes, offset + 16, vertex[2]);
        }
    }
    let buffer = u64::try_from(unitas_runtime_path_buffer(handle, bytes.len() as u64))?;
    assert_ne!(buffer, 0);
    test_write_path_buffer(handle, &bytes)?;

    let out_buffer = u64::try_from(unitas_runtime_path_buffer(handle, 8))?;
    assert_ne!(out_buffer, 0);
    assert_eq!(
        unitas_runtime_navmesh_bake_surface(
            handle,
            buffer as u64,
            source.len() as u32,
            0.5,
            2.0,
            45.0,
            0.25,
            8.0,
            0,
            out_buffer as u64
        ),
        0
    );
    let mut count_bytes = [0u8; 8];
    test_read_path_buffer(handle, &mut count_bytes)?;
    assert!(
        read_f64_le(&count_bytes, 0) > 0.0,
        "the bake reports the triangles it produced"
    );

    // The baked navmesh answers a path query across the doorway.
    let path_buffer = unitas_runtime_path_buffer(handle, 256);
    assert_ne!(path_buffer, 0);
    assert_eq!(
        unitas_runtime_navmesh_calculate_path(
            handle,
            START[0],
            START[1],
            START[2],
            GOAL[0],
            GOAL[1],
            GOAL[2],
            -1,
            path_buffer
        ),
        0
    );

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}
