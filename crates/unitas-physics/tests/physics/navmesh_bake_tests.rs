use unitas_physics::bake::{bake, NavMeshBuildSettings};
use unitas_physics::navigation::{
    NavMesh, NavMeshSurface, NavMeshTriangle, NavigationError, PathQueryStatus,
};

const TOLERANCE: f64 = 1e-6;

const CONCAVE_FRAME_VERTICES: [[f64; 3]; 16] = [
    [-2.0, 2.0, 0.0],
    [2.0, 2.0, 0.0],
    [2.0, 1.0, 0.0],
    [-2.0, 1.0, 0.0],
    [-2.0, -2.0, 0.0],
    [-2.0, -1.0, 0.0],
    [2.0, -1.0, 0.0],
    [2.0, -2.0, 0.0],
    [-2.0, 1.0, 0.0],
    [-2.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [2.0, -1.0, 0.0],
    [2.0, 1.0, 0.0],
];

const CONCAVE_FRAME_QUADS: [(usize, usize, usize, usize); 4] =
    [(0, 1, 2, 3), (4, 5, 6, 7), (8, 9, 10, 11), (12, 13, 14, 15)];

fn settings() -> NavMeshBuildSettings {
    NavMeshBuildSettings::default()
}

fn flat_quad(x0: f64, z0: f64, x1: f64, z1: f64, y: f64) -> Vec<[[f64; 3]; 3]> {
    vec![
        [[x0, y, z0], [x0, y, z1], [x1, y, z0]],
        [[x1, y, z0], [x0, y, z1], [x1, y, z1]],
    ]
}

fn downward_quad(x0: f64, z0: f64, x1: f64, z1: f64, y: f64) -> Vec<[[f64; 3]; 3]> {
    vec![
        [[x0, y, z0], [x1, y, z1], [x0, y, z1]],
        [[x0, y, z0], [x1, y, z0], [x1, y, z1]],
    ]
}

fn vertical_wall(x: f64, z0: f64, z1: f64, y0: f64, y1: f64) -> Vec<[[f64; 3]; 3]> {
    vec![
        [[x, y0, z0], [x, y1, z0], [x, y1, z1]],
        [[x, y0, z0], [x, y1, z1], [x, y0, z1]],
    ]
}

fn triangle_area(triangle: &NavMeshTriangle) -> f64 {
    let [a, b, c] = triangle.vertices;
    0.5 * ((b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2])).abs()
}

fn total_area(triangles: &[NavMeshTriangle]) -> f64 {
    triangles.iter().map(triangle_area).sum()
}

fn concave_frame_triangles() -> Vec<[[f64; 3]; 3]> {
    let mut triangles = Vec::new();
    for (a, b, c, d) in CONCAVE_FRAME_QUADS {
        triangles.push([
            CONCAVE_FRAME_VERTICES[a],
            CONCAVE_FRAME_VERTICES[b],
            CONCAVE_FRAME_VERTICES[c],
        ]);
        triangles.push([
            CONCAVE_FRAME_VERTICES[a],
            CONCAVE_FRAME_VERTICES[c],
            CONCAVE_FRAME_VERTICES[d],
        ]);
    }
    triangles
}

fn two_rooms_with_wall(wall_segments: &[(f64, f64)]) -> Vec<[[f64; 3]; 3]> {
    let mut input = flat_quad(-3.0, -2.0, -0.05, 2.0, 0.0);
    input.extend(flat_quad(0.05, -2.0, 3.0, 2.0, 0.0));
    for (z0, z1) in wall_segments {
        input.extend(vertical_wall(0.0, *z0, *z1, 0.0, 2.0));
    }
    input
}

#[test]
fn navmesh_bake_covers_a_flat_plane_with_walkable_triangles() -> Result<(), NavigationError> {
    let settings = settings();
    let baked = bake(&flat_quad(0.0, 0.0, 3.0, 3.0, 0.0), &settings)?;

    assert!(
        !baked.is_empty(),
        "a flat plane must bake to walkable triangles"
    );
    assert!(
        (total_area(&baked) - 9.0).abs() < 1e-6,
        "the baked triangles must cover the whole plane: got {}",
        total_area(&baked)
    );
    assert!(
        baked
            .iter()
            .all(|triangle| triangle.area == settings.walkable_area),
        "every baked triangle must carry the configured walkable area"
    );
    assert!(
        baked.iter().all(|triangle| triangle
            .vertices
            .iter()
            .all(|vertex| vertex[1].abs() < TOLERANCE)),
        "a flat plane must bake at the plane height"
    );
    let navmesh = NavMesh::build(&baked, &[])?;
    assert!(
        navmesh.polygon_at([1.5, 0.0, 1.5]).is_some(),
        "the baked plane must carry the navmesh"
    );
    Ok(())
}

#[test]
fn navmesh_bake_excludes_a_face_steeper_than_the_maximum_slope() -> Result<(), NavigationError> {
    let settings = settings();
    let mut input = flat_quad(0.0, 0.0, 1.0, 1.0, 0.0);
    input.extend(vec![
        [[2.0, 0.0, 0.0], [2.0, 0.0, 1.0], [3.0, 1.732_050_8, 1.0]],
        [
            [2.0, 0.0, 0.0],
            [3.0, 1.732_050_8, 1.0],
            [3.0, 1.732_050_8, 0.0],
        ],
    ]);

    let baked = bake(&input, &settings)?;

    assert!(!baked.is_empty(), "the flat part must stay walkable");
    assert!(
        baked
            .iter()
            .all(|triangle| triangle.vertices.iter().all(|vertex| vertex[0] < 2.0)),
        "a face steeper than the maximum slope must not be baked"
    );
    let navmesh = NavMesh::build(&baked, &[])?;
    assert!(
        navmesh.polygon_at([0.5, 0.0, 0.5]).is_some(),
        "the flat part must stay walkable"
    );
    assert!(
        navmesh.polygon_at([2.5, 0.866_025_4, 0.5]).is_none(),
        "the steep face must not be walkable"
    );
    Ok(())
}

#[test]
fn navmesh_bake_separates_two_rooms_until_a_doorway_gap_connects_them(
) -> Result<(), NavigationError> {
    let settings = settings();
    let sealed = bake(&two_rooms_with_wall(&[(-2.0, 2.0)]), &settings)?;
    let sealed_mesh = NavMesh::build(&sealed, &[])?;
    let sealed_path = sealed_mesh.find_path([-2.0, 0.0, 0.0], [2.0, 0.0, 0.0]);
    assert_ne!(
        sealed_path.status,
        PathQueryStatus::Complete,
        "a wall without a gap must separate the two rooms"
    );

    let doored = bake(&two_rooms_with_wall(&[(-2.0, -0.8), (0.8, 2.0)]), &settings)?;
    let doored_mesh = NavMesh::build(&doored, &[])?;
    let doored_path = doored_mesh.find_path([-2.0, 0.0, 0.0], [2.0, 0.0, 0.0]);
    assert_eq!(
        doored_path.status,
        PathQueryStatus::Complete,
        "a doorway gap must connect the two rooms"
    );
    Ok(())
}

#[test]
fn navmesh_bake_erodes_a_corridor_narrower_than_twice_the_agent_radius(
) -> Result<(), NavigationError> {
    let settings = settings();
    let mut narrow = flat_quad(-2.0, -2.0, 2.0, 2.0, 0.0);
    narrow.extend(vertical_wall(-0.4, -2.0, 2.0, 0.0, 2.0));
    narrow.extend(vertical_wall(0.4, -2.0, 2.0, 0.0, 2.0));

    let baked = bake(&narrow, &settings)?;

    assert!(
        baked.iter().all(|triangle| triangle
            .vertices
            .iter()
            .all(|vertex| vertex[0].abs() > 0.4 - TOLERANCE)),
        "a corridor narrower than twice the agent radius must be eroded away"
    );
    let mut wide = flat_quad(-2.0, -2.0, 2.0, 2.0, 0.0);
    wide.extend(vertical_wall(-0.8, -2.0, 2.0, 0.0, 2.0));
    wide.extend(vertical_wall(0.8, -2.0, 2.0, 0.0, 2.0));

    let wide_baked = bake(&wide, &settings)?;

    assert!(
        wide_baked
            .iter()
            .any(|triangle| triangle.vertices.iter().all(|vertex| vertex[0].abs() < 0.4)),
        "a corridor wider than twice the agent radius must stay walkable"
    );
    Ok(())
}

#[test]
fn navmesh_bake_drops_a_region_below_the_minimum_area() -> Result<(), NavigationError> {
    let settings = settings();
    let mut input = flat_quad(0.0, 0.0, 2.0, 2.0, 0.0);
    input.extend(flat_quad(5.0, 5.0, 5.2, 5.2, 0.0));

    let baked = bake(&input, &settings)?;

    assert!(!baked.is_empty(), "the large region must survive");
    assert!(
        baked.iter().all(|triangle| triangle
            .vertices
            .iter()
            .all(|vertex| vertex[0] < 3.0 && vertex[2] < 3.0)),
        "a region below the minimum area must be dropped"
    );
    assert!(
        total_area(&baked) > 3.0,
        "the large region must keep its area: got {}",
        total_area(&baked)
    );
    Ok(())
}

#[test]
fn navmesh_bake_rejects_invalid_build_settings() {
    let triangles = flat_quad(0.0, 0.0, 1.0, 1.0, 0.0);
    let invalid = [
        NavMeshBuildSettings {
            cell_size: 0.0,
            ..NavMeshBuildSettings::default()
        },
        NavMeshBuildSettings {
            cell_size: -0.1,
            ..NavMeshBuildSettings::default()
        },
        NavMeshBuildSettings {
            cell_size: f64::NAN,
            ..NavMeshBuildSettings::default()
        },
        NavMeshBuildSettings {
            agent_radius: -0.5,
            ..NavMeshBuildSettings::default()
        },
        NavMeshBuildSettings {
            agent_height: 0.0,
            ..NavMeshBuildSettings::default()
        },
        NavMeshBuildSettings {
            agent_height: -1.0,
            ..NavMeshBuildSettings::default()
        },
        NavMeshBuildSettings {
            max_slope: 90.1,
            ..NavMeshBuildSettings::default()
        },
        NavMeshBuildSettings {
            max_slope: -1.0,
            ..NavMeshBuildSettings::default()
        },
        NavMeshBuildSettings {
            min_region_area: -1.0,
            ..NavMeshBuildSettings::default()
        },
    ];

    for build_settings in invalid {
        let error = bake(&triangles, &build_settings);
        assert!(
            matches!(error, Err(NavigationError::InvalidBuildSettings { .. })),
            "invalid build settings must be rejected: got {error:?}"
        );
    }
}

#[test]
fn navmesh_bake_feeds_the_navmesh_pathfinder_across_two_rooms() -> Result<(), NavigationError> {
    let settings = settings();
    let baked = bake(&two_rooms_with_wall(&[(-2.0, -0.8), (0.8, 2.0)]), &settings)?;
    let mut surface = NavMeshSurface::new();
    surface.set_geometry(baked);

    let navmesh = surface.build_navmesh()?;
    let path = navmesh.find_path([-2.0, 0.0, 0.0], [2.0, 0.0, 0.0]);

    assert_eq!(path.status, PathQueryStatus::Complete);
    assert!(path.corners.len() >= 2);
    assert!((path.corners[0][0] + 2.0).abs() < TOLERANCE);
    let last = path.corners[path.corners.len() - 1];
    assert!((last[0] - 2.0).abs() < TOLERANCE);
    Ok(())
}

#[test]
fn navmesh_bake_is_deterministic() -> Result<(), NavigationError> {
    let settings = settings();
    let input = two_rooms_with_wall(&[(-2.0, -0.8), (0.8, 2.0)]);

    let first = bake(&input, &settings)?;
    let second = bake(&input, &settings)?;

    assert_eq!(first, second, "the same input must bake to the same output");
    Ok(())
}

#[test]
fn navmesh_bake_excludes_a_cell_without_enough_clearance() -> Result<(), NavigationError> {
    let settings = settings();
    let mut input = flat_quad(0.0, 0.0, 3.0, 3.0, 0.0);
    input.extend(downward_quad(1.0, 0.0, 2.0, 3.0, 1.0));

    let baked = bake(&input, &settings)?;

    assert!(
        baked.iter().all(|triangle| triangle
            .vertices
            .iter()
            .all(|vertex| !(vertex[0] > 1.0 + TOLERANCE && vertex[0] < 2.0 - TOLERANCE))),
        "a cell with less clearance than the agent height must not be walkable"
    );
    assert!(!baked.is_empty(), "the open floor must stay walkable");
    let navmesh = NavMesh::build(&baked, &[])?;
    assert!(
        navmesh.polygon_at([0.075, 0.0, 1.5]).is_some(),
        "the open floor must stay walkable"
    );
    assert!(
        navmesh.polygon_at([1.5, 0.0, 1.5]).is_none(),
        "the floor under the low ceiling must not be walkable"
    );
    Ok(())
}

#[test]
fn navmesh_bake_finds_no_walkable_surface_in_a_unity_sample_frame_mesh(
) -> Result<(), NavigationError> {
    let settings = settings();
    let frame = concave_frame_triangles();

    let baked = bake(&frame, &settings)?;

    assert!(
        baked.is_empty(),
        "the vertical faces of the sample frame mesh are not walkable: got {}",
        baked.len()
    );
    Ok(())
}
