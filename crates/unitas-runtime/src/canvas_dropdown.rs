//! Dropdown state, selection and rendering for the canvas.

use std::collections::HashMap;

use unitas_asset::scene_ui::UiDropdownComponent;
use unitas_core::EntityId;

use super::{CanvasState, TextLayoutConfig, UiDrawItem, UiTextItem};

/// The height of one option row of the open list, in canvas units.
pub(super) const OPTION_ROW_HEIGHT: f32 = 24.0;

/// The font size of the option and caption text, in canvas units.
const DROPDOWN_FONT_SIZE: f32 = 14.0;

const OPTION_BACKGROUND: [f32; 4] = [0.12, 0.12, 0.14, 0.95];
const OPTION_BACKGROUND_SELECTED: [f32; 4] = [0.20, 0.45, 0.90, 1.0];
const OPTION_TEXT: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

/// A dropdown selection change reported to the managed layer.
#[derive(Clone, Debug, PartialEq)]
pub struct DropdownValueChangedEvent {
    pub entity: EntityId,
    pub value: i32,
}

/// The pixel rectangles the open option list occupies, one row per option.
///
/// The list opens below the dropdown and grows downwards.
pub(super) fn option_row_rects(
    dropdown_rect: [f32; 4],
    row_height: f32,
    option_count: usize,
) -> Vec<[f32; 4]> {
    (0..option_count)
        .map(|index| {
            let top = dropdown_rect[1] - index as f32 * row_height;
            [
                dropdown_rect[0],
                top - row_height,
                dropdown_rect[2],
                row_height,
            ]
        })
        .collect()
}

impl CanvasState {
    /// The dropdowns the canvas knows about, the runtime overrides first.
    pub(super) fn dropdown_components(&self) -> Vec<UiDropdownComponent> {
        let mut dropdowns: Vec<UiDropdownComponent> = Vec::new();
        if let Ok(guard) = self.dropdown_overrides.read() {
            dropdowns.extend(guard.values().cloned());
        }
        for dropdown in &self.binding.dropdowns {
            if !dropdowns
                .iter()
                .any(|known| known.entity == dropdown.entity)
            {
                dropdowns.push(dropdown.clone());
            }
        }
        dropdowns
    }

    pub fn set_dropdown_options(&self, entity: EntityId, options: Vec<String>) -> bool {
        let mut dropdown = self.active_dropdown(entity).unwrap_or(UiDropdownComponent {
            entity,
            options: Vec::new(),
            selected_index: 0,
        });
        dropdown.options = options;
        let last = dropdown.options.len() as i32 - 1;
        dropdown.selected_index = dropdown.selected_index.clamp(0, last.max(0));
        self.set_dropdown(dropdown)
    }

    /// Selects an option and reports the change to the managed layer.
    pub fn set_dropdown_value(&self, entity: EntityId, value: i32) -> bool {
        self.select_dropdown_value(entity, value, true)
    }

    /// Selects an option without reporting the change.
    pub fn set_dropdown_value_silently(&self, entity: EntityId, value: i32) -> bool {
        self.select_dropdown_value(entity, value, false)
    }

    fn select_dropdown_value(&self, entity: EntityId, value: i32, notify: bool) -> bool {
        let Some(mut dropdown) = self.active_dropdown(entity) else {
            return false;
        };
        let selected = if dropdown.options.is_empty() {
            0
        } else {
            value.clamp(0, dropdown.options.len() as i32 - 1)
        };
        let changed = dropdown.selected_index != selected;
        dropdown.selected_index = selected;
        if !self.set_dropdown(dropdown) {
            return false;
        }
        if changed
            && notify
            && let Ok(mut pending) = self.pending_dropdown_changed.lock()
        {
            pending.push(DropdownValueChangedEvent {
                entity,
                value: selected,
            });
        }
        true
    }

    /// Selects an option of an open dropdown and closes the list.
    pub fn select_dropdown_option(&self, entity: EntityId, index: i32) -> bool {
        if !self.select_dropdown_value(entity, index, true) {
            return false;
        }
        self.set_dropdown_open(entity, false)
    }

    pub fn set_dropdown_open(&self, entity: EntityId, open: bool) -> bool {
        let Ok(mut guard) = self.dropdown_open.write() else {
            return false;
        };
        if open {
            guard.insert(entity);
        } else {
            guard.remove(&entity);
        }
        true
    }

    pub fn dropdown_is_open(&self, entity: EntityId) -> bool {
        self.dropdown_open
            .read()
            .is_ok_and(|guard| guard.contains(&entity))
    }

    pub fn take_dropdown_value_changed(&self) -> Vec<DropdownValueChangedEvent> {
        self.pending_dropdown_changed
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default()
    }

    /// The closed dropdown the pointer is over, so a click on a dropdown
    /// reaches the managed dropdown that opens its option list.
    pub fn hit_test_dropdown(
        &self,
        position: (f32, f32),
        screen_size: [f32; 2],
    ) -> Option<EntityId> {
        let (px, py) = position;
        if screen_size[0] <= 0.0 || screen_size[1] <= 0.0 {
            return None;
        }
        for dropdown in self.dropdown_components().into_iter().rev() {
            if self.dropdown_is_open(dropdown.entity) {
                continue;
            }
            let Some((rect_px, _)) = self.element_rect(dropdown.entity, screen_size) else {
                continue;
            };
            if px >= rect_px[0]
                && py >= rect_px[1]
                && px <= rect_px[0] + rect_px[2]
                && py <= rect_px[1] + rect_px[3]
            {
                return Some(dropdown.entity);
            }
        }
        None
    }

    /// The open option the pointer is over.
    pub fn hit_test_dropdown_option(
        &self,
        position: (f32, f32),
        screen_size: [f32; 2],
    ) -> Option<(EntityId, i32)> {
        let (px, py) = position;
        for dropdown in self.dropdown_components().into_iter().rev() {
            if !self.dropdown_is_open(dropdown.entity) {
                continue;
            }
            let Some((rect_px, scale)) = self.element_rect(dropdown.entity, screen_size) else {
                continue;
            };
            for (index, row) in
                option_row_rects(rect_px, OPTION_ROW_HEIGHT * scale, dropdown.options.len())
                    .into_iter()
                    .enumerate()
            {
                if px >= row[0] && py >= row[1] && px <= row[0] + row[2] && py <= row[1] + row[3] {
                    return Some((dropdown.entity, index as i32));
                }
            }
        }
        None
    }

    /// The open option lists the canvas draws.
    pub(super) fn push_dropdown_items(
        &self,
        resolved_rects: &HashMap<EntityId, ([f32; 4], f32)>,
        items: &mut Vec<UiDrawItem>,
    ) {
        for dropdown in self.dropdown_components() {
            if !self.dropdown_is_open(dropdown.entity) || dropdown.options.is_empty() {
                continue;
            }
            if !self.is_hierarchy_visible(dropdown.entity) {
                continue;
            }
            let Some((rect_px, scale)) = resolved_rects.get(&dropdown.entity).copied() else {
                continue;
            };
            let row_height = OPTION_ROW_HEIGHT * scale;
            let font_px = (DROPDOWN_FONT_SIZE * scale).max(1.0);
            for (index, row) in option_row_rects(rect_px, row_height, dropdown.options.len())
                .into_iter()
                .enumerate()
            {
                let selected = dropdown.selected_index == index as i32;
                let background = if selected {
                    OPTION_BACKGROUND_SELECTED
                } else {
                    OPTION_BACKGROUND
                };
                items.push(UiDrawItem {
                    rect_px: row,
                    color: background,
                    sprite: None,
                    text: None,
                    text_layout: TextLayoutConfig::default(),
                    text_clip_rect: None,
                    text_font_family: None,
                    clip_rect: None,
                    rich_text: false,
                });
                items.push(UiDrawItem {
                    rect_px: row,
                    color: OPTION_TEXT,
                    sprite: None,
                    text: Some(UiTextItem {
                        text: dropdown.options[index].clone(),
                        x: row[0] + 4.0 * scale,
                        y: row[1] + 4.0 * scale,
                        size_px: font_px,
                        color: OPTION_TEXT,
                    }),
                    text_layout: TextLayoutConfig::default(),
                    text_clip_rect: Some(row),
                    text_font_family: None,
                    clip_rect: None,
                    rich_text: false,
                });
            }
        }
    }
}
