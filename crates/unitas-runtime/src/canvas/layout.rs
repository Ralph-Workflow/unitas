use super::{
    AspectRatioMode, CanvasRect, CanvasRenderMode, CanvasState, DrawModifiers, EntityId,
    FOCUS_BORDER_THICKNESS, FOCUS_INDICATOR_COLOR, GridLayoutConstraint, HashMap,
    MAX_HIERARCHY_DEPTH, SubtreeLayoutContext, TextLayoutConfig, TextOverride, UiButtonComponent,
    UiDrawItem, UiElementComponent, UiInputFieldComponent, UiTextItem, WorldCameraTransform,
    apply_content_size_fitter, canvas_rect_to_pixels, focus_border_rects,
    layout_group_preferred_size, measure_text_preferred, push_input_field_caret_item,
    resolve_canvas_rect, resolve_layout_group_children, screen_space_canvas_layouts, step_focus,
};

impl CanvasState {
    pub(super) fn push_focus_border_items(
        &self,
        focused_id: Option<EntityId>,
        resolved_rects: &HashMap<EntityId, ([f32; 4], f32)>,
        items: &mut Vec<UiDrawItem>,
    ) {
        let Some(focused_id) = focused_id else {
            return;
        };
        let Some((rect_px, scale)) = resolved_rects.get(&focused_id).copied() else {
            return;
        };
        let thickness = (FOCUS_BORDER_THICKNESS * scale).round().max(1.0);
        for edge_rect in focus_border_rects(rect_px, thickness) {
            items.push(UiDrawItem {
                rect_px: edge_rect,
                color: FOCUS_INDICATOR_COLOR,
                sprite: None,
                text: None,
                text_layout: TextLayoutConfig::default(),
                text_clip_rect: None,
                text_font_family: None,
                clip_rect: None,
                rich_text: false,
            });
        }
    }

    pub(super) fn push_input_field_draw_items(
        &self,
        field: &UiInputFieldComponent,
        rect_px: [f32; 4],
        scale: f32,
        is_focused: bool,
        modifiers: DrawModifiers,
        items: &mut Vec<UiDrawItem>,
    ) {
        let clip = modifiers.clip;
        let alpha = modifiers.alpha;
        let has_image =
            self.binding.elements.iter().any(
                |el| matches!(el, UiElementComponent::Image(img) if img.entity == field.entity),
            );
        if !has_image {
            items.push(UiDrawItem {
                rect_px,
                color: [
                    field.background_color[0],
                    field.background_color[1],
                    field.background_color[2],
                    field.background_color[3] * alpha,
                ],
                sprite: None,
                text: None,
                text_layout: TextLayoutConfig::default(),
                text_clip_rect: None,
                text_font_family: None,
                clip_rect: clip,
                rich_text: false,
            });
        }
        let pad_x = (6.0 * scale).min(rect_px[2] * 0.25);
        let pad_y = (4.0 * scale).min(rect_px[3] * 0.2);
        let text_rect = [
            rect_px[0] + pad_x,
            rect_px[1] + pad_y,
            (rect_px[2] - 2.0 * pad_x).max(0.0),
            (rect_px[3] - 2.0 * pad_y).max(0.0),
        ];
        let font_px = (field.font_size * scale).max(1.0);
        let has_composition = is_focused && !field.composition_text.is_empty();
        let composed_text: String;
        let (display_text, mut text_color) = if has_composition {
            let caret = UiInputFieldComponent::clamp_caret(&field.text, field.caret_position);
            composed_text = format!(
                "{}{}{}",
                &field.text[..caret],
                field.composition_text,
                &field.text[caret..]
            );
            (composed_text.as_str(), field.color)
        } else if !field.text.is_empty() {
            (field.text.as_str(), field.color)
        } else {
            (field.placeholder.as_str(), field.placeholder_color)
        };
        text_color[3] *= alpha;
        if !display_text.is_empty() {
            items.push(UiDrawItem {
                rect_px: text_rect,
                color: text_color,
                sprite: None,
                text: Some(UiTextItem {
                    text: display_text.to_string(),
                    x: text_rect[0],
                    y: text_rect[1],
                    size_px: font_px,
                    color: text_color,
                }),
                text_layout: TextLayoutConfig::default(),
                text_clip_rect: Some(rect_px),
                text_font_family: None,
                clip_rect: clip,
                rich_text: false,
            });
        }
        if has_composition {
            let caret = UiInputFieldComponent::clamp_caret(&field.text, field.caret_position);
            let prefix_w = measure_text_preferred(
                &field.text[..caret],
                font_px,
                field.color,
                None,
                false,
                TextLayoutConfig::default(),
                [0.0, 0.0],
            )[0];
            let comp_w = measure_text_preferred(
                &field.composition_text,
                font_px,
                field.color,
                None,
                false,
                TextLayoutConfig::default(),
                [0.0, 0.0],
            )[0]
            .max(2.0);
            let underline_h = (1.5 * scale).max(1.0);
            let underline_y = (text_rect[1] + font_px.min(text_rect[3]))
                .min(rect_px[1] + rect_px[3] - underline_h);
            items.push(UiDrawItem {
                rect_px: [text_rect[0] + prefix_w, underline_y, comp_w, underline_h],
                color: text_color,
                sprite: None,
                text: None,
                text_layout: TextLayoutConfig::default(),
                text_clip_rect: Some(rect_px),
                text_font_family: None,
                clip_rect: clip,
                rich_text: false,
            });
        }
        if is_focused {
            push_input_field_caret_item(field, rect_px, text_rect, font_px, scale, clip, items);
        }
    }

    pub(super) fn is_input_field_focusable(
        &self,
        field: &UiInputFieldComponent,
        rect: Option<([f32; 4], f32)>,
    ) -> bool {
        if !field.interactable
            || !self.is_element_enabled(field.entity, field.enabled)
            || !self.group_interactable(field.entity)
        {
            return false;
        }
        let Some((rect_px, _)) = rect else {
            return false;
        };
        if rect_px[2] <= 0.0 || rect_px[3] <= 0.0 {
            return false;
        }
        self.is_hierarchy_visible(field.entity)
    }

    pub(super) fn is_element_enabled(&self, entity: EntityId, default_enabled: bool) -> bool {
        self.element_enabled
            .get(&entity)
            .copied()
            .unwrap_or(default_enabled)
    }

    pub(super) fn is_hierarchy_visible(&self, entity: EntityId) -> bool {
        let Some(chain) = self.chain_to_canvas(entity) else {
            return false;
        };
        for ancestor in chain {
            for element in &self.binding.elements {
                if let UiElementComponent::Image(image) = element
                    && image.entity == ancestor
                    && !self.is_element_enabled(image.entity, image.enabled)
                {
                    return false;
                }
            }
        }
        true
    }

    pub(super) fn is_button_focusable(
        &self,
        button: &UiButtonComponent,
        rect: Option<([f32; 4], f32)>,
    ) -> bool {
        let interactable = self
            .button_interactable
            .get(&button.entity)
            .copied()
            .unwrap_or(button.interactable);
        if !interactable || !self.group_interactable(button.entity) {
            return false;
        }
        let Some((rect_px, _)) = rect else {
            return false;
        };
        if rect_px[2] <= 0.0 || rect_px[3] <= 0.0 {
            return false;
        }
        if !self.is_hierarchy_visible(button.entity) {
            return false;
        }
        if let Some(target) = button.target_graphic {
            for element in &self.binding.elements {
                match element {
                    UiElementComponent::Image(image) if image.entity == target => {
                        if !self.is_element_enabled(image.entity, image.enabled) {
                            return false;
                        }
                    }
                    UiElementComponent::Text(text) if text.entity == target => {
                        if !self.is_element_enabled(text.entity, text.enabled) {
                            return false;
                        }
                    }
                    _ => {}
                }
            }
        }
        true
    }

    pub(super) fn navigate_direction(
        &self,
        focusables: &[EntityId],
        current: Option<EntityId>,
        direction: [f32; 2],
        screen_size: [f32; 2],
    ) -> EntityId {
        let Some(current_id) = current else {
            return focusables[0];
        };
        let Some((current_rect, _)) = self.element_rect(current_id, screen_size) else {
            return step_focus(
                focusables,
                Some(current_id),
                2 * i32::from(direction[0] > 0.0 || direction[1] > 0.0) - 1,
            );
        };
        let current_center = [
            current_rect[0] + current_rect[2] * 0.5,
            current_rect[1] + current_rect[3] * 0.5,
        ];
        let mut best: Option<(EntityId, f32)> = None;
        for &candidate in focusables {
            if candidate == current_id {
                continue;
            }
            let Some((rect, _)) = self.element_rect(candidate, screen_size) else {
                continue;
            };
            let center = [rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5];
            let dx = center[0] - current_center[0];
            let dy = center[1] - current_center[1];
            let dist_sq = dx * dx + dy * dy;
            if dist_sq <= f32::EPSILON {
                continue;
            }
            let dist = dist_sq.sqrt();
            let dot = (dx * direction[0] + dy * direction[1]) / dist;
            if dot <= 0.1 {
                continue;
            }
            let score = dot / dist;
            if best.is_none_or(|(_, best_score)| score > best_score) {
                best = Some((candidate, score));
            }
        }
        if let Some((winner, _)) = best {
            return winner;
        }
        let fallback_step = 2 * i32::from(direction[0] > 0.0 || direction[1] > 0.0) - 1;
        step_focus(focusables, Some(current_id), fallback_step)
    }

    pub fn element_rect(&self, entity: EntityId, screen_size: [f32; 2]) -> Option<([f32; 4], f32)> {
        self.element_rect_with(entity, screen_size, &HashMap::new())
    }

    pub fn element_rect_with(
        &self,
        entity: EntityId,
        screen_size: [f32; 2],
        texts: &HashMap<EntityId, TextOverride>,
    ) -> Option<([f32; 4], f32)> {
        if screen_size[0] <= 0.0 || screen_size[1] <= 0.0 {
            return None;
        }
        let resolved = self.resolve_all_element_rects(screen_size, texts);
        resolved.get(&entity).copied()
    }

    pub(super) fn resolve_all_element_rects(
        &self,
        screen_size: [f32; 2],
        texts: &HashMap<EntityId, TextOverride>,
    ) -> HashMap<EntityId, ([f32; 4], f32)> {
        let mut results = HashMap::new();
        if screen_size[0] <= 0.0 || screen_size[1] <= 0.0 {
            return results;
        }
        for canvas in &self.binding.canvases {
            if canvas.render_mode == CanvasRenderMode::WorldSpace {
                let cam = self
                    .world_camera
                    .unwrap_or_else(|| WorldCameraTransform::default_for_screen(screen_size));
                let root_transform = self.rects.get(&canvas.entity);
                let world_size = root_transform
                    .map(|r| {
                        [
                            r.size_delta[0].abs().max(1.0),
                            r.size_delta[1].abs().max(1.0),
                        ]
                    })
                    .unwrap_or([400.0, 300.0]);
                let world_center = root_transform
                    .map(|r| [r.anchored_position[0], r.anchored_position[1], 0.0])
                    .unwrap_or([0.0, 0.0, 0.0]);
                let Some((projected_rect_px, scale)) =
                    cam.project_world_rect(world_center, world_size, screen_size)
                else {
                    continue;
                };
                if projected_rect_px[2] <= 0.0 || projected_rect_px[3] <= 0.0 || scale <= 0.0 {
                    continue;
                }
                let pref_sizes = self.compute_preferred_sizes(texts, world_size);
                let root_rect = CanvasRect {
                    min: [0.0, 0.0],
                    size: world_size,
                };
                let ctx = SubtreeLayoutContext {
                    canvas_size: world_size,
                    scale,
                    pref_sizes: &pref_sizes,
                };
                let mut world_results = HashMap::new();
                self.resolve_subtree_rects(canvas.entity, root_rect, &ctx, &mut world_results, 0);
                for (entity, (local_px, elem_scale)) in world_results {
                    results.insert(
                        entity,
                        (
                            [
                                projected_rect_px[0] + local_px[0],
                                projected_rect_px[1] + local_px[1],
                                local_px[2],
                                local_px[3],
                            ],
                            elem_scale,
                        ),
                    );
                }
                continue;
            }
            if !screen_space_canvas_layouts(canvas.render_mode) {
                continue;
            }
            let scale = self.active_scaler_scale(canvas, screen_size);
            if scale <= 0.0 {
                continue;
            }
            let canvas_size = [screen_size[0] / scale, screen_size[1] / scale];
            let pref_sizes = self.compute_preferred_sizes(texts, canvas_size);
            let root_rect = CanvasRect {
                min: [0.0, 0.0],
                size: canvas_size,
            };
            let ctx = SubtreeLayoutContext {
                canvas_size,
                scale,
                pref_sizes: &pref_sizes,
            };
            self.resolve_subtree_rects(canvas.entity, root_rect, &ctx, &mut results, 0);
        }
        results
    }

    pub(super) fn resolve_subtree_rects(
        &self,
        entity: EntityId,
        mut current_rect: CanvasRect,
        ctx: &SubtreeLayoutContext<'_>,
        results: &mut HashMap<EntityId, ([f32; 4], f32)>,
        depth: usize,
    ) {
        if depth >= MAX_HIERARCHY_DEPTH {
            return;
        }
        if let Some([offset_x, offset_y]) = self.scroll_content_offset(entity, ctx, results) {
            current_rect.min[0] += offset_x;
            current_rect.min[1] += offset_y;
        }
        results.insert(
            entity,
            (
                canvas_rect_to_pixels(current_rect, ctx.canvas_size, ctx.scale),
                ctx.scale,
            ),
        );
        if let Some(group) = self.active_layout_group(entity) {
            let children = self.active_children_of(entity);
            if children.is_empty() {
                return;
            }
            let child_rects = resolve_layout_group_children(
                &group,
                current_rect,
                &children,
                &self.rects,
                ctx.pref_sizes,
            );
            for (child, child_rect) in children.into_iter().zip(child_rects) {
                self.resolve_subtree_rects(child, child_rect, ctx, results, depth + 1);
            }
            return;
        }
        if let Some(grid) = self.active_grid_layout_group(entity) {
            let children = self.active_children_of(entity);
            if children.is_empty() {
                return;
            }
            let cell_w = grid.cell_size[0].max(0.0);
            let cell_h = grid.cell_size[1].max(0.0);
            let spacing_x = grid.spacing[0].max(0.0);
            let spacing_y = grid.spacing[1].max(0.0);
            let cols = match grid.constraint {
                GridLayoutConstraint::Flexible => {
                    let denom = cell_w + spacing_x;
                    if denom > 0.0 {
                        ((current_rect.size[0] + spacing_x) / denom)
                            .floor()
                            .max(1.0) as usize
                    } else {
                        1
                    }
                }
                GridLayoutConstraint::FixedColumns => grid.constraint_count.max(1) as usize,
                GridLayoutConstraint::FixedRows => {
                    let rows = grid.constraint_count.max(1) as usize;
                    children.len().div_ceil(rows).max(1)
                }
            };
            for (index, child) in children.into_iter().enumerate() {
                let col = index % cols;
                let row = index / cols;
                let child_rect = CanvasRect {
                    min: [
                        current_rect.min[0] + col as f32 * (cell_w + spacing_x),
                        current_rect.min[1] + row as f32 * (cell_h + spacing_y),
                    ],
                    size: [cell_w, cell_h],
                };
                self.resolve_subtree_rects(child, child_rect, ctx, results, depth + 1);
            }
            return;
        }
        let children = self.children_of(entity);
        if children.is_empty() {
            return;
        }
        for child in children {
            let Some(transform) = self.rects.get(&child) else {
                continue;
            };
            let mut child_rect = resolve_canvas_rect(transform, current_rect);
            if let Some(fitter) = self.active_content_size_fitter(child) {
                let pref = ctx
                    .pref_sizes
                    .get(&child)
                    .copied()
                    .unwrap_or(transform.size_delta);
                child_rect = apply_content_size_fitter(&fitter, transform, child_rect, pref);
            }
            if let Some(aspect) = self.active_aspect_ratio_fitter(child)
                && aspect.aspect_ratio > 0.0
            {
                match aspect.mode {
                    AspectRatioMode::WidthControlsHeight => {
                        let new_h = child_rect.size[0] / aspect.aspect_ratio;
                        let dy = (child_rect.size[1] - new_h) * 0.5;
                        child_rect.min[1] += dy;
                        child_rect.size[1] = new_h;
                    }
                    AspectRatioMode::HeightControlsWidth => {
                        let new_w = child_rect.size[1] * aspect.aspect_ratio;
                        let dx = (child_rect.size[0] - new_w) * 0.5;
                        child_rect.min[0] += dx;
                        child_rect.size[0] = new_w;
                    }
                }
            }
            self.resolve_subtree_rects(child, child_rect, ctx, results, depth + 1);
        }
    }

    pub(super) fn compute_preferred_sizes_for_screen(
        &self,
        texts: &HashMap<EntityId, TextOverride>,
        screen_size: [f32; 2],
    ) -> HashMap<EntityId, [f32; 2]> {
        for canvas in &self.binding.canvases {
            if canvas.render_mode == CanvasRenderMode::WorldSpace {
                let world_size = self
                    .rects
                    .get(&canvas.entity)
                    .map(|r| {
                        [
                            r.size_delta[0].abs().max(1.0),
                            r.size_delta[1].abs().max(1.0),
                        ]
                    })
                    .unwrap_or(screen_size);
                return self.compute_preferred_sizes(texts, world_size);
            }
            if !screen_space_canvas_layouts(canvas.render_mode) {
                continue;
            }
            let scale = self.active_scaler_scale(canvas, screen_size);
            if scale <= 0.0 {
                continue;
            }
            return self
                .compute_preferred_sizes(texts, [screen_size[0] / scale, screen_size[1] / scale]);
        }
        self.compute_preferred_sizes(texts, screen_size)
    }

    pub(super) fn compute_preferred_sizes(
        &self,
        texts: &HashMap<EntityId, TextOverride>,
        canvas_size: [f32; 2],
    ) -> HashMap<EntityId, [f32; 2]> {
        let mut sizes = HashMap::new();
        for canvas in &self.binding.canvases {
            self.compute_node_preferred_size(canvas.entity, texts, canvas_size, &mut sizes, 0);
        }
        for rect in &self.binding.rect_transforms {
            if !sizes.contains_key(&rect.entity) {
                self.compute_node_preferred_size(rect.entity, texts, canvas_size, &mut sizes, 0);
            }
        }
        sizes
    }

    pub(super) fn compute_node_preferred_size(
        &self,
        entity: EntityId,
        texts: &HashMap<EntityId, TextOverride>,
        canvas_size: [f32; 2],
        sizes: &mut HashMap<EntityId, [f32; 2]>,
        depth: usize,
    ) -> [f32; 2] {
        if let Some(&cached) = sizes.get(&entity) {
            return cached;
        }
        if depth >= MAX_HIERARCHY_DEPTH {
            return [0.0, 0.0];
        }
        let children = self.active_children_of(entity);
        let mut child_prefs = Vec::with_capacity(children.len());
        for &child in &children {
            child_prefs.push(self.compute_node_preferred_size(
                child,
                texts,
                canvas_size,
                sizes,
                depth + 1,
            ));
        }
        let size = if let Some(group) = self.active_layout_group(entity) {
            layout_group_preferred_size(&group, &child_prefs)
        } else if let Some(text_pref) = self.text_preferred_size(entity, texts, canvas_size) {
            text_pref
        } else {
            self.rects.get(&entity).map_or([0.0, 0.0], |r| {
                [r.size_delta[0].max(0.0), r.size_delta[1].max(0.0)]
            })
        };
        sizes.insert(entity, size);
        size
    }
}
