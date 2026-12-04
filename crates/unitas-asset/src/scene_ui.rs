use std::collections::{HashMap, HashSet};

use unitas_core::EntityId;

use crate::meta::GuidIndex;
use crate::unity_yaml::{Node, Stream};

use super::scene_sprite::{sprite_border, ui_image_draw_mode};
use super::{
    color4_or, component_entity, reference_id, sprite_guid, vector2_or, yaml_bool, yaml_f32,
    yaml_i32, yaml_u32, AssetGuid, GameObjectRecords, SpriteDrawMode, MONO_BEHAVIOUR_CLASS,
};

pub const CANVAS_CLASS: u32 = 223;
pub const RECT_TRANSFORM_CLASS: u32 = 224;
use super::{
    BUTTON_SCRIPT_GUID, CANVAS_SCALER_SCRIPT_GUID, CONTENT_SIZE_FITTER_SCRIPT_GUID,
    HORIZONTAL_LAYOUT_GROUP_SCRIPT_GUID, IMAGE_SCRIPT_GUID, TEXTMESHPRO_UGUI_SCRIPT_GUID,
    TEXT_SCRIPT_GUID, VERTICAL_LAYOUT_GROUP_SCRIPT_GUID,
};

const DEFAULT_UI_COLOR: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const DEFAULT_UI_FONT_SIZE: f32 = 14.0;
const DEFAULT_UI_ENABLED: bool = true;
const DEFAULT_UI_ALPHA: f32 = 1.0;
const DEFAULT_SCROLL_SENSITIVITY: f32 = 1.0;
const DEFAULT_INPUT_FONT_SIZE: f32 = 16.0;
const DEFAULT_INPUT_COLOR: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const DEFAULT_PLACEHOLDER_COLOR: [f32; 4] = [0.6, 0.6, 0.6, 0.85];
const DEFAULT_INPUT_BACKGROUND_COLOR: [f32; 4] = [0.16, 0.18, 0.24, 1.0];
const TOGGLE_SCRIPT_GUID: &str = "9085046f02f69544eb97fd06b6048fe2";
const SLIDER_SCRIPT_GUID: &str = "67db9e8f0e2ae9c40bc1e2b64352a6b4";
const SCROLL_RECT_SCRIPT_GUID: &str = "1aa08ab6e0800fa44ae55d278d1423e3";
const INPUT_FIELD_SCRIPT_GUID: &str = "2da0c512f12947e489f739169773d7ca";
const CANVAS_GROUP_SCRIPT_GUID: &str = "0dc44c1031e13a943bb63640046fad76";
const DEFAULT_UI_BEST_FIT_MIN: f32 = 10.0;
const DEFAULT_UI_BEST_FIT_MAX: f32 = 40.0;
const DEFAULT_UI_RICH_TEXT: bool = true;
const DEFAULT_REFERENCE_RESOLUTION: [f32; 2] = [800.0, 600.0];
const DEFAULT_MATCH_WIDTH_OR_HEIGHT: f32 = 0.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasRenderMode {
    ScreenSpaceOverlay,
    ScreenSpaceCamera,
    WorldSpace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasScaleMode {
    ConstantPixelSize,
    ScaleWithScreenSize,
    ConstantPhysicalSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasMatchMode {
    MatchWidthOrHeight,
    Shrink,
    Expand,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CanvasScalerComponent {
    pub ui_scale_mode: CanvasScaleMode,
    pub reference_resolution: [f32; 2],
    pub screen_match_mode: CanvasMatchMode,
    pub match_width_or_height: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CanvasComponent {
    pub entity: EntityId,
    pub render_mode: CanvasRenderMode,
    pub sorting_order: i64,
    pub scaler: Option<CanvasScalerComponent>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RectTransformComponent {
    pub entity: EntityId,
    pub parent: Option<EntityId>,
    pub anchor_min: [f32; 2],
    pub anchor_max: [f32; 2],
    pub anchored_position: [f32; 2],
    pub size_delta: [f32; 2],
    pub pivot: [f32; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiImageComponent {
    pub entity: EntityId,
    pub color: [f32; 4],
    pub sprite_guid: Option<AssetGuid>,
    pub enabled: bool,
    pub draw_mode: SpriteDrawMode,
    pub sprite_border: [f32; 4],
}

/// The bounds a text element sizes itself within when it best fits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextBestFit {
    pub enabled: bool,
    pub min_size: f32,
    pub max_size: f32,
}
#[derive(Debug, Clone, PartialEq)]
pub struct UiTextComponent {
    pub entity: EntityId,
    pub text: String,
    pub color: [f32; 4],
    pub font_size: f32,
    pub enabled: bool,
    /// The best-fit bounds the author gave the element, absent when the
    /// element does not best fit.
    pub best_fit: Option<TextBestFit>,
    /// Whether rich-text tags in the text are parsed.
    pub rich_text: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiButtonComponent {
    pub entity: EntityId,
    pub target_graphic: Option<EntityId>,
    pub interactable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UiPadding {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutGroupAxis {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiLayoutGroupComponent {
    pub entity: EntityId,
    pub axis: LayoutGroupAxis,
    pub padding: UiPadding,
    pub spacing: f32,
    pub child_alignment: u32,
    pub child_control_width: bool,
    pub child_control_height: bool,
    pub child_force_expand_width: bool,
    pub child_force_expand_height: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContentSizeFitMode {
    #[default]
    Unconstrained = 0,
    MinSize = 1,
    PreferredSize = 2,
}

impl ContentSizeFitMode {
    pub const fn from_u32(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Unconstrained),
            1 => Some(Self::MinSize),
            2 => Some(Self::PreferredSize),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiContentSizeFitterComponent {
    pub entity: EntityId,
    pub horizontal_fit: ContentSizeFitMode,
    pub vertical_fit: ContentSizeFitMode,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiDropdownComponent {
    pub entity: EntityId,
    pub options: Vec<String>,
    pub selected_index: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GridLayoutConstraint {
    #[default]
    Flexible,
    FixedColumns,
    FixedRows,
}

impl GridLayoutConstraint {
    pub const fn from_u32(code: u32) -> Self {
        match code {
            1 => Self::FixedColumns,
            2 => Self::FixedRows,
            _ => Self::Flexible,
        }
    }

    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Flexible => 0,
            Self::FixedColumns => 1,
            Self::FixedRows => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiGridLayoutGroupComponent {
    pub entity: EntityId,
    pub cell_size: [f32; 2],
    pub spacing: [f32; 2],
    pub constraint: GridLayoutConstraint,
    pub constraint_count: i32,
    pub enabled: bool,
}

/// Unity's `AspectRatioFitter` mode, with Unity's own numbering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AspectRatioMode {
    #[default]
    None,
    WidthControlsHeight,
    HeightControlsWidth,
    FitInParent,
    EnvelopeParent,
}

impl AspectRatioMode {
    pub const fn from_u32(code: u32) -> Self {
        match code {
            1 => Self::WidthControlsHeight,
            2 => Self::HeightControlsWidth,
            3 => Self::FitInParent,
            4 => Self::EnvelopeParent,
            _ => Self::None,
        }
    }

    pub const fn as_u8(self) -> u8 {
        match self {
            Self::None => 0,
            Self::WidthControlsHeight => 1,
            Self::HeightControlsWidth => 2,
            Self::FitInParent => 3,
            Self::EnvelopeParent => 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiAspectRatioFitterComponent {
    pub entity: EntityId,
    pub aspect_ratio: f32,
    pub mode: AspectRatioMode,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UiElementComponent {
    Image(UiImageComponent),
    Text(UiTextComponent),
    Button(UiButtonComponent),
    Toggle {
        entity: EntityId,
        is_on: bool,
        interactable: bool,
        enabled: bool,
        graphic: Option<EntityId>,
        group: Option<EntityId>,
    },
    Slider {
        entity: EntityId,
        value: f32,
        min_value: f32,
        max_value: f32,
        whole_numbers: bool,
        interactable: bool,
        enabled: bool,
        direction: u8,
        fill_rect: Option<EntityId>,
        handle_rect: Option<EntityId>,
    },
    ScrollRect {
        entity: EntityId,
        content: Option<EntityId>,
        viewport: Option<EntityId>,
        horizontal: bool,
        vertical: bool,
        scroll_sensitivity: f32,
        normalized_position: [f32; 2],
        enabled: bool,
    },
    InputField {
        entity: EntityId,
        text: String,
        placeholder: String,
        caret_position: usize,
        interactable: bool,
        character_limit: usize,
        color: [f32; 4],
        placeholder_color: [f32; 4],
        background_color: [f32; 4],
        font_size: f32,
        enabled: bool,
    },
    CanvasGroup {
        entity: EntityId,
        alpha: f32,
        interactable: bool,
        blocks_raycasts: bool,
        ignore_parent_groups: bool,
        enabled: bool,
    },
}

impl UiElementComponent {
    pub fn entity(&self) -> EntityId {
        match self {
            Self::Image(image) => image.entity,
            Self::Text(text) => text.entity,
            Self::Button(button) => button.entity,
            Self::Toggle { entity, .. }
            | Self::Slider { entity, .. }
            | Self::ScrollRect { entity, .. }
            | Self::InputField { entity, .. }
            | Self::CanvasGroup { entity, .. } => *entity,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct UiBinding {
    pub canvases: Vec<CanvasComponent>,
    pub rect_transforms: Vec<RectTransformComponent>,
    pub elements: Vec<UiElementComponent>,
    pub layout_groups: Vec<UiLayoutGroupComponent>,
    pub content_size_fitters: Vec<UiContentSizeFitterComponent>,
    pub dropdowns: Vec<UiDropdownComponent>,
    pub grid_layout_groups: Vec<UiGridLayoutGroupComponent>,
    pub aspect_ratio_fitters: Vec<UiAspectRatioFitterComponent>,
}

impl UiBinding {
    pub fn shift_entity_ids(&mut self, base: u64) {
        for canvas in &mut self.canvases {
            canvas.entity = EntityId::new(base + canvas.entity.as_u64());
        }
        for rect in &mut self.rect_transforms {
            rect.entity = EntityId::new(base + rect.entity.as_u64());
            rect.parent = rect
                .parent
                .map(|parent| EntityId::new(base + parent.as_u64()));
        }
        for element in &mut self.elements {
            match element {
                UiElementComponent::Image(image) => {
                    image.entity = EntityId::new(base + image.entity.as_u64());
                }
                UiElementComponent::Text(text) => {
                    text.entity = EntityId::new(base + text.entity.as_u64());
                }
                UiElementComponent::Button(button) => {
                    button.entity = EntityId::new(base + button.entity.as_u64());
                    button.target_graphic = button
                        .target_graphic
                        .map(|target| EntityId::new(base + target.as_u64()));
                }
                UiElementComponent::Toggle {
                    entity,
                    graphic,
                    group,
                    ..
                } => {
                    *entity = EntityId::new(base + entity.as_u64());
                    *graphic = graphic.map(|target| EntityId::new(base + target.as_u64()));
                    *group = group.map(|target| EntityId::new(base + target.as_u64()));
                }
                UiElementComponent::Slider {
                    entity,
                    fill_rect,
                    handle_rect,
                    ..
                } => {
                    *entity = EntityId::new(base + entity.as_u64());
                    *fill_rect = fill_rect.map(|target| EntityId::new(base + target.as_u64()));
                    *handle_rect = handle_rect.map(|target| EntityId::new(base + target.as_u64()));
                }
                UiElementComponent::ScrollRect {
                    entity,
                    content,
                    viewport,
                    ..
                } => {
                    *entity = EntityId::new(base + entity.as_u64());
                    *content = content.map(|target| EntityId::new(base + target.as_u64()));
                    *viewport = viewport.map(|target| EntityId::new(base + target.as_u64()));
                }
                UiElementComponent::InputField { entity, .. } => {
                    *entity = EntityId::new(base + entity.as_u64());
                }
                UiElementComponent::CanvasGroup { entity, .. } => {
                    *entity = EntityId::new(base + entity.as_u64());
                }
            }
        }
        for group in &mut self.layout_groups {
            group.entity = EntityId::new(base + group.entity.as_u64());
        }
        for fitter in &mut self.content_size_fitters {
            fitter.entity = EntityId::new(base + fitter.entity.as_u64());
        }
        for dropdown in &mut self.dropdowns {
            dropdown.entity = EntityId::new(base + dropdown.entity.as_u64());
        }
        for grid in &mut self.grid_layout_groups {
            grid.entity = EntityId::new(base + grid.entity.as_u64());
        }
        for fitter in &mut self.aspect_ratio_fitters {
            fitter.entity = EntityId::new(base + fitter.entity.as_u64());
        }
    }
}

pub(super) fn collect_ui(
    stream: &Stream,
    game_objects: &GameObjectRecords,
    instance_roots: &HashSet<i64>,
    index: Option<&GuidIndex>,
) -> UiBinding {
    let mut binding = UiBinding::default();
    let mut collectors = UiCollectors::default();
    let mut rect_entities: HashMap<i64, EntityId> = HashMap::new();
    let mut rect_fathers: HashMap<i64, i64> = HashMap::new();
    let mut rects: Vec<(i64, RectTransformComponent)> = Vec::new();
    for doc in &stream.documents {
        if doc.stripped {
            continue;
        }
        if doc.class_id == RECT_TRANSFORM_CLASS {
            let Some(body) = doc.root.get("RectTransform") else {
                continue;
            };
            let Some(entity) = component_entity(body, game_objects, instance_roots) else {
                continue;
            };
            rect_entities.insert(doc.file_id, entity);
            if let Ok(Some(father)) = reference_id(body.get("m_Father")) {
                rect_fathers.insert(doc.file_id, father);
            }
            rects.push((doc.file_id, parse_rect_transform(entity, body)));
        } else if doc.class_id == CANVAS_CLASS {
            let Some(body) = doc.root.get("Canvas") else {
                continue;
            };
            let Some(entity) = component_entity(body, game_objects, instance_roots) else {
                continue;
            };
            binding.canvases.push(CanvasComponent {
                entity,
                render_mode: canvas_render_mode(body.get("m_RenderMode")),
                sorting_order: body
                    .get("m_SortingOrder")
                    .and_then(Node::as_i64)
                    .unwrap_or(0),
                scaler: None,
            });
        }
    }
    for (file_id, rect) in &mut rects {
        rect.parent = rect_fathers
            .get(file_id)
            .and_then(|f| rect_entities.get(f))
            .copied();
    }
    binding.rect_transforms = rects.into_iter().map(|(_, rect)| rect).collect();
    collectors.rects = rect_entities;
    for doc in &stream.documents {
        if doc.stripped || doc.class_id != MONO_BEHAVIOUR_CLASS {
            continue;
        }
        let Some(body) = doc.root.get("MonoBehaviour") else {
            continue;
        };
        let Some(guid) = body
            .get("m_Script")
            .and_then(|n| n.get("guid"))
            .and_then(Node::as_str)
            .map(str::trim)
        else {
            continue;
        };
        let Some(entity) = component_entity(body, game_objects, instance_roots) else {
            continue;
        };
        collectors.components.insert(doc.file_id, entity);
        collect_ui_mono_behaviour(
            doc.file_id,
            entity,
            guid,
            body,
            index,
            &mut binding,
            &mut collectors,
        );
    }
    for (slot, target) in std::mem::take(&mut collectors.button_targets) {
        if let Some(entity) = collectors.graphics.get(&target).copied() {
            if let Some(UiElementComponent::Button(button)) = binding.elements.get_mut(slot) {
                button.target_graphic = Some(entity);
            }
        }
    }
    resolve_ui_references(&collectors, &mut binding);
    binding
}

/// The component references a control carries, resolved after every
/// document is read so a control may name a component declared later.
#[derive(Clone, Copy)]
enum UiReference {
    ToggleGraphic,
    ToggleGroup,
    SliderFill,
    SliderHandle,
    ScrollContent,
    ScrollViewport,
    InputText,
    InputPlaceholder,
}

#[derive(Default)]
struct UiCollectors {
    graphics: HashMap<i64, EntityId>,
    components: HashMap<i64, EntityId>,
    rects: HashMap<i64, EntityId>,
    button_targets: Vec<(usize, i64)>,
    references: Vec<(usize, UiReference, i64)>,
}

fn resolve_ui_references(collectors: &UiCollectors, binding: &mut UiBinding) {
    for (slot, kind, target) in &collectors.references {
        let component = collectors.components.get(target).copied();
        let rect = collectors.rects.get(target).copied();
        let source = match kind {
            UiReference::InputText | UiReference::InputPlaceholder => {
                component.and_then(|entity| text_source(binding, entity))
            }
            _ => None,
        };
        let Some(element) = binding.elements.get_mut(*slot) else {
            continue;
        };
        match (kind, element) {
            (UiReference::ToggleGraphic, UiElementComponent::Toggle { graphic, .. }) => {
                *graphic = component;
            }
            (UiReference::ToggleGroup, UiElementComponent::Toggle { group, .. }) => {
                *group = component;
            }
            (UiReference::SliderFill, UiElementComponent::Slider { fill_rect, .. }) => {
                *fill_rect = rect;
            }
            (UiReference::SliderHandle, UiElementComponent::Slider { handle_rect, .. }) => {
                *handle_rect = rect;
            }
            (UiReference::ScrollContent, UiElementComponent::ScrollRect { content, .. }) => {
                *content = rect;
            }
            (UiReference::ScrollViewport, UiElementComponent::ScrollRect { viewport, .. }) => {
                *viewport = rect;
            }
            (
                UiReference::InputText,
                UiElementComponent::InputField {
                    text,
                    color,
                    font_size,
                    ..
                },
            ) => {
                if let Some(source) = source {
                    *text = source.text;
                    *color = source.color;
                    *font_size = source.font_size;
                }
            }
            (
                UiReference::InputPlaceholder,
                UiElementComponent::InputField {
                    placeholder,
                    placeholder_color,
                    ..
                },
            ) => {
                if let Some(source) = source {
                    *placeholder = source.text;
                    *placeholder_color = source.color;
                }
            }
            _ => {}
        }
    }
}

/// The text a control's label carries, taken from the text element the
/// control names.
fn text_source(binding: &UiBinding, entity: EntityId) -> Option<UiTextComponent> {
    binding.elements.iter().find_map(|element| match element {
        UiElementComponent::Text(text) if text.entity == entity => Some(text.clone()),
        _ => None,
    })
}

fn parse_rect_transform(entity: EntityId, body: &Node) -> RectTransformComponent {
    RectTransformComponent {
        entity,
        parent: None,
        anchor_min: vector2_or(body.get("m_AnchorMin"), [0.0, 0.0]),
        anchor_max: vector2_or(body.get("m_AnchorMax"), [1.0, 1.0]),
        anchored_position: vector2_or(body.get("m_AnchoredPosition"), [0.0, 0.0]),
        size_delta: vector2_or(body.get("m_SizeDelta"), [0.0, 0.0]),
        pivot: vector2_or(body.get("m_Pivot"), [0.5, 0.5]),
    }
}

fn collect_ui_mono_behaviour(
    file_id: i64,
    entity: EntityId,
    guid: &str,
    body: &Node,
    index: Option<&GuidIndex>,
    binding: &mut UiBinding,
    collectors: &mut UiCollectors,
) {
    match guid {
        IMAGE_SCRIPT_GUID => {
            collectors.graphics.insert(file_id, entity);
            let sprite = body.get("m_Sprite");
            let sprite_guid = sprite_guid(sprite);
            binding
                .elements
                .push(UiElementComponent::Image(UiImageComponent {
                    entity,
                    color: color4_or(body.get("m_Color"), DEFAULT_UI_COLOR),
                    sprite_border: sprite_border(index, sprite_guid.as_deref()),
                    sprite_guid,
                    enabled: yaml_bool(body.get("m_Enabled"), DEFAULT_UI_ENABLED),
                    draw_mode: ui_image_draw_mode(body.get("m_Type")),
                }));
        }
        TEXT_SCRIPT_GUID | TEXTMESHPRO_UGUI_SCRIPT_GUID => {
            let text_node = body.get("m_Text").or_else(|| body.get("m_text"));
            let color_node = body.get("m_Color").or_else(|| body.get("m_fontColor"));
            let font_size_node = body.get("m_FontSize").or_else(|| body.get("m_fontSize"));
            let best_fit = yaml_bool(body.get("m_BestFit"), false).then(|| TextBestFit {
                enabled: true,
                min_size: yaml_f32(body.get("m_MinSize"), DEFAULT_UI_BEST_FIT_MIN, |v| v > 0.0),
                max_size: yaml_f32(body.get("m_MaxSize"), DEFAULT_UI_BEST_FIT_MAX, |v| v > 0.0),
            });
            let rich_text_node = body.get("m_RichText").or_else(|| body.get("m_richText"));
            binding
                .elements
                .push(UiElementComponent::Text(UiTextComponent {
                    entity,
                    text: text_node
                        .and_then(Node::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    color: color4_or(color_node, DEFAULT_UI_COLOR),
                    font_size: yaml_f32(font_size_node, DEFAULT_UI_FONT_SIZE, |v| v > 0.0),
                    enabled: yaml_bool(body.get("m_Enabled"), DEFAULT_UI_ENABLED),
                    best_fit,
                    rich_text: yaml_bool(rich_text_node, DEFAULT_UI_RICH_TEXT),
                }));
        }
        BUTTON_SCRIPT_GUID => {
            let index = binding.elements.len();
            binding
                .elements
                .push(UiElementComponent::Button(UiButtonComponent {
                    entity,
                    target_graphic: None,
                    interactable: yaml_bool(body.get("m_Interactable"), DEFAULT_UI_ENABLED),
                }));
            if let Ok(Some(target)) = reference_id(body.get("m_TargetGraphic")) {
                collectors.button_targets.push((index, target));
            }
        }
        TOGGLE_SCRIPT_GUID => {
            let index = binding.elements.len();
            binding.elements.push(UiElementComponent::Toggle {
                entity,
                is_on: yaml_bool(body.get("m_IsOn"), false),
                interactable: yaml_bool(body.get("m_Interactable"), DEFAULT_UI_ENABLED),
                enabled: yaml_bool(body.get("m_Enabled"), DEFAULT_UI_ENABLED),
                graphic: None,
                group: None,
            });
            if let Ok(Some(target)) = reference_id(body.get("m_Graphic")) {
                collectors
                    .references
                    .push((index, UiReference::ToggleGraphic, target));
            }
            if let Ok(Some(target)) = reference_id(body.get("m_Group")) {
                collectors
                    .references
                    .push((index, UiReference::ToggleGroup, target));
            }
        }
        SLIDER_SCRIPT_GUID => {
            let index = binding.elements.len();
            binding.elements.push(UiElementComponent::Slider {
                entity,
                value: yaml_f32(body.get("m_Value"), 0.0, f32::is_finite),
                min_value: yaml_f32(body.get("m_MinValue"), 0.0, f32::is_finite),
                max_value: yaml_f32(body.get("m_MaxValue"), 1.0, f32::is_finite),
                whole_numbers: yaml_bool(body.get("m_WholeNumbers"), false),
                interactable: yaml_bool(body.get("m_Interactable"), DEFAULT_UI_ENABLED),
                enabled: yaml_bool(body.get("m_Enabled"), DEFAULT_UI_ENABLED),
                direction: yaml_u32(body.get("m_Direction"), 0).min(3) as u8,
                fill_rect: None,
                handle_rect: None,
            });
            if let Ok(Some(target)) = reference_id(body.get("m_FillRect")) {
                collectors
                    .references
                    .push((index, UiReference::SliderFill, target));
            }
            if let Ok(Some(target)) = reference_id(body.get("m_HandleRect")) {
                collectors
                    .references
                    .push((index, UiReference::SliderHandle, target));
            }
        }
        SCROLL_RECT_SCRIPT_GUID => {
            let index = binding.elements.len();
            binding.elements.push(UiElementComponent::ScrollRect {
                entity,
                content: None,
                viewport: None,
                horizontal: yaml_bool(body.get("m_Horizontal"), true),
                vertical: yaml_bool(body.get("m_Vertical"), true),
                scroll_sensitivity: yaml_f32(
                    body.get("m_ScrollSensitivity"),
                    DEFAULT_SCROLL_SENSITIVITY,
                    |value| value > 0.0,
                ),
                normalized_position: [0.0, 0.0],
                enabled: yaml_bool(body.get("m_Enabled"), DEFAULT_UI_ENABLED),
            });
            if let Ok(Some(target)) = reference_id(body.get("m_Content")) {
                collectors
                    .references
                    .push((index, UiReference::ScrollContent, target));
            }
            if let Ok(Some(target)) = reference_id(body.get("m_Viewport")) {
                collectors
                    .references
                    .push((index, UiReference::ScrollViewport, target));
            }
        }
        INPUT_FIELD_SCRIPT_GUID => {
            let index = binding.elements.len();
            binding.elements.push(UiElementComponent::InputField {
                entity,
                text: String::new(),
                placeholder: String::new(),
                caret_position: 0,
                interactable: yaml_bool(body.get("m_Interactable"), DEFAULT_UI_ENABLED),
                character_limit: usize::try_from(yaml_u32(body.get("m_CharacterLimit"), 0))
                    .unwrap_or(0),
                color: DEFAULT_INPUT_COLOR,
                placeholder_color: DEFAULT_PLACEHOLDER_COLOR,
                background_color: DEFAULT_INPUT_BACKGROUND_COLOR,
                font_size: DEFAULT_INPUT_FONT_SIZE,
                enabled: yaml_bool(body.get("m_Enabled"), DEFAULT_UI_ENABLED),
            });
            if let Ok(Some(target)) = reference_id(body.get("m_Text")) {
                collectors
                    .references
                    .push((index, UiReference::InputText, target));
            }
            if let Ok(Some(target)) = reference_id(body.get("m_Placeholder")) {
                collectors
                    .references
                    .push((index, UiReference::InputPlaceholder, target));
            }
        }
        CANVAS_GROUP_SCRIPT_GUID => {
            binding.elements.push(UiElementComponent::CanvasGroup {
                entity,
                alpha: yaml_f32(body.get("m_Alpha"), DEFAULT_UI_ALPHA, |value| {
                    (0.0..=1.0).contains(&value)
                }),
                interactable: yaml_bool(body.get("m_Interactable"), DEFAULT_UI_ENABLED),
                blocks_raycasts: yaml_bool(body.get("m_BlocksRaycasts"), DEFAULT_UI_ENABLED),
                ignore_parent_groups: yaml_bool(body.get("m_IgnoreParentGroups"), false),
                enabled: yaml_bool(body.get("m_Enabled"), DEFAULT_UI_ENABLED),
            });
        }
        CANVAS_SCALER_SCRIPT_GUID => {
            if let Some(canvas) = binding.canvases.iter_mut().find(|c| c.entity == entity) {
                canvas.scaler = Some(CanvasScalerComponent {
                    ui_scale_mode: canvas_scale_mode(body.get("m_UiScaleMode")),
                    reference_resolution: vector2_or(
                        body.get("m_ReferenceResolution"),
                        DEFAULT_REFERENCE_RESOLUTION,
                    ),
                    screen_match_mode: canvas_match_mode(body.get("m_ScreenMatchMode")),
                    match_width_or_height: yaml_f32(
                        body.get("m_MatchWidthOrHeight"),
                        DEFAULT_MATCH_WIDTH_OR_HEIGHT,
                        |v| (0.0..=1.0).contains(&v),
                    ),
                });
            }
        }
        HORIZONTAL_LAYOUT_GROUP_SCRIPT_GUID => binding.layout_groups.push(parse_layout_group(
            entity,
            LayoutGroupAxis::Horizontal,
            body,
        )),
        VERTICAL_LAYOUT_GROUP_SCRIPT_GUID => {
            binding
                .layout_groups
                .push(parse_layout_group(entity, LayoutGroupAxis::Vertical, body));
        }
        CONTENT_SIZE_FITTER_SCRIPT_GUID => binding
            .content_size_fitters
            .push(parse_content_size_fitter(entity, body)),
        _ => collect_unmatched_ui_component(entity, body, binding),
    }
}

fn collect_unmatched_ui_component(entity: EntityId, body: &Node, binding: &mut UiBinding) {
    if let Some(dropdown) = parse_dropdown(entity, body) {
        binding.dropdowns.push(dropdown);
    }
    if let Some(grid) = parse_grid_layout_group(entity, body) {
        binding.grid_layout_groups.push(grid);
    }
    if let Some(fitter) = parse_aspect_ratio_fitter(entity, body) {
        binding.aspect_ratio_fitters.push(fitter);
    }
}

fn parse_layout_group(
    entity: EntityId,
    axis: LayoutGroupAxis,
    body: &Node,
) -> UiLayoutGroupComponent {
    let padding = body
        .get("m_Padding")
        .map_or_else(UiPadding::default, |n| UiPadding {
            left: yaml_i32(n.get("m_Left"), 0),
            right: yaml_i32(n.get("m_Right"), 0),
            top: yaml_i32(n.get("m_Top"), 0),
            bottom: yaml_i32(n.get("m_Bottom"), 0),
        });
    UiLayoutGroupComponent {
        entity,
        axis,
        padding,
        spacing: yaml_f32(body.get("m_Spacing"), 0.0, f32::is_finite),
        child_alignment: yaml_u32(body.get("m_ChildAlignment"), 0).min(8),
        child_control_width: yaml_bool(body.get("m_ChildControlWidth"), true),
        child_control_height: yaml_bool(body.get("m_ChildControlHeight"), true),
        child_force_expand_width: yaml_bool(body.get("m_ChildForceExpandWidth"), true),
        child_force_expand_height: yaml_bool(body.get("m_ChildForceExpandHeight"), true),
        enabled: yaml_bool(body.get("m_Enabled"), DEFAULT_UI_ENABLED),
    }
}

fn parse_content_size_fitter(entity: EntityId, body: &Node) -> UiContentSizeFitterComponent {
    UiContentSizeFitterComponent {
        entity,
        horizontal_fit: ContentSizeFitMode::from_u32(yaml_u32(body.get("m_HorizontalFit"), 0))
            .unwrap_or(ContentSizeFitMode::Unconstrained),
        vertical_fit: ContentSizeFitMode::from_u32(yaml_u32(body.get("m_VerticalFit"), 0))
            .unwrap_or(ContentSizeFitMode::Unconstrained),
        enabled: yaml_bool(body.get("m_Enabled"), DEFAULT_UI_ENABLED),
    }
}

fn parse_dropdown(entity: EntityId, body: &Node) -> Option<UiDropdownComponent> {
    let options_node = body.get("m_Options")?;
    let options = options_node
        .as_sequence()
        .map(|sequence| {
            sequence
                .iter()
                .map(|option| {
                    option
                        .get("m_Text")
                        .and_then(Node::as_str)
                        .unwrap_or_default()
                        .to_string()
                })
                .collect()
        })
        .unwrap_or_default();
    Some(UiDropdownComponent {
        entity,
        options,
        selected_index: yaml_i32(body.get("m_SelectedIndex"), 0),
    })
}

fn parse_grid_layout_group(entity: EntityId, body: &Node) -> Option<UiGridLayoutGroupComponent> {
    let cell_size = body.get("m_CellSize")?;
    Some(UiGridLayoutGroupComponent {
        entity,
        cell_size: vector2_or(Some(cell_size), [0.0, 0.0]),
        spacing: vector2_or(body.get("m_Spacing"), [0.0, 0.0]),
        constraint: GridLayoutConstraint::from_u32(yaml_u32(body.get("m_Constraint"), 0)),
        constraint_count: yaml_i32(body.get("m_ConstraintCount"), 0),
        enabled: yaml_bool(body.get("m_Enabled"), DEFAULT_UI_ENABLED),
    })
}

fn parse_aspect_ratio_fitter(
    entity: EntityId,
    body: &Node,
) -> Option<UiAspectRatioFitterComponent> {
    let aspect_ratio = body.get("m_AspectRatio")?;
    Some(UiAspectRatioFitterComponent {
        entity,
        aspect_ratio: yaml_f32(Some(aspect_ratio), 1.0, |value| {
            value.is_finite() && value > 0.0
        }),
        mode: AspectRatioMode::from_u32(yaml_u32(body.get("m_AspectMode"), 0)),
        enabled: yaml_bool(body.get("m_Enabled"), DEFAULT_UI_ENABLED),
    })
}

fn canvas_render_mode(node: Option<&Node>) -> CanvasRenderMode {
    match node.and_then(Node::as_i64).unwrap_or(0) {
        1 => CanvasRenderMode::ScreenSpaceCamera,
        2 => CanvasRenderMode::WorldSpace,
        _ => CanvasRenderMode::ScreenSpaceOverlay,
    }
}

fn canvas_scale_mode(node: Option<&Node>) -> CanvasScaleMode {
    match node.and_then(Node::as_i64).unwrap_or(0) {
        1 => CanvasScaleMode::ScaleWithScreenSize,
        2 => CanvasScaleMode::ConstantPhysicalSize,
        _ => CanvasScaleMode::ConstantPixelSize,
    }
}

fn canvas_match_mode(node: Option<&Node>) -> CanvasMatchMode {
    match node.and_then(Node::as_i64).unwrap_or(0) {
        1 => CanvasMatchMode::Shrink,
        2 => CanvasMatchMode::Expand,
        _ => CanvasMatchMode::MatchWidthOrHeight,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::assemble_scene_bundle;
    use crate::unity_yaml;
    use std::error::Error;

    const UI_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: HudCanvas, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_AnchoredPosition: {x: 0, y: 0}, m_SizeDelta: {x: 0, y: 0}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!223 &3
Canvas: {m_GameObject: {fileID: 1}, m_Enabled: 1, m_RenderMode: 0, m_SortingOrder: 7}
--- !u!114 &4
MonoBehaviour: {m_GameObject: {fileID: 1}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 0cd44c1031e13a943bb63640046fad76, type: 3}, m_UiScaleMode: 1, m_ReferenceResolution: {x: 800, y: 600}, m_ScreenMatchMode: 0, m_MatchWidthOrHeight: 0.5}
--- !u!1 &5
GameObject: {m_Name: HealthBar, m_Layer: 5}
--- !u!224 &6
RectTransform: {m_GameObject: {fileID: 5}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0.5, y: 0.5}, m_AnchorMax: {x: 0.5, y: 0.5}, m_AnchoredPosition: {x: -120, y: 30}, m_SizeDelta: {x: 200, y: 40}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &7
MonoBehaviour: {m_GameObject: {fileID: 5}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 0.5, b: 0.25, a: 0.75}, m_Sprite: {fileID: 21300000, guid: 22222222222222222222222222222222, type: 3}, m_UnknownFutureField: 12}
--- !u!1 &8
GameObject: {m_Name: ScoreLabel, m_Layer: 5}
--- !u!224 &9
RectTransform: {m_GameObject: {fileID: 8}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 1}, m_AnchorMax: {x: 0, y: 1}, m_AnchoredPosition: {x: 16, y: -12}, m_SizeDelta: {x: 320, y: 28}, m_Pivot: {x: 0, y: 1}}
--- !u!114 &10
MonoBehaviour: {m_GameObject: {fileID: 8}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: \"Score 0\", m_FontSize: 18, m_Color: {r: 1, g: 1, b: 1, a: 1}}
";

    #[test]
    fn ui_scene_exposes_the_full_control_set() -> Result<(), Box<dyn Error>> {
        let stream = unity_yaml::parse(CONTROL_SCENE)?;
        let assembled = assemble_scene_bundle(&stream)?;
        let elements = &assembled.ui.elements;
        let image = |color: [f32; 4]| {
            elements
                .iter()
                .find_map(|element| match element {
                    UiElementComponent::Image(image) if image.color == color => Some(image.entity),
                    _ => None,
                })
                .ok_or("the scene has no image with the expected color")
        };
        let toggle = elements
            .iter()
            .find(|element| matches!(*element, UiElementComponent::Toggle { .. }))
            .ok_or("the scene has no toggle")?;
        assert!(matches!(
            toggle,
            UiElementComponent::Toggle {
                is_on: true,
                interactable: true,
                enabled: true,
                ..
            }
        ));
        let UiElementComponent::Toggle { graphic, group, .. } = toggle else {
            return Err("the toggle lost its shape".into());
        };
        assert_eq!(*graphic, Some(image([0.0, 1.0, 0.0, 1.0])?));
        assert_eq!(*group, None);
        let slider = elements
            .iter()
            .find(|element| matches!(*element, UiElementComponent::Slider { .. }))
            .ok_or("the scene has no slider")?;
        assert!(matches!(
            slider,
            UiElementComponent::Slider {
                value,
                min_value,
                max_value,
                whole_numbers: false,
                interactable: true,
                enabled: true,
                direction: 0,
                ..
            } if *value == 0.25 && *min_value == 0.0 && *max_value == 1.0
        ));
        let UiElementComponent::Slider {
            fill_rect,
            handle_rect,
            ..
        } = slider
        else {
            return Err("the slider lost its shape".into());
        };
        assert_eq!(*fill_rect, Some(image([0.0, 0.0, 1.0, 1.0])?));
        assert_eq!(*handle_rect, Some(image([1.0, 1.0, 0.0, 1.0])?));
        let scroll = elements
            .iter()
            .find(|element| matches!(*element, UiElementComponent::ScrollRect { .. }))
            .ok_or("the scene has no scroll rect")?;
        assert!(matches!(
            scroll,
            UiElementComponent::ScrollRect {
                horizontal: true,
                vertical: false,
                scroll_sensitivity,
                enabled: true,
                ..
            } if *scroll_sensitivity == 20.0
        ));
        let UiElementComponent::ScrollRect {
            content, viewport, ..
        } = scroll
        else {
            return Err("the scroll rect lost its shape".into());
        };
        assert!(content.is_some() && viewport.is_some());
        let field = elements
            .iter()
            .find(|element| matches!(*element, UiElementComponent::InputField { .. }))
            .ok_or("the scene has no input field")?;
        assert!(matches!(
            field,
            UiElementComponent::InputField {
                text,
                placeholder,
                interactable: true,
                character_limit: 12,
                enabled: true,
                ..
            } if text == "Ada" && placeholder == "Name"
        ));
        let group = elements
            .iter()
            .find(|element| matches!(*element, UiElementComponent::CanvasGroup { .. }))
            .ok_or("the scene has no canvas group")?;
        assert!(matches!(
            group,
            UiElementComponent::CanvasGroup {
                alpha,
                interactable: true,
                blocks_raycasts: true,
                ignore_parent_groups: false,
                enabled: true,
                ..
            } if *alpha == 0.5
        ));
        Ok(())
    }

    const CONTROL_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Hud, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_SizeDelta: {x: 0, y: 0}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!223 &3
Canvas: {m_GameObject: {fileID: 1}, m_RenderMode: 0, m_SortingOrder: 0}
--- !u!1 &4
GameObject: {m_Name: SoundToggle, m_Layer: 5}
--- !u!224 &5
RectTransform: {m_GameObject: {fileID: 4}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -20}, m_SizeDelta: {x: 40, y: 40}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &6
GameObject: {m_Name: CheckMark, m_Layer: 5}
--- !u!224 &7
RectTransform: {m_GameObject: {fileID: 6}, m_Father: {fileID: 5}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 20, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &8
MonoBehaviour: {m_GameObject: {fileID: 6}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 0, g: 1, b: 0, a: 1}}
--- !u!114 &9
MonoBehaviour: {m_GameObject: {fileID: 4}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 9085046f02f69544eb97fd06b6048fe2, type: 3}, m_IsOn: 1, m_Interactable: 1, m_Graphic: {fileID: 8}}
--- !u!1 &10
GameObject: {m_Name: VolumeSlider, m_Layer: 5}
--- !u!224 &11
RectTransform: {m_GameObject: {fileID: 10}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -80}, m_SizeDelta: {x: 200, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &12
GameObject: {m_Name: Fill, m_Layer: 5}
--- !u!224 &13
RectTransform: {m_GameObject: {fileID: 12}, m_Father: {fileID: 11}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 200, y: 0}, m_Pivot: {x: 0, y: 0.5}}
--- !u!114 &14
MonoBehaviour: {m_GameObject: {fileID: 12}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 0, g: 0, b: 1, a: 1}}
--- !u!1 &15
GameObject: {m_Name: Handle, m_Layer: 5}
--- !u!224 &16
RectTransform: {m_GameObject: {fileID: 15}, m_Father: {fileID: 11}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 20, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &17
MonoBehaviour: {m_GameObject: {fileID: 15}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 1, b: 0, a: 1}}
--- !u!114 &18
MonoBehaviour: {m_GameObject: {fileID: 10}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 67db9e8f0e2ae9c40bc1e2b64352a6b4, type: 3}, m_Value: 0.25, m_MinValue: 0, m_MaxValue: 1, m_WholeNumbers: 0, m_Interactable: 1, m_Direction: 0, m_FillRect: {fileID: 13}, m_HandleRect: {fileID: 16}}
--- !u!1 &19
GameObject: {m_Name: LogView, m_Layer: 5}
--- !u!224 &20
RectTransform: {m_GameObject: {fileID: 19}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -120}, m_SizeDelta: {x: 300, y: 120}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &21
GameObject: {m_Name: Viewport, m_Layer: 5}
--- !u!224 &22
RectTransform: {m_GameObject: {fileID: 21}, m_Father: {fileID: 20}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 300, y: 120}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &23
GameObject: {m_Name: Content, m_Layer: 5}
--- !u!224 &24
RectTransform: {m_GameObject: {fileID: 23}, m_Father: {fileID: 22}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 300, y: 400}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &25
MonoBehaviour: {m_GameObject: {fileID: 19}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 1aa08ab6e0800fa44ae55d278d1423e3, type: 3}, m_Content: {fileID: 24}, m_Viewport: {fileID: 22}, m_Horizontal: 1, m_Vertical: 0, m_ScrollSensitivity: 20}
--- !u!1 &26
GameObject: {m_Name: NameField, m_Layer: 5}
--- !u!224 &27
RectTransform: {m_GameObject: {fileID: 26}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -260}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &28
GameObject: {m_Name: FieldText, m_Layer: 5}
--- !u!224 &29
RectTransform: {m_GameObject: {fileID: 28}, m_Father: {fileID: 27}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &30
MonoBehaviour: {m_GameObject: {fileID: 28}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: \"Ada\", m_FontSize: 16, m_Color: {r: 1, g: 1, b: 1, a: 1}}
--- !u!1 &31
GameObject: {m_Name: Placeholder, m_Layer: 5}
--- !u!224 &32
RectTransform: {m_GameObject: {fileID: 31}, m_Father: {fileID: 27}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &33
MonoBehaviour: {m_GameObject: {fileID: 31}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: \"Name\", m_FontSize: 16, m_Color: {r: 0.6, g: 0.6, b: 0.6, a: 0.85}}
--- !u!114 &34
MonoBehaviour: {m_GameObject: {fileID: 26}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 2da0c512f12947e489f739169773d7ca, type: 3}, m_Text: {fileID: 30}, m_Placeholder: {fileID: 33}, m_CharacterLimit: 12, m_Interactable: 1}
--- !u!1 &35
GameObject: {m_Name: Dimmed, m_Layer: 5}
--- !u!224 &36
RectTransform: {m_GameObject: {fileID: 35}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 100, y: 40}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &37
GameObject: {m_Name: DimmedImage, m_Layer: 5}
--- !u!224 &38
RectTransform: {m_GameObject: {fileID: 37}, m_Father: {fileID: 36}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_SizeDelta: {x: 0, y: 0}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &39
MonoBehaviour: {m_GameObject: {fileID: 37}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 0, b: 1, a: 1}}
--- !u!114 &40
MonoBehaviour: {m_GameObject: {fileID: 35}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 0dc44c1031e13a943bb63640046fad76, type: 3}, m_Alpha: 0.5, m_Interactable: 1, m_BlocksRaycasts: 1, m_IgnoreParentGroups: 0}
";

    const BUTTON_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: PlayButton, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_AnchorMin: {x: 0.5, y: 0.5}, m_AnchorMax: {x: 0.5, y: 0.5}, m_AnchoredPosition: {x: 0, y: 0}, m_SizeDelta: {x: 160, y: 40}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &5
GameObject: {m_Name: ButtonFace, m_Layer: 5}
--- !u!224 &6
RectTransform: {m_GameObject: {fileID: 5}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_AnchoredPosition: {x: 0, y: 0}, m_SizeDelta: {x: 0, y: 0}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &7
MonoBehaviour: {m_GameObject: {fileID: 5}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 1, b: 1, a: 1}}
--- !u!114 &8
MonoBehaviour: {m_GameObject: {fileID: 1}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 4e29b1a8efbd4b44bb3f3716e73f07ff, type: 3}, m_TargetGraphic: {fileID: 7}, m_Interactable: 1}
";

    #[test]
    fn ui_scene_exposes_a_button_with_its_target_graphic() -> Result<(), Box<dyn Error>> {
        let stream = unity_yaml::parse(BUTTON_SCENE)?;
        let assembled = assemble_scene_bundle(&stream)?;
        let button = assembled
            .ui
            .elements
            .iter()
            .find_map(|element| match element {
                UiElementComponent::Button(button) => Some(button),
                _ => None,
            })
            .ok_or("the scene has no button")?;
        assert_eq!(button.entity, EntityId::new(0));
        assert_eq!(button.target_graphic, Some(EntityId::new(1)));
        assert!(button.interactable);
        Ok(())
    }

    #[test]
    fn shifting_the_ui_binding_moves_every_object_id() -> Result<(), Box<dyn Error>> {
        let mut binding = UiBinding {
            canvases: vec![CanvasComponent {
                entity: EntityId::new(0),
                render_mode: CanvasRenderMode::ScreenSpaceOverlay,
                sorting_order: 0,
                scaler: None,
            }],
            rect_transforms: vec![RectTransformComponent {
                entity: EntityId::new(1),
                parent: Some(EntityId::new(0)),
                anchor_min: [0.0, 0.0],
                anchor_max: [1.0, 1.0],
                anchored_position: [0.0, 0.0],
                size_delta: [0.0, 0.0],
                pivot: [0.5, 0.5],
            }],
            elements: vec![UiElementComponent::Button(UiButtonComponent {
                entity: EntityId::new(1),
                target_graphic: Some(EntityId::new(2)),
                interactable: true,
            })],
            layout_groups: Vec::new(),
            content_size_fitters: Vec::new(),
            dropdowns: Vec::new(),
            grid_layout_groups: Vec::new(),
            aspect_ratio_fitters: Vec::new(),
        };
        binding.shift_entity_ids(100);
        assert_eq!(binding.canvases[0].entity, EntityId::new(100));
        assert_eq!(binding.rect_transforms[0].entity, EntityId::new(101));
        assert_eq!(binding.rect_transforms[0].parent, Some(EntityId::new(100)));
        let UiElementComponent::Button(button) = &binding.elements[0] else {
            return Err(String::from("the element is not a button").into());
        };
        assert_eq!(button.entity, EntityId::new(101));
        assert_eq!(button.target_graphic, Some(EntityId::new(102)));
        Ok(())
    }

    #[test]
    fn ui_scene_exposes_canvas_rect_transform_image_and_text() -> Result<(), Box<dyn Error>> {
        let assembled = assemble_scene_bundle(&unity_yaml::parse(UI_SCENE)?)?;
        let canvas = &assembled.ui.canvases[0];
        assert_eq!((canvas.entity, canvas.sorting_order), (EntityId::new(0), 7));
        assert_eq!(canvas.render_mode, CanvasRenderMode::ScreenSpaceOverlay);
        let scaler = canvas.scaler.as_ref().ok_or("the canvas has no scaler")?;
        assert_eq!(scaler.ui_scale_mode, CanvasScaleMode::ScaleWithScreenSize);
        assert_eq!(scaler.reference_resolution, [800.0, 600.0]);
        assert_eq!(scaler.match_width_or_height, 0.5);
        assert_eq!(assembled.ui.rect_transforms.len(), 3);
        let bar = &assembled.ui.rect_transforms[1];
        assert_eq!(
            (bar.entity, bar.parent),
            (EntityId::new(1), Some(EntityId::new(0)))
        );
        assert_eq!((bar.anchor_min, bar.anchor_max), ([0.5, 0.5], [0.5, 0.5]));
        assert_eq!(bar.anchored_position, [-120.0, 30.0]);
        assert_eq!((bar.size_delta, bar.pivot), ([200.0, 40.0], [0.5, 0.5]));
        let UiElementComponent::Image(img) = &assembled.ui.elements[0] else {
            return Err("the first element is not an image".into());
        };
        assert_eq!((img.entity, img.enabled), (EntityId::new(1), true));
        assert_eq!(img.color, [1.0, 0.5, 0.25, 0.75]);
        assert_eq!(
            img.sprite_guid.as_deref(),
            Some("22222222222222222222222222222222")
        );
        let UiElementComponent::Text(txt) = &assembled.ui.elements[1] else {
            return Err("the second element is not a text".into());
        };
        assert_eq!(
            (txt.entity, txt.text.as_str(), txt.font_size),
            (EntityId::new(2), "Score 0", 18.0)
        );
        assert_eq!((txt.color, txt.enabled), ([1.0, 1.0, 1.0, 1.0], true));
        Ok(())
    }

    const LAYOUT_GROUP_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: MenuPanel, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_SizeDelta: {x: 300, y: 200}}
--- !u!114 &3
MonoBehaviour: {m_GameObject: {fileID: 1}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 59f8146938fff824cb5fd77236b75775, type: 3}, m_Padding: {m_Left: 10, m_Right: 12, m_Top: 8, m_Bottom: 16}, m_ChildAlignment: 4, m_Spacing: 6, m_ChildForceExpandWidth: 1, m_ChildForceExpandHeight: 0, m_ChildControlWidth: 1, m_ChildControlHeight: 0}
--- !u!114 &4
MonoBehaviour: {m_GameObject: {fileID: 1}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 3245ec927659c4140ac4f8d17403cc18, type: 3}, m_HorizontalFit: 1, m_VerticalFit: 2}
--- !u!1 &5
GameObject: {m_Name: ToolbarRow, m_Layer: 5}
--- !u!224 &6
RectTransform: {m_GameObject: {fileID: 5}, m_Father: {fileID: 2}, m_SizeDelta: {x: 0, y: 40}}
--- !u!114 &7
MonoBehaviour: {m_GameObject: {fileID: 5}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 306cc8c2b49d7114eaa3623786fc2126, type: 3}, m_Padding: {m_Left: 4, m_Right: 4, m_Top: 2, m_Bottom: 2}, m_ChildAlignment: 3, m_Spacing: 8, m_ChildForceExpandWidth: 0, m_ChildForceExpandHeight: 1, m_ChildControlWidth: 1, m_ChildControlHeight: 1}
";

    #[test]
    fn ui_scene_exposes_layout_groups_and_content_size_fitter() -> Result<(), Box<dyn Error>> {
        let assembled = assemble_scene_bundle(&unity_yaml::parse(LAYOUT_GROUP_SCENE)?)?;
        assert_eq!(assembled.ui.layout_groups.len(), 2);
        let v = &assembled.ui.layout_groups[0];
        assert_eq!(v.entity, EntityId::new(0));
        assert_eq!(v.axis, LayoutGroupAxis::Vertical);
        assert_eq!((v.padding.left, v.padding.right), (10, 12));
        assert_eq!((v.padding.top, v.padding.bottom), (8, 16));
        assert_eq!((v.child_alignment, v.spacing, v.enabled), (4, 6.0, true));
        assert!(v.child_control_width && !v.child_control_height);
        assert!(v.child_force_expand_width && !v.child_force_expand_height);
        let h = &assembled.ui.layout_groups[1];
        assert_eq!(h.entity, EntityId::new(1));
        assert_eq!(h.axis, LayoutGroupAxis::Horizontal);
        assert_eq!((h.padding.left, h.padding.right), (4, 4));
        assert_eq!((h.padding.top, h.padding.bottom), (2, 2));
        assert_eq!((h.child_alignment, h.spacing), (3, 8.0));
        assert!(h.child_control_width && h.child_control_height);
        assert!(!h.child_force_expand_width && h.child_force_expand_height);
        let f = &assembled.ui.content_size_fitters[0];
        assert_eq!((f.entity, f.enabled), (EntityId::new(0), true));
        assert_eq!(f.horizontal_fit, ContentSizeFitMode::MinSize);
        assert_eq!(f.vertical_fit, ContentSizeFitMode::PreferredSize);
        Ok(())
    }

    const NEW_COMPONENT_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Menu, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_SizeDelta: {x: 300, y: 200}}
--- !u!114 &3
MonoBehaviour:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Options:
  - m_Text: One
    m_Images: []
  - m_Text: Two
    m_Images: []
  m_SelectedIndex: 1
--- !u!114 &4
MonoBehaviour:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, type: 3}
  m_CellSize: {x: 100, y: 50}
  m_Spacing: {x: 8, y: 4}
  m_Constraint: 1
  m_ConstraintCount: 3
--- !u!114 &5
MonoBehaviour:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: cccccccccccccccccccccccccccccccc, type: 3}
  m_AspectMode: 1
  m_AspectRatio: 1.5
";

    #[test]
    fn ui_scene_exposes_dropdowns_grid_groups_and_aspect_fitters() -> Result<(), Box<dyn Error>> {
        let assembled = assemble_scene_bundle(&unity_yaml::parse(NEW_COMPONENT_SCENE)?)?;
        let dropdown = assembled
            .ui
            .dropdowns
            .first()
            .ok_or("the scene has no dropdown")?;
        assert_eq!(dropdown.entity, EntityId::new(0));
        assert_eq!(dropdown.options, vec!["One", "Two"]);
        assert_eq!(dropdown.selected_index, 1);
        let grid = assembled
            .ui
            .grid_layout_groups
            .first()
            .ok_or("the scene has no grid layout group")?;
        assert_eq!(grid.entity, EntityId::new(0));
        assert_eq!(grid.cell_size, [100.0, 50.0]);
        assert_eq!(grid.spacing, [8.0, 4.0]);
        assert_eq!(grid.constraint, GridLayoutConstraint::FixedColumns);
        assert_eq!(grid.constraint_count, 3);
        assert!(grid.enabled);
        let fitter = assembled
            .ui
            .aspect_ratio_fitters
            .first()
            .ok_or("the scene has no aspect ratio fitter")?;
        assert_eq!(fitter.entity, EntityId::new(0));
        assert_eq!(fitter.aspect_ratio, 1.5);
        assert_eq!(fitter.mode, AspectRatioMode::WidthControlsHeight);
        Ok(())
    }

    #[test]
    fn aspect_ratio_modes_use_unity_numbering() {
        assert_eq!(AspectRatioMode::from_u32(0), AspectRatioMode::None);
        assert_eq!(
            AspectRatioMode::from_u32(1),
            AspectRatioMode::WidthControlsHeight
        );
        assert_eq!(
            AspectRatioMode::from_u32(2),
            AspectRatioMode::HeightControlsWidth
        );
        assert_eq!(AspectRatioMode::from_u32(3), AspectRatioMode::FitInParent);
        assert_eq!(
            AspectRatioMode::from_u32(4),
            AspectRatioMode::EnvelopeParent
        );
        assert_eq!(AspectRatioMode::None.as_u8(), 0);
        assert_eq!(AspectRatioMode::WidthControlsHeight.as_u8(), 1);
        assert_eq!(AspectRatioMode::HeightControlsWidth.as_u8(), 2);
        assert_eq!(AspectRatioMode::FitInParent.as_u8(), 3);
        assert_eq!(AspectRatioMode::EnvelopeParent.as_u8(), 4);
    }

    #[test]
    fn a_legacy_ui_scene_decodes_without_the_new_components() -> Result<(), Box<dyn Error>> {
        let assembled = assemble_scene_bundle(&unity_yaml::parse(UI_SCENE)?)?;
        assert!(assembled.ui.dropdowns.is_empty());
        assert!(assembled.ui.grid_layout_groups.is_empty());
        assert!(assembled.ui.aspect_ratio_fitters.is_empty());
        Ok(())
    }
}
