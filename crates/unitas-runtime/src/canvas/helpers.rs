use unitas_render::glyphs::count_characters_and_words;

use super::{
    CanvasRect, ContentSizeFitMode, EntityId, FontLibrary, GAMEPAD_BUTTON_DPAD_DOWN,
    GAMEPAD_BUTTON_DPAD_LEFT, GAMEPAD_BUTTON_DPAD_RIGHT, GAMEPAD_BUTTON_DPAD_UP, HashMap,
    HorizontalAlign, HorizontalWrapMode, KEY_DOWN_ARROW, KEY_LEFT_ARROW, KEY_RIGHT_ARROW,
    KEY_UP_ARROW, LayoutGroupAxis, Rect, RectTransformComponent, STICK_NAVIGATION_THRESHOLD,
    TextAnchor, TextLayoutBox, TextLayoutConfig, TextStyle, UiContentSizeFitterComponent,
    UiDrawItem, UiInputFieldComponent, UiLayoutGroupComponent, VerticalAlign,
    layout_rich_text_in_box, layout_text_in_box, parse_rich_spans, project_font_families,
    runtime_fonts, with_item_font_family,
};
use crate::InputState;

pub(super) fn push_input_field_caret_item(
    field: &UiInputFieldComponent,
    rect_px: [f32; 4],
    text_rect: [f32; 4],
    font_px: f32,
    scale: f32,
    clip: Option<[f32; 4]>,
    items: &mut Vec<UiDrawItem>,
) {
    let caret_idx = UiInputFieldComponent::clamp_caret(&field.text, field.caret_position);
    let prefix = &field.text[..caret_idx];
    let comp_prefix = if field.composition_text.is_empty() {
        ""
    } else if let Some((_, cursor_end)) = field.composition_cursor {
        let clamped = UiInputFieldComponent::clamp_caret(&field.composition_text, cursor_end);
        &field.composition_text[..clamped]
    } else {
        field.composition_text.as_str()
    };
    let full_prefix = if comp_prefix.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix}{comp_prefix}")
    };
    let prefix_width = measure_text_preferred(
        &full_prefix,
        font_px,
        field.color,
        None,
        false,
        TextLayoutConfig::default(),
        [0.0, 0.0],
    )[0];
    let caret_w = (2.0 * scale).round().max(2.0);
    let caret_h = font_px.min(text_rect[3]).max(4.0);
    let max_x = (text_rect[0] + text_rect[2] - caret_w).max(text_rect[0]);
    let caret_x = (text_rect[0] + prefix_width).min(max_x);
    let caret_y = text_rect[1];
    items.push(UiDrawItem {
        rect_px: [caret_x, caret_y, caret_w, caret_h],
        color: field.color,
        sprite: None,
        text: None,
        text_layout: TextLayoutConfig::default(),
        text_clip_rect: Some(rect_px),
        text_font_family: None,
        clip_rect: clip,
        rich_text: false,
    });
}

pub(super) fn intersect_clip(a: Option<[f32; 4]>, b: Option<[f32; 4]>) -> Option<[f32; 4]> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let x = a[0].max(b[0]);
            let y = a[1].max(b[1]);
            let right = (a[0] + a[2]).min(b[0] + b[2]);
            let bottom = (a[1] + a[3]).min(b[1] + b[3]);
            (right > x && bottom > y).then_some([x, y, right - x, bottom - y])
        }
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

pub(super) fn step_focus(
    focusables: &[EntityId],
    current: Option<EntityId>,
    step: i32,
) -> EntityId {
    let index = current
        .and_then(|id| focusables.iter().position(|&candidate| candidate == id))
        .unwrap_or(0);
    let next = (index as i32 + step).rem_euclid(focusables.len() as i32) as usize;
    focusables[next]
}

pub(super) fn prev_char_boundary(text: &str, pos: usize) -> usize {
    let mut idx = pos.min(text.len());
    if idx == 0 {
        return 0;
    }
    idx -= 1;
    while idx > 0 && !text.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

pub(super) fn next_char_boundary(text: &str, pos: usize) -> usize {
    let mut idx = pos.min(text.len());
    if idx >= text.len() {
        return text.len();
    }
    idx += 1;
    while idx < text.len() && !text.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

pub(super) fn navigation_direction(
    input: &InputState,
    prev_axes: [f64; 2],
    axes: [f64; 2],
) -> Option<[f32; 2]> {
    if input.is_key_pressed(KEY_RIGHT_ARROW)
        || input.is_gamepad_button_pressed(GAMEPAD_BUTTON_DPAD_RIGHT)
        || (prev_axes[0] < STICK_NAVIGATION_THRESHOLD && axes[0] >= STICK_NAVIGATION_THRESHOLD)
    {
        return Some([1.0, 0.0]);
    }
    if input.is_key_pressed(KEY_LEFT_ARROW)
        || input.is_gamepad_button_pressed(GAMEPAD_BUTTON_DPAD_LEFT)
        || (prev_axes[0] > -STICK_NAVIGATION_THRESHOLD && axes[0] <= -STICK_NAVIGATION_THRESHOLD)
    {
        return Some([-1.0, 0.0]);
    }
    if input.is_key_pressed(KEY_DOWN_ARROW)
        || input.is_gamepad_button_pressed(GAMEPAD_BUTTON_DPAD_DOWN)
        || (prev_axes[1] > -STICK_NAVIGATION_THRESHOLD && axes[1] <= -STICK_NAVIGATION_THRESHOLD)
    {
        return Some([0.0, 1.0]);
    }
    if input.is_key_pressed(KEY_UP_ARROW)
        || input.is_gamepad_button_pressed(GAMEPAD_BUTTON_DPAD_UP)
        || (prev_axes[1] < STICK_NAVIGATION_THRESHOLD && axes[1] >= STICK_NAVIGATION_THRESHOLD)
    {
        return Some([0.0, -1.0]);
    }
    None
}

pub(super) fn canvas_rect_to_pixels(
    rect: CanvasRect,
    canvas_size: [f32; 2],
    scale: f32,
) -> [f32; 4] {
    let x = rect.min[0] * scale;
    let width = rect.size[0] * scale;
    let top = (canvas_size[1] - rect.min[1] - rect.size[1]) * scale;
    let height = rect.size[1] * scale;
    [x, top, width, height]
}

pub(super) struct SubtreeLayoutContext<'a> {
    pub(super) canvas_size: [f32; 2],
    pub(super) scale: f32,
    pub(super) pref_sizes: &'a HashMap<EntityId, [f32; 2]>,
}

#[derive(Clone, Copy)]
pub(super) struct DrawModifiers {
    pub(super) clip: Option<[f32; 4]>,
    pub(super) alpha: f32,
}

pub(super) fn measure_text_preferred(
    content: &str,
    font_size: f32,
    color: [f32; 4],
    family: Option<&str>,
    rich_text: bool,
    layout: TextLayoutConfig,
    box_size: [f32; 2],
) -> [f32; 2] {
    let measured = measure_text_layout(
        content, font_size, color, family, rich_text, layout, box_size,
    );
    [measured.width, measured.height]
}

/// The measurements of a laid-out text: its size and the counts of the
/// characters, the words and the lines it laid out.
pub(super) struct MeasuredText {
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) character_count: u32,
    pub(super) word_count: u32,
    pub(super) line_count: u32,
}

/// Measures a text the draw path lays out and counts what it laid out.
pub(super) fn measure_text_layout(
    content: &str,
    font_size: f32,
    color: [f32; 4],
    family: Option<&str>,
    rich_text: bool,
    layout: TextLayoutConfig,
    box_size: [f32; 2],
) -> MeasuredText {
    if content.is_empty() || font_size <= 0.0 {
        return MeasuredText {
            width: 0.0,
            height: 0.0,
            character_count: 0,
            word_count: 0,
            line_count: 0,
        };
    }
    let Ok(mut fonts) = runtime_fonts::ui_fonts().lock() else {
        let (character_count, word_count) = count_characters_and_words(content);
        return MeasuredText {
            width: content.len() as f32 * font_size * 0.6,
            height: font_size,
            character_count,
            word_count,
            line_count: u32::from(character_count > 0),
        };
    };
    fonts.sync_active_family();
    let wrap = layout.horizontal_overflow == HorizontalWrapMode::Wrap;
    let layout_box = TextLayoutBox {
        rect: Rect {
            x: 0.0,
            y: 0.0,
            width: box_size[0],
            height: box_size[1],
        },
        horizontal_align: layout.alignment.horizontal(),
        vertical_align: layout.alignment.vertical(),
        wrap,
        max_width: wrap.then_some(box_size[0]),
        line_spacing: layout.line_spacing,
    };
    let style = TextStyle::new(font_size, font_size, color);
    let measured = with_item_font_family(&mut fonts, family, |fonts| {
        if rich_text {
            ensure_rich_weight_faces(fonts, family);
            let spans = parse_rich_spans(content);
            layout_rich_text_in_box(fonts, &spans, &layout_box, &style)
        } else {
            layout_text_in_box(fonts, content, &layout_box, &style)
        }
    });
    MeasuredText {
        width: measured.width,
        height: measured.height.max(font_size),
        character_count: measured.character_count,
        word_count: measured.word_count,
        line_count: measured.line_count,
    }
}

pub(super) fn ensure_rich_weight_faces(fonts: &mut FontLibrary, family: Option<&str>) {
    let Some(name) = family.map(str::trim).filter(|n| !n.is_empty()) else {
        return;
    };
    let bold = format!("{name} Bold");
    if !project_font_families()
        .iter()
        .any(|registered| registered.as_str() == bold)
    {
        return;
    }
    let previous = fonts.family().map(str::to_string);
    let _ = fonts.resolve_family(&bold);
    fonts.set_family(previous.as_deref().or(Some(name)));
}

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
