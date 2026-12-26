use unitas_asset::ui_toolkit_import::{
    Align as CookedAlign, CookedStyleBlock, CookedStyleRule, CookedStyleSelector, CookedStyleSheet,
    CookedVisualNode, CookedVisualTreeAsset, DisplayStyle as CookedDisplayStyle,
    FlexDirection as CookedFlexDirection, Justify as CookedJustify, VisualElementKind,
    decode_cooked_style_sheet, decode_cooked_visual_tree,
};

use crate::ui_toolkit::{
    Align, DisplayStyle, ElementKind, FlexDirection, Justify, StyleBlock, StyleProperty, StyleRule,
    StyleSelector, StyleSheet, UiToolkitError, UiToolkitWorld, VisualTreeAsset, VisualTreeNode,
};

use super::{
    RuntimeState, path_buffer_offset, with_runtime_state, write_float_output, write_output,
    write_string_to_path_buffer,
};

fn element_kind_from_u32(kind: u32) -> Option<ElementKind> {
    match kind {
        0 => Some(ElementKind::VisualElement),
        1 => Some(ElementKind::Label),
        2 => Some(ElementKind::Button),
        3 => Some(ElementKind::ScrollView),
        _ => None,
    }
}

fn style_property_from_u32(property: u32) -> Option<StyleProperty> {
    match property {
        0 => Some(StyleProperty::Width),
        1 => Some(StyleProperty::Height),
        2 => Some(StyleProperty::FlexGrow),
        3 => Some(StyleProperty::FontSize),
        4 => Some(StyleProperty::BorderWidth),
        5 => Some(StyleProperty::Opacity),
        _ => None,
    }
}

fn color_property_from_u32(property: u32) -> Option<StyleProperty> {
    match property {
        6 => Some(StyleProperty::BackgroundColor),
        7 => Some(StyleProperty::Color),
        8 => Some(StyleProperty::BorderColor),
        _ => None,
    }
}

fn read_buffer_text(
    state: &mut RuntimeState,
    address: usize,
    length: usize,
) -> Result<String, i32> {
    if length == 0 {
        return Ok(String::new());
    }
    let Some(offset) = path_buffer_offset(state, address, length) else {
        state.set_error("buffer address is outside the runtime buffer");
        return Err(-2);
    };
    match std::str::from_utf8(&state.path_buffer[offset..offset + length]) {
        Ok(text) => Ok(text.trim_end_matches('\0').to_string()),
        Err(error) => {
            let message = error.to_string();
            state.set_error(&message);
            Err(-3)
        }
    }
}

fn read_buffer_bytes(
    state: &mut RuntimeState,
    address: usize,
    length: usize,
) -> Result<Vec<u8>, i32> {
    if length == 0 {
        return Ok(Vec::new());
    }
    let Some(offset) = path_buffer_offset(state, address, length) else {
        state.set_error("buffer address is outside the runtime buffer");
        return Err(-2);
    };
    Ok(state.path_buffer[offset..offset + length].to_vec())
}

fn map_element_kind(kind: VisualElementKind) -> ElementKind {
    match kind {
        VisualElementKind::VisualElement => ElementKind::VisualElement,
        VisualElementKind::Label => ElementKind::Label,
        VisualElementKind::Button => ElementKind::Button,
        VisualElementKind::ScrollView => ElementKind::ScrollView,
    }
}

fn map_display(display: CookedDisplayStyle) -> DisplayStyle {
    match display {
        CookedDisplayStyle::Flex => DisplayStyle::Flex,
        CookedDisplayStyle::None => DisplayStyle::None,
    }
}

fn map_flex_direction(direction: CookedFlexDirection) -> FlexDirection {
    match direction {
        CookedFlexDirection::Row => FlexDirection::Row,
        CookedFlexDirection::Column => FlexDirection::Column,
        CookedFlexDirection::RowReverse => FlexDirection::RowReverse,
        CookedFlexDirection::ColumnReverse => FlexDirection::ColumnReverse,
    }
}

fn map_justify(justify: CookedJustify) -> Justify {
    match justify {
        CookedJustify::FlexStart => Justify::FlexStart,
        CookedJustify::Center => Justify::Center,
        CookedJustify::FlexEnd => Justify::FlexEnd,
        CookedJustify::SpaceBetween => Justify::SpaceBetween,
        CookedJustify::SpaceAround => Justify::SpaceAround,
        CookedJustify::SpaceEvenly => Justify::SpaceEvenly,
    }
}

fn map_align(align: CookedAlign) -> Align {
    match align {
        CookedAlign::FlexStart => Align::FlexStart,
        CookedAlign::Center => Align::Center,
        CookedAlign::FlexEnd => Align::FlexEnd,
        CookedAlign::Stretch => Align::Stretch,
    }
}

fn map_style_block(block: CookedStyleBlock) -> StyleBlock {
    StyleBlock {
        display: block.display.map(map_display),
        flex_direction: block.flex_direction.map(map_flex_direction),
        justify_content: block.justify_content.map(map_justify),
        align_items: block.align_items.map(map_align),
        flex_grow: block.flex_grow,
        width: block.width,
        height: block.height,
        margin: block.margin,
        padding: block.padding,
        background_color: block.background_color,
        color: block.color,
        font_size: block.font_size,
        border_width: block.border_width,
        border_color: block.border_color,
        overflow_hidden: block.overflow_hidden,
        opacity: block.opacity,
    }
}

fn map_style_selector(selector: CookedStyleSelector) -> StyleSelector {
    match selector {
        CookedStyleSelector::Type(name) => StyleSelector::Type(name),
        CookedStyleSelector::Class(name) => StyleSelector::Class(name),
        CookedStyleSelector::Name(name) => StyleSelector::Name(name),
    }
}

fn map_style_rule(rule: CookedStyleRule) -> StyleRule {
    StyleRule {
        selector: map_style_selector(rule.selector),
        specificity: rule.specificity,
        declarations: map_style_block(rule.declarations),
    }
}

fn map_style_sheet(sheet: CookedStyleSheet) -> StyleSheet {
    StyleSheet {
        rules: sheet.rules.into_iter().map(map_style_rule).collect(),
    }
}

fn map_visual_node(node: CookedVisualNode) -> VisualTreeNode {
    VisualTreeNode {
        id: node.id,
        parent: node.parent,
        kind: map_element_kind(node.kind),
        name: node.name,
        classes: node.classes,
        text: node.text,
        inline_style: map_style_block(node.inline_style),
    }
}

fn map_visual_tree(asset: CookedVisualTreeAsset) -> VisualTreeAsset {
    VisualTreeAsset {
        nodes: asset.nodes.into_iter().map(map_visual_node).collect(),
    }
}

pub(crate) fn cooked_visual_tree(bytes: &[u8]) -> Result<VisualTreeAsset, UiToolkitError> {
    let cooked = decode_cooked_visual_tree(bytes)
        .map_err(|error| UiToolkitError::InvalidTree(error.to_string()))?;
    Ok(map_visual_tree(cooked))
}

pub(crate) fn cooked_style_sheet(bytes: &[u8]) -> Result<StyleSheet, UiToolkitError> {
    let cooked = decode_cooked_style_sheet(bytes)
        .map_err(|error| UiToolkitError::InvalidTree(error.to_string()))?;
    Ok(map_style_sheet(cooked))
}

impl UiToolkitWorld {
    pub(crate) fn add_cooked_style_sheet(
        &mut self,
        doc_id: u64,
        bytes: &[u8],
    ) -> Result<(), UiToolkitError> {
        let sheet = cooked_style_sheet(bytes)?;
        self.add_style_sheet(doc_id, &sheet);
        Ok(())
    }
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_document_create(
    handle: u64,
    entity_id: u64,
    sorting_order: i32,
) -> u64 {
    with_runtime_state(handle, |state| {
        let document = state.runtime.ui_toolkit_document_create(entity_id, sorting_order);
        if document == 0 {
            state.set_error("the ui toolkit document could not be created");
        } else {
            state.clear_error();
        }
        document
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_document_root(handle: u64, doc_id: u64) -> u64 {
    with_runtime_state(handle, |state| {
        state.runtime.ui_toolkit_document_root(doc_id).unwrap_or_default()
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_document_load_cooked_uxml(
    handle: u64,
    doc_id: u64,
    ptr: u64,
    len: u64,
) -> i32 {
    let Ok(address) = usize::try_from(ptr) else {
        return -2;
    };
    let Ok(length) = usize::try_from(len) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        let bytes = match read_buffer_bytes(state, address, length) {
            Ok(bytes) => bytes,
            Err(code) => return code,
        };
        match state
            .runtime
            .ui_toolkit_load_cooked_visual_tree(doc_id, &bytes)
        {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(error) => {
                state.set_error(&error.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_document_add_cooked_uss(
    handle: u64,
    doc_id: u64,
    ptr: u64,
    len: u64,
) -> i32 {
    let Ok(address) = usize::try_from(ptr) else {
        return -2;
    };
    let Ok(length) = usize::try_from(len) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        let bytes = match read_buffer_bytes(state, address, length) {
            Ok(bytes) => bytes,
            Err(code) => return code,
        };
        match state
            .runtime
            .ui_toolkit_add_cooked_style_sheet(doc_id, &bytes)
        {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(error) => {
                state.set_error(&error.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_element_create(
    handle: u64,
    doc_id: u64,
    parent_id: u64,
    kind: u32,
    name_ptr: u64,
    name_len: u64,
) -> u64 {
    let Some(element_kind) = element_kind_from_u32(kind) else {
        return 0;
    };
    let Ok(address) = usize::try_from(name_ptr) else {
        return 0;
    };
    let Ok(length) = usize::try_from(name_len) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        let name = match read_buffer_text(state, address, length) {
            Ok(name) => name,
            Err(_) => return 0,
        };
        let parent = if parent_id == 0 { None } else { Some(parent_id) };
        let element = state
            .runtime
            .ui_toolkit_create_element(doc_id, parent, element_kind, &name);
        if element == 0 {
            state.set_error("the ui toolkit element could not be created");
        } else {
            state.clear_error();
        }
        element
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_element_query(
    handle: u64,
    root_id: u64,
    name_offset: u64,
    name_len: u64,
    class_offset: u64,
    class_len: u64,
    kind_filter: u32,
) -> u64 {
    let Ok(name_address) = usize::try_from(name_offset) else {
        return 0;
    };
    let Ok(name_length) = usize::try_from(name_len) else {
        return 0;
    };
    let Ok(class_address) = usize::try_from(class_offset) else {
        return 0;
    };
    let Ok(class_length) = usize::try_from(class_len) else {
        return 0;
    };
    let kind = if kind_filter > 3 {
        None
    } else {
        element_kind_from_u32(kind_filter)
    };
    with_runtime_state(handle, |state| {
        let name = match read_buffer_text(state, name_address, name_length) {
            Ok(name) => name,
            Err(_) => return 0,
        };
        let class = match read_buffer_text(state, class_address, class_length) {
            Ok(class) => class,
            Err(_) => return 0,
        };
        state
            .runtime
            .ui_toolkit_query_element(root_id, &name, &class, kind)
            .unwrap_or_default()
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_element_set_text(
    handle: u64,
    elem_id: u64,
    ptr: u64,
    len: u64,
) -> i32 {
    let Ok(address) = usize::try_from(ptr) else {
        return -2;
    };
    let Ok(length) = usize::try_from(len) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        let text = match read_buffer_text(state, address, length) {
            Ok(text) => text,
            Err(code) => return code,
        };
        match state.runtime.ui_toolkit_set_text(elem_id, &text) {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(error) => {
                state.set_error(&error.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_element_get_text(handle: u64, elem_id: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        match state.runtime.ui_toolkit_element_text(elem_id) {
            Ok(text) => write_string_to_path_buffer(
                state,
                &text,
                "the element text exceeds supported length",
            ),
            Err(error) => {
                state.set_error(&error.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_element_set_style_f32(
    handle: u64,
    elem_id: u64,
    prop_id: u32,
    value: f32,
) -> i32 {
    let Some(property) = style_property_from_u32(prop_id) else {
        return -2;
    };
    if !value.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        match state
            .runtime
            .ui_toolkit
            .set_style_f32(elem_id, property, value)
        {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(error) => {
                state.set_error(&error.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_element_set_style_color(
    handle: u64,
    elem_id: u64,
    prop_id: u32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
) -> i32 {
    let Some(property) = color_property_from_u32(prop_id) else {
        return -2;
    };
    if !r.is_finite() || !g.is_finite() || !b.is_finite() || !a.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        match state
            .runtime
            .ui_toolkit
            .set_style_color(elem_id, property, [r, g, b, a])
        {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(error) => {
                state.set_error(&error.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_element_add_class(
    handle: u64,
    elem_id: u64,
    ptr: u64,
    len: u64,
) -> i32 {
    let Ok(address) = usize::try_from(ptr) else {
        return -2;
    };
    let Ok(length) = usize::try_from(len) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        let class = match read_buffer_text(state, address, length) {
            Ok(class) => class,
            Err(code) => return code,
        };
        match state.runtime.ui_toolkit_add_class(elem_id, &class) {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(error) => {
                state.set_error(&error.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_element_layout_rect(
    handle: u64,
    elem_id: u64,
    out_ptr: u64,
) -> i32 {
    if out_ptr == 0 || !out_ptr.is_multiple_of(std::mem::align_of::<f32>() as u64) {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let Some(rect) = state.runtime.ui_toolkit.element_rect(elem_id) else {
            state.set_error("no ui toolkit element for that id");
            return -4;
        };
        for (index, value) in rect.iter().enumerate() {
            let slot = (out_ptr as usize + index * std::mem::size_of::<f32>()) as *mut f32;
            if !write_float_output(slot, *value) {
                state.set_error("the layout rect output pointer is null");
                return -2;
            }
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
pub extern "C" fn unitas_runtime_uitk_dispatch_click(
    handle: u64,
    x: f32,
    y: f32,
    out_ptr: u64,
    max_ids: u32,
) -> i32 {
    if out_ptr == 0 || !out_ptr.is_multiple_of(std::mem::align_of::<u64>() as u64) {
        return -2;
    }
    if !x.is_finite() || !y.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let viewport = state.runtime.ui_screen_size();
        let clicked = state
            .runtime
            .ui_toolkit
            .dispatch_pointer_click(viewport, [x, y]);
        let limit = clicked.len().min(max_ids as usize);
        for (index, id) in clicked.iter().take(limit).enumerate() {
            let slot = (out_ptr as usize + index * std::mem::size_of::<u64>()) as *mut u64;
            if !write_output(slot, *id) {
                state.set_error("the click output pointer is null");
                return -2;
            }
        }
        state.clear_error();
        i32::try_from(limit).unwrap_or(0)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_uitk_take_clicked(
    handle: u64,
    out_ptr: u64,
    max_ids: u32,
) -> i32 {
    if out_ptr == 0 || !out_ptr.is_multiple_of(std::mem::align_of::<u64>() as u64) {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let clicked = state.runtime.ui_toolkit_take_clicked();
        let limit = clicked.len().min(max_ids as usize);
        for (index, id) in clicked.iter().take(limit).enumerate() {
            let slot = (out_ptr as usize + index * std::mem::size_of::<u64>()) as *mut u64;
            if !write_output(slot, *id) {
                state.set_error("the click output pointer is null");
                return -2;
            }
        }
        state.clear_error();
        i32::try_from(limit).unwrap_or(0)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
