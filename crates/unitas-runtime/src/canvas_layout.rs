//! Layout-group helpers for `canvas` (size-gate split).

use std::collections::HashMap;

use unitas_asset::scene::{
    ContentSizeFitMode, LayoutGroupAxis, RectTransformComponent, UiContentSizeFitterComponent,
    UiLayoutGroupComponent,
};
use unitas_core::EntityId;

use super::{CanvasRect, HorizontalAlign, TextAnchor, VerticalAlign};

pub(super) fn layout_group_preferred_size(
    group: &UiLayoutGroupComponent,
    child_prefs: &[[f32; 2]],
) -> [f32; 2] {
    let pad_h = (group.padding.left + group.padding.right) as f32;
    let pad_v = (group.padding.top + group.padding.bottom) as f32;
    if child_prefs.is_empty() {
        return [pad_h.max(0.0), pad_v.max(0.0)];
    }
    let total_spacing = group.spacing * (child_prefs.len().saturating_sub(1) as f32);
    match group.axis {
        LayoutGroupAxis::Horizontal => {
            let sum_w: f32 = child_prefs.iter().map(|p| p[0]).sum();
            let max_h: f32 = child_prefs.iter().map(|p| p[1]).fold(0.0, f32::max);
            [
                (pad_h + sum_w + total_spacing).max(0.0),
                (pad_v + max_h).max(0.0),
            ]
        }
        LayoutGroupAxis::Vertical => {
            let max_w: f32 = child_prefs.iter().map(|p| p[0]).fold(0.0, f32::max);
            let sum_h: f32 = child_prefs.iter().map(|p| p[1]).sum();
            [
                (pad_h + max_w).max(0.0),
                (pad_v + sum_h + total_spacing).max(0.0),
            ]
        }
    }
}

pub(super) fn apply_content_size_fitter(
    fitter: &UiContentSizeFitterComponent,
    transform: &RectTransformComponent,
    mut rect: CanvasRect,
    pref: [f32; 2],
) -> CanvasRect {
    if matches!(
        fitter.horizontal_fit,
        ContentSizeFitMode::MinSize | ContentSizeFitMode::PreferredSize
    ) {
        let old_w = rect.size[0];
        let new_w = pref[0].max(0.0);
        rect.min[0] += (old_w - new_w) * transform.pivot[0];
        rect.size[0] = new_w;
    }
    if matches!(
        fitter.vertical_fit,
        ContentSizeFitMode::MinSize | ContentSizeFitMode::PreferredSize
    ) {
        let old_h = rect.size[1];
        let new_h = pref[1].max(0.0);
        rect.min[1] += (old_h - new_h) * transform.pivot[1];
        rect.size[1] = new_h;
    }
    rect
}

pub(super) fn alignment_fractions(alignment: u32) -> (f32, f32) {
    let anchor = TextAnchor::from_u32(alignment).unwrap_or(TextAnchor::UpperLeft);
    let h = match anchor.horizontal() {
        HorizontalAlign::Left => 0.0,
        HorizontalAlign::Center => 0.5,
        HorizontalAlign::Right => 1.0,
    };
    let v = match anchor.vertical() {
        VerticalAlign::Top => 0.0,
        VerticalAlign::Middle => 0.5,
        VerticalAlign::Bottom => 1.0,
    };
    (h, v)
}

pub(super) fn resolve_layout_group_children(
    group: &UiLayoutGroupComponent,
    parent_rect: CanvasRect,
    children: &[EntityId],
    rects: &HashMap<EntityId, RectTransformComponent>,
    pref_sizes: &HashMap<EntityId, [f32; 2]>,
) -> Vec<CanvasRect> {
    let count = children.len();
    if count == 0 {
        return Vec::new();
    }
    let pad_l = group.padding.left as f32;
    let pad_r = group.padding.right as f32;
    let pad_t = group.padding.top as f32;
    let pad_b = group.padding.bottom as f32;
    let inner_w = (parent_rect.size[0] - pad_l - pad_r).max(0.0);
    let inner_h = (parent_rect.size[1] - pad_t - pad_b).max(0.0);
    let base_sizes: Vec<[f32; 2]> = children
        .iter()
        .map(|id| {
            let raw = rects.get(id).map_or([0.0, 0.0], |r| r.size_delta);
            let pref = pref_sizes.get(id).copied().unwrap_or(raw);
            [
                if group.child_control_width {
                    pref[0]
                } else {
                    raw[0]
                }
                .max(0.0),
                if group.child_control_height {
                    pref[1]
                } else {
                    raw[1]
                }
                .max(0.0),
            ]
        })
        .collect();
    let (align_x, align_y) = alignment_fractions(group.child_alignment);
    match group.axis {
        LayoutGroupAxis::Horizontal => layout_horizontal_children(
            group,
            parent_rect,
            inner_w,
            inner_h,
            &base_sizes,
            (align_x, align_y),
        ),
        LayoutGroupAxis::Vertical => layout_vertical_children(
            group,
            parent_rect,
            inner_w,
            inner_h,
            &base_sizes,
            (align_x, align_y),
        ),
    }
}

pub(super) fn layout_horizontal_children(
    group: &UiLayoutGroupComponent,
    parent_rect: CanvasRect,
    inner_w: f32,
    inner_h: f32,
    base_sizes: &[[f32; 2]],
    align: (f32, f32),
) -> Vec<CanvasRect> {
    let count = base_sizes.len();
    let total_spacing = group.spacing * (count.saturating_sub(1) as f32);
    let sum_w: f32 = base_sizes.iter().map(|s| s[0]).sum();
    let extra_w = (inner_w - (sum_w + total_spacing)).max(0.0);
    let expand_add = if group.child_force_expand_width {
        extra_w / (count as f32)
    } else {
        0.0
    };
    let start_offset_x = if group.child_force_expand_width {
        0.0
    } else {
        extra_w * align.0
    };
    let mut cursor_x = parent_rect.min[0] + (group.padding.left as f32) + start_offset_x;
    let top_y = parent_rect.min[1] + parent_rect.size[1] - (group.padding.top as f32);
    let mut out = Vec::with_capacity(count);
    for base in base_sizes {
        let w = if group.child_control_width {
            base[0] + expand_add
        } else {
            base[0]
        };
        let h = if group.child_control_height && group.child_force_expand_height {
            inner_h
        } else {
            base[1]
        };
        let slack_y = (inner_h - h).max(0.0);
        let child_top_y = top_y - slack_y * align.1;
        out.push(CanvasRect {
            min: [cursor_x, child_top_y - h],
            size: [w, h],
        });
        cursor_x += w + group.spacing;
    }
    out
}

pub(super) fn layout_vertical_children(
    group: &UiLayoutGroupComponent,
    parent_rect: CanvasRect,
    inner_w: f32,
    inner_h: f32,
    base_sizes: &[[f32; 2]],
    align: (f32, f32),
) -> Vec<CanvasRect> {
    let count = base_sizes.len();
    let total_spacing = group.spacing * (count.saturating_sub(1) as f32);
    let sum_h: f32 = base_sizes.iter().map(|s| s[1]).sum();
    let extra_h = (inner_h - (sum_h + total_spacing)).max(0.0);
    let expand_add = if group.child_force_expand_height {
        extra_h / (count as f32)
    } else {
        0.0
    };
    let start_offset_y = if group.child_force_expand_height {
        0.0
    } else {
        extra_h * align.1
    };
    let left_x = parent_rect.min[0] + (group.padding.left as f32);
    let mut cursor_top_y =
        parent_rect.min[1] + parent_rect.size[1] - (group.padding.top as f32) - start_offset_y;
    let mut out = Vec::with_capacity(count);
    for base in base_sizes {
        let h = if group.child_control_height {
            base[1] + expand_add
        } else {
            base[1]
        };
        let w = if group.child_control_width && group.child_force_expand_width {
            inner_w
        } else {
            base[0]
        };
        let slack_x = (inner_w - w).max(0.0);
        let child_min_x = left_x + slack_x * align.0;
        out.push(CanvasRect {
            min: [child_min_x, cursor_top_y - h],
            size: [w, h],
        });
        cursor_top_y -= h + group.spacing;
    }
    out
}
