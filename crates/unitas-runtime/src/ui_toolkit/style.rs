#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementKind {
    VisualElement,
    Label,
    Button,
    ScrollView,
}

impl ElementKind {
    pub fn type_name(self) -> &'static str {
        match self {
            Self::VisualElement => "VisualElement",
            Self::Label => "Label",
            Self::Button => "Button",
            Self::ScrollView => "ScrollView",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayStyle {
    #[default]
    Flex,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexDirection {
    Row,
    #[default]
    Column,
    RowReverse,
    ColumnReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Justify {
    #[default]
    FlexStart,
    Center,
    FlexEnd,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Stretch,
    FlexStart,
    Center,
    FlexEnd,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StyleBlock {
    pub display: Option<DisplayStyle>,
    pub flex_direction: Option<FlexDirection>,
    pub justify_content: Option<Justify>,
    pub align_items: Option<Align>,
    pub flex_grow: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub margin: [Option<f32>; 4],
    pub padding: [Option<f32>; 4],
    pub background_color: Option<[f32; 4]>,
    pub color: Option<[f32; 4]>,
    pub font_size: Option<f32>,
    pub border_width: Option<f32>,
    pub border_color: Option<[f32; 4]>,
    pub overflow_hidden: Option<bool>,
    pub opacity: Option<f32>,
}

impl StyleBlock {
    pub fn merge(&mut self, other: &Self) {
        if other.display.is_some() {
            self.display = other.display;
        }
        if other.flex_direction.is_some() {
            self.flex_direction = other.flex_direction;
        }
        if other.justify_content.is_some() {
            self.justify_content = other.justify_content;
        }
        if other.align_items.is_some() {
            self.align_items = other.align_items;
        }
        if other.flex_grow.is_some() {
            self.flex_grow = other.flex_grow;
        }
        if other.width.is_some() {
            self.width = other.width;
        }
        if other.height.is_some() {
            self.height = other.height;
        }
        if other.background_color.is_some() {
            self.background_color = other.background_color;
        }
        if other.color.is_some() {
            self.color = other.color;
        }
        if other.font_size.is_some() {
            self.font_size = other.font_size;
        }
        if other.border_width.is_some() {
            self.border_width = other.border_width;
        }
        if other.border_color.is_some() {
            self.border_color = other.border_color;
        }
        if other.overflow_hidden.is_some() {
            self.overflow_hidden = other.overflow_hidden;
        }
        if other.opacity.is_some() {
            self.opacity = other.opacity;
        }
        self.margin = merge_sides(self.margin, other.margin);
        self.padding = merge_sides(self.padding, other.padding);
    }
}

fn merge_sides(base: [Option<f32>; 4], other: [Option<f32>; 4]) -> [Option<f32>; 4] {
    let mut merged = base;
    for (slot, value) in merged.iter_mut().zip(other.iter()) {
        if let Some(value) = *value {
            *slot = Some(value);
        }
    }
    merged
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleSelector {
    Type(String),
    Class(String),
    Name(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct StyleRule {
    pub selector: StyleSelector,
    pub specificity: u16,
    pub declarations: StyleBlock,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StyleSheet {
    pub rules: Vec<StyleRule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleProperty {
    Width,
    Height,
    FlexGrow,
    FontSize,
    BorderWidth,
    Opacity,
    BackgroundColor,
    Color,
    BorderColor,
}

pub struct CascadeInput<'a> {
    pub kind: ElementKind,
    pub name: &'a str,
    pub classes: &'a [String],
    pub inline: &'a StyleBlock,
    pub rules: &'a [StyleRule],
}

pub fn resolve_style(input: &CascadeInput<'_>) -> StyleBlock {
    let mut matched: Vec<(u8, u16, usize, usize)> = Vec::new();
    for (index, rule) in input.rules.iter().enumerate() {
        let (rank, class_order) = match &rule.selector {
            StyleSelector::Type(name) => {
                if name != input.kind.type_name() {
                    continue;
                }
                (0u8, 0usize)
            }
            StyleSelector::Class(name) => {
                let Some(position) = input.classes.iter().position(|class| class == name) else {
                    continue;
                };
                (1u8, position)
            }
            StyleSelector::Name(name) => {
                if name != input.name {
                    continue;
                }
                (2u8, 0usize)
            }
        };
        matched.push((rank, rule.specificity, class_order, index));
    }
    matched.sort_unstable();
    let mut resolved = StyleBlock::default();
    for (_, _, _, index) in matched {
        if let Some(rule) = input.rules.get(index) {
            resolved.merge(&rule.declarations);
        }
    }
    resolved.merge(input.inline);
    resolved
}
