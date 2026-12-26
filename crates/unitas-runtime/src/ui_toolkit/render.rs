use std::collections::HashMap;

use unitas_render::{CanvasRect, CanvasUiItem, TextOverlayItem};

use super::Element;
use super::layout::DEFAULT_FONT_SIZE;
use super::style::{ElementKind, StyleBlock};

pub fn emit_items(
    elements: &HashMap<u64, Element>,
    styles: &HashMap<u64, StyleBlock>,
    rects: &HashMap<u64, [f32; 4]>,
    clips: &HashMap<u64, Option<[f32; 4]>>,
    order: &[u64],
) -> Vec<CanvasUiItem> {
    let mut items: Vec<CanvasUiItem> = Vec::new();
    for id in order {
        let Some(element) = elements.get(id) else {
            continue;
        };
        let Some(style) = styles.get(id) else {
            continue;
        };
        let Some(rect) = rects.get(id).copied() else {
            continue;
        };
        let clip = clips.get(id).copied().flatten();
        let opacity = style.opacity.unwrap_or(1.0);
        if let Some(color) = style.background_color {
            items.push(CanvasUiItem::Rect(CanvasRect {
                rect,
                color: apply_opacity(color, opacity),
                sprite: None,
                uv_rect: [0.0, 0.0, 1.0, 1.0],
                clip_rect: clip,
            }));
        }
        if let Some(width) = style.border_width
            && width > 0.0
            && let Some(color) = style.border_color
        {
            for border in border_rects(rect, width) {
                items.push(CanvasUiItem::Rect(CanvasRect {
                    rect: border,
                    color: apply_opacity(color, opacity),
                    sprite: None,
                    uv_rect: [0.0, 0.0, 1.0, 1.0],
                    clip_rect: clip,
                }));
            }
        }
        if let Some(text) = element.text.as_ref()
            && !text.is_empty()
            && matches!(element.kind, ElementKind::Label | ElementKind::Button)
        {
            let item = TextOverlayItem {
                text: text.clone(),
                x: rect[0],
                y: rect[1],
                size_px: style.font_size.unwrap_or(DEFAULT_FONT_SIZE),
                color: apply_opacity(style.color.unwrap_or([1.0, 1.0, 1.0, 1.0]), opacity),
                rect,
                clip_rect: clip,
                ..TextOverlayItem::default()
            };
            items.push(CanvasUiItem::Text(item));
        }
    }
    items
}

pub fn hit_test(
    rects: &HashMap<u64, [f32; 4]>,
    clips: &HashMap<u64, Option<[f32; 4]>>,
    order: &[u64],
    pos: [f32; 2],
) -> Option<u64> {
    for id in order.iter().rev() {
        let Some(rect) = rects.get(id).copied() else {
            continue;
        };
        if !contains(rect, pos) {
            continue;
        }
        if let Some(clip) = clips.get(id).copied().flatten()
            && !contains(clip, pos)
        {
            continue;
        }
        return Some(*id);
    }
    None
}

fn apply_opacity(color: [f32; 4], opacity: f32) -> [f32; 4] {
    [color[0], color[1], color[2], color[3] * opacity]
}

fn border_rects(rect: [f32; 4], width: f32) -> [[f32; 4]; 4] {
    let [x, y, w, h] = rect;
    [
        [x, y, w, width],
        [x + w - width, y, width, h],
        [x, y + h - width, w, width],
        [x, y, width, h],
    ]
}

fn contains(rect: [f32; 4], pos: [f32; 2]) -> bool {
    pos[0] >= rect[0]
        && pos[0] <= rect[0] + rect[2]
        && pos[1] >= rect[1]
        && pos[1] <= rect[1] + rect[3]
}
