use crate::body::ColliderShape;

use super::Terrain;

pub fn heightfield_collider(terrain: &Terrain) -> Option<ColliderShape> {
    let data = terrain.data();
    let resolution = data.heightmap_resolution();
    let size = data.size();
    let heights = data.heights();
    let holes = data.holes();
    let cells = resolution * resolution;
    if heights.len() != cells || holes.len() != cells {
        return None;
    }
    let corners = corner_heights(&heights, resolution);
    Some(ColliderShape::Heightfield {
        heights: corners,
        rows: resolution,
        columns: resolution,
        scale: [size[0], 1.0, size[2]],
        holes,
    })
}

fn corner_heights(heights: &[f64], resolution: usize) -> Vec<f64> {
    let corner_columns = resolution + 1;
    let mut corners = vec![0.0_f64; corner_columns * corner_columns];
    for row in 0..corner_columns {
        for column in 0..corner_columns {
            let first_row = row.saturating_sub(1);
            let last_row = row.min(resolution - 1);
            let first_column = column.saturating_sub(1);
            let last_column = column.min(resolution - 1);
            let mut sum = 0.0;
            let mut count = 0usize;
            for sample_row in first_row..=last_row {
                for sample_column in first_column..=last_column {
                    sum += heights[sample_row * resolution + sample_column];
                    count += 1;
                }
            }
            corners[row * corner_columns + column] =
                if count == 0 { 0.0 } else { sum / count as f64 };
        }
    }
    corners
}
