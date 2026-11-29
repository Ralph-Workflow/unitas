use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub use crate::glyphs::{HorizontalAlign, VerticalAlign};
use crate::image::Rgba8;

static UI_SPRITE_REGISTRY: OnceLock<Mutex<HashMap<String, Arc<Rgba8>>>> = OnceLock::new();

fn ui_sprite_registry() -> &'static Mutex<HashMap<String, Arc<Rgba8>>> {
    UI_SPRITE_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn register_ui_sprite_image(guid: impl Into<String>, image: Rgba8) {
    let mut guard = match ui_sprite_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.insert(guid.into(), Arc::new(image));
}

pub fn ui_sprite_image(guid: &str) -> Option<Rgba8> {
    let guard = match ui_sprite_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.get(guid).map(|image| (**image).clone())
}

pub fn ui_sprite_texture(guid: &str) -> Option<Arc<Rgba8>> {
    let guard = match ui_sprite_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.get(guid).cloned()
}

pub fn ui_sprite_size(guid: &str) -> Option<[f32; 2]> {
    let guard = match ui_sprite_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard
        .get(guid)
        .map(|image| [image.width as f32, image.height as f32])
}

pub const FOCUS_INDICATOR_COLOR: [f32; 4] = [1.0, 0.9, 0.0, 1.0];

pub fn focus_border_rects(rect: [f32; 4], thickness: f32) -> [[f32; 4]; 4] {
    let clamped = thickness.min(rect[2] * 0.5).min(rect[3] * 0.5).max(1.0);
    [
        [rect[0], rect[1], rect[2], clamped],
        [rect[0], rect[1] + rect[3] - clamped, rect[2], clamped],
        [rect[0], rect[1], clamped, rect[3]],
        [rect[0] + rect[2] - clamped, rect[1], clamped, rect[3]],
    ]
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpriteRef {
    pub texture_guid: String,
    pub uv_rect: [f32; 4],
}
