use crate::canvas::{
    BestFitConfig, CanvasScalerOverride, CanvasState, InputFieldEndEditEvent,
    InputFieldValueChangedEvent, SliderValueChangedEvent, TextLayoutConfig, TextOverride,
    ToggleValueChangedEvent, UiCanvasGroupComponent, UiDrawItem, UiInputFieldComponent,
    UiScrollRectComponent, UiSliderComponent, UiToggleComponent,
};
use std::collections::HashMap;
use unitas_asset::scene::{UiBinding, UiElementComponent};
use unitas_core::EntityId;
pub struct UiComponents {
    canvas: CanvasState,
    texts: HashMap<EntityId, TextOverride>,
}
impl UiComponents {
    pub fn new(binding: UiBinding) -> Self {
        let mut texts = HashMap::new();
        let mut configs: Vec<(EntityId, Option<BestFitConfig>, bool)> = Vec::new();
        for element in &binding.elements {
            if let UiElementComponent::Text(text) = element {
                texts.insert(
                    text.entity,
                    TextOverride {
                        text: text.text.clone(),
                        font_size: text.font_size,
                        color: text.color,
                        layout: TextLayoutConfig::default(),
                    },
                );
                configs.push((
                    text.entity,
                    text.best_fit.map(|best_fit| BestFitConfig {
                        enabled: best_fit.enabled,
                        min_size: best_fit.min_size,
                        max_size: best_fit.max_size,
                    }),
                    text.rich_text,
                ));
            }
        }
        let mut canvas = CanvasState::new(binding);
        for (entity, best_fit, rich_text) in configs {
            if let Some(best_fit) = best_fit {
                canvas.set_text_best_fit(entity, best_fit);
            }
            canvas.set_text_rich(entity, rich_text);
        }
        Self { canvas, texts }
    }
    pub fn canvas(&self) -> &CanvasState {
        &self.canvas
    }
    pub fn canvas_mut(&mut self) -> &mut CanvasState {
        &mut self.canvas
    }
    /// The runtime text overrides the draw path applies, so a metrics query
    /// reads the same text, size, and layout the draw reads.
    pub fn text_overrides(&self) -> &HashMap<EntityId, TextOverride> {
        &self.texts
    }
    pub fn set_input_field(&mut self, field: UiInputFieldComponent, screen_size: [f32; 2]) {
        self.canvas
            .ensure_canvas_and_rect(field.entity, screen_size);
        self.canvas.set_input_field(field);
    }
    pub fn input_field(&self, entity: EntityId) -> Option<&UiInputFieldComponent> {
        self.canvas.input_field(entity)
    }
    pub fn set_toggle(&mut self, toggle: UiToggleComponent, screen_size: [f32; 2]) {
        self.canvas
            .ensure_canvas_and_rect(toggle.entity, screen_size);
        self.canvas.set_toggle(toggle);
    }
    pub fn toggle(&self, entity: EntityId) -> Option<&UiToggleComponent> {
        self.canvas.toggle(entity)
    }
    pub fn set_toggle_value(&mut self, entity: EntityId, is_on: bool, notify: bool) -> bool {
        self.canvas.set_toggle_value(entity, is_on, notify)
    }
    pub fn take_toggle_value_changed(&mut self) -> Vec<ToggleValueChangedEvent> {
        self.canvas.take_toggle_value_changed()
    }
    pub fn set_slider(&mut self, slider: UiSliderComponent, screen_size: [f32; 2]) {
        self.canvas
            .ensure_canvas_and_rect(slider.entity, screen_size);
        self.canvas.set_slider(slider);
    }
    pub fn slider(&self, entity: EntityId) -> Option<&UiSliderComponent> {
        self.canvas.slider(entity)
    }
    pub fn set_slider_value(&mut self, entity: EntityId, value: f32, notify: bool) -> bool {
        self.canvas.set_slider_value(entity, value, notify)
    }
    pub fn take_slider_value_changed(&mut self) -> Vec<SliderValueChangedEvent> {
        self.canvas.take_slider_value_changed()
    }
    pub fn set_rect_mask(&mut self, entity: EntityId, enabled: bool) {
        self.canvas.set_rect_mask(entity, enabled);
    }
    pub fn set_scroll_rect(
        &mut self,
        scroll: UiScrollRectComponent,
        screen_size: [f32; 2],
    ) -> bool {
        if scroll.entity.as_u64() == 0 {
            return false;
        }
        self.canvas
            .ensure_canvas_and_rect(scroll.entity, screen_size);
        self.canvas.set_scroll_rect(scroll);
        true
    }
    pub fn scroll_rect(&self, entity: EntityId) -> Option<&UiScrollRectComponent> {
        self.canvas.scroll_rect(entity)
    }
    pub fn set_scroll_rect_normalized_position(
        &mut self,
        entity: EntityId,
        position: [f32; 2],
    ) -> bool {
        self.canvas
            .set_scroll_rect_normalized_position(entity, position)
    }
    pub fn has_text(&self, entity: EntityId) -> bool {
        self.texts.contains_key(&entity)
    }

    /// True when the entity already carries a non-text UI element (button or
    /// image). Auto-allocating a text item on that entity would erase the
    /// "no text component" contract the ABI returns for buttons.
    pub fn has_non_text_element(&self, entity: EntityId) -> bool {
        self.canvas
            .binding()
            .elements
            .iter()
            .any(|element| match element {
                UiElementComponent::Button(button) => button.entity == entity,
                UiElementComponent::Image(image) => image.entity == entity,
                UiElementComponent::Text(_) => false,
                UiElementComponent::Toggle {
                    entity: control, ..
                }
                | UiElementComponent::Slider {
                    entity: control, ..
                }
                | UiElementComponent::ScrollRect {
                    entity: control, ..
                }
                | UiElementComponent::InputField {
                    entity: control, ..
                }
                | UiElementComponent::CanvasGroup {
                    entity: control, ..
                } => *control == entity,
            })
    }

    pub fn ensure_text(&mut self, entity: EntityId, screen_size: [f32; 2]) -> bool {
        if entity.as_u64() == 0 {
            return false;
        }
        if !self.canvas.ensure_text_element(entity, screen_size) {
            return false;
        }
        self.texts.entry(entity).or_insert_with(|| TextOverride {
            text: String::new(),
            font_size: 14.0,
            color: [1.0, 1.0, 1.0, 1.0],
            layout: TextLayoutConfig::default(),
        });
        true
    }

    pub fn set_text_rich(&mut self, entity: EntityId, rich_text: bool) -> bool {
        if !self.texts.contains_key(&entity) {
            return false;
        }
        self.canvas.set_text_rich(entity, rich_text)
    }
    pub fn set_canvas_group(&mut self, group: UiCanvasGroupComponent) -> bool {
        self.canvas.set_canvas_group(group)
    }
    pub fn set_canvas_scaler(&self, scaler: CanvasScalerOverride) -> bool {
        self.canvas.set_canvas_scaler(scaler)
    }
    pub fn set_screen_dpi(&mut self, dpi: f32) {
        self.canvas.set_screen_dpi(dpi);
    }
    pub fn set_input_field_text(&mut self, entity: EntityId, text: &str, notify: bool) -> bool {
        self.canvas.set_input_field_text(entity, text, notify)
    }
    pub fn set_input_field_placeholder(&mut self, entity: EntityId, placeholder: &str) -> bool {
        self.canvas.set_input_field_placeholder(entity, placeholder)
    }
    pub fn set_input_field_interactable(&mut self, entity: EntityId, interactable: bool) -> bool {
        self.canvas
            .set_input_field_interactable(entity, interactable)
    }
    pub fn set_input_field_character_limit(&mut self, entity: EntityId, limit: usize) -> bool {
        self.canvas.set_input_field_character_limit(entity, limit)
    }
    pub fn set_input_field_caret_position(&mut self, entity: EntityId, caret: usize) -> bool {
        self.canvas.set_input_field_caret_position(entity, caret)
    }
    pub fn focus_input_field(&mut self, entity: EntityId, focused: bool) -> bool {
        self.canvas.focus_input_field(entity, focused)
    }
    pub fn hit_input_field(&self, screen_size: [f32; 2], point: (f32, f32)) -> Option<EntityId> {
        self.canvas.hit_test_input_field(point, screen_size)
    }
    pub fn take_input_field_value_changed(&mut self) -> Vec<InputFieldValueChangedEvent> {
        self.canvas.take_input_field_value_changed()
    }
    pub fn take_input_field_end_edit(&mut self) -> Vec<InputFieldEndEditEvent> {
        self.canvas.take_input_field_end_edit()
    }
    pub fn set_text(&mut self, entity: EntityId, text: &str) -> bool {
        match self.texts.get_mut(&entity) {
            Some(state) => {
                state.text = text.to_string();
                true
            }
            None => false,
        }
    }
    /// Overrides the enabled state the scene author gave the element's
    /// object: the seam managed `GameObject.SetActive` pushes through.
    pub fn set_element_enabled(&mut self, entity: EntityId, enabled: bool) -> bool {
        self.canvas.set_element_enabled(entity, enabled);
        true
    }
    pub fn set_style(&mut self, entity: EntityId, font_size: f32, color: [f32; 4]) -> bool {
        match self.texts.get_mut(&entity) {
            Some(state) => {
                state.font_size = font_size;
                state.color = color;
                true
            }
            None => false,
        }
    }
    pub fn set_layout(&mut self, entity: EntityId, layout: TextLayoutConfig) -> bool {
        match self.texts.get_mut(&entity) {
            Some(state) => {
                state.layout = layout;
                true
            }
            None => false,
        }
    }
    pub fn draw_items(&self, screen_size: [f32; 2]) -> Vec<UiDrawItem> {
        self.canvas.draw_items_with(screen_size, &self.texts)
    }
    pub fn hit_button(&self, screen_size: [f32; 2], point: (f32, f32)) -> Option<EntityId> {
        self.canvas.hit_test_button(point, screen_size)
    }
    pub fn pointer_over(&self, screen_size: [f32; 2], point: (f32, f32)) -> bool {
        self.canvas.binding().elements.iter().any(|element| {
            self.canvas
                .element_receives_pointer(element.entity(), screen_size, point)
        }) || self
            .canvas
            .hit_test_input_field(point, screen_size)
            .is_some()
    }
}
