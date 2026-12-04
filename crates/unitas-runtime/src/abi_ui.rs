use unitas_asset::scene::{
    CanvasMatchMode, CanvasScaleMode, ContentSizeFitMode, LayoutGroupAxis, RectTransformComponent,
    UiPadding,
};
use unitas_asset::scene_ui::{
    AspectRatioFitMode, AspectRatioMode, GridLayoutConstraint, UiAspectRatioFitterComponent,
    UiGridLayoutGroupComponent,
};
use unitas_core::EntityId;

use crate::canvas::{
    CanvasScalerOverride, HorizontalWrapMode, PhysicalUnit, SliderDirection, TextAnchor,
    TextLayoutConfig, UiCanvasGroupComponent, UiInputFieldComponent, UiScrollRectComponent,
    UiSliderComponent, UiToggleComponent, VerticalWrapMode,
};
use crate::runtime::Runtime;

use super::{
    RuntimeState, path_buffer_offset, read_path_buffer, with_runtime_state, write_float_output,
    write_output, write_string_to_path_buffer,
};

/// The canvas of the scene the object belongs to, so a push lands in the
/// scene that holds the object.
fn ui_canvas_mut(
    runtime: &mut Runtime,
    entity: EntityId,
) -> Option<&mut crate::canvas::CanvasState> {
    let index = runtime
        .scenes
        .iter()
        .position(|scene| scene.ui.canvas().active_dropdown(entity).is_some())
        .or_else(|| {
            runtime
                .scenes
                .iter()
                .position(|scene| scene.graph.contains(entity))
        })
        .unwrap_or(0);
    runtime
        .scenes
        .get_mut(index)
        .map(|scene| scene.ui.canvas_mut())
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_text_set(
    handle: u64,
    object_id: u64,
    ptr: u64,
    len: u64,
) -> i32 {
    let length = match usize::try_from(len) {
        Ok(length) => length,
        Err(_) => return -2,
    };
    match with_runtime_state(handle, |state| {
        let text = match read_path_buffer(state, ptr as usize, length) {
            Ok(text) => text,
            Err(code) => return code,
        };
        if state.runtime.set_ui_text(object_id, &text) {
            state.clear_error();
            0
        } else {
            state.set_error("no text component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
// Pushes a managed `GameObject.SetActive` result: a disabled element hides
// its whole subtree, an enabled one restores it.
pub extern "C" fn unitas_runtime_ui_element_enabled_set(
    handle: u64,
    object_id: u64,
    enabled: u32,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_ui_element_enabled(object_id, enabled != 0)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no ui object for that id");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_text_style(
    handle: u64,
    object_id: u64,
    font_size: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if state.runtime.set_ui_text_style(object_id, font_size, [r, g, b, a]) {
            state.clear_error();
            0
        } else {
            state.set_error("no text component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_text_metrics_get(
    runtime: u64,
    object_id: u64,
    resolved_font_size: *mut f32,
    layout_width: *mut f32,
    character_count: *mut u32,
    word_count: *mut u32,
    line_count: *mut u32,
) -> i32 {
    if object_id == 0
        || resolved_font_size.is_null()
        || layout_width.is_null()
        || character_count.is_null()
        || word_count.is_null()
        || line_count.is_null()
    {
        return -2;
    }
    if !write_float_output(resolved_font_size, 0.0)
        || !write_float_output(layout_width, 0.0)
        || !write_output(character_count, 0)
        || !write_output(word_count, 0)
        || !write_output(line_count, 0)
    {
        return -2;
    }
    match with_runtime_state(runtime, |state| {
        let Some(metrics) = state.runtime.ui_text_metrics(object_id) else {
            state.set_error("no text component for that object");
            return -4;
        };
        if !write_float_output(resolved_font_size, metrics.resolved_size)
            || !write_float_output(layout_width, metrics.width)
            || !write_output(character_count, metrics.character_count)
            || !write_output(word_count, metrics.word_count)
            || !write_output(line_count, metrics.line_count)
        {
            state.set_error("text metrics output pointer is null");
            return -2;
        }
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_ui_text_missing_glyph_get(runtime: u64, object_id: u64) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(runtime, |state| {
        let diagnostic = state
            .runtime
            .ui_text_missing_glyph(object_id)
            .unwrap_or_default();
        write_string_to_path_buffer(
            state,
            &diagnostic,
            "missing glyph diagnostic exceeds supported length",
        )
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_ui_text_best_fit_set(
    runtime: u64,
    object_id: u64,
    enabled: u32,
    min: f32,
    max: f32,
) -> i32 {
    if object_id == 0 || !min.is_finite() || !max.is_finite() || min <= 0.0 || max < min {
        return -2;
    }
    match with_runtime_state(runtime, |state| {
        if state
            .runtime
            .set_ui_text_best_fit(object_id, enabled != 0, min, max)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no text component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_ui_text_layout(
    handle: u64,
    object_id: u64,
    alignment: u32,
    horizontal_overflow: u32,
    vertical_overflow: u32,
    line_spacing: f32,
) -> i32 {
    let Some(alignment) = TextAnchor::from_u32(alignment) else {
        return -2;
    };
    let Some(horizontal_overflow) = HorizontalWrapMode::from_u32(horizontal_overflow) else {
        return -2;
    };
    let Some(vertical_overflow) = VerticalWrapMode::from_u32(vertical_overflow) else {
        return -2;
    };
    if !line_spacing.is_finite() || line_spacing <= 0.0 {
        return -2;
    }
    let layout = TextLayoutConfig {
        alignment,
        horizontal_overflow,
        vertical_overflow,
        line_spacing,
    };
    match with_runtime_state(handle, |state| {
        if state.runtime.set_ui_text_layout(object_id, layout) {
            state.clear_error();
            0
        } else {
            state.set_error("no text component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_pointer_over(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        i32::from(state.runtime.ui_pointer_over())
    }) {
        Ok(over) => over,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_layout_group_set(
    handle: u64,
    object_id: u64,
    axis: u32,
    padding_packed: u64,
    spacing: f32,
    child_alignment: u32,
    flags: u32,
) -> i32 {
    let axis = match axis {
        0 => LayoutGroupAxis::Horizontal,
        1 => LayoutGroupAxis::Vertical,
        _ => return -2,
    };
    if !spacing.is_finite() || child_alignment > 8 {
        return -2;
    }
    let padding = UiPadding {
        left: (padding_packed & 0xFFFF) as i16 as i32,
        right: ((padding_packed >> 16) & 0xFFFF) as i16 as i32,
        top: ((padding_packed >> 32) & 0xFFFF) as i16 as i32,
        bottom: ((padding_packed >> 48) & 0xFFFF) as i16 as i32,
    };
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_ui_layout_group(object_id, axis, padding, spacing, child_alignment, flags)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no ui target for layout group");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_content_size_fitter_set(
    handle: u64,
    object_id: u64,
    horizontal_fit: u32,
    vertical_fit: u32,
    enabled: u32,
) -> i32 {
    let Some(horizontal_fit) = ContentSizeFitMode::from_u32(horizontal_fit) else {
        return -2;
    };
    let Some(vertical_fit) = ContentSizeFitMode::from_u32(vertical_fit) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        if state.runtime.set_ui_content_size_fitter(
            object_id,
            horizontal_fit,
            vertical_fit,
            enabled != 0,
        ) {
            state.clear_error();
            0
        } else {
            state.set_error("no ui target for content size fitter");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_input_char_event(handle: u64, codepoint: u32) -> i32 {
    let Some(ch) = char::from_u32(codepoint) else {
        return -2;
    };
    if ch.is_control() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state.runtime.input_char_event(ch);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_create(
    handle: u64,
    object_id: u64,
    interactable: u32,
    character_limit: u32,
    font_size: f32,
) -> i32 {
    if object_id == 0 || !font_size.is_finite() || font_size <= 0.0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let mut field = state
            .runtime
            .ui_input_field(object_id)
            .cloned()
            .unwrap_or_else(|| UiInputFieldComponent {
                entity: EntityId::new(object_id),
                ..UiInputFieldComponent::default()
            });
        field.interactable = interactable != 0;
        field.character_limit = character_limit as usize;
        field.font_size = font_size;
        if state.runtime.set_ui_input_field(field) {
            state.clear_error();
            0
        } else {
            state.set_error("no ui target for input field");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_set_text(
    handle: u64,
    object_id: u64,
    ptr: u64,
    len: u64,
    notify: u32,
) -> i32 {
    let length = match usize::try_from(len) {
        Ok(length) => length,
        Err(_) => return -2,
    };
    match with_runtime_state(handle, |state| {
        let text = match read_path_buffer(state, ptr as usize, length) {
            Ok(text) => text,
            Err(code) => return code,
        };
        if state
            .runtime
            .set_ui_input_field_text(object_id, &text, notify != 0)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no input field component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_get_text(
    handle: u64,
    object_id: u64,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let Some(field) = state.runtime.ui_input_field(object_id) else {
            state.set_error("no input field component for that object");
            return -4;
        };
        let text = field.text.clone();
        write_string_to_path_buffer(state, &text, "input field text exceeds supported length")
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_set_placeholder(
    handle: u64,
    object_id: u64,
    ptr: u64,
    len: u64,
) -> i32 {
    let length = match usize::try_from(len) {
        Ok(length) => length,
        Err(_) => return -2,
    };
    match with_runtime_state(handle, |state| {
        let text = match read_path_buffer(state, ptr as usize, length) {
            Ok(text) => text,
            Err(code) => return code,
        };
        if state
            .runtime
            .set_ui_input_field_placeholder(object_id, &text)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no input field component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_set_interactable(
    handle: u64,
    object_id: u64,
    interactable: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_ui_input_field_interactable(object_id, interactable != 0)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no input field component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_set_character_limit(
    handle: u64,
    object_id: u64,
    character_limit: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_ui_input_field_character_limit(object_id, character_limit as usize)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no input field component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_get_caret_position(
    handle: u64,
    object_id: u64,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let Some(caret_position) = state
            .runtime
            .ui_input_field(object_id)
            .map(|field| field.caret_position)
        else {
            state.set_error("no input field component for that object");
            return -4;
        };
        state.clear_error();
        i32::try_from(caret_position).unwrap_or(0)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_set_caret_position(
    handle: u64,
    object_id: u64,
    caret_position: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_ui_input_field_caret_position(object_id, caret_position as usize)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no input field component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_focus(
    handle: u64,
    object_id: u64,
    focused: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .focus_ui_input_field(object_id, focused != 0)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no input field component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_is_focused(
    handle: u64,
    object_id: u64,
) -> i32 {
    match with_runtime_state(handle, |state| {
        state.clear_error();
        i32::from(state.runtime.is_ui_input_field_focused(object_id))
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_was_canceled(
    handle: u64,
    object_id: u64,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let Some(was_canceled) = state
            .runtime
            .ui_input_field(object_id)
            .map(|field| field.was_canceled)
        else {
            state.set_error("no input field component for that object");
            return -4;
        };
        state.clear_error();
        i32::from(was_canceled)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_take_value_changed(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        let events = state.runtime.take_ui_input_field_value_changed();
        if events.is_empty() {
            state.clear_error();
            return 0;
        }
        let mut total_bytes = 0usize;
        for ev in &events {
            total_bytes = total_bytes
                .saturating_add(12)
                .saturating_add(ev.text.len());
        }
        if state.path_buffer.len() < total_bytes {
            state.path_buffer.resize(total_bytes, 0);
        }
        let mut offset = 0usize;
        for ev in &events {
            let text_bytes = ev.text.as_bytes();
            let text_len = u32::try_from(text_bytes.len()).unwrap_or(0);
            state.path_buffer[offset..offset + 8]
                .copy_from_slice(&ev.entity.as_u64().to_le_bytes());
            offset += 8;
            state.path_buffer[offset..offset + 4].copy_from_slice(&text_len.to_le_bytes());
            offset += 4;
            let len = text_len as usize;
            state.path_buffer[offset..offset + len].copy_from_slice(&text_bytes[..len]);
            offset += len;
        }
        state.clear_error();
        i32::try_from(events.len()).unwrap_or(-4)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_input_field_take_end_edit(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        let events = state.runtime.take_ui_input_field_end_edit();
        if events.is_empty() {
            state.clear_error();
            return 0;
        }
        let mut total_bytes = 0usize;
        for ev in &events {
            total_bytes = total_bytes
                .saturating_add(16)
                .saturating_add(ev.text.len());
        }
        if state.path_buffer.len() < total_bytes {
            state.path_buffer.resize(total_bytes, 0);
        }
        let mut offset = 0usize;
        for ev in &events {
            let text_bytes = ev.text.as_bytes();
            let text_len = u32::try_from(text_bytes.len()).unwrap_or(0);
            let canceled = u32::from(ev.canceled);
            state.path_buffer[offset..offset + 8]
                .copy_from_slice(&ev.entity.as_u64().to_le_bytes());
            offset += 8;
            state.path_buffer[offset..offset + 4].copy_from_slice(&canceled.to_le_bytes());
            offset += 4;
            state.path_buffer[offset..offset + 4].copy_from_slice(&text_len.to_le_bytes());
            offset += 4;
            let len = text_len as usize;
            state.path_buffer[offset..offset + len].copy_from_slice(&text_bytes[..len]);
            offset += len;
        }
        state.clear_error();
        i32::try_from(events.len()).unwrap_or(-4)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_toggle_create(
    handle: u64,
    object_id: u64,
    is_on: u32,
    interactable: u32,
    graphic_id: u64,
    group_id: u64,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let mut toggle = state
            .runtime
            .ui_toggle(object_id)
            .cloned()
            .unwrap_or_else(|| UiToggleComponent {
                entity: EntityId::new(object_id),
                ..UiToggleComponent::default()
            });
        toggle.is_on = is_on != 0;
        toggle.interactable = interactable != 0;
        toggle.graphic = (graphic_id != 0).then_some(EntityId::new(graphic_id));
        toggle.group = (group_id != 0).then_some(EntityId::new(group_id));
        if state.runtime.set_ui_toggle(toggle) {
            state.clear_error();
            0
        } else {
            state.set_error("no ui target for toggle");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_toggle_set_value(
    handle: u64,
    object_id: u64,
    is_on: u32,
    notify: u32,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_ui_toggle_value(object_id, is_on != 0, notify != 0)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no toggle component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_toggle_get(handle: u64, object_id: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        let is_on = state.runtime.ui_toggle(object_id).map(|toggle| toggle.is_on);
        let Some(is_on) = is_on else {
            state.set_error("no toggle component for that object");
            return -4;
        };
        state.clear_error();
        i32::from(is_on)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_toggle_take_value_changed(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        let events = state.runtime.take_ui_toggle_value_changed();
        if events.is_empty() {
            state.clear_error();
            return 0;
        }
        let total_bytes = events.len().saturating_mul(9);
        if state.path_buffer.len() < total_bytes {
            state.path_buffer.resize(total_bytes, 0);
        }
        let mut offset = 0usize;
        for ev in &events {
            state.path_buffer[offset..offset + 8]
                .copy_from_slice(&ev.entity.as_u64().to_le_bytes());
            offset += 8;
            state.path_buffer[offset] = u8::from(ev.is_on);
            offset += 1;
        }
        state.clear_error();
        i32::try_from(events.len()).unwrap_or(-4)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_slider_create(
    handle: u64,
    object_id: u64,
    min_value: f32,
    max_value: f32,
    value: f32,
    whole_numbers: u32,
    direction: u32,
    interactable: u32,
    fill_id: u64,
    handle_id: u64,
) -> i32 {
    if object_id == 0 || !min_value.is_finite() || !max_value.is_finite() || !value.is_finite() {
        return -2;
    }
    let Some(direction) = SliderDirection::from_u32(direction) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        let slider = UiSliderComponent {
            entity: EntityId::new(object_id),
            value: value.clamp(min_value.min(max_value), min_value.max(max_value)),
            min_value,
            max_value,
            whole_numbers: whole_numbers != 0,
            interactable: interactable != 0,
            enabled: true,
            direction,
            fill_rect: (fill_id != 0).then_some(EntityId::new(fill_id)),
            handle_rect: (handle_id != 0).then_some(EntityId::new(handle_id)),
        };
        if state.runtime.set_ui_slider(slider) {
            state.clear_error();
            0
        } else {
            state.set_error("no ui target for slider");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_slider_set_value(
    handle: u64,
    object_id: u64,
    value: f32,
    notify: u32,
) -> i32 {
    if object_id == 0 || !value.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_ui_slider_value(object_id, value, notify != 0)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no slider component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_slider_get_value(handle: u64, object_id: u64) -> f32 {
    with_runtime_state(handle, |state| {
        let value = state.runtime.ui_slider(object_id).map(|slider| slider.value);
        let Some(value) = value else {
            state.set_error("no slider component for that object");
            return f32::NAN;
        };
        state.clear_error();
        value
    })
    .unwrap_or(f32::NAN)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_slider_take_value_changed(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        let events = state.runtime.take_ui_slider_value_changed();
        if events.is_empty() {
            state.clear_error();
            return 0;
        }
        let total_bytes = events.len().saturating_mul(12);
        if state.path_buffer.len() < total_bytes {
            state.path_buffer.resize(total_bytes, 0);
        }
        let mut offset = 0usize;
        for ev in &events {
            state.path_buffer[offset..offset + 8]
                .copy_from_slice(&ev.entity.as_u64().to_le_bytes());
            offset += 8;
            state.path_buffer[offset..offset + 4].copy_from_slice(&ev.value.to_le_bytes());
            offset += 4;
        }
        state.clear_error();
        i32::try_from(events.len()).unwrap_or(-4)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_canvas_scaler_set(
    handle: u64,
    object_id: u64,
    scale_mode: u32,
    scale_factor: f32,
    reference_width: f32,
    reference_height: f32,
    match_mode: u32,
    match_value: f32,
    physical_unit: u32,
    fallback_dpi: f32,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    let ui_scale_mode = match scale_mode {
        0 => CanvasScaleMode::ConstantPixelSize,
        1 => CanvasScaleMode::ScaleWithScreenSize,
        2 => CanvasScaleMode::ConstantPhysicalSize,
        _ => return -2,
    };
    let screen_match_mode = match match_mode {
        0 => CanvasMatchMode::MatchWidthOrHeight,
        1 => CanvasMatchMode::Expand,
        2 => CanvasMatchMode::Shrink,
        _ => return -2,
    };
    let Some(physical_unit) = PhysicalUnit::from_u32(physical_unit) else {
        return -2;
    };
    if !scale_factor.is_finite()
        || !reference_width.is_finite()
        || !reference_height.is_finite()
        || !match_value.is_finite()
        || !fallback_dpi.is_finite()
        || fallback_dpi <= 0.0
    {
        return -2;
    }
    let scaler = CanvasScalerOverride {
        entity: EntityId::new(object_id),
        ui_scale_mode,
        scale_factor,
        reference_resolution: [reference_width, reference_height],
        screen_match_mode,
        match_width_or_height: match_value,
        physical_unit,
        fallback_dpi,
    };
    match with_runtime_state(handle, |state| {
        if state.runtime.set_ui_canvas_scaler(scaler) {
            state.clear_error();
            0
        } else {
            state.set_error("no canvas for the scaler");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_canvas_group_set(
    handle: u64,
    object_id: u64,
    alpha: f32,
    interactable: u32,
    blocks_raycasts: u32,
    ignore_parent_groups: u32,
    enabled: u32,
) -> i32 {
    if object_id == 0 || !alpha.is_finite() {
        return -2;
    }
    let group = UiCanvasGroupComponent {
        entity: EntityId::new(object_id),
        alpha,
        interactable: interactable != 0,
        blocks_raycasts: blocks_raycasts != 0,
        ignore_parent_groups: ignore_parent_groups != 0,
        enabled: enabled != 0,
    };
    match with_runtime_state(handle, |state| {
        if state.runtime.set_ui_canvas_group(group) {
            state.clear_error();
            0
        } else {
            state.set_error("no ui target for canvas group");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_rect_mask_set(
    handle: u64,
    object_id: u64,
    enabled: u32,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state.runtime.set_ui_rect_mask(object_id, enabled != 0) {
            state.clear_error();
            0
        } else {
            state.set_error("no ui target for rect mask");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_screen_dpi_set(handle: u64, dpi: f32) -> i32 {
    if !dpi.is_finite() || dpi < 0.0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        state.runtime.set_ui_screen_dpi(dpi);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_text_rich_set(
    handle: u64,
    object_id: u64,
    rich_text: u32,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_ui_text_rich(object_id, rich_text != 0)
        {
            state.clear_error();
            0
        } else {
            state.set_error("no text component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_scroll_rect_create(
    handle: u64,
    object_id: u64,
    content_id: u64,
    viewport_id: u64,
    horizontal: u32,
    vertical: u32,
    scroll_sensitivity: f32,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    if !scroll_sensitivity.is_finite() || scroll_sensitivity <= 0.0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let scroll = UiScrollRectComponent {
            entity: EntityId::new(object_id),
            content: (content_id != 0).then_some(EntityId::new(content_id)),
            viewport: (viewport_id != 0).then_some(EntityId::new(viewport_id)),
            horizontal: horizontal != 0,
            vertical: vertical != 0,
            scroll_sensitivity,
            normalized_position: [0.0, 1.0],
            enabled: true,
        };
        let screen_size = state.runtime.ui_screen_size();
        if state
            .runtime
            .scenes
            .iter_mut()
            .any(|scene| scene.ui.set_scroll_rect(scroll.clone(), screen_size))
        {
            state.clear_error();
            0
        } else {
            state.set_error("no ui target for scroll rect");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_scroll_rect_set_normalized(
    handle: u64,
    object_id: u64,
    x: f32,
    y: f32,
) -> i32 {
    if object_id == 0 || !x.is_finite() || !y.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let entity = EntityId::new(object_id);
        if state
            .runtime
            .scenes
            .iter_mut()
            .any(|scene| scene.ui.set_scroll_rect_normalized_position(entity, [x, y]))
        {
            state.clear_error();
            0
        } else {
            state.set_error("no scroll rect for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_scroll_rect_get_horizontal(
    handle: u64,
    object_id: u64,
) -> f32 {
    with_runtime_state(handle, |state| {
        let entity = EntityId::new(object_id);
        let value = state
            .runtime
            .scenes
            .iter()
            .find_map(|scene| scene.ui.scroll_rect(entity))
            .map(|scroll| scroll.normalized_position[0]);
        let Some(value) = value else {
            state.set_error("no scroll rect for that object");
            return f32::NAN;
        };
        state.clear_error();
        value
    })
    .unwrap_or(f32::NAN)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_scroll_rect_get_vertical(
    handle: u64,
    object_id: u64,
) -> f32 {
    with_runtime_state(handle, |state| {
        let entity = EntityId::new(object_id);
        let value = state
            .runtime
            .scenes
            .iter()
            .find_map(|scene| scene.ui.scroll_rect(entity))
            .map(|scroll| scroll.normalized_position[1]);
        let Some(value) = value else {
            state.set_error("no scroll rect for that object");
            return f32::NAN;
        };
        state.clear_error();
        value
    })
    .unwrap_or(f32::NAN)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_register_font(
    handle: u64,
    family_pointer: u64,
    family_length: u64,
    data_pointer: u64,
    data_length: u64,
) -> i32 {
    let Ok(family_length) = usize::try_from(family_length) else {
        return -2;
    };
    let Ok(data_length) = usize::try_from(data_length) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        let family = match read_path_buffer(state, family_pointer as usize, family_length) {
            Ok(family) => family,
            Err(code) => return code,
        };
        let Some(data) = read_font_bytes(state, data_pointer, data_length) else {
            state.set_error("the font data address is outside the path buffer");
            return -2;
        };
        if state.runtime.register_ui_font(&family, &data) {
            state.clear_error();
            0
        } else {
            state.set_error("the font data is not a font the runtime can register");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_set_text_font(
    handle: u64,
    object_id: u64,
    family_pointer: u64,
    family_length: u64,
) -> i32 {
    let Ok(family_length) = usize::try_from(family_length) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        let family = match read_path_buffer(state, family_pointer as usize, family_length) {
            Ok(family) => family,
            Err(code) => return code,
        };
        match state.runtime.set_ui_text_font(object_id, &family) {
            Some(resolution) => {
                if let Some(diagnostic) = resolution.diagnostic {
                    state.set_error(&diagnostic);
                } else {
                    state.clear_error();
                }
                0
            }
            None => {
                state.set_error("no text component for that object");
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

fn rect_transform_scene_index(
    runtime: &crate::runtime::Runtime,
    entity: EntityId,
) -> Option<usize> {
    runtime.scenes.iter().position(|scene| {
        scene.graph.contains(entity) || scene.ui.canvas().has_rect_transform(entity)
    })
}

fn write_rect_f32_buffer(state: &mut RuntimeState, out_ptr: u64, values: &[f32]) -> i32 {
    let byte_len = values.len() * 4;
    if out_ptr != 0 {
        if out_ptr != state.path_buffer.as_ptr() as usize as u64
            || state.path_buffer.len() < byte_len
        {
            state.set_error("buffer address mismatch");
            return -2;
        }
    } else if state.path_buffer.len() < byte_len {
        state.path_buffer.resize(byte_len, 0);
    }
    for (index, value) in values.iter().enumerate() {
        let start = index * 4;
        state.path_buffer[start..start + 4].copy_from_slice(&value.to_le_bytes());
    }
    state.clear_error();
    0
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_rect_transform_set(
    handle: u64,
    object_id: u64,
    anchor_min_x: f32,
    anchor_min_y: f32,
    anchor_max_x: f32,
    anchor_max_y: f32,
    anchored_position_x: f32,
    anchored_position_y: f32,
    size_delta_x: f32,
    size_delta_y: f32,
    pivot_x: f32,
    pivot_y: f32,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    let values = [
        anchor_min_x,
        anchor_min_y,
        anchor_max_x,
        anchor_max_y,
        anchored_position_x,
        anchored_position_y,
        size_delta_x,
        size_delta_y,
        pivot_x,
        pivot_y,
    ];
    if values.iter().any(|value| !value.is_finite()) {
        return -2;
    }
    let rect = RectTransformComponent {
        entity: EntityId::new(object_id),
        parent: None,
        anchor_min: [anchor_min_x, anchor_min_y],
        anchor_max: [anchor_max_x, anchor_max_y],
        anchored_position: [anchored_position_x, anchored_position_y],
        size_delta: [size_delta_x, size_delta_y],
        pivot: [pivot_x, pivot_y],
    };
    match with_runtime_state(handle, |state| {
        let screen_size = state.runtime.ui_screen_size();
        let entity = EntityId::new(object_id);
        let Some(scene_idx) = rect_transform_scene_index(&state.runtime, entity) else {
            state.set_error("no ui target for rect transform");
            return -4;
        };
        let Some(scene) = state.runtime.scenes.get_mut(scene_idx) else {
            state.set_error("no ui target for rect transform");
            return -4;
        };
        let canvas = scene.ui.canvas_mut();
        if !canvas.has_rect_transform(entity) {
            canvas.ensure_canvas_and_rect(entity, screen_size);
        }
        if canvas.set_rect_transform(entity, rect, screen_size) {
            state.clear_error();
            0
        } else {
            state.set_error("no ui target for rect transform");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_rect_transform_get(
    handle: u64,
    object_id: u64,
    out_ptr: u64,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let entity = EntityId::new(object_id);
        let Some(scene_idx) = rect_transform_scene_index(&state.runtime, entity) else {
            state.set_error("no rect transform for that object");
            return -4;
        };
        let Some(rect) = state
            .runtime
            .scenes
            .get(scene_idx)
            .and_then(|scene| scene.ui.canvas().rect_transform(entity))
            .cloned()
        else {
            state.set_error("no rect transform for that object");
            return -4;
        };
        write_rect_f32_buffer(
            state,
            out_ptr,
            &[
                rect.anchor_min[0],
                rect.anchor_min[1],
                rect.anchor_max[0],
                rect.anchor_max[1],
                rect.anchored_position[0],
                rect.anchored_position[1],
                rect.size_delta[0],
                rect.size_delta[1],
                rect.pivot[0],
                rect.pivot[1],
            ],
        )
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_ui_rect_transform_corners_get(
    handle: u64,
    object_id: u64,
    out_ptr: u64,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let screen_size = state.runtime.ui_screen_size();
        let entity = EntityId::new(object_id);
        let Some(scene_idx) = rect_transform_scene_index(&state.runtime, entity) else {
            state.set_error("no rect transform for that object");
            return -4;
        };
        let Some(corners) = state
            .runtime
            .scenes
            .get(scene_idx)
            .and_then(|scene| scene.ui.canvas().rect_transform_corners(entity, screen_size))
        else {
            state.set_error("no rect transform for that object");
            return -4;
        };
        write_rect_f32_buffer(
            state,
            out_ptr,
            &[
                corners[0][0],
                corners[0][1],
                corners[1][0],
                corners[1][1],
                corners[2][0],
                corners[2][1],
                corners[3][0],
                corners[3][1],
            ],
        )
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

fn read_font_bytes(state: &RuntimeState, address: u64, length: usize) -> Option<Vec<u8>> {
    if address == 0 {
        return None;
    }
    let start = usize::try_from(address).ok()?;
    let offset = path_buffer_offset(state, start, length)?;
    state
        .path_buffer
        .get(offset..offset + length)
        .map(<[u8]>::to_vec)
}

ffi_export! {
// Pushes the managed dropdown options onto the native canvas. The options
// arrive as one buffer of NUL-separated UTF-8 strings.
pub extern "C" fn unitas_runtime_ui_dropdown_set_options(
    handle: u64,
    object_id: u64,
    ptr: u64,
    len: u64,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    let length = match usize::try_from(len) {
        Ok(length) => length,
        Err(_) => return -2,
    };
    match with_runtime_state(handle, |state| {
        let blob = match read_path_buffer(state, ptr as usize, length) {
            Ok(blob) => blob,
            Err(code) => return code,
        };
        let options: Vec<String> = if blob.is_empty() {
            Vec::new()
        } else {
            blob.split('\0').map(str::to_string).collect()
        };
        let entity = EntityId::new(object_id);
        let Some(canvas) = ui_canvas_mut(&mut state.runtime, entity) else {
            state.set_error("no scene for that object");
            return -4;
        };
        if canvas.set_dropdown_options(entity, options) {
            state.clear_error();
            0
        } else {
            state.set_error("no dropdown component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
// Selects a dropdown option. A notified change reports the new value to the
// managed layer through the take-selection call.
pub extern "C" fn unitas_runtime_ui_dropdown_set_value(
    handle: u64,
    object_id: u64,
    value: i32,
    notify: u32,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let entity = EntityId::new(object_id);
        let Some(canvas) = ui_canvas_mut(&mut state.runtime, entity) else {
            state.set_error("no scene for that object");
            return -4;
        };
        let changed = if notify != 0 {
            canvas.set_dropdown_value(entity, value)
        } else {
            canvas.set_dropdown_value_silently(entity, value)
        };
        if changed {
            state.clear_error();
            0
        } else {
            state.set_error("no dropdown component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
// Opens or closes the dropdown option list.
pub extern "C" fn unitas_runtime_ui_dropdown_set_open(
    handle: u64,
    object_id: u64,
    open: u32,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let entity = EntityId::new(object_id);
        let Some(canvas) = ui_canvas_mut(&mut state.runtime, entity) else {
            state.set_error("no scene for that object");
            return -4;
        };
        if canvas.set_dropdown_open(entity, open != 0) {
            state.clear_error();
            0
        } else {
            state.set_error("no dropdown component for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
// Takes the dropdown selections the native canvas made. Every record holds
// the entity id and the selected index.
pub extern "C" fn unitas_runtime_ui_dropdown_take_value_changed(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        let mut events = Vec::new();
        for scene in &mut state.runtime.scenes {
            events.extend(scene.ui.canvas_mut().take_dropdown_value_changed());
        }
        if events.is_empty() {
            state.clear_error();
            return 0;
        }
        let total_bytes = events.len().saturating_mul(12);
        if state.path_buffer.len() < total_bytes {
            state.path_buffer.resize(total_bytes, 0);
        }
        let mut offset = 0usize;
        for ev in &events {
            state.path_buffer[offset..offset + 8]
                .copy_from_slice(&ev.entity.as_u64().to_le_bytes());
            offset += 8;
            state.path_buffer[offset..offset + 4].copy_from_slice(&ev.value.to_le_bytes());
            offset += 4;
        }
        state.clear_error();
        i32::try_from(events.len()).unwrap_or(-4)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
// Pushes the managed grid layout group onto the native canvas.
pub extern "C" fn unitas_runtime_ui_grid_layout_group_set(
    handle: u64,
    object_id: u64,
    cell_width: f32,
    cell_height: f32,
    spacing_x: f32,
    spacing_y: f32,
    constraint: u32,
    constraint_count: u32,
    enabled: u32,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let entity = EntityId::new(object_id);
        let Some(canvas) = ui_canvas_mut(&mut state.runtime, entity) else {
            state.set_error("no scene for that object");
            return -4;
        };
        let group = UiGridLayoutGroupComponent {
            entity,
            cell_size: [cell_width, cell_height],
            spacing: [spacing_x, spacing_y],
            constraint: GridLayoutConstraint::from_u32(constraint),
            constraint_count: i32::try_from(constraint_count).unwrap_or(1),
            enabled: enabled != 0,
        };
        if canvas.set_grid_layout_group(group) {
            state.clear_error();
            0
        } else {
            state.set_error("no grid layout group for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
// Pushes the managed aspect ratio fitter onto the native canvas.
pub extern "C" fn unitas_runtime_ui_aspect_ratio_fitter_set(
    handle: u64,
    object_id: u64,
    aspect_ratio: f32,
    mode: u32,
    fit_mode: u32,
    enabled: u32,
) -> i32 {
    if object_id == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let entity = EntityId::new(object_id);
        let Some(canvas) = ui_canvas_mut(&mut state.runtime, entity) else {
            state.set_error("no scene for that object");
            return -4;
        };
        let fitter = UiAspectRatioFitterComponent {
            entity,
            aspect_ratio,
            mode: AspectRatioMode::from_u32(mode),
            fit_mode: AspectRatioFitMode::from_u32(fit_mode),
            enabled: enabled != 0,
        };
        if canvas.set_aspect_ratio_fitter(fitter) {
            state.clear_error();
            0
        } else {
            state.set_error("no aspect ratio fitter for that object");
            -4
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
