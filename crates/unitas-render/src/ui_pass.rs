use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub use crate::glyphs::{HorizontalAlign, VerticalAlign};
use crate::gpu::{CanvasRect, CanvasUiItem};
use crate::image::Rgba8;
use crate::render_targets::{RenderTargetHandle, render_target_frame, render_target_size};

static UI_SPRITE_REGISTRY: OnceLock<Mutex<HashMap<String, Arc<Rgba8>>>> = OnceLock::new();
static RENDER_TEXTURE_REGISTRY: OnceLock<Mutex<HashMap<String, RenderTargetHandle>>> =
    OnceLock::new();

fn ui_sprite_registry() -> &'static Mutex<HashMap<String, Arc<Rgba8>>> {
    UI_SPRITE_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn render_texture_registry() -> &'static Mutex<HashMap<String, RenderTargetHandle>> {
    RENDER_TEXTURE_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Binds a render target to a texture guid, so the canvas resolves the guid
/// to the latest frame of that target.
pub fn register_render_texture_guid(guid: &str, handle: RenderTargetHandle) {
    let mut guard = match render_texture_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.insert(guid.to_string(), handle);
}

fn render_texture_handle(guid: &str) -> Option<RenderTargetHandle> {
    let guard = match render_texture_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.get(guid).copied()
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
    if let Some(handle) = render_texture_handle(guid)
        && let Some(frame) = render_target_frame(handle)
    {
        return Some(frame);
    }
    let guard = match ui_sprite_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.get(guid).cloned()
}

pub fn ui_sprite_size(guid: &str) -> Option<[f32; 2]> {
    if let Some(handle) = render_texture_handle(guid)
        && let Some((width, height)) = render_target_size(handle)
    {
        return Some([width as f32, height as f32]);
    }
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UiTextureSource<'a> {
    Solid,
    Sprite(&'a Rgba8),
    Atlas,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiDrawRun<'a> {
    pub start: usize,
    pub end: usize,
    pub source: UiTextureSource<'a>,
    pub clip: Option<[f32; 4]>,
}

pub fn ui_draw_runs(items: &[CanvasUiItem]) -> Vec<UiDrawRun<'_>> {
    let mut runs: Vec<UiDrawRun<'_>> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let (source, clip) = match item {
            CanvasUiItem::Rect(rect) => (rect_texture(rect), rect.clip_rect),
            CanvasUiItem::Text(text) => (UiTextureSource::Atlas, text.clip_rect),
        };
        match runs.last_mut() {
            Some(run) if run.source == source && run.clip == clip => run.end = index + 1,
            _ => runs.push(UiDrawRun {
                start: index,
                end: index + 1,
                source,
                clip,
            }),
        }
    }
    runs
}

fn rect_texture(rect: &CanvasRect) -> UiTextureSource<'_> {
    match rect
        .sprite
        .as_ref()
        .map(|image| image.as_ref())
        .filter(|image| image.width > 0 && image.height > 0)
    {
        Some(image) => UiTextureSource::Sprite(image),
        None => UiTextureSource::Solid,
    }
}
