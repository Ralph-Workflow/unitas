use super::{
    CanvasState, EntityId, HashMap, MAX_HIERARCHY_DEPTH, TextLayoutConfig, TextOverride,
    UiContentSizeFitterComponent, UiElementComponent, UiLayoutGroupComponent,
    measure_text_preferred,
};

impl CanvasState {
    pub(super) fn raw_rect_size(
        &self,
        entity: EntityId,
        root_size: [f32; 2],
        depth: usize,
    ) -> [f32; 2] {
        if depth >= MAX_HIERARCHY_DEPTH {
            return [0.0, 0.0];
        }
        let Some(transform) = self.rects.get(&entity) else {
            return [0.0, 0.0];
        };
        let parent_size = match transform.parent {
            Some(parent) if self.rects.contains_key(&parent) => {
                self.raw_rect_size(parent, root_size, depth + 1)
            }
            _ => root_size,
        };
        [
            ((transform.anchor_max[0] - transform.anchor_min[0]) * parent_size[0]
                + transform.size_delta[0])
                .max(0.0),
            ((transform.anchor_max[1] - transform.anchor_min[1]) * parent_size[1]
                + transform.size_delta[1])
                .max(0.0),
        ]
    }

    pub(super) fn text_preferred_size(
        &self,
        entity: EntityId,
        texts: &HashMap<EntityId, TextOverride>,
        canvas_size: [f32; 2],
    ) -> Option<[f32; 2]> {
        for element in &self.binding.elements {
            let UiElementComponent::Text(text) = element else {
                continue;
            };
            if text.entity != entity || !self.is_element_enabled(text.entity, text.enabled) {
                continue;
            }
            let state = texts.get(&text.entity);
            let rich_text = self.texts_rich.get(&entity).copied().unwrap_or(false);
            let content = Self::effective_text(text.text.as_str(), state);
            let font_size = state.map_or(text.font_size, |s| s.font_size);
            let color = state.map_or(text.color, |s| s.color);
            let family = self.text_fonts.get(&entity).map(String::as_str);
            let layout = state.map_or_else(TextLayoutConfig::default, |state| state.layout);
            let box_size = self.raw_rect_size(entity, canvas_size, 0);
            return Some(measure_text_preferred(
                content, font_size, color, family, rich_text, layout, box_size,
            ));
        }
        None
    }

    pub(super) fn children_of(&self, parent: EntityId) -> Vec<EntityId> {
        let mut children = Vec::new();
        for rect in &self.binding.rect_transforms {
            if rect.parent == Some(parent) {
                children.push(rect.entity);
            }
        }
        children
    }

    pub(super) fn active_children_of(&self, parent: EntityId) -> Vec<EntityId> {
        let mut children = Vec::new();
        for rect in &self.binding.rect_transforms {
            if rect.parent == Some(parent) && self.is_node_active(rect.entity) {
                children.push(rect.entity);
            }
        }
        children
    }

    pub(super) fn is_node_active(&self, entity: EntityId) -> bool {
        if let Some(&enabled) = self.element_enabled.get(&entity) {
            return enabled;
        }
        for element in &self.binding.elements {
            match element {
                UiElementComponent::Image(img) if img.entity == entity => return img.enabled,
                UiElementComponent::Text(txt) if txt.entity == entity => return txt.enabled,
                _ => {}
            }
        }
        true
    }

    pub(super) fn active_layout_group(&self, entity: EntityId) -> Option<UiLayoutGroupComponent> {
        if let Ok(guard) = self.layout_group_overrides.read()
            && let Some(group) = guard.get(&entity)
        {
            return self
                .is_element_enabled(group.entity, group.enabled)
                .then(|| group.clone());
        }
        self.binding
            .layout_groups
            .iter()
            .find(|g| g.entity == entity && self.is_element_enabled(g.entity, g.enabled))
            .cloned()
    }

    pub(super) fn active_content_size_fitter(
        &self,
        entity: EntityId,
    ) -> Option<UiContentSizeFitterComponent> {
        if let Ok(guard) = self.fitter_overrides.read()
            && let Some(fitter) = guard.get(&entity)
        {
            return self
                .is_element_enabled(fitter.entity, fitter.enabled)
                .then(|| fitter.clone());
        }
        self.binding
            .content_size_fitters
            .iter()
            .find(|f| f.entity == entity && self.is_element_enabled(f.entity, f.enabled))
            .cloned()
    }

    pub(super) fn chain_to_canvas(&self, entity: EntityId) -> Option<Vec<EntityId>> {
        let mut chain = Vec::new();
        let mut current = Some(entity);
        while let Some(node) = current {
            if chain.len() >= MAX_HIERARCHY_DEPTH {
                return None;
            }
            chain.push(node);
            if self
                .binding
                .canvases
                .iter()
                .any(|canvas| canvas.entity == node)
            {
                chain.reverse();
                return Some(chain);
            }
            current = self.rects.get(&node).and_then(|rect| rect.parent);
        }
        None
    }
}
