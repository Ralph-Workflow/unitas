use unitas_asset::scene::{
    ContentSizeFitMode, LayoutGroupAxis, UiContentSizeFitterComponent, UiLayoutGroupComponent,
    UiPadding,
};
use unitas_core::EntityId;

use super::{DEFAULT_UI_REFERENCE_RESOLUTION, Runtime};
use crate::canvas::{
    BestFitConfig, CanvasScalerOverride, InputFieldEndEditEvent, InputFieldValueChangedEvent,
    SliderValueChangedEvent, TextLayoutConfig, TextMetrics, ToggleValueChangedEvent,
    UiCanvasGroupComponent, UiDrawItem, UiInputFieldComponent, UiSliderComponent,
    UiToggleComponent,
};
use crate::ui_toolkit::{ElementKind, UiToolkitError, VisualTreeAsset};

pub(crate) struct UiToolkitElementIndex {
    pub(crate) document: u64,
    pub(crate) name: String,
    pub(crate) classes: Vec<String>,
    pub(crate) kind: ElementKind,
    pub(crate) children: Vec<u64>,
    pub(crate) text: Option<String>,
}

fn ui_toolkit_element_matches(
    entry: &UiToolkitElementIndex,
    name: &str,
    class: &str,
    kind: Option<ElementKind>,
) -> bool {
    if !name.is_empty() && entry.name != name {
        return false;
    }
    if !class.is_empty() && !entry.classes.iter().any(|value| value == class) {
        return false;
    }
    match kind {
        Some(kind) => entry.kind == kind,
        None => true,
    }
}

impl Runtime {
    pub fn ui_screen_size(&self) -> [f32; 2] {
        if let Some(size) = self.ui_screen_size {
            return size;
        }
        if let Some((width, height)) = self.render_viewport() {
            return [width as f32, height as f32];
        }
        self.ui_reference_resolution()
    }

    pub fn set_ui_screen_size(&mut self, width: f32, height: f32) {
        if width > 0.0 && height > 0.0 {
            self.ui_screen_size = Some([width, height]);
        }
    }

    pub fn ui_draw_items(&self) -> Vec<UiDrawItem> {
        self.ui_draw_items_for(self.ui_screen_size())
    }

    pub(crate) fn ui_draw_items_for(&self, screen_size: [f32; 2]) -> Vec<UiDrawItem> {
        let mut items = Vec::new();
        for scene in &self.scenes {
            items.extend(scene.ui.draw_items(screen_size));
        }
        // The immediate-mode GUI draws after the cameras, in screen
        // coordinates with the origin at the top left.
        items.extend(self.imgui.draw_items());
        items
    }

    pub fn ui_pointer_over(&self) -> bool {
        let screen_size = self.ui_screen_size();
        let (x, y) = self.input.pointer_frame().position;
        self.scenes
            .iter()
            .rev()
            .any(|scene| scene.ui.pointer_over(screen_size, (x, y)))
    }

    pub fn ensure_ui_text(&mut self, object_id: u64) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        let screen_size = self.ui_screen_size();
        for scene in &mut self.scenes {
            if scene.ui.has_text(entity) {
                return scene.ui.ensure_text(entity, screen_size);
            }
            // Allocate a shared text item for graph entities that do not already
            // own a button/image element (dynamic TextMeshProUGUI / Text).
            if scene.graph.contains(entity) && !scene.ui.has_non_text_element(entity) {
                return scene.ui.ensure_text(entity, screen_size);
            }
        }
        false
    }

    pub fn set_ui_text(&mut self, object_id: u64, text: &str) -> bool {
        if !self.ensure_ui_text(object_id) {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_text(entity, text))
    }

    /// Pushes a managed `GameObject.SetActive` result onto the native
    /// canvas. A disabled element hides its whole subtree, so this is the
    /// seam that lets the bridge's panel toggles reach the native hit test
    /// and draw path.
    pub fn set_ui_element_enabled(&mut self, object_id: u64, enabled: bool) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_element_enabled(entity, enabled))
    }

    pub fn set_ui_text_style(&mut self, object_id: u64, font_size: f32, color: [f32; 4]) -> bool {
        if !self.ensure_ui_text(object_id) {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_style(entity, font_size, color))
    }

    pub fn set_ui_text_layout(&mut self, object_id: u64, layout: TextLayoutConfig) -> bool {
        if !self.ensure_ui_text(object_id) {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_layout(entity, layout))
    }

    pub fn set_ui_text_rich(&mut self, object_id: u64, rich_text: bool) -> bool {
        if !self.ensure_ui_text(object_id) {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_text_rich(entity, rich_text))
    }
    /// The metrics of a text element: the font size the draw path resolves
    /// for it and the width that layout measures.
    pub fn ui_text_metrics(&self, object_id: u64) -> Option<TextMetrics> {
        if object_id == 0 {
            return None;
        }
        let entity = EntityId::new(object_id);
        let screen_size = self.ui_screen_size();
        self.scenes.iter().rev().find_map(|scene| {
            scene
                .ui
                .canvas()
                .text_metrics(entity, screen_size, scene.ui.text_overrides())
        })
    }
    /// The diagnostic of the character no font of the text's chain renders.
    pub fn ui_text_missing_glyph(&self, object_id: u64) -> Option<String> {
        if object_id == 0 {
            return None;
        }
        let entity = EntityId::new(object_id);
        self.scenes.iter().rev().find_map(|scene| {
            scene
                .ui
                .canvas()
                .text_missing_glyph(entity, scene.ui.text_overrides())
        })
    }
    /// Sets the best-fit bounds a text element sizes itself within.
    pub fn set_ui_text_best_fit(
        &mut self,
        object_id: u64,
        enabled: bool,
        min: f32,
        max: f32,
    ) -> bool {
        if !min.is_finite() || !max.is_finite() || min <= 0.0 || max < min {
            return false;
        }
        if !self.ensure_ui_text(object_id) {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes.iter_mut().any(|scene| {
            scene.ui.canvas_mut().set_text_best_fit(
                entity,
                BestFitConfig {
                    enabled,
                    min_size: min,
                    max_size: max,
                },
            )
        })
    }

    pub fn set_ui_layout_group(
        &mut self,
        object_id: u64,
        axis: LayoutGroupAxis,
        padding: UiPadding,
        spacing: f32,
        child_alignment: u32,
        flags: u32,
    ) -> bool {
        if object_id == 0 || !spacing.is_finite() || child_alignment > 8 {
            return false;
        }
        let entity = EntityId::new(object_id);
        let group = UiLayoutGroupComponent {
            entity,
            axis,
            padding,
            spacing,
            child_alignment,
            child_control_width: (flags & 1) != 0,
            child_control_height: (flags & 2) != 0,
            child_force_expand_width: (flags & 4) != 0,
            child_force_expand_height: (flags & 8) != 0,
            enabled: (flags & 16) != 0,
        };
        let scene_idx = self
            .scenes
            .iter()
            .position(|s| {
                s.graph.contains(entity)
                    || s.ui
                        .canvas()
                        .binding()
                        .rect_transforms
                        .iter()
                        .any(|r| r.entity == entity)
            })
            .or(self.active_scene);
        let Some(idx) = scene_idx else {
            return false;
        };
        let Some(scene) = self.scenes.get_mut(idx) else {
            return false;
        };
        scene.ui.canvas().set_layout_group(group)
    }

    pub fn set_ui_content_size_fitter(
        &mut self,
        object_id: u64,
        horizontal_fit: ContentSizeFitMode,
        vertical_fit: ContentSizeFitMode,
        enabled: bool,
    ) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        let fitter = UiContentSizeFitterComponent {
            entity,
            horizontal_fit,
            vertical_fit,
            enabled,
        };
        let scene_idx = self
            .scenes
            .iter()
            .position(|s| {
                s.graph.contains(entity)
                    || s.ui
                        .canvas()
                        .binding()
                        .rect_transforms
                        .iter()
                        .any(|r| r.entity == entity)
            })
            .or(self.active_scene);
        let Some(idx) = scene_idx else {
            return false;
        };
        let Some(scene) = self.scenes.get_mut(idx) else {
            return false;
        };
        scene.ui.canvas().set_content_size_fitter(fitter)
    }

    pub fn ui_hit_test_button(&self, position: (f32, f32), screen_size: [f32; 2]) -> Option<u64> {
        self.scenes
            .iter()
            .rev()
            .find_map(|scene| scene.ui.hit_button(screen_size, position))
            .map(|entity| entity.as_u64())
    }

    pub fn take_ui_clicks(&mut self) -> Vec<u64> {
        let mut clicks = std::mem::take(&mut self.pending_ui_clicks);
        for scene in &mut self.scenes {
            clicks.extend(scene.ui.canvas_mut().take_focused_clicks());
        }
        clicks
    }

    fn resolve_ui_scene_index(&self, entity: EntityId) -> Option<usize> {
        self.scenes
            .iter()
            .position(|s| {
                s.graph.contains(entity)
                    || s.ui.input_field(entity).is_some()
                    || s.ui
                        .canvas()
                        .binding()
                        .rect_transforms
                        .iter()
                        .any(|r| r.entity == entity)
            })
            .or(self.active_scene)
    }

    pub fn set_ui_input_field(&mut self, field: UiInputFieldComponent) -> bool {
        if field.entity.as_u64() == 0 {
            return false;
        }
        let screen_size = self.ui_screen_size();
        let Some(idx) = self.resolve_ui_scene_index(field.entity) else {
            return false;
        };
        let Some(scene) = self.scenes.get_mut(idx) else {
            return false;
        };
        scene.ui.set_input_field(field, screen_size);
        true
    }
    pub fn set_ui_toggle(&mut self, toggle: UiToggleComponent) -> bool {
        if toggle.entity.as_u64() == 0 {
            return false;
        }
        let screen_size = self.ui_screen_size();
        let Some(idx) = self.resolve_ui_scene_index(toggle.entity) else {
            return false;
        };
        let Some(scene) = self.scenes.get_mut(idx) else {
            return false;
        };
        scene.ui.set_toggle(toggle, screen_size);
        true
    }
    pub fn ui_toggle(&self, object_id: u64) -> Option<&UiToggleComponent> {
        if object_id == 0 {
            return None;
        }
        let entity = EntityId::new(object_id);
        self.scenes.iter().find_map(|scene| scene.ui.toggle(entity))
    }
    pub fn set_ui_toggle_value(&mut self, object_id: u64, is_on: bool, notify: bool) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_toggle_value(entity, is_on, notify))
    }
    pub fn take_ui_toggle_value_changed(&mut self) -> Vec<ToggleValueChangedEvent> {
        let mut events = Vec::new();
        for scene in &mut self.scenes {
            events.extend(scene.ui.take_toggle_value_changed());
        }
        events
    }
    pub fn set_ui_slider(&mut self, slider: UiSliderComponent) -> bool {
        if slider.entity.as_u64() == 0 {
            return false;
        }
        let screen_size = self.ui_screen_size();
        let Some(idx) = self.resolve_ui_scene_index(slider.entity) else {
            return false;
        };
        let Some(scene) = self.scenes.get_mut(idx) else {
            return false;
        };
        scene.ui.set_slider(slider, screen_size);
        true
    }
    pub fn ui_slider(&self, object_id: u64) -> Option<&UiSliderComponent> {
        if object_id == 0 {
            return None;
        }
        let entity = EntityId::new(object_id);
        self.scenes.iter().find_map(|scene| scene.ui.slider(entity))
    }
    pub fn set_ui_slider_value(&mut self, object_id: u64, value: f32, notify: bool) -> bool {
        if object_id == 0 || !value.is_finite() {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_slider_value(entity, value, notify))
    }
    pub fn take_ui_slider_value_changed(&mut self) -> Vec<SliderValueChangedEvent> {
        let mut events = Vec::new();
        for scene in &mut self.scenes {
            events.extend(scene.ui.take_slider_value_changed());
        }
        events
    }
    pub fn set_ui_canvas_scaler(&mut self, scaler: CanvasScalerOverride) -> bool {
        let entity = scaler.entity;
        let scene_idx = self
            .scenes
            .iter()
            .position(|s| {
                s.ui.canvas()
                    .binding()
                    .canvases
                    .iter()
                    .any(|c| c.entity == entity)
            })
            .or(self.active_scene);
        let Some(idx) = scene_idx else {
            return false;
        };
        let Some(scene) = self.scenes.get_mut(idx) else {
            return false;
        };
        scene.ui.set_canvas_scaler(scaler)
    }
    pub fn set_ui_canvas_group(&mut self, group: UiCanvasGroupComponent) -> bool {
        let entity = group.entity;
        let scene_idx = self
            .scenes
            .iter()
            .position(|s| {
                s.graph.contains(entity)
                    || s.ui
                        .canvas()
                        .binding()
                        .rect_transforms
                        .iter()
                        .any(|r| r.entity == entity)
            })
            .or(self.active_scene);
        let Some(idx) = scene_idx else {
            return false;
        };
        let Some(scene) = self.scenes.get_mut(idx) else {
            return false;
        };
        scene.ui.set_canvas_group(group)
    }
    pub fn set_ui_rect_mask(&mut self, object_id: u64, enabled: bool) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        let scene_idx = self
            .scenes
            .iter()
            .position(|s| {
                s.ui.canvas()
                    .binding()
                    .rect_transforms
                    .iter()
                    .any(|r| r.entity == entity)
            })
            .or(self.active_scene);
        let Some(idx) = scene_idx else {
            return false;
        };
        let Some(scene) = self.scenes.get_mut(idx) else {
            return false;
        };
        scene.ui.set_rect_mask(entity, enabled);
        true
    }
    pub fn set_ui_screen_dpi(&mut self, dpi: f32) {
        if !dpi.is_finite() || dpi < 0.0 {
            return;
        }
        for scene in &mut self.scenes {
            scene.ui.set_screen_dpi(dpi);
        }
    }

    pub fn ui_input_field(&self, object_id: u64) -> Option<&UiInputFieldComponent> {
        if object_id == 0 {
            return None;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter()
            .find_map(|scene| scene.ui.input_field(entity))
    }

    pub fn set_ui_input_field_text(&mut self, object_id: u64, text: &str, notify: bool) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_input_field_text(entity, text, notify))
    }

    pub fn set_ui_input_field_placeholder(&mut self, object_id: u64, placeholder: &str) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_input_field_placeholder(entity, placeholder))
    }

    pub fn set_ui_input_field_interactable(&mut self, object_id: u64, interactable: bool) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_input_field_interactable(entity, interactable))
    }

    pub fn set_ui_input_field_character_limit(&mut self, object_id: u64, limit: usize) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_input_field_character_limit(entity, limit))
    }

    pub fn set_ui_input_field_caret_position(&mut self, object_id: u64, caret: usize) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.set_input_field_caret_position(entity, caret))
    }

    pub fn focus_ui_input_field(&mut self, object_id: u64, focused: bool) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        self.scenes
            .iter_mut()
            .any(|scene| scene.ui.focus_input_field(entity, focused))
    }

    pub fn is_ui_input_field_focused(&self, object_id: u64) -> bool {
        if object_id == 0 {
            return false;
        }
        let entity = EntityId::new(object_id);
        let screen_size = self.ui_screen_size();
        self.scenes.iter().any(|scene| {
            scene.ui.input_field(entity).is_some()
                && scene.ui.canvas().focused_button(screen_size) == Some(entity)
        })
    }

    pub fn take_ui_input_field_value_changed(&mut self) -> Vec<InputFieldValueChangedEvent> {
        let mut events = Vec::new();
        for scene in &mut self.scenes {
            events.extend(scene.ui.take_input_field_value_changed());
        }
        events
    }

    pub fn take_ui_input_field_end_edit(&mut self) -> Vec<InputFieldEndEditEvent> {
        let mut events = Vec::new();
        for scene in &mut self.scenes {
            events.extend(scene.ui.take_input_field_end_edit());
        }
        events
    }

    fn ui_reference_resolution(&self) -> [f32; 2] {
        for scene in &self.scenes {
            for canvas in &scene.ui.canvas().binding().canvases {
                if let Some(scaler) = &canvas.scaler {
                    return scaler.reference_resolution;
                }
            }
        }
        DEFAULT_UI_REFERENCE_RESOLUTION
    }

    pub(super) fn route_ui_pointer(&mut self) {
        let pointer = self.input.pointer_frame();
        let screen_size = self.ui_screen_size();
        if self.imgui.pointer_hit(pointer.position) {
            // The immediate-mode GUI owns the pointer: the click stays inside
            // the overlay and never reaches the scene behind it.
            self.ui_pressed_button = None;
            return;
        }
        let hovered = self
            .scenes
            .iter()
            .rev()
            .find_map(|scene| scene.ui.hit_button(screen_size, pointer.position));
        let hovered_input_field = self
            .scenes
            .iter()
            .rev()
            .find_map(|scene| scene.ui.hit_input_field(screen_size, pointer.position));
        if pointer.primary_pressed {
            self.ui_pressed_button = hovered;
            if let Some(field_entity) = hovered_input_field {
                for scene in &mut self.scenes {
                    if scene.ui.input_field(field_entity).is_some() {
                        let _ = scene.ui.focus_input_field(field_entity, true);
                    }
                }
            }
            for scene in &mut self.scenes {
                scene
                    .ui
                    .canvas_mut()
                    .press_pointer(pointer.position, screen_size);
            }
        }
        if pointer.primary_pressed {
            let position = [pointer.position.0, pointer.position.1];
            let clicked = self
                .ui_toolkit
                .dispatch_pointer_click(screen_size, position);
            self.ui_toolkit_clicked.extend(clicked);
        }
        for scene in &mut self.scenes {
            scene
                .ui
                .canvas_mut()
                .move_pointer(pointer.position, screen_size);
        }
        if self.ui_pressed_button.is_some() && self.ui_pressed_button != hovered {
            self.ui_pressed_button = None;
        }
        if pointer.primary_released {
            if let Some(pressed) = self.ui_pressed_button
                && hovered == Some(pressed)
            {
                self.pending_ui_clicks.push(pressed.as_u64());
            }
            self.ui_pressed_button = None;
            for scene in &mut self.scenes {
                scene
                    .ui
                    .canvas_mut()
                    .release_pointer(pointer.position, screen_size);
            }
        }
        let mut active_scene_idx = None;
        for (idx, scene) in self.scenes.iter().enumerate() {
            let focusables = scene.ui.canvas().focusable_buttons(screen_size);
            if !focusables.is_empty() {
                active_scene_idx = Some(idx);
                break;
            }
        }
        if let Some(idx) = active_scene_idx
            && let Some(scene) = self.scenes.get_mut(idx)
        {
            let _ = scene.ui.canvas_mut().handle_focus(&self.input, screen_size);
        }
    }

    pub fn ui_toolkit_document_create(&mut self, entity_id: u64, sorting_order: i32) -> u64 {
        let document = self.ui_toolkit_next_document_id;
        self.ui_toolkit_next_document_id = self.ui_toolkit_next_document_id.wrapping_add(1);
        let created = self
            .ui_toolkit
            .create_document(document, entity_id, sorting_order);
        if created != 0 {
            self.ui_toolkit_elements
                .retain(|_, element| element.document != created);
            self.ui_toolkit_roots.remove(&created);
        }
        created
    }

    pub fn ui_toolkit_document_root(&self, doc_id: u64) -> Option<u64> {
        self.ui_toolkit_roots.get(&doc_id).copied()
    }

    pub fn ui_toolkit_load_cooked_visual_tree(
        &mut self,
        doc_id: u64,
        bytes: &[u8],
    ) -> Result<(), UiToolkitError> {
        let tree = crate::abi::abi_ui_toolkit::cooked_visual_tree(bytes)?;
        self.ui_toolkit.load_visual_tree(doc_id, &tree)?;
        self.index_ui_toolkit_tree(doc_id, &tree);
        Ok(())
    }

    pub fn ui_toolkit_add_cooked_style_sheet(
        &mut self,
        doc_id: u64,
        bytes: &[u8],
    ) -> Result<(), UiToolkitError> {
        self.ui_toolkit.add_cooked_style_sheet(doc_id, bytes)
    }

    pub fn ui_toolkit_create_element(
        &mut self,
        doc_id: u64,
        parent: Option<u64>,
        kind: ElementKind,
        name: &str,
    ) -> u64 {
        let element = self.ui_toolkit.create_element(doc_id, parent, kind, name);
        if element == 0 {
            return 0;
        }
        let parent_element = match parent {
            Some(candidate) => Some(candidate),
            None => self.ui_toolkit_roots.get(&doc_id).copied(),
        };
        self.ui_toolkit_elements.insert(
            element,
            UiToolkitElementIndex {
                document: doc_id,
                name: name.to_string(),
                classes: Vec::new(),
                kind,
                children: Vec::new(),
                text: None,
            },
        );
        match parent_element {
            Some(parent_element) => {
                if let Some(entry) = self.ui_toolkit_elements.get_mut(&parent_element) {
                    entry.children.push(element);
                }
            }
            None => {
                self.ui_toolkit_roots.insert(doc_id, element);
            }
        }
        element
    }

    pub fn ui_toolkit_set_text(&mut self, elem_id: u64, text: &str) -> Result<(), UiToolkitError> {
        self.ui_toolkit.set_text(elem_id, text)?;
        if let Some(entry) = self.ui_toolkit_elements.get_mut(&elem_id) {
            entry.text = Some(text.to_string());
        }
        Ok(())
    }

    pub fn ui_toolkit_add_class(
        &mut self,
        elem_id: u64,
        class_name: &str,
    ) -> Result<(), UiToolkitError> {
        self.ui_toolkit.add_class(elem_id, class_name)?;
        if let Some(entry) = self.ui_toolkit_elements.get_mut(&elem_id)
            && !entry.classes.iter().any(|class| class == class_name)
        {
            entry.classes.push(class_name.to_string());
        }
        Ok(())
    }

    pub fn ui_toolkit_element_text(&self, elem_id: u64) -> Result<String, UiToolkitError> {
        match self.ui_toolkit_elements.get(&elem_id) {
            Some(entry) => Ok(entry.text.clone().unwrap_or_default()),
            None => Err(UiToolkitError::MissingElement(elem_id)),
        }
    }

    pub fn ui_toolkit_query_element(
        &self,
        root_id: u64,
        name: &str,
        class: &str,
        kind: Option<ElementKind>,
    ) -> Option<u64> {
        self.find_ui_toolkit_element(root_id, name, class, kind)
    }

    pub fn ui_toolkit_take_clicked(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.ui_toolkit_clicked)
    }

    fn find_ui_toolkit_element(
        &self,
        root_id: u64,
        name: &str,
        class: &str,
        kind: Option<ElementKind>,
    ) -> Option<u64> {
        let entry = self.ui_toolkit_elements.get(&root_id)?;
        if ui_toolkit_element_matches(entry, name, class, kind) {
            return Some(root_id);
        }
        for child in &entry.children {
            if let Some(found) = self.find_ui_toolkit_element(*child, name, class, kind) {
                return Some(found);
            }
        }
        None
    }

    pub(crate) fn index_ui_toolkit_tree(&mut self, doc_id: u64, tree: &VisualTreeAsset) {
        self.ui_toolkit_elements
            .retain(|_, element| element.document != doc_id);
        self.ui_toolkit_roots.remove(&doc_id);
        for node in &tree.nodes {
            let Some(element) = self.ui_toolkit.element_for_node(doc_id, node.id) else {
                continue;
            };
            self.ui_toolkit_elements.insert(
                element,
                UiToolkitElementIndex {
                    document: doc_id,
                    name: node.name.clone(),
                    classes: node.classes.clone(),
                    kind: node.kind,
                    children: Vec::new(),
                    text: node.text.clone(),
                },
            );
        }
        for node in &tree.nodes {
            let Some(element) = self.ui_toolkit.element_for_node(doc_id, node.id) else {
                continue;
            };
            let Some(parent_node) = node.parent else {
                self.ui_toolkit_roots.insert(doc_id, element);
                continue;
            };
            let Some(parent) = self.ui_toolkit.element_for_node(doc_id, parent_node) else {
                continue;
            };
            if let Some(entry) = self.ui_toolkit_elements.get_mut(&parent) {
                entry.children.push(element);
            }
        }
    }
}

#[cfg(test)]
mod ui_toolkit_pointer_tests {
    use unitas_asset::ui_toolkit_import::{
        CookedStyleBlock, CookedVisualNode, CookedVisualTreeAsset, VisualElementKind,
        encode_cooked_visual_tree,
    };

    use crate::input::PRIMARY_MOUSE_BUTTON;

    use super::{ElementKind, Runtime};

    #[test]
    fn the_pointer_press_selects_the_ui_toolkit_element() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut runtime = Runtime::new()?;
        runtime.set_ui_screen_size(800.0, 600.0);
        let document = runtime.ui_toolkit_document_create(0, 0);
        assert_ne!(document, 0);
        let tree = CookedVisualTreeAsset {
            nodes: vec![
                CookedVisualNode {
                    id: 0,
                    parent: None,
                    kind: VisualElementKind::VisualElement,
                    name: "root".to_string(),
                    classes: Vec::new(),
                    text: None,
                    inline_style: CookedStyleBlock::default(),
                },
                CookedVisualNode {
                    id: 1,
                    parent: Some(0),
                    kind: VisualElementKind::Button,
                    name: "ok".to_string(),
                    classes: Vec::new(),
                    text: None,
                    inline_style: CookedStyleBlock {
                        width: Some(80.0),
                        height: Some(30.0),
                        ..CookedStyleBlock::default()
                    },
                },
            ],
        };
        runtime.ui_toolkit_load_cooked_visual_tree(document, &encode_cooked_visual_tree(&tree))?;
        let root = runtime
            .ui_toolkit_document_root(document)
            .ok_or("the document must hold a root element")?;
        let button = runtime
            .ui_toolkit_query_element(root, "ok", "", Some(ElementKind::Button))
            .ok_or("the loaded tree must hold the button")?;

        runtime.input_mut().inject_pointer_move(10.0, 10.0);
        runtime
            .input_mut()
            .inject_mouse_button(PRIMARY_MOUSE_BUTTON, true);
        runtime.input_mut().begin_frame(0.016);
        runtime.route_ui_pointer();

        let clicked = runtime.ui_toolkit_take_clicked();
        assert!(
            clicked.contains(&button),
            "the press must select the button"
        );
        assert!(runtime.ui_toolkit_take_clicked().is_empty());
        Ok(())
    }
}
