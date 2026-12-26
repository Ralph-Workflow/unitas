use std::collections::HashMap;

use super::Element;
use super::style::{Align, DisplayStyle, ElementKind, FlexDirection, Justify, StyleBlock};

pub const DEFAULT_FONT_SIZE: f32 = 16.0;
pub const GLYPH_WIDTH_RATIO: f32 = 0.5;

pub struct Sides {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Sides {
    pub fn from(values: [Option<f32>; 4]) -> Self {
        Self {
            top: values[0].unwrap_or(0.0),
            right: values[1].unwrap_or(0.0),
            bottom: values[2].unwrap_or(0.0),
            left: values[3].unwrap_or(0.0),
        }
    }
}

pub fn content_box(rect: [f32; 4], padding: [Option<f32>; 4]) -> [f32; 4] {
    let padding = Sides::from(padding);
    [
        rect[0] + padding.left,
        rect[1] + padding.top,
        (rect[2] - padding.left - padding.right).max(0.0),
        (rect[3] - padding.top - padding.bottom).max(0.0),
    ]
}

pub fn element_size(style: &StyleBlock, kind: ElementKind, text: Option<&str>) -> (f32, f32) {
    let font_size = style.font_size.unwrap_or(DEFAULT_FONT_SIZE);
    let (text_width, text_height) = match (kind, text) {
        (ElementKind::Label | ElementKind::Button, Some(text)) if !text.is_empty() => (
            text.chars().count() as f32 * font_size * GLYPH_WIDTH_RATIO,
            font_size,
        ),
        _ => (0.0, 0.0),
    };
    let padding = Sides::from(style.padding);
    let width = style
        .width
        .unwrap_or(text_width + padding.left + padding.right);
    let height = style
        .height
        .unwrap_or(text_height + padding.top + padding.bottom);
    (width, height)
}

pub fn layout_tree(
    elements: &HashMap<u64, Element>,
    styles: &HashMap<u64, StyleBlock>,
    root: u64,
    viewport: [f32; 2],
    rects: &mut HashMap<u64, [f32; 4]>,
    clips: &mut HashMap<u64, Option<[f32; 4]>>,
    order: &mut Vec<u64>,
) {
    let Some(root_style) = styles.get(&root) else {
        return;
    };
    if root_style.display.unwrap_or_default() == DisplayStyle::None {
        return;
    }
    rects.insert(root, [0.0, 0.0, viewport[0], viewport[1]]);
    let mut stack: Vec<(u64, Option<[f32; 4]>)> = vec![(root, None)];
    while let Some((id, parent_clip)) = stack.pop() {
        let Some(element) = elements.get(&id) else {
            continue;
        };
        let Some(style) = styles.get(&id) else {
            continue;
        };
        let Some(rect) = rects.get(&id).copied() else {
            continue;
        };
        order.push(id);
        let clip = if style.overflow_hidden.unwrap_or(false) {
            Some(rect)
        } else {
            parent_clip
        };
        clips.insert(id, clip);
        let children: Vec<u64> = element
            .children
            .iter()
            .copied()
            .filter(|child| is_visible(styles.get(child)))
            .collect();
        if children.is_empty() {
            continue;
        }
        let placements = place_children(&children, rect, style, elements, styles);
        for (child, child_rect) in placements.into_iter().rev() {
            rects.insert(child, child_rect);
            stack.push((child, clip));
        }
    }
}

fn is_visible(style: Option<&StyleBlock>) -> bool {
    style
        .map(|style| style.display.unwrap_or_default() != DisplayStyle::None)
        .unwrap_or(false)
}

struct ChildMeasure {
    id: u64,
    main: f32,
    cross: f32,
    cross_explicit: bool,
    main_margin_start: f32,
    main_margin_end: f32,
    cross_margin_start: f32,
    cross_margin_end: f32,
    grow: f32,
}

fn place_children(
    children: &[u64],
    parent_rect: [f32; 4],
    parent_style: &StyleBlock,
    elements: &HashMap<u64, Element>,
    styles: &HashMap<u64, StyleBlock>,
) -> Vec<(u64, [f32; 4])> {
    let content = content_box(parent_rect, parent_style.padding);
    let direction = parent_style.flex_direction.unwrap_or_default();
    let horizontal = matches!(direction, FlexDirection::Row | FlexDirection::RowReverse);
    let reverse = matches!(
        direction,
        FlexDirection::RowReverse | FlexDirection::ColumnReverse
    );
    let justify = parent_style.justify_content.unwrap_or_default();
    let align = parent_style.align_items.unwrap_or_default();

    let main_content = if horizontal { content[2] } else { content[3] };
    let cross_content = if horizontal { content[3] } else { content[2] };
    let main_start = if horizontal { content[0] } else { content[1] };
    let cross_start = if horizontal { content[1] } else { content[0] };

    let mut measures: Vec<ChildMeasure> = Vec::with_capacity(children.len());
    for id in children {
        let Some(element) = elements.get(id) else {
            continue;
        };
        let Some(style) = styles.get(id) else {
            continue;
        };
        let (width, height) = element_size(style, element.kind, element.text.as_deref());
        let margin = Sides::from(style.margin);
        let grow = style.flex_grow.unwrap_or(0.0).max(0.0);
        measures.push(if horizontal {
            ChildMeasure {
                id: *id,
                main: width,
                cross: height,
                cross_explicit: style.height.is_some(),
                main_margin_start: margin.left,
                main_margin_end: margin.right,
                cross_margin_start: margin.top,
                cross_margin_end: margin.bottom,
                grow,
            }
        } else {
            ChildMeasure {
                id: *id,
                main: height,
                cross: width,
                cross_explicit: style.width.is_some(),
                main_margin_start: margin.top,
                main_margin_end: margin.bottom,
                cross_margin_start: margin.left,
                cross_margin_end: margin.right,
                grow,
            }
        });
    }
    if measures.is_empty() {
        return Vec::new();
    }

    let occupied: f32 = measures
        .iter()
        .map(|measure| measure.main + measure.main_margin_start + measure.main_margin_end)
        .sum();
    let mut free = main_content - occupied;
    let grow_total: f32 = measures.iter().map(|measure| measure.grow).sum();
    if grow_total > 0.0 && free > 0.0 {
        for measure in &mut measures {
            if measure.grow > 0.0 {
                measure.main += free * measure.grow / grow_total;
            }
        }
        free = 0.0;
    }
    if free < 0.0 {
        free = 0.0;
    }

    let count = measures.len() as f32;
    let (offset, gap) = match justify {
        Justify::FlexStart => (0.0, 0.0),
        Justify::Center => (free / 2.0, 0.0),
        Justify::FlexEnd => (free, 0.0),
        Justify::SpaceBetween => {
            if count > 1.0 {
                (0.0, free / (count - 1.0))
            } else {
                (0.0, 0.0)
            }
        }
        Justify::SpaceAround => (free / count / 2.0, free / count),
        Justify::SpaceEvenly => (free / (count + 1.0), free / (count + 1.0)),
    };

    let mut placements: Vec<(u64, [f32; 4])> = Vec::with_capacity(measures.len());
    let mut cursor = main_start + offset;
    let placement_order: Vec<usize> = if reverse {
        (0..measures.len()).rev().collect()
    } else {
        (0..measures.len()).collect()
    };
    for index in placement_order {
        let measure = &measures[index];
        let cross_available =
            (cross_content - measure.cross_margin_start - measure.cross_margin_end).max(0.0);
        let cross_size = if measure.cross_explicit {
            measure.cross
        } else if align == Align::Stretch {
            cross_available
        } else {
            measure.cross
        };
        let cross_position = match align {
            Align::FlexStart | Align::Stretch => cross_start + measure.cross_margin_start,
            Align::Center => {
                cross_start + measure.cross_margin_start + (cross_available - cross_size) / 2.0
            }
            Align::FlexEnd => {
                cross_start + measure.cross_margin_start + (cross_available - cross_size)
            }
        };
        let main_position = cursor + measure.main_margin_start;
        let rect = if horizontal {
            [main_position, cross_position, measure.main, cross_size]
        } else {
            [cross_position, main_position, cross_size, measure.main]
        };
        placements.push((measure.id, rect));
        cursor = main_position + measure.main + measure.main_margin_end + gap;
    }
    placements
}
