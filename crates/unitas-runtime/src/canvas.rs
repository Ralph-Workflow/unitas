use std::collections::HashMap;
use std::sync::RwLock;

use unitas_asset::scene::{
    CanvasComponent, CanvasMatchMode, CanvasRenderMode, CanvasScaleMode, ContentSizeFitMode,
    LayoutGroupAxis, RectTransformComponent, SpriteDrawMode, UiBinding, UiButtonComponent,
    UiContentSizeFitterComponent, UiElementComponent, UiImageComponent, UiLayoutGroupComponent,
    UiTextComponent,
};
use unitas_core::EntityId;
use unitas_render::glyphs::{
    FontLibrary, Rect, TextLayoutBox, TextStyle, layout_rich_text_in_box, layout_text,
    layout_text_in_box, parse_rich_spans, project_font_families, with_item_font_family,
};
use unitas_render::ui_pass::{
    FOCUS_INDICATOR_COLOR, HorizontalAlign, VerticalAlign, focus_border_rects, ui_sprite_size,
};

use crate::input::{
    GAMEPAD_AXIS_LEFT_X, GAMEPAD_AXIS_LEFT_Y, GAMEPAD_BUTTON_DPAD_DOWN, GAMEPAD_BUTTON_DPAD_LEFT,
    GAMEPAD_BUTTON_DPAD_RIGHT, GAMEPAD_BUTTON_DPAD_UP, GAMEPAD_BUTTON_SOUTH, InputState,
    KEY_BACKSPACE, KEY_DELETE, KEY_DOWN_ARROW, KEY_ESCAPE, KEY_LEFT_ARROW, KEY_LEFT_SHIFT,
    KEY_RETURN, KEY_RIGHT_ARROW, KEY_RIGHT_SHIFT, KEY_SPACE, KEY_TAB, KEY_UP_ARROW, STATE_PRESSED,
};
use crate::ui::UiTextItem;

use self::helpers::{
    DrawModifiers, SubtreeLayoutContext, apply_content_size_fitter, canvas_rect_to_pixels,
    intersect_clip, layout_group_preferred_size, measure_text_preferred, navigation_direction,
    next_char_boundary, prev_char_boundary, push_input_field_caret_item,
    resolve_layout_group_children, step_focus,
};

#[path = "runtime_fonts.rs"]
pub(crate) mod runtime_fonts;

pub use self::canvas_ellipsis::ELLIPSIS;
pub use unitas_render::ui_pass::SpriteRef;

pub const KEY_HOME: u32 = 278;
pub const KEY_END: u32 = 279;

#[derive(Clone, Debug, PartialEq)]
pub struct UiInputFieldComponent {
    pub entity: EntityId,
    pub text: String,
    pub placeholder: String,
    pub caret_position: usize,
    pub interactable: bool,
    pub character_limit: usize,
    pub color: [f32; 4],
    pub placeholder_color: [f32; 4],
    pub background_color: [f32; 4],
    pub font_size: f32,
    pub enabled: bool,
    pub editing_original_text: Option<String>,
    pub was_canceled: bool,
}

impl Default for UiInputFieldComponent {
    fn default() -> Self {
        Self {
            entity: EntityId::new(0),
            text: String::new(),
            placeholder: String::new(),
            caret_position: 0,
            interactable: true,
            character_limit: 0,
            color: [1.0, 1.0, 1.0, 1.0],
            placeholder_color: [0.6, 0.6, 0.6, 0.85],
            background_color: [0.16, 0.18, 0.24, 1.0],
            font_size: 16.0,
            enabled: true,
            editing_original_text: None,
            was_canceled: false,
        }
    }
}

impl UiInputFieldComponent {
    pub fn clamp_caret(text: &str, pos: usize) -> usize {
        let clamped = pos.min(text.len());
        if text.is_char_boundary(clamped) {
            return clamped;
        }
        let mut idx = clamped;
        while idx > 0 && !text.is_char_boundary(idx) {
            idx -= 1;
        }
        idx
    }

    pub fn char_count(&self) -> usize {
        self.text.chars().count()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputFieldValueChangedEvent {
    pub entity: EntityId,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputFieldEndEditEvent {
    pub entity: EntityId,
    pub text: String,
    pub canceled: bool,
}

const MAX_HIERARCHY_DEPTH: usize = 64;
const FOCUS_BORDER_THICKNESS: f32 = 2.0;
const STICK_NAVIGATION_THRESHOLD: f64 = 0.5;
const FULL_UV: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TextAnchor {
    #[default]
    UpperLeft = 0,
    UpperCenter = 1,
    UpperRight = 2,
    MiddleLeft = 3,
    MiddleCenter = 4,
    MiddleRight = 5,
    LowerLeft = 6,
    LowerCenter = 7,
    LowerRight = 8,
}

impl TextAnchor {
    pub const fn from_u32(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::UpperLeft),
            1 => Some(Self::UpperCenter),
            2 => Some(Self::UpperRight),
            3 => Some(Self::MiddleLeft),
            4 => Some(Self::MiddleCenter),
            5 => Some(Self::MiddleRight),
            6 => Some(Self::LowerLeft),
            7 => Some(Self::LowerCenter),
            8 => Some(Self::LowerRight),
            _ => None,
        }
    }

    pub const fn horizontal(self) -> HorizontalAlign {
        match self {
            Self::UpperLeft | Self::MiddleLeft | Self::LowerLeft => HorizontalAlign::Left,
            Self::UpperCenter | Self::MiddleCenter | Self::LowerCenter => HorizontalAlign::Center,
            Self::UpperRight | Self::MiddleRight | Self::LowerRight => HorizontalAlign::Right,
        }
    }

    pub const fn vertical(self) -> VerticalAlign {
        match self {
            Self::UpperLeft | Self::UpperCenter | Self::UpperRight => VerticalAlign::Top,
            Self::MiddleLeft | Self::MiddleCenter | Self::MiddleRight => VerticalAlign::Middle,
            Self::LowerLeft | Self::LowerCenter | Self::LowerRight => VerticalAlign::Bottom,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HorizontalWrapMode {
    Wrap = 0,
    #[default]
    Overflow = 1,
}

impl HorizontalWrapMode {
    pub const fn from_u32(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Wrap),
            1 => Some(Self::Overflow),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VerticalWrapMode {
    Truncate = 0,
    #[default]
    Overflow = 1,
    Ellipsis = 2,
}

impl VerticalWrapMode {
    pub const fn from_u32(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Truncate),
            1 => Some(Self::Overflow),
            2 => Some(Self::Ellipsis),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextLayoutConfig {
    pub alignment: TextAnchor,
    pub horizontal_overflow: HorizontalWrapMode,
    pub vertical_overflow: VerticalWrapMode,
    pub line_spacing: f32,
}

impl Default for TextLayoutConfig {
    fn default() -> Self {
        Self {
            alignment: TextAnchor::UpperLeft,
            horizontal_overflow: HorizontalWrapMode::Overflow,
            vertical_overflow: VerticalWrapMode::Overflow,
            line_spacing: 1.0,
        }
    }
}

/// The best-fit state of a text element: whether the font size is searched
/// for the largest size whose wrapped text fits the rect, and the bounds the
/// search stays inside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BestFitConfig {
    pub enabled: bool,
    pub min_size: f32,
    pub max_size: f32,
}

impl Default for BestFitConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            min_size: 10.0,
            max_size: 40.0,
        }
    }
}

/// The metrics of a text element: the font size the draw path resolves for
/// it and the width that layout measures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextMetrics {
    /// The resolved font size, in canvas units.
    pub resolved_size: f32,
    /// The measured width of the laid-out text, in canvas units.
    pub width: f32,
}
/// The largest font size whose wrapped text fits the rect, bounded by the
/// best-fit minimum and maximum.
fn best_fit_font_size(
    content: &str,
    family: Option<&str>,
    rich_text: bool,
    layout: &TextLayoutConfig,
    rect_px: [f32; 4],
    best_fit: &BestFitConfig,
    scale: f32,
) -> f32 {
    let min = (best_fit.min_size * scale).max(1.0);
    let max = (best_fit.max_size * scale).max(min);
    if content.is_empty() {
        return min;
    }
    let fits = |size: f32| {
        let measured = measure_text_preferred(
            content,
            size,
            [1.0, 1.0, 1.0, 1.0],
            family,
            rich_text,
            *layout,
            [rect_px[2], rect_px[3]],
        );
        measured[0] <= rect_px[2] && measured[1] <= rect_px[3]
    };
    if !fits(min) {
        // Not even the smallest size fits, so the smallest size is the fit.
        return min;
    }
    let mut low = min;
    let mut high = max;
    while high - low > 0.5 {
        let mut mid = ((low + high) * 0.5).floor();
        if mid <= low {
            mid = low + 1.0;
        }
        if mid >= high {
            break;
        }
        if fits(mid) {
            low = mid;
        } else {
            high = mid;
        }
    }
    if fits(high) { high } else { low }
}

pub(crate) fn measure_text_line_width(content: &str, font_size: f32, family: Option<&str>) -> f32 {
    if content.is_empty() || font_size <= 0.0 {
        return 0.0;
    }
    let Ok(mut fonts) = runtime_fonts::ui_fonts().lock() else {
        return content.len() as f32 * font_size * 0.6;
    };
    fonts.sync_active_family();
    let style = TextStyle::new(font_size, font_size, [1.0, 1.0, 1.0, 1.0]);
    with_item_font_family(&mut fonts, family, |fonts| {
        layout_text(fonts, content, None, &style).width
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiDrawItem {
    pub rect_px: [f32; 4],
    pub color: [f32; 4],
    pub sprite: Option<SpriteRef>,
    pub text: Option<UiTextItem>,
    pub text_layout: TextLayoutConfig,
    pub text_clip_rect: Option<[f32; 4]>,
    // The resolved family of the text element, so shaping stays per item.
    pub text_font_family: Option<String>,
    pub clip_rect: Option<[f32; 4]>,
    pub rich_text: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasRect {
    pub min: [f32; 2],
    pub size: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpriteQuad {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
}

fn clamp_sliced_borders(border: [f32; 4], rect: [f32; 4], scale: f32) -> (f32, f32, f32, f32) {
    let (mut left, mut bottom, mut right, mut top) = (
        border[0] * scale,
        border[1] * scale,
        border[2] * scale,
        border[3] * scale,
    );
    let (width, height) = (rect[2], rect[3]);
    if left + right > width {
        let difference = left - right;
        left = 0.5 * width + 0.5 * difference;
        right = 0.5 * width - 0.5 * difference;
    }
    if bottom + top > height {
        let difference = top - bottom;
        bottom = 0.5 * height - 0.5 * difference;
        top = 0.5 * height + 0.5 * difference;
    }
    (left, bottom, right, top)
}

pub fn slice_sprite_quads(
    border: [f32; 4],
    sprite_size: [f32; 2],
    rect: [f32; 4],
    uv_rect: [f32; 4],
    scale: f32,
) -> Vec<SpriteQuad> {
    let (left, bottom, right, top) = clamp_sliced_borders(border, rect, scale);
    let (width, height) = (rect[2], rect[3]);
    let (u0, v0, u1, v1) = (uv_rect[0], uv_rect[1], uv_rect[2], uv_rect[3]);
    let (u_span, v_span) = (u1 - u0, v1 - v0);
    let u_left = u0 + border[0] / sprite_size[0] * u_span;
    let u_right = u1 - border[2] / sprite_size[0] * u_span;
    let v_top = v0 + border[3] / sprite_size[1] * v_span;
    let v_bottom = v1 - border[1] / sprite_size[1] * v_span;
    let (x, y) = (rect[0], rect[1]);
    let (mid_x, end_x) = (x + left, x + width - right);
    let (mid_y, end_y) = (y + top, y + height - bottom);
    let (mid_w, mid_h) = (end_x - mid_x, end_y - mid_y);
    let quad = |r, uv| SpriteQuad { rect: r, uv };
    vec![
        quad([x, y, left, top], [u0, v0, u_left, v_top]),
        quad([mid_x, y, mid_w, top], [u_left, v0, u_right, v_top]),
        quad([end_x, y, right, top], [u_right, v0, u1, v_top]),
        quad([x, mid_y, left, mid_h], [u0, v_top, u_left, v_bottom]),
        quad(
            [mid_x, mid_y, mid_w, mid_h],
            [u_left, v_top, u_right, v_bottom],
        ),
        quad([end_x, mid_y, right, mid_h], [u_right, v_top, u1, v_bottom]),
        quad([x, end_y, left, bottom], [u0, v_bottom, u_left, v1]),
        quad(
            [mid_x, end_y, mid_w, bottom],
            [u_left, v_bottom, u_right, v1],
        ),
        quad([end_x, end_y, right, bottom], [u_right, v_bottom, u1, v1]),
    ]
}

pub fn tile_sprite_quads(
    sprite_size: [f32; 2],
    rect: [f32; 4],
    uv_rect: [f32; 4],
    scale: f32,
) -> Vec<SpriteQuad> {
    let tile_width = sprite_size[0] * scale;
    let tile_height = sprite_size[1] * scale;
    if tile_width <= 0.0 || tile_height <= 0.0 {
        return Vec::new();
    }
    let columns = (rect[2] / tile_width).ceil().max(1.0) as usize;
    let rows = (rect[3] / tile_height).ceil().max(1.0) as usize;
    let mut quads = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let x = rect[0] + column as f32 * tile_width;
            let y = rect[1] + row as f32 * tile_height;
            let width = tile_width.min(rect[0] + rect[2] - x);
            let height = tile_height.min(rect[1] + rect[3] - y);
            if width <= 0.0 || height <= 0.0 {
                continue;
            }
            quads.push(SpriteQuad {
                rect: [x, y, width, height],
                uv: uv_rect,
            });
        }
    }
    quads
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextOverride {
    pub text: String,
    pub font_size: f32,
    pub color: [f32; 4],
    pub layout: TextLayoutConfig,
}

pub fn resolve_canvas_rect(rect: &RectTransformComponent, parent: CanvasRect) -> CanvasRect {
    let anchor_size = [
        (rect.anchor_max[0] - rect.anchor_min[0]) * parent.size[0],
        (rect.anchor_max[1] - rect.anchor_min[1]) * parent.size[1],
    ];
    let size = [
        anchor_size[0] + rect.size_delta[0],
        anchor_size[1] + rect.size_delta[1],
    ];
    let pivot = [
        rect.anchor_min[0] * parent.size[0]
            + anchor_size[0] * rect.pivot[0]
            + rect.anchored_position[0],
        rect.anchor_min[1] * parent.size[1]
            + anchor_size[1] * rect.pivot[1]
            + rect.anchored_position[1],
    ];
    CanvasRect {
        min: [
            parent.min[0] + pivot[0] - rect.pivot[0] * size[0],
            parent.min[1] + pivot[1] - rect.pivot[1] * size[1],
        ],
        size,
    }
}

pub const FALLBACK_SCREEN_DPI: f32 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PhysicalUnit {
    #[default]
    Centimeters,
    Millimeters,
    Inches,
    Points,
    Picas,
}

impl PhysicalUnit {
    pub const fn from_u32(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Centimeters),
            1 => Some(Self::Millimeters),
            2 => Some(Self::Inches),
            3 => Some(Self::Points),
            4 => Some(Self::Picas),
            _ => None,
        }
    }

    pub const fn units_per_inch(self) -> f32 {
        match self {
            Self::Centimeters => 2.54,
            Self::Millimeters => 25.4,
            Self::Inches => 1.0,
            Self::Points => 72.0,
            Self::Picas => 6.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CanvasScalerOverride {
    pub entity: EntityId,
    pub ui_scale_mode: CanvasScaleMode,
    pub scale_factor: f32,
    pub reference_resolution: [f32; 2],
    pub screen_match_mode: CanvasMatchMode,
    pub match_width_or_height: f32,
    pub physical_unit: PhysicalUnit,
    pub fallback_dpi: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiToggleComponent {
    pub entity: EntityId,
    pub is_on: bool,
    pub interactable: bool,
    pub enabled: bool,
    pub graphic: Option<EntityId>,
    pub group: Option<EntityId>,
}

impl Default for UiToggleComponent {
    fn default() -> Self {
        Self {
            entity: EntityId::new(0),
            is_on: false,
            interactable: true,
            enabled: true,
            graphic: None,
            group: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToggleValueChangedEvent {
    pub entity: EntityId,
    pub is_on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SliderDirection {
    #[default]
    LeftToRight,
    RightToLeft,
    BottomToTop,
    TopToBottom,
}

impl SliderDirection {
    pub const fn from_u32(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::LeftToRight),
            1 => Some(Self::RightToLeft),
            2 => Some(Self::BottomToTop),
            3 => Some(Self::TopToBottom),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiSliderComponent {
    pub entity: EntityId,
    pub value: f32,
    pub min_value: f32,
    pub max_value: f32,
    pub whole_numbers: bool,
    pub interactable: bool,
    pub enabled: bool,
    pub direction: SliderDirection,
    pub fill_rect: Option<EntityId>,
    pub handle_rect: Option<EntityId>,
}

impl Default for UiSliderComponent {
    fn default() -> Self {
        Self {
            entity: EntityId::new(0),
            value: 0.0,
            min_value: 0.0,
            max_value: 1.0,
            whole_numbers: false,
            interactable: true,
            enabled: true,
            direction: SliderDirection::LeftToRight,
            fill_rect: None,
            handle_rect: None,
        }
    }
}

impl UiSliderComponent {
    pub fn normalized_value(&self) -> f32 {
        let span = self.max_value - self.min_value;
        if span <= 0.0 {
            return 0.0;
        }
        ((self.value - self.min_value) / span).clamp(0.0, 1.0)
    }

    pub fn set_normalized_value(&mut self, t: f32) {
        let mut value = self.min_value + t.clamp(0.0, 1.0) * (self.max_value - self.min_value);
        if self.whole_numbers {
            value = value.round();
        }
        let low = self.min_value.min(self.max_value);
        let high = self.min_value.max(self.max_value);
        self.value = value.clamp(low, high);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SliderValueChangedEvent {
    pub entity: EntityId,
    pub value: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiScrollRectComponent {
    pub entity: EntityId,
    pub content: Option<EntityId>,
    pub viewport: Option<EntityId>,
    pub horizontal: bool,
    pub vertical: bool,
    pub scroll_sensitivity: f32,
    pub normalized_position: [f32; 2],
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiCanvasGroupComponent {
    pub entity: EntityId,
    pub alpha: f32,
    pub interactable: bool,
    pub blocks_raycasts: bool,
    pub ignore_parent_groups: bool,
    pub enabled: bool,
}

impl Default for UiCanvasGroupComponent {
    fn default() -> Self {
        Self {
            entity: EntityId::new(0),
            alpha: 1.0,
            interactable: true,
            blocks_raycasts: true,
            ignore_parent_groups: false,
            enabled: true,
        }
    }
}

fn screen_space_canvas_layouts(mode: CanvasRenderMode) -> bool {
    matches!(
        mode,
        CanvasRenderMode::ScreenSpaceOverlay | CanvasRenderMode::ScreenSpaceCamera
    )
}

pub fn canvas_scale_factor(canvas: &CanvasComponent, screen_size: [f32; 2]) -> f32 {
    let scaler = match canvas.scaler.as_ref() {
        Some(scaler) => scaler,
        None => return 1.0,
    };
    if scaler.ui_scale_mode != CanvasScaleMode::ScaleWithScreenSize {
        return 1.0;
    }
    screen_size_scale(
        scaler.reference_resolution,
        scaler.screen_match_mode,
        scaler.match_width_or_height,
        screen_size,
    )
}

fn screen_size_scale(
    reference: [f32; 2],
    match_mode: CanvasMatchMode,
    match_value: f32,
    screen_size: [f32; 2],
) -> f32 {
    if reference[0] <= 0.0 || reference[1] <= 0.0 {
        return 1.0;
    }
    let width_ratio = screen_size[0] / reference[0];
    let height_ratio = screen_size[1] / reference[1];
    match match_mode {
        CanvasMatchMode::MatchWidthOrHeight => {
            let t = match_value.clamp(0.0, 1.0);
            let log_w = width_ratio.max(f32::MIN_POSITIVE).log2();
            let log_h = height_ratio.max(f32::MIN_POSITIVE).log2();
            2f32.powf(log_w + (log_h - log_w) * t)
        }
        CanvasMatchMode::Shrink => width_ratio.min(height_ratio),
        CanvasMatchMode::Expand => width_ratio.max(height_ratio),
    }
}

fn physical_size_scale(unit: PhysicalUnit, fallback_dpi: f32, screen_dpi: f32) -> f32 {
    let dpi = if screen_dpi > 0.0 {
        screen_dpi
    } else {
        fallback_dpi
    };
    dpi / unit.units_per_inch()
}

fn scaler_override_scale(
    override_: &CanvasScalerOverride,
    screen_size: [f32; 2],
    screen_dpi: f32,
) -> f32 {
    match override_.ui_scale_mode {
        CanvasScaleMode::ConstantPixelSize => override_.scale_factor,
        CanvasScaleMode::ConstantPhysicalSize => {
            physical_size_scale(override_.physical_unit, override_.fallback_dpi, screen_dpi)
        }
        CanvasScaleMode::ScaleWithScreenSize => screen_size_scale(
            override_.reference_resolution,
            override_.screen_match_mode,
            override_.match_width_or_height,
            screen_size,
        ),
    }
}

/// The pointer events the canvas reports to the managed side. The kind
/// codes are the wire format of the packed event stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiPointerEventKind {
    Enter = 1,
    Exit = 2,
    Down = 3,
    Up = 4,
    Click = 5,
}

/// One pointer event: the kind, the object it happened to and where the
/// pointer stood.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiPointerEvent {
    pub kind: UiPointerEventKind,
    pub object_id: u64,
    pub position: [f32; 2],
}

impl UiPointerEvent {
    /// The wire form: the kind, the object id and the pointer position
    /// packed into one word.
    pub fn packed(&self) -> [u64; 3] {
        [
            self.kind as u64,
            self.object_id,
            (self.position[0].to_bits() as u64) | ((self.position[1].to_bits() as u64) << 32),
        ]
    }
}

pub struct CanvasState {
    binding: UiBinding,
    rects: HashMap<EntityId, RectTransformComponent>,
    focused: Option<EntityId>,
    focus_axis_prev: [f64; 2],
    pending_clicks: Vec<u64>,
    pointer_target: Option<EntityId>,
    pointer_pressed: Option<EntityId>,
    pending_pointer_events: Vec<UiPointerEvent>,
    element_enabled: HashMap<EntityId, bool>,
    button_interactable: HashMap<EntityId, bool>,
    input_fields: HashMap<EntityId, UiInputFieldComponent>,
    input_field_order: Vec<EntityId>,
    pending_value_changed: Vec<InputFieldValueChangedEvent>,
    pending_end_edit: Vec<InputFieldEndEditEvent>,
    toggles: HashMap<EntityId, UiToggleComponent>,
    toggle_order: Vec<EntityId>,
    pending_toggle_changed: Vec<ToggleValueChangedEvent>,
    pressed_toggle: Option<EntityId>,
    sliders: HashMap<EntityId, UiSliderComponent>,
    slider_order: Vec<EntityId>,
    pending_slider_changed: Vec<SliderValueChangedEvent>,
    pressed_slider: Option<EntityId>,
    rect_masks: HashMap<EntityId, bool>,
    scroll_rects: HashMap<EntityId, UiScrollRectComponent>,
    scroll_rect_order: Vec<EntityId>,
    pressed_scroll_rect: Option<EntityId>,
    scroll_drag_last: [f32; 2],
    texts_rich: HashMap<EntityId, bool>,
    text_fonts: HashMap<EntityId, String>,
    text_best_fit: HashMap<EntityId, BestFitConfig>,
    canvas_groups: HashMap<EntityId, UiCanvasGroupComponent>,
    scaler_overrides: RwLock<HashMap<EntityId, CanvasScalerOverride>>,
    screen_dpi: f32,
    layout_group_overrides: RwLock<HashMap<EntityId, UiLayoutGroupComponent>>,
    fitter_overrides: RwLock<HashMap<EntityId, UiContentSizeFitterComponent>>,
}


mod helpers;

mod state;

#[path = "canvas_ellipsis.rs"]
mod canvas_ellipsis;

#[cfg(test)]
#[path = "canvas_tests.rs"]
mod canvas_tests;

#[cfg(test)]
#[path = "rect_transform_tests.rs"]
mod rect_transform_tests;
