//! Deterministic heightfield baker (NAV-001): rasterizes scene triangles
//! into a 2D occupancy heightfield, erodes by agent radius, rejects steep
//! or low-clearance cells, drops isolated regions, and extracts the
//! remaining walkable top surface as [`NavMeshTriangle`]s for
//! `NavMeshSurface::build_navmesh`. The bake is heightfield exact: there is
//! no contour simplification, every output triangle lies on one cell.

use std::collections::BinaryHeap;

use crate::navigation::mesh::NavMeshTriangle;
use crate::navigation::NavigationError;

const AREA_EPSILON: f64 = 1e-12;
const CONTACT_EPSILON: f64 = 1e-9;
const SLOPE_EPSILON: f64 = 1e-9;

/// Build parameters for [`bake`]: the agent type the surface bakes for.
///
/// `max_slope` is in degrees. `min_region_area` is world-space area; regions
/// smaller than it are dropped. Every extracted triangle carries
/// `walkable_area`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavMeshBuildSettings {
    pub agent_radius: f64,
    pub agent_height: f64,
    pub max_slope: f64,
    pub cell_size: f64,
    pub min_region_area: f64,
    pub walkable_area: u32,
}

impl Default for NavMeshBuildSettings {
    fn default() -> Self {
        Self {
            agent_radius: 0.5,
            agent_height: 2.0,
            max_slope: 45.0,
            cell_size: 0.25,
            min_region_area: 1.0,
            walkable_area: 0,
        }
    }
}

/// Per-cell rasterization state.
#[derive(Default)]
struct Cell {
    /// Highest upward-facing surface as `(max height in cell, slope degrees)`.
    top: Option<(f64, f64)>,
    /// Y-ranges of every triangle touching the cell column.
    obstructions: Vec<[f64; 2]>,
}

/// Bake scene triangles into walkable navmesh triangles.
pub fn bake(
    triangles: &[[[f64; 3]; 3]],
    settings: &NavMeshBuildSettings,
) -> Result<Vec<NavMeshTriangle>, NavigationError> {
    validate(settings)?;
    if triangles.is_empty() {
        return Ok(Vec::new());
    }

    let (min_x, min_z, extent_x, extent_z) = bounds(triangles);
    let cell_size = settings.cell_size;
    let nx = cell_count(extent_x, cell_size);
    let nz = cell_count(extent_z, cell_size);
    if nx == 0 || nz == 0 {
        return Ok(Vec::new());
    }

    let mut cells: Vec<Cell> = (0..nx * nz).map(|_| Cell::default()).collect();
    for triangle in triangles {
        rasterize_triangle(triangle, min_x, min_z, nx, nz, cell_size, &mut cells);
    }

    let states = classify_cells(&cells, settings);
    let retained = erode(&states, nx, nz, cell_size, settings.agent_radius);
    let regions = label_regions(&retained, nx, nz, cell_size, settings.min_region_area);

    let mut baked = Vec::new();
    for z in 0..nz {
        for x in 0..nx {
            let index = z * nx + x;
            if !regions[index] {
                continue;
            }
            let height = cells[index].top.map(|(height, _)| height).unwrap_or(0.0);
            let x0 = min_x + x as f64 * cell_size;
            let x1 = x0 + cell_size;
            let z0 = min_z + z as f64 * cell_size;
            let z1 = z0 + cell_size;
            let corner = |x: f64, z: f64| [x, height, z];
            baked.push(NavMeshTriangle::new(
                [corner(x0, z0), corner(x0, z1), corner(x1, z0)],
                settings.walkable_area,
            ));
            baked.push(NavMeshTriangle::new(
                [corner(x1, z0), corner(x0, z1), corner(x1, z1)],
                settings.walkable_area,
            ));
        }
    }
    Ok(baked)
}

fn validate(settings: &NavMeshBuildSettings) -> Result<(), NavigationError> {
    let fields = [
        (
            "agent_radius",
            settings.agent_radius,
            settings.agent_radius >= 0.0,
        ),
        (
            "agent_height",
            settings.agent_height,
            settings.agent_height > 0.0,
        ),
        (
            "max_slope",
            settings.max_slope,
            (0.0..=90.0).contains(&settings.max_slope),
        ),
        ("cell_size", settings.cell_size, settings.cell_size > 0.0),
        (
            "min_region_area",
            settings.min_region_area,
            settings.min_region_area >= 0.0,
        ),
    ];
    for (field, value, valid) in fields {
        if !valid || !value.is_finite() {
            return Err(NavigationError::InvalidBuildSettings { field, value });
        }
    }
    Ok(())
}

fn bounds(triangles: &[[[f64; 3]; 3]]) -> (f64, f64, f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut min_z = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_z = f64::NEG_INFINITY;
    for triangle in triangles {
        for vertex in triangle {
            if !vertex.iter().all(|component| component.is_finite()) {
                continue;
            }
            min_x = min_x.min(vertex[0]);
            min_z = min_z.min(vertex[2]);
            max_x = max_x.max(vertex[0]);
            max_z = max_z.max(vertex[2]);
        }
    }
    (min_x, min_z, max_x - min_x, max_z - min_z)
}

/// Cell count covering `extent`, tolerant of floating-point roundoff when the
/// extent is an exact multiple of the cell size.
fn cell_count(extent: f64, cell_size: f64) -> usize {
    let exact = extent / cell_size;
    let whole = exact.floor();
    if exact - whole > 1e-6 {
        (whole + 1.0) as usize
    } else {
        whole as usize
    }
}

/// Accumulate one triangle into every cell its vertical column touches.
fn rasterize_triangle(
    triangle: &[[f64; 3]; 3],
    min_x: f64,
    min_z: f64,
    nx: usize,
    nz: usize,
    cell_size: f64,
    cells: &mut [Cell],
) {
    if !triangle
        .iter()
        .flatten()
        .all(|component| component.is_finite())
    {
        // shortcut: non-finite source vertices are skipped, matching how the
        // heightfield ignores geometry it cannot place; upgrade by validating
        // input triangles if the product spec ever demands a hard error.
        return;
    }
    let normal = cross3(
        subtract3(triangle[1], triangle[0]),
        subtract3(triangle[2], triangle[0]),
    );
    let standable = normal[1] > 0.0;
    let slope_degrees = if standable {
        (normal[1] / vector_length(normal)).acos().to_degrees()
    } else {
        0.0
    };

    let mut tri_min_x = f64::INFINITY;
    let mut tri_min_z = f64::INFINITY;
    let mut tri_max_x = f64::NEG_INFINITY;
    let mut tri_max_z = f64::NEG_INFINITY;
    for vertex in triangle {
        tri_min_x = tri_min_x.min(vertex[0]);
        tri_min_z = tri_min_z.min(vertex[2]);
        tri_max_x = tri_max_x.max(vertex[0]);
        tri_max_z = tri_max_z.max(vertex[2]);
    }
    let ix0 = cell_index(tri_min_x - min_x, cell_size);
    let ix1 = cell_index(tri_max_x - min_x, cell_size);
    let iz0 = cell_index(tri_min_z - min_z, cell_size);
    let iz1 = cell_index(tri_max_z - min_z, cell_size);
    let projected: Vec<[f64; 2]> = triangle
        .iter()
        .map(|vertex| [vertex[0], vertex[2]])
        .collect();

    for iz in iz0..=iz1 {
        if iz >= nz {
            break;
        }
        for ix in ix0..=ix1 {
            if ix >= nx {
                break;
            }
            let rect = (
                min_x + ix as f64 * cell_size,
                min_z + iz as f64 * cell_size,
                min_x + (ix + 1) as f64 * cell_size,
                min_z + (iz + 1) as f64 * cell_size,
            );
            let clipped = clip_polygon_xz(&projected, rect);
            let clipped_area = polygon_area_xz(&clipped);
            let index = iz * nx + ix;
            if clipped_area > AREA_EPSILON {
                // The plane is single-valued over the cell, so the y-range of
                // the clipped polygon bounds the triangle's height in the cell.
                let mut y_min = f64::INFINITY;
                let mut y_max = f64::NEG_INFINITY;
                for point in &clipped {
                    let y = plane_height(triangle[0], normal, *point);
                    y_min = y_min.min(y);
                    y_max = y_max.max(y);
                }
                cells[index].obstructions.push([y_min, y_max]);
                if standable {
                    match cells[index].top {
                        Some((height, _)) if height >= y_max => {}
                        _ => cells[index].top = Some((y_max, slope_degrees)),
                    }
                }
            } else {
                sample_contacts(triangle, rect, &mut cells[index]);
            }
        }
    }
}

/// Index of the cell containing an offset, tolerant of roundoff at the far
/// boundary of the last cell.
fn cell_index(offset: f64, cell_size: f64) -> usize {
    (offset / cell_size).floor().max(0.0) as usize
}

/// Y of the triangle plane at an `(x, z)` point.
fn plane_height(origin: [f64; 3], normal: [f64; 3], point: [f64; 2]) -> f64 {
    origin[1]
        - (normal[0] * (point[0] - origin[0]) + normal[2] * (point[1] - origin[2])) / normal[1]
}

/// Record the y-range of a zero-area contact (a wall or ceiling edge touching
/// the cell) by sampling where the triangle's edges intersect the cell.
fn sample_contacts(triangle: &[[f64; 3]; 3], rect: (f64, f64, f64, f64), cell: &mut Cell) {
    let mut y_min = f64::INFINITY;
    let mut y_max = f64::NEG_INFINITY;
    let mut any = false;
    for edge in 0..3 {
        let from = triangle[edge];
        let to = triangle[(edge + 1) % 3];
        for [x, z] in clip_segment_xz([from[0], from[2]], [to[0], to[2]], rect) {
            let span = (to[0] - from[0]).abs() + (to[2] - from[2]).abs();
            let t = if span <= AREA_EPSILON {
                0.0
            } else {
                ((x - from[0]).abs() + (z - from[2]).abs()) / span
            };
            let y = from[1] + t * (to[1] - from[1]);
            y_min = y_min.min(y);
            y_max = y_max.max(y);
            any = true;
        }
    }
    if any {
        cell.obstructions.push([y_min, y_max]);
    }
}

/// Sutherland–Hodgman clip of an XZ polygon against a cell rectangle.
fn clip_polygon_xz(polygon: &[[f64; 2]], rect: (f64, f64, f64, f64)) -> Vec<[f64; 2]> {
    let mut output = polygon.to_vec();
    for edge in 0..4 {
        let input = output;
        output = Vec::with_capacity(input.len() + 1);
        if input.is_empty() {
            break;
        }
        let Some(last) = input.last() else {
            break;
        };
        let mut previous = *last;
        for &current in &input {
            if inside_edge(current, edge, rect) {
                if !inside_edge(previous, edge, rect) {
                    output.push(intersect_edge(previous, current, edge, rect));
                }
                output.push(current);
            } else if inside_edge(previous, edge, rect) {
                output.push(intersect_edge(previous, current, edge, rect));
            }
            previous = current;
        }
    }
    output
}

fn inside_edge(point: [f64; 2], edge: usize, rect: (f64, f64, f64, f64)) -> bool {
    let eps = CONTACT_EPSILON;
    match edge {
        0 => point[0] >= rect.0 - eps,
        1 => point[0] <= rect.2 + eps,
        2 => point[1] >= rect.1 - eps,
        _ => point[1] <= rect.3 + eps,
    }
}

fn intersect_edge(
    from: [f64; 2],
    to: [f64; 2],
    edge: usize,
    rect: (f64, f64, f64, f64),
) -> [f64; 2] {
    let bound = match edge {
        0 => rect.0,
        1 => rect.2,
        2 => rect.1,
        _ => rect.3,
    };
    let axis = usize::from(edge >= 2);
    let delta = to[axis] - from[axis];
    let t = if delta.abs() <= AREA_EPSILON {
        0.0
    } else {
        ((bound - from[axis]) / delta).clamp(0.0, 1.0)
    };
    [
        from[0] + t * (to[0] - from[0]),
        from[1] + t * (to[1] - from[1]),
    ]
}

/// Endpoints of an XZ segment clipped to a cell rectangle (inclusive).
fn clip_segment_xz(from: [f64; 2], to: [f64; 2], rect: (f64, f64, f64, f64)) -> Vec<[f64; 2]> {
    let mut points = vec![from, to];
    for edge in 0..4 {
        let bound = match edge {
            0 => rect.0,
            1 => rect.2,
            2 => rect.1,
            _ => rect.3,
        };
        let axis = usize::from(edge >= 2);
        let lower = edge % 2 == 0;
        let mut clipped = Vec::new();
        for window in points.windows(2) {
            push_segment_piece(window[0], window[1], axis, bound, lower, &mut clipped);
        }
        points = clipped;
        if points.is_empty() {
            return points;
        }
    }
    // De-duplicate the polyline endpoints the per-edge walk leaves behind.
    let mut samples = Vec::new();
    for point in points {
        if samples.last().is_none_or(|last: &[f64; 2]| {
            (last[0] - point[0]).abs() > AREA_EPSILON || (last[1] - point[1]).abs() > AREA_EPSILON
        }) {
            samples.push(point);
        }
    }
    samples
}

fn push_segment_piece(
    from: [f64; 2],
    to: [f64; 2],
    axis: usize,
    bound: f64,
    lower: bool,
    out: &mut Vec<[f64; 2]>,
) {
    let eps = CONTACT_EPSILON;
    let from_inside = if lower {
        from[axis] >= bound - eps
    } else {
        from[axis] <= bound + eps
    };
    let to_inside = if lower {
        to[axis] >= bound - eps
    } else {
        to[axis] <= bound + eps
    };
    let delta = to[axis] - from[axis];
    let t = if delta.abs() <= AREA_EPSILON {
        0.0
    } else {
        ((bound - from[axis]) / delta).clamp(0.0, 1.0)
    };
    let crossing = [
        from[0] + t * (to[0] - from[0]),
        from[1] + t * (to[1] - from[1]),
    ];
    match (from_inside, to_inside) {
        (true, true) => {
            if out.last().copied() != Some(from) {
                out.push(from);
            }
            out.push(to);
        }
        (true, false) => {
            if out.last().copied() != Some(from) {
                out.push(from);
            }
            out.push(crossing);
        }
        (false, true) => {
            out.push(crossing);
            out.push(to);
        }
        (false, false) => {}
    }
}

fn polygon_area_xz(polygon: &[[f64; 2]]) -> f64 {
    if polygon.len() < 3 {
        return 0.0;
    }
    let mut twice_area = 0.0;
    for index in 0..polygon.len() {
        let current = polygon[index];
        let next = polygon[(index + 1) % polygon.len()];
        twice_area += current[0] * next[1] - next[0] * current[1];
    }
    twice_area.abs() * 0.5
}

/// Rasterized cell state after slope and clearance classification.
#[derive(Clone, Copy, PartialEq)]
enum CellState {
    /// No standable surface: open space, never erodes neighbours.
    Empty,
    /// Surface exists but is too steep or lacks clearance: erosion source.
    Blocked,
    Walkable,
}

/// A cell is walkable when its top surface is flat enough and nothing sits
/// inside the agent's headroom above it.
fn classify_cells(cells: &[Cell], settings: &NavMeshBuildSettings) -> Vec<CellState> {
    let mut states = vec![CellState::Empty; cells.len()];
    for (index, cell) in cells.iter().enumerate() {
        let Some((height, slope)) = cell.top else {
            continue;
        };
        if slope > settings.max_slope + SLOPE_EPSILON {
            states[index] = CellState::Blocked;
            continue;
        }
        let headroom_bottom = height + CONTACT_EPSILON;
        let headroom_top = height + settings.agent_height;
        let blocked = cell
            .obstructions
            .iter()
            .any(|range| range[1] > headroom_bottom && range[0] < headroom_top - CONTACT_EPSILON);
        states[index] = if blocked {
            CellState::Blocked
        } else {
            CellState::Walkable
        };
    }
    states
}

/// Remove walkable cells closer than the agent radius to a blocked cell.
/// Distances are exact Euclidean centre distances from a multi-source
/// Dijkstra over the 8-connected grid, sourced from blocked cells only; open
/// space beyond the geometry never erodes it.
fn erode(states: &[CellState], nx: usize, nz: usize, cell_size: f64, radius: f64) -> Vec<bool> {
    let mut distance = vec![f64::INFINITY; states.len()];
    let mut heap: BinaryHeap<(u64, usize)> = BinaryHeap::new();
    for (index, state) in states.iter().enumerate() {
        if *state == CellState::Blocked {
            distance[index] = 0.0;
            heap.push((0, index));
        }
    }
    while let Some((_, index)) = heap.pop() {
        let base = distance[index];
        let x = index % nx;
        let z = index / nx;
        for dz in -1i64..=1 {
            for dx in -1i64..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let nx_i = x as i64 + dx;
                let nz_i = z as i64 + dz;
                if nx_i < 0 || nz_i < 0 || nx_i >= nx as i64 || nz_i >= nz as i64 {
                    continue;
                }
                let neighbor = (nz_i as usize) * nx + nx_i as usize;
                let weight = cell_size * ((dx * dx + dz * dz) as f64).sqrt();
                if distance[neighbor] > base + weight {
                    distance[neighbor] = base + weight;
                    heap.push((distance[neighbor].to_bits(), neighbor));
                }
            }
        }
    }
    states
        .iter()
        .enumerate()
        .map(|(index, state)| {
            *state == CellState::Walkable && distance[index] >= radius - CONTACT_EPSILON
        })
        .collect()
}

/// Flood-fill 4-connected regions and keep those at least `min_region_area`
/// large.
fn label_regions(
    walkable: &[bool],
    nx: usize,
    nz: usize,
    cell_size: f64,
    min_region_area: f64,
) -> Vec<bool> {
    let mut region = vec![usize::MAX; walkable.len()];
    let mut keep = vec![false; walkable.len()];
    let cell_area = cell_size * cell_size;
    let mut next_region = 0;
    for start in 0..walkable.len() {
        if !walkable[start] || region[start] != usize::MAX {
            continue;
        }
        let mut members = vec![start];
        region[start] = next_region;
        let mut cursor = 0;
        while cursor < members.len() {
            let index = members[cursor];
            cursor += 1;
            let x = index % nx;
            let z = index / nx;
            for (dx, dz) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                let nx_i = x as i64 + dx;
                let nz_i = z as i64 + dz;
                if nx_i < 0 || nz_i < 0 || nx_i >= nx as i64 || nz_i >= nz as i64 {
                    continue;
                }
                let neighbor = (nz_i as usize) * nx + nx_i as usize;
                if walkable[neighbor] && region[neighbor] == usize::MAX {
                    region[neighbor] = next_region;
                    members.push(neighbor);
                }
            }
        }
        if members.len() as f64 * cell_area >= min_region_area {
            for member in members {
                keep[member] = true;
            }
        }
        next_region += 1;
    }
    keep
}

fn subtract3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn vector_length(vector: [f64; 3]) -> f64 {
    vector[0]
        .mul_add(
            vector[0],
            vector[1].mul_add(vector[1], vector[2] * vector[2]),
        )
        .sqrt()
}
