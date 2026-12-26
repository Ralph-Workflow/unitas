use unitas_render::{CanvasRect, CanvasUiItem, TextOverlayItem};

use crate::canvas::HorizontalWrapMode;
use crate::runtime::Runtime;

/// Converts the runtime canvas into the ordered GPU canvas contract.
///
/// The order of the returned items is the canvas draw order, so the GPU draws
/// rectangles and text exactly where the canvas places them.
pub(crate) fn canvas_ui_items(runtime: &Runtime, width: u32, height: u32) -> Vec<CanvasUiItem> {
    let mut items = Vec::new();
    for item in runtime.ui_draw_items_for([width as f32, height as f32]) {
        match item.text {
            Some(text) => {
                let wrap = item.text_layout.horizontal_overflow == HorizontalWrapMode::Wrap;
                items.push(CanvasUiItem::Text(TextOverlayItem {
                    text: text.text,
                    x: text.x,
                    y: text.y,
                    size_px: text.size_px,
                    color: text.color,
                    rect: item.rect_px,
                    horizontal_align: item.text_layout.alignment.horizontal(),
                    vertical_align: item.text_layout.alignment.vertical(),
                    wrap,
                    max_width: wrap.then_some(item.rect_px[2]),
                    line_spacing: item.text_layout.line_spacing,
                    clip_rect: item.text_clip_rect,
                    rich_text: item.rich_text,
                    font_family: item.text_font_family.clone(),
                }));
            }
            None => {
                let (sprite, uv_rect) = match item.sprite.as_ref() {
                    Some(sprite_ref) => (
                        unitas_render::ui_pass::ui_sprite_texture(&sprite_ref.texture_guid),
                        sprite_ref.uv_rect,
                    ),
                    None => (None, [0.0, 0.0, 1.0, 1.0]),
                };
                items.push(CanvasUiItem::Rect(CanvasRect {
                    rect: item.rect_px,
                    color: item.color,
                    sprite,
                    uv_rect,
                    clip_rect: intersect_clip(item.clip_rect, item.text_clip_rect),
                }));
            }
        }
    }
    items.extend(
        runtime
            .ui_toolkit
            .emit_canvas_ui_items([width as f32, height as f32]),
    );
    items
}

/// Keeps the element mask and the item clip, so masked canvas rects stay clipped.
fn intersect_clip(mask: Option<[f32; 4]>, item_clip: Option<[f32; 4]>) -> Option<[f32; 4]> {
    match (mask, item_clip) {
        (Some(mask), Some(item_clip)) => {
            let x = mask[0].max(item_clip[0]);
            let y = mask[1].max(item_clip[1]);
            let right = (mask[0] + mask[2]).min(item_clip[0] + item_clip[2]);
            let bottom = (mask[1] + mask[3]).min(item_clip[1] + item_clip[3]);
            if right <= x || bottom <= y {
                // The clips do not overlap; a degenerate clip hides the item,
                // as the CPU compositor skipped it.
                return Some([x, y, 0.0, 0.0]);
            }
            Some([x, y, right - x, bottom - y])
        }
        (Some(mask), None) => Some(mask),
        (None, Some(item_clip)) => Some(item_clip),
        (None, None) => None,
    }
}
