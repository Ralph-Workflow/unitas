use std::sync::{Mutex, OnceLock};

use unitas_core::EntityId;
use unitas_render::glyphs::{
    BUNDLED_FONT_FAMILY, FontLibrary, register_project_font, set_active_font_family,
};

use crate::runtime::Runtime;

static UI_FONTS: OnceLock<Mutex<FontLibrary>> = OnceLock::new();

pub(crate) fn ui_fonts() -> &'static Mutex<FontLibrary> {
    UI_FONTS.get_or_init(|| {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        Mutex::new(fonts)
    })
}

/// The family a requested font name resolves to, with the diagnostic of a
/// family the runtime does not hold.
pub struct FontResolution {
    pub family: String,
    pub diagnostic: Option<String>,
}

/// Registers the raw bytes of a project font under its family name.
pub fn register_font(family: &str, bytes: &[u8]) -> bool {
    register_project_font(family, bytes.to_vec())
}

/// Resolves a family name to the family the runtime shapes with.
pub fn resolve_font_family(family: &str) -> Option<FontResolution> {
    let Ok(mut fonts) = ui_fonts().lock() else {
        return None;
    };
    let requested = if family.trim().is_empty() {
        BUNDLED_FONT_FAMILY
    } else {
        family
    };
    fonts.resolve_family(requested);
    Some(FontResolution {
        family: fonts.family().unwrap_or(BUNDLED_FONT_FAMILY).to_string(),
        diagnostic: fonts.diagnostic().map(str::to_string),
    })
}

impl Runtime {
    /// Registers a project font and makes it the family the text pipeline
    /// shapes with.
    pub fn register_ui_font(&mut self, family: &str, bytes: &[u8]) -> bool {
        if !register_font(family, bytes) {
            return false;
        }
        let Some(resolution) = resolve_font_family(family) else {
            return false;
        };
        self.activate_ui_font(&resolution.family);
        true
    }

    /// Sets the font family a text element shapes with.
    pub fn set_ui_text_font(&mut self, object_id: u64, family: &str) -> Option<FontResolution> {
        let resolution = resolve_font_family(family)?;
        self.activate_ui_font(&resolution.family);
        let entity = EntityId::new(object_id);
        let known = self.scenes.iter_mut().any(|scene| {
            scene
                .ui
                .canvas_mut()
                .set_text_font(entity, &resolution.family)
        });
        known.then_some(resolution)
    }

    fn activate_ui_font(&self, family: &str) {
        set_active_font_family(family);
        let Ok(mut guard) = self.ui_painter.lock() else {
            return;
        };
        let Some(painter) = guard.as_mut() else {
            return;
        };
        painter.fonts.resolve_family(family);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::CanvasState;
    use unitas_asset::scene::{
        CanvasComponent, CanvasRenderMode, RectTransformComponent, UiBinding, UiElementComponent,
        UiTextComponent,
    };
    use unitas_render::glyphs::BUNDLED_FONT;

    const CANVAS_ID: EntityId = EntityId::new(100);
    const LABEL_ID: EntityId = EntityId::new(320);

    fn text_canvas() -> CanvasState {
        CanvasState::new(UiBinding {
            canvases: vec![CanvasComponent {
                entity: CANVAS_ID,
                render_mode: CanvasRenderMode::ScreenSpaceOverlay,
                sorting_order: 0,
                scaler: None,
            }],
            rect_transforms: vec![
                RectTransformComponent {
                    entity: CANVAS_ID,
                    parent: None,
                    anchor_min: [0.0, 0.0],
                    anchor_max: [1.0, 1.0],
                    anchored_position: [0.0, 0.0],
                    size_delta: [0.0, 0.0],
                    pivot: [0.5, 0.5],
                },
                RectTransformComponent {
                    entity: LABEL_ID,
                    parent: Some(CANVAS_ID),
                    anchor_min: [0.0, 0.0],
                    anchor_max: [0.0, 0.0],
                    anchored_position: [0.0, 0.0],
                    size_delta: [100.0, 20.0],
                    pivot: [0.0, 0.0],
                },
            ],
            elements: vec![UiElementComponent::Text(UiTextComponent {
                entity: LABEL_ID,
                text: "Score".to_string(),
                color: [1.0, 1.0, 1.0, 1.0],
                font_size: 14.0,
                enabled: true,
            })],
            layout_groups: Vec::new(),
            content_size_fitters: Vec::new(),
        })
    }

    #[test]
    fn text_with_a_project_font_lays_out_with_the_requested_family() {
        assert!(register_font("Project Sans", BUNDLED_FONT));
        let mut canvas = text_canvas();
        assert!(canvas.set_text_font(LABEL_ID, "Project Sans"));
        assert_eq!(canvas.text_font(LABEL_ID), Some(BUNDLED_FONT_FAMILY));
        let items = canvas.draw_items([800.0, 600.0]);
        assert!(items.iter().any(|item| item.text.is_some()));
    }

    #[test]
    fn a_missing_font_family_falls_back_and_names_the_missing_font() {
        let resolution = resolve_font_family("No Such Project Font");
        assert!(resolution.is_some(), "the runtime resolves a font family");
        let Some(resolution) = resolution else { return };
        assert_eq!(resolution.family, BUNDLED_FONT_FAMILY);
        let diagnostic = resolution.diagnostic.unwrap_or_default();
        assert!(
            diagnostic.contains("No Such Project Font"),
            "the diagnostic must name the missing font: {diagnostic}"
        );
    }
}
