//! Grid-layout and aspect-ratio maths for the canvas layout pass.

use unitas_asset::scene_ui::{
    AspectRatioMode, GridLayoutConstraint, UiAspectRatioFitterComponent, UiGridLayoutGroupComponent,
};

use super::CanvasRect;

/// The number of columns the grid lays its children out in.
pub(super) fn grid_column_count(
    grid: &UiGridLayoutGroupComponent,
    parent_width: f32,
    child_count: usize,
) -> usize {
    let cell_width = grid.cell_size[0].max(0.0);
    let spacing_x = grid.spacing[0].max(0.0);
    match grid.constraint {
        GridLayoutConstraint::Flexible => {
            let step = cell_width + spacing_x;
            if step > 0.0 {
                ((parent_width + spacing_x) / step).floor().max(1.0) as usize
            } else {
                1
            }
        }
        GridLayoutConstraint::FixedColumns => grid.constraint_count.max(1) as usize,
        GridLayoutConstraint::FixedRows => {
            let rows = grid.constraint_count.max(1) as usize;
            child_count.div_ceil(rows).max(1)
        }
    }
}

/// The cell rectangles the grid hands its children, one per child.
///
/// The grid fills left to right and wraps downwards, so the first row sits
/// at the top of the parent rectangle.
pub(super) fn grid_cell_rects(
    grid: &UiGridLayoutGroupComponent,
    parent: CanvasRect,
    child_count: usize,
) -> Vec<CanvasRect> {
    if child_count == 0 {
        return Vec::new();
    }
    let cell = [grid.cell_size[0].max(0.0), grid.cell_size[1].max(0.0)];
    let spacing = [grid.spacing[0].max(0.0), grid.spacing[1].max(0.0)];
    let columns = grid_column_count(grid, parent.size[0], child_count);
    let top = parent.min[1] + parent.size[1];
    (0..child_count)
        .map(|index| {
            let column = (index % columns) as f32;
            let row = (index / columns) as f32;
            CanvasRect {
                min: [
                    parent.min[0] + column * (cell[0] + spacing[0]),
                    top - (row + 1.0) * cell[1] - row * spacing[1],
                ],
                size: cell,
            }
        })
        .collect()
}

/// The rectangle the aspect-ratio fitter produces for its mode.
///
/// The pivot stays where it was, so the fitter grows and shrinks the
/// rectangle around the pivot point. The two parent-relative modes size the
/// rectangle against the parent rectangle and centre it there.
pub(super) fn apply_aspect_ratio(
    fitter: &UiAspectRatioFitterComponent,
    pivot: [f32; 2],
    mut rect: CanvasRect,
    parent: Option<CanvasRect>,
) -> CanvasRect {
    let ratio = fitter.aspect_ratio;
    if ratio <= 0.0 {
        return rect;
    }
    match fitter.mode {
        AspectRatioMode::None => {}
        AspectRatioMode::WidthControlsHeight => {
            let height = rect.size[0] / ratio;
            rect.min[1] += (rect.size[1] - height) * pivot[1];
            rect.size[1] = height;
        }
        AspectRatioMode::HeightControlsWidth => {
            let width = rect.size[1] * ratio;
            rect.min[0] += (rect.size[0] - width) * pivot[0];
            rect.size[0] = width;
        }
        AspectRatioMode::FitInParent => {
            if let Some(parent) = parent {
                rect = fitted_rect(ratio, parent, false);
            }
        }
        AspectRatioMode::EnvelopeParent => {
            if let Some(parent) = parent {
                rect = fitted_rect(ratio, parent, true);
            }
        }
    }
    rect
}

/// The rectangle that fits inside the parent rectangle, or the rectangle that
/// envelops it, keeping the aspect ratio and centred in the parent.
fn fitted_rect(ratio: f32, parent: CanvasRect, envelope: bool) -> CanvasRect {
    let [parent_width, parent_height] = parent.size;
    if parent_width <= 0.0 || parent_height <= 0.0 {
        return CanvasRect {
            min: parent.min,
            size: parent.size,
        };
    }
    let size = if ratio >= parent_width / parent_height {
        if envelope {
            [parent_height * ratio, parent_height]
        } else {
            [parent_width, parent_width / ratio]
        }
    } else if envelope {
        [parent_width, parent_width / ratio]
    } else {
        [parent_height * ratio, parent_height]
    };
    CanvasRect {
        min: [
            parent.min[0] + (parent_width - size[0]) * 0.5,
            parent.min[1] + (parent_height - size[1]) * 0.5,
        ],
        size,
    }
}
