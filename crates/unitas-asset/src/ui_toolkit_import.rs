use std::fmt;

const VISUAL_TREE_MAGIC: [u8; 8] = *b"UITKVT01";
const STYLE_SHEET_MAGIC: [u8; 8] = *b"UITKSS01";
const COOKED_VERSION: u32 = 1;
const MAX_ELEMENT_DEPTH: usize = 64;

const DISPLAY_VALUES: &[(&str, DisplayStyle)] =
    &[("flex", DisplayStyle::Flex), ("none", DisplayStyle::None)];

const FLEX_DIRECTION_VALUES: &[(&str, FlexDirection)] = &[
    ("row", FlexDirection::Row),
    ("column", FlexDirection::Column),
    ("row-reverse", FlexDirection::RowReverse),
    ("column-reverse", FlexDirection::ColumnReverse),
];

const JUSTIFY_VALUES: &[(&str, Justify)] = &[
    ("flex-start", Justify::FlexStart),
    ("center", Justify::Center),
    ("flex-end", Justify::FlexEnd),
    ("space-between", Justify::SpaceBetween),
    ("space-around", Justify::SpaceAround),
    ("space-evenly", Justify::SpaceEvenly),
];

const ALIGN_VALUES: &[(&str, Align)] = &[
    ("flex-start", Align::FlexStart),
    ("center", Align::Center),
    ("flex-end", Align::FlexEnd),
    ("stretch", Align::Stretch),
];

const OVERFLOW_VALUES: &[(&str, bool)] = &[("hidden", true), ("visible", false)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualElementKind {
    VisualElement,
    Label,
    Button,
    ScrollView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayStyle {
    Flex,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexDirection {
    Row,
    Column,
    RowReverse,
    ColumnReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Justify {
    FlexStart,
    Center,
    FlexEnd,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    FlexStart,
    Center,
    FlexEnd,
    Stretch,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CookedStyleBlock {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CookedStyleSelector {
    Type(String),
    Class(String),
    Name(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct CookedStyleRule {
    pub selector: CookedStyleSelector,
    pub specificity: u16,
    pub declarations: CookedStyleBlock,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CookedStyleSheet {
    pub rules: Vec<CookedStyleRule>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CookedVisualNode {
    pub id: u32,
    pub parent: Option<u32>,
    pub kind: VisualElementKind,
    pub name: String,
    pub classes: Vec<String>,
    pub text: Option<String>,
    pub inline_style: CookedStyleBlock,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CookedVisualTreeAsset {
    pub nodes: Vec<CookedVisualNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CookError {
    MalformedXml { line: usize, message: String },
    MalformedStyleSheet { line: usize, message: String },
    UnknownElement { name: String },
    MalformedCooked { message: String },
}

impl fmt::Display for CookError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedXml { line, message } => {
                write!(formatter, "line {line}: malformed uxml: {message}")
            }
            Self::MalformedStyleSheet { line, message } => {
                write!(formatter, "line {line}: malformed uss: {message}")
            }
            Self::UnknownElement { name } => {
                write!(formatter, "unknown element {name}")
            }
            Self::MalformedCooked { message } => {
                write!(formatter, "malformed cooked asset: {message}")
            }
        }
    }
}

impl std::error::Error for CookError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StyleContext {
    Xml,
    StyleSheet,
}

fn style_error(context: StyleContext, line: usize, message: String) -> CookError {
    match context {
        StyleContext::Xml => CookError::MalformedXml { line, message },
        StyleContext::StyleSheet => CookError::MalformedStyleSheet { line, message },
    }
}

fn style_value<T>(
    result: Result<T, String>,
    context: StyleContext,
    line: usize,
) -> Result<T, CookError> {
    match result {
        Ok(value) => Ok(value),
        Err(message) => Err(style_error(context, line, message)),
    }
}

fn malformed_cooked(message: &str) -> CookError {
    CookError::MalformedCooked {
        message: message.to_owned(),
    }
}

fn local_name(name: &str) -> String {
    match name.rsplit_once(':') {
        Some((_, local)) => local.to_owned(),
        None => name.to_owned(),
    }
}

struct RawElement {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<RawElement>,
    text: String,
    line: usize,
}

struct XmlParser<'a> {
    source: &'a str,
    pos: usize,
}

impl<'a> XmlParser<'a> {
    fn new(source: &'a str) -> Self {
        Self { source, pos: 0 }
    }

    fn slice(&self, start: usize, end: usize) -> &'a str {
        let source: &'a str = self.source;
        &source[start..end]
    }

    fn rest(&self) -> &'a str {
        self.slice(self.pos, self.source.len())
    }

    fn line_at(&self, pos: usize) -> usize {
        1 + self.slice(0, pos).matches('\n').count()
    }

    fn error(&self, message: &str) -> CookError {
        CookError::MalformedXml {
            line: self.line_at(self.pos),
            message: message.to_owned(),
        }
    }

    fn skip_whitespace(&mut self) {
        let bytes = self.source.as_bytes();
        while self.pos < bytes.len() && bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn skip_ignorable(&mut self) -> Result<(), CookError> {
        loop {
            self.skip_whitespace();
            let rest = self.rest();
            if rest.starts_with("<?") {
                match rest.find("?>") {
                    Some(index) => self.pos += index + 2,
                    None => return Err(self.error("processing instruction is not terminated")),
                }
            } else if rest.starts_with("<!--") {
                self.skip_comment()?;
            } else {
                return Ok(());
            }
        }
    }

    fn skip_comment(&mut self) -> Result<(), CookError> {
        match self.rest().find("-->") {
            Some(index) => {
                self.pos += index + 3;
                Ok(())
            }
            None => Err(self.error("comment is not terminated")),
        }
    }

    fn read_name(&mut self) -> String {
        let bytes = self.source.as_bytes();
        let start = self.pos;
        while self.pos < bytes.len() {
            let byte = bytes[self.pos];
            if byte == b'>'
                || byte == b'/'
                || byte == b'='
                || byte == b'<'
                || byte.is_ascii_whitespace()
            {
                break;
            }
            self.pos += 1;
        }
        local_name(self.slice(start, self.pos))
    }

    fn parse_element(&mut self, depth: usize) -> Result<RawElement, CookError> {
        if depth > MAX_ELEMENT_DEPTH {
            return Err(self.error("element nesting is too deep"));
        }
        self.skip_whitespace();
        if !self.rest().starts_with('<') {
            return Err(self.error("expected an element start tag"));
        }
        self.pos += 1;
        let name = self.read_name();
        if name.is_empty() {
            return Err(self.error("element name is empty"));
        }
        let line = self.line_at(self.pos);
        let mut attributes: Vec<(String, String)> = Vec::new();
        loop {
            self.skip_whitespace();
            let rest = self.rest();
            if rest.starts_with("/>") {
                self.pos += 2;
                return Ok(RawElement {
                    name,
                    attributes,
                    children: Vec::new(),
                    text: String::new(),
                    line,
                });
            }
            if rest.starts_with('>') {
                self.pos += 1;
                break;
            }
            if rest.is_empty() {
                return Err(self.error("element start tag is not closed"));
            }
            let attribute_name = self.read_name();
            if attribute_name.is_empty() {
                return Err(self.error("attribute name is empty"));
            }
            self.skip_whitespace();
            if !self.rest().starts_with('=') {
                return Err(self.error("expected '=' after an attribute name"));
            }
            self.pos += 1;
            self.skip_whitespace();
            let quote = match self.rest().chars().next() {
                Some(mark @ ('"' | '\'')) => mark,
                _ => return Err(self.error("attribute value must be quoted")),
            };
            self.pos += quote.len_utf8();
            let start = self.pos;
            let end = match self.slice(start, self.source.len()).find(quote) {
                Some(index) => start + index,
                None => return Err(self.error("attribute value is not terminated")),
            };
            let value = self.slice(start, end).to_owned();
            self.pos = end + quote.len_utf8();
            attributes.push((attribute_name, value));
        }
        let mut children: Vec<RawElement> = Vec::new();
        let mut text = String::new();
        loop {
            let rest = self.rest();
            if rest.starts_with("</") {
                self.pos += 2;
                let closing = self.read_name();
                self.skip_whitespace();
                if !self.rest().starts_with('>') {
                    return Err(self.error("closing tag is malformed"));
                }
                self.pos += 1;
                if closing != name {
                    return Err(self.error("closing tag does not match the element"));
                }
                return Ok(RawElement {
                    name,
                    attributes,
                    children,
                    text,
                    line,
                });
            }
            if rest.starts_with("<!--") {
                self.skip_comment()?;
                continue;
            }
            if rest.starts_with("<?") {
                self.skip_ignorable()?;
                continue;
            }
            if rest.starts_with('<') {
                children.push(self.parse_element(depth + 1)?);
                continue;
            }
            if rest.is_empty() {
                return Err(self.error("element is not closed"));
            }
            let end = match self.slice(self.pos, self.source.len()).find('<') {
                Some(index) => self.pos + index,
                None => return Err(self.error("element is not closed")),
            };
            text.push_str(self.slice(self.pos, end));
            self.pos = end;
        }
    }
}

fn element_kind(name: &str) -> Result<VisualElementKind, CookError> {
    match name {
        "VisualElement" => Ok(VisualElementKind::VisualElement),
        "TextElement" | "Label" => Ok(VisualElementKind::Label),
        "Button" => Ok(VisualElementKind::Button),
        "ScrollView" => Ok(VisualElementKind::ScrollView),
        other => Err(CookError::UnknownElement {
            name: other.to_owned(),
        }),
    }
}

fn attribute_value<'a>(element: &'a RawElement, key: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

fn node_text(element: &RawElement, kind: VisualElementKind) -> Option<String> {
    if let Some(value) = attribute_value(element, "text") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    if matches!(kind, VisualElementKind::Label | VisualElementKind::Button) {
        let trimmed = element.text.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    None
}

fn append_node(
    element: &RawElement,
    parent: Option<u32>,
    nodes: &mut Vec<CookedVisualNode>,
) -> Result<(), CookError> {
    let kind = element_kind(&element.name)?;
    let id = u32::try_from(nodes.len()).unwrap_or(u32::MAX);
    let classes = match attribute_value(element, "class") {
        Some(value) => value.split_whitespace().map(str::to_owned).collect(),
        None => Vec::new(),
    };
    let inline_style = match attribute_value(element, "style") {
        Some(value) => parse_style_block(value, element.line, StyleContext::Xml)?,
        None => CookedStyleBlock::default(),
    };
    nodes.push(CookedVisualNode {
        id,
        parent,
        kind,
        name: attribute_value(element, "name")
            .unwrap_or_default()
            .to_owned(),
        classes,
        text: node_text(element, kind),
        inline_style,
    });
    for child in &element.children {
        append_node(child, Some(id), nodes)?;
    }
    Ok(())
}

pub fn parse_uxml(source: &str) -> Result<CookedVisualTreeAsset, CookError> {
    let mut parser = XmlParser::new(source);
    parser.skip_ignorable()?;
    if parser.rest().is_empty() {
        return Ok(CookedVisualTreeAsset::default());
    }
    let root = parser.parse_element(0)?;
    parser.skip_ignorable()?;
    if !parser.rest().is_empty() {
        return Err(parser.error("unexpected content after the root element"));
    }
    let mut nodes: Vec<CookedVisualNode> = Vec::new();
    if root.name == "UXML" {
        for child in &root.children {
            append_node(child, None, &mut nodes)?;
        }
    } else {
        append_node(&root, None, &mut nodes)?;
    }
    Ok(CookedVisualTreeAsset { nodes })
}

fn strip_comments(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find("/*") {
        output.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("*/") {
            Some(end) => {
                for character in after[..end].chars() {
                    output.push(if character == '\n' { '\n' } else { ' ' });
                }
                rest = &after[end + 2..];
            }
            None => {
                for character in after.chars() {
                    output.push(if character == '\n' { '\n' } else { ' ' });
                }
                rest = "";
            }
        }
    }
    output.push_str(rest);
    output
}

struct UssScanner<'a> {
    source: &'a str,
    pos: usize,
}

impl<'a> UssScanner<'a> {
    fn new(source: &'a str) -> Self {
        Self { source, pos: 0 }
    }

    fn slice(&self, start: usize, end: usize) -> &'a str {
        let source: &'a str = self.source;
        &source[start..end]
    }

    fn rest(&self) -> &'a str {
        self.slice(self.pos, self.source.len())
    }

    fn line_at(&self, pos: usize) -> usize {
        1 + self.slice(0, pos).matches('\n').count()
    }

    fn skip_whitespace(&mut self) {
        let bytes = self.source.as_bytes();
        while self.pos < bytes.len() && bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn read_until(&mut self, delimiter: char, message: &str) -> Result<&'a str, CookError> {
        let start = self.pos;
        match self.rest().find(delimiter) {
            Some(index) => {
                let end = start + index;
                self.pos = end + delimiter.len_utf8();
                Ok(self.slice(start, end))
            }
            None => Err(CookError::MalformedStyleSheet {
                line: self.line_at(start),
                message: message.to_owned(),
            }),
        }
    }
}

fn selector_of(text: &str) -> CookedStyleSelector {
    if let Some(name) = text.strip_prefix('#') {
        CookedStyleSelector::Name(name.to_owned())
    } else if let Some(name) = text.strip_prefix('.') {
        CookedStyleSelector::Class(name.to_owned())
    } else {
        CookedStyleSelector::Type(text.to_owned())
    }
}

fn specificity_of(selector: &CookedStyleSelector) -> u16 {
    match selector {
        CookedStyleSelector::Type(_) => 1,
        CookedStyleSelector::Class(_) => 10,
        CookedStyleSelector::Name(_) => 100,
    }
}

fn parse_selector_list(text: &str, line: usize) -> Result<Vec<CookedStyleSelector>, CookError> {
    let mut selectors: Vec<CookedStyleSelector> = Vec::new();
    for part in text.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            return Err(CookError::MalformedStyleSheet {
                line,
                message: "selector list holds an empty selector".to_owned(),
            });
        }
        selectors.push(selector_of(trimmed));
    }
    Ok(selectors)
}

pub fn parse_uss(source: &str) -> Result<CookedStyleSheet, CookError> {
    let stripped = strip_comments(source);
    let mut scanner = UssScanner::new(&stripped);
    let mut sheet = CookedStyleSheet::default();
    loop {
        scanner.skip_whitespace();
        if scanner.rest().is_empty() {
            break;
        }
        let line = scanner.line_at(scanner.pos);
        let selector_text = scanner.read_until('{', "rule block is not opened")?;
        let selectors = parse_selector_list(selector_text, line)?;
        let block_text = scanner.read_until('}', "rule block is not closed")?;
        let declarations = parse_style_block(block_text, line, StyleContext::StyleSheet)?;
        for selector in selectors {
            let specificity = specificity_of(&selector);
            sheet.rules.push(CookedStyleRule {
                selector,
                specificity,
                declarations: declarations.clone(),
            });
        }
    }
    Ok(sheet)
}

fn parse_style_block(
    text: &str,
    line: usize,
    context: StyleContext,
) -> Result<CookedStyleBlock, CookError> {
    let mut block = CookedStyleBlock::default();
    for declaration in text.split(';') {
        let trimmed = declaration.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (property, value) = match trimmed.split_once(':') {
            Some(pair) => pair,
            None => {
                return Err(style_error(
                    context,
                    line,
                    format!("declaration '{trimmed}' has no ':'"),
                ))
            }
        };
        apply_declaration(&mut block, property.trim(), value.trim(), line, context)?;
    }
    Ok(block)
}

fn apply_declaration(
    block: &mut CookedStyleBlock,
    property: &str,
    value: &str,
    line: usize,
    context: StyleContext,
) -> Result<(), CookError> {
    match property.to_ascii_lowercase().as_str() {
        "display" => {
            block.display = Some(style_value(
                keyword(value, DISPLAY_VALUES, "display"),
                context,
                line,
            )?);
        }
        "flex-direction" => {
            block.flex_direction = Some(style_value(
                keyword(value, FLEX_DIRECTION_VALUES, "flex-direction"),
                context,
                line,
            )?);
        }
        "justify-content" => {
            block.justify_content = Some(style_value(
                keyword(value, JUSTIFY_VALUES, "justify-content"),
                context,
                line,
            )?);
        }
        "align-items" => {
            block.align_items = Some(style_value(
                keyword(value, ALIGN_VALUES, "align-items"),
                context,
                line,
            )?);
        }
        "flex-grow" => {
            block.flex_grow = Some(style_value(number(value, "flex-grow"), context, line)?);
        }
        "width" => {
            block.width = Some(style_value(length(value, "width"), context, line)?);
        }
        "height" => {
            block.height = Some(style_value(length(value, "height"), context, line)?);
        }
        "margin" => {
            block.margin = style_value(box_lengths(value, "margin"), context, line)?;
        }
        "padding" => {
            block.padding = style_value(box_lengths(value, "padding"), context, line)?;
        }
        "background-color" => {
            block.background_color = Some(style_value(
                color(value, "background-color"),
                context,
                line,
            )?);
        }
        "color" => {
            block.color = Some(style_value(color(value, "color"), context, line)?);
        }
        "font-size" => {
            block.font_size = Some(style_value(length(value, "font-size"), context, line)?);
        }
        "border-width" => {
            block.border_width = Some(style_value(length(value, "border-width"), context, line)?);
        }
        "border-color" => {
            block.border_color = Some(style_value(color(value, "border-color"), context, line)?);
        }
        "overflow" => {
            block.overflow_hidden = Some(style_value(
                keyword(value, OVERFLOW_VALUES, "overflow"),
                context,
                line,
            )?);
        }
        "opacity" => {
            block.opacity = Some(style_value(opacity_value(value), context, line)?);
        }
        _ => {}
    }
    Ok(())
}

fn keyword<T: Copy>(value: &str, options: &[(&str, T)], property: &str) -> Result<T, String> {
    for (name, code) in options {
        if value.eq_ignore_ascii_case(name) {
            return Ok(*code);
        }
    }
    Err(format!("{property} does not accept '{value}'"))
}

fn number(value: &str, property: &str) -> Result<f32, String> {
    match value.trim().parse::<f32>() {
        Ok(parsed) if parsed.is_finite() => Ok(parsed),
        _ => Err(format!("{property} expects a number, got '{value}'")),
    }
}

fn length(value: &str, property: &str) -> Result<f32, String> {
    let trimmed = value.trim();
    if trimmed.ends_with('%') {
        return Err(format!(
            "{property} does not support percentage lengths, got '{value}'"
        ));
    }
    let bytes = trimmed.as_bytes();
    let numeric = if bytes.len() >= 2
        && bytes[bytes.len() - 2].eq_ignore_ascii_case(&b'p')
        && bytes[bytes.len() - 1].eq_ignore_ascii_case(&b'x')
    {
        &trimmed[..bytes.len() - 2]
    } else {
        trimmed
    };
    number(numeric, property)
}

fn box_lengths(value: &str, property: &str) -> Result<[Option<f32>; 4], String> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.is_empty() || parts.len() > 4 {
        return Err(format!("{property} expects one to four values"));
    }
    let mut numbers: Vec<f32> = Vec::with_capacity(parts.len());
    for part in &parts {
        numbers.push(length(part, property)?);
    }
    match numbers.len() {
        1 => Ok([
            Some(numbers[0]),
            Some(numbers[0]),
            Some(numbers[0]),
            Some(numbers[0]),
        ]),
        2 => Ok([
            Some(numbers[0]),
            Some(numbers[1]),
            Some(numbers[0]),
            Some(numbers[1]),
        ]),
        3 => Ok([
            Some(numbers[0]),
            Some(numbers[1]),
            Some(numbers[2]),
            Some(numbers[1]),
        ]),
        4 => Ok([
            Some(numbers[0]),
            Some(numbers[1]),
            Some(numbers[2]),
            Some(numbers[3]),
        ]),
        _ => Err(format!("{property} expects one to four values")),
    }
}

fn opacity_value(value: &str) -> Result<f32, String> {
    let parsed = number(value, "opacity")?;
    if !(0.0..=1.0).contains(&parsed) {
        return Err(format!("opacity expects a value in 0..1, got '{value}'"));
    }
    Ok(parsed)
}

fn color(value: &str, property: &str) -> Result<[f32; 4], String> {
    let trimmed = value.trim();
    let lowered = trimmed.to_ascii_lowercase();
    if let Some(hex) = lowered.strip_prefix('#') {
        return hex_color(hex, property);
    }
    if let Some(arguments) = lowered.strip_prefix("rgba(") {
        let inner = match arguments.strip_suffix(')') {
            Some(inner) => inner,
            None => return Err(format!("{property} does not accept '{value}'")),
        };
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() != 4 {
            return Err(format!("{property} does not accept '{value}'"));
        }
        let alpha = number(parts[3], property)?;
        if !(0.0..=1.0).contains(&alpha) {
            return Err(format!("{property} does not accept '{value}'"));
        }
        return Ok([
            channel_from_text(parts[0])?,
            channel_from_text(parts[1])?,
            channel_from_text(parts[2])?,
            alpha,
        ]);
    }
    if let Some(arguments) = lowered.strip_prefix("rgb(") {
        let inner = match arguments.strip_suffix(')') {
            Some(inner) => inner,
            None => return Err(format!("{property} does not accept '{value}'")),
        };
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() != 3 {
            return Err(format!("{property} does not accept '{value}'"));
        }
        return Ok([
            channel_from_text(parts[0])?,
            channel_from_text(parts[1])?,
            channel_from_text(parts[2])?,
            1.0,
        ]);
    }
    match lowered.as_str() {
        "black" => Ok([0.0, 0.0, 0.0, 1.0]),
        "white" => Ok([1.0, 1.0, 1.0, 1.0]),
        "red" => Ok([1.0, 0.0, 0.0, 1.0]),
        "green" => Ok([0.0, 128.0 / 255.0, 0.0, 1.0]),
        "blue" => Ok([0.0, 0.0, 1.0, 1.0]),
        "yellow" => Ok([1.0, 1.0, 0.0, 1.0]),
        "cyan" => Ok([0.0, 1.0, 1.0, 1.0]),
        "magenta" => Ok([1.0, 0.0, 1.0, 1.0]),
        "gray" | "grey" => Ok([128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0]),
        "transparent" => Ok([0.0, 0.0, 0.0, 0.0]),
        _ => Err(format!("{property} does not accept '{value}'")),
    }
}

fn hex_color(hex: &str, property: &str) -> Result<[f32; 4], String> {
    let digits: Vec<char> = hex.chars().collect();
    let value = hex_value(&digits)?;
    match digits.len() {
        3 => Ok([
            channel(((value >> 8) & 0xF) * 17),
            channel(((value >> 4) & 0xF) * 17),
            channel((value & 0xF) * 17),
            1.0,
        ]),
        6 => Ok([
            channel((value >> 16) & 0xFF),
            channel((value >> 8) & 0xFF),
            channel(value & 0xFF),
            1.0,
        ]),
        8 => Ok([
            channel((value >> 24) & 0xFF),
            channel((value >> 16) & 0xFF),
            channel((value >> 8) & 0xFF),
            channel(value & 0xFF),
        ]),
        _ => Err(format!("{property} does not accept '#{hex}'")),
    }
}

fn hex_value(digits: &[char]) -> Result<u32, String> {
    let mut value = 0u32;
    for digit in digits {
        match digit.to_digit(16) {
            Some(nibble) => value = value * 16 + nibble,
            None => return Err(format!("invalid hex digit '{digit}'")),
        }
    }
    Ok(value)
}

fn channel(value: u32) -> f32 {
    let byte = u8::try_from(value & 0xFF).unwrap_or(0);
    f32::from(byte) / 255.0
}

fn channel_from_text(value: &str) -> Result<f32, String> {
    match value.parse::<u8>() {
        Ok(byte) => Ok(f32::from(byte) / 255.0),
        Err(_) => Err(format!("invalid color channel '{value}'")),
    }
}

#[derive(Debug, Default)]
struct BinaryWriter {
    bytes: Vec<u8>,
}

impl BinaryWriter {
    fn write_u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    fn write_u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn write_u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn write_f32(&mut self, value: f32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn write_string(&mut self, value: &str) {
        self.write_u32(u32::try_from(value.len()).unwrap_or(u32::MAX));
        self.bytes.extend_from_slice(value.as_bytes());
    }

    fn write_opt_string(&mut self, value: &Option<String>) {
        match value {
            Some(inner) => {
                self.write_u8(1);
                self.write_string(inner);
            }
            None => self.write_u8(0),
        }
    }

    fn write_opt_u8(&mut self, value: Option<u8>) {
        match value {
            Some(inner) => {
                self.write_u8(1);
                self.write_u8(inner);
            }
            None => self.write_u8(0),
        }
    }

    fn write_opt_f32(&mut self, value: Option<f32>) {
        match value {
            Some(inner) => {
                self.write_u8(1);
                self.write_f32(inner);
            }
            None => self.write_u8(0),
        }
    }

    fn write_opt_color(&mut self, value: Option<[f32; 4]>) {
        match value {
            Some(inner) => {
                self.write_u8(1);
                for entry in inner {
                    self.write_f32(entry);
                }
            }
            None => self.write_u8(0),
        }
    }

    fn write_opt_box(&mut self, value: &[Option<f32>; 4]) {
        for side in value {
            self.write_opt_f32(*side);
        }
    }
}

struct BinaryReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> BinaryReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], CookError> {
        let end = match self.pos.checked_add(count) {
            Some(end) => end,
            None => return Err(malformed_cooked("payload length overflows")),
        };
        if end > self.bytes.len() {
            return Err(malformed_cooked("payload is truncated"));
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, CookError> {
        match self.take(1)?.first() {
            Some(byte) => Ok(*byte),
            None => Err(malformed_cooked("payload is truncated")),
        }
    }

    fn read_u16(&mut self) -> Result<u16, CookError> {
        match self.take(2)?.try_into() {
            Ok(array) => Ok(u16::from_le_bytes(array)),
            Err(_) => Err(malformed_cooked("payload is truncated")),
        }
    }

    fn read_u32(&mut self) -> Result<u32, CookError> {
        match self.take(4)?.try_into() {
            Ok(array) => Ok(u32::from_le_bytes(array)),
            Err(_) => Err(malformed_cooked("payload is truncated")),
        }
    }

    fn read_f32(&mut self) -> Result<f32, CookError> {
        match self.take(4)?.try_into() {
            Ok(array) => Ok(f32::from_le_bytes(array)),
            Err(_) => Err(malformed_cooked("payload is truncated")),
        }
    }

    fn read_string(&mut self) -> Result<String, CookError> {
        let length = self.read_u32()?;
        let count = match usize::try_from(length) {
            Ok(count) => count,
            Err(_) => return Err(malformed_cooked("string length overflows")),
        };
        let slice = self.take(count)?;
        match String::from_utf8(slice.to_vec()) {
            Ok(text) => Ok(text),
            Err(_) => Err(malformed_cooked("string is not valid utf-8")),
        }
    }

    fn read_opt_string(&mut self) -> Result<Option<String>, CookError> {
        match self.read_u8()? {
            0 => Ok(None),
            1 => Ok(Some(self.read_string()?)),
            _ => Err(malformed_cooked("unknown option tag")),
        }
    }

    fn read_opt_u8(&mut self) -> Result<Option<u8>, CookError> {
        match self.read_u8()? {
            0 => Ok(None),
            1 => Ok(Some(self.read_u8()?)),
            _ => Err(malformed_cooked("unknown option tag")),
        }
    }

    fn read_opt_f32(&mut self) -> Result<Option<f32>, CookError> {
        match self.read_u8()? {
            0 => Ok(None),
            1 => Ok(Some(self.read_f32()?)),
            _ => Err(malformed_cooked("unknown option tag")),
        }
    }

    fn read_opt_color(&mut self) -> Result<Option<[f32; 4]>, CookError> {
        match self.read_u8()? {
            0 => Ok(None),
            1 => {
                let mut channels: [f32; 4] = [0.0; 4];
                for entry in &mut channels {
                    *entry = self.read_f32()?;
                }
                Ok(Some(channels))
            }
            _ => Err(malformed_cooked("unknown option tag")),
        }
    }

    fn read_opt_box(&mut self) -> Result<[Option<f32>; 4], CookError> {
        let mut sides: [Option<f32>; 4] = [None; 4];
        for side in &mut sides {
            *side = self.read_opt_f32()?;
        }
        Ok(sides)
    }
}

fn kind_code(kind: VisualElementKind) -> u8 {
    match kind {
        VisualElementKind::VisualElement => 0,
        VisualElementKind::Label => 1,
        VisualElementKind::Button => 2,
        VisualElementKind::ScrollView => 3,
    }
}

fn kind_from_code(code: u8) -> Result<VisualElementKind, CookError> {
    match code {
        0 => Ok(VisualElementKind::VisualElement),
        1 => Ok(VisualElementKind::Label),
        2 => Ok(VisualElementKind::Button),
        3 => Ok(VisualElementKind::ScrollView),
        _ => Err(malformed_cooked("unknown element kind")),
    }
}

fn display_code(value: DisplayStyle) -> u8 {
    match value {
        DisplayStyle::Flex => 0,
        DisplayStyle::None => 1,
    }
}

fn display_from_code(code: u8) -> Result<DisplayStyle, CookError> {
    match code {
        0 => Ok(DisplayStyle::Flex),
        1 => Ok(DisplayStyle::None),
        _ => Err(malformed_cooked("unknown display value")),
    }
}

fn flex_direction_code(value: FlexDirection) -> u8 {
    match value {
        FlexDirection::Row => 0,
        FlexDirection::Column => 1,
        FlexDirection::RowReverse => 2,
        FlexDirection::ColumnReverse => 3,
    }
}

fn flex_direction_from_code(code: u8) -> Result<FlexDirection, CookError> {
    match code {
        0 => Ok(FlexDirection::Row),
        1 => Ok(FlexDirection::Column),
        2 => Ok(FlexDirection::RowReverse),
        3 => Ok(FlexDirection::ColumnReverse),
        _ => Err(malformed_cooked("unknown flex direction")),
    }
}

fn justify_code(value: Justify) -> u8 {
    match value {
        Justify::FlexStart => 0,
        Justify::Center => 1,
        Justify::FlexEnd => 2,
        Justify::SpaceBetween => 3,
        Justify::SpaceAround => 4,
        Justify::SpaceEvenly => 5,
    }
}

fn justify_from_code(code: u8) -> Result<Justify, CookError> {
    match code {
        0 => Ok(Justify::FlexStart),
        1 => Ok(Justify::Center),
        2 => Ok(Justify::FlexEnd),
        3 => Ok(Justify::SpaceBetween),
        4 => Ok(Justify::SpaceAround),
        5 => Ok(Justify::SpaceEvenly),
        _ => Err(malformed_cooked("unknown justify value")),
    }
}

fn align_code(value: Align) -> u8 {
    match value {
        Align::FlexStart => 0,
        Align::Center => 1,
        Align::FlexEnd => 2,
        Align::Stretch => 3,
    }
}

fn align_from_code(code: u8) -> Result<Align, CookError> {
    match code {
        0 => Ok(Align::FlexStart),
        1 => Ok(Align::Center),
        2 => Ok(Align::FlexEnd),
        3 => Ok(Align::Stretch),
        _ => Err(malformed_cooked("unknown align value")),
    }
}

fn selector_code(selector: &CookedStyleSelector) -> u8 {
    match selector {
        CookedStyleSelector::Type(_) => 0,
        CookedStyleSelector::Class(_) => 1,
        CookedStyleSelector::Name(_) => 2,
    }
}

fn selector_from_code(code: u8, name: String) -> Result<CookedStyleSelector, CookError> {
    match code {
        0 => Ok(CookedStyleSelector::Type(name)),
        1 => Ok(CookedStyleSelector::Class(name)),
        2 => Ok(CookedStyleSelector::Name(name)),
        _ => Err(malformed_cooked("unknown selector kind")),
    }
}

fn write_style_block(writer: &mut BinaryWriter, block: &CookedStyleBlock) {
    writer.write_opt_u8(block.display.map(display_code));
    writer.write_opt_u8(block.flex_direction.map(flex_direction_code));
    writer.write_opt_u8(block.justify_content.map(justify_code));
    writer.write_opt_u8(block.align_items.map(align_code));
    writer.write_opt_f32(block.flex_grow);
    writer.write_opt_f32(block.width);
    writer.write_opt_f32(block.height);
    writer.write_opt_box(&block.margin);
    writer.write_opt_box(&block.padding);
    writer.write_opt_color(block.background_color);
    writer.write_opt_color(block.color);
    writer.write_opt_f32(block.font_size);
    writer.write_opt_f32(block.border_width);
    writer.write_opt_color(block.border_color);
    writer.write_opt_u8(block.overflow_hidden.map(u8::from));
    writer.write_opt_f32(block.opacity);
}

fn read_style_block(reader: &mut BinaryReader<'_>) -> Result<CookedStyleBlock, CookError> {
    let display = match reader.read_opt_u8()? {
        Some(code) => Some(display_from_code(code)?),
        None => None,
    };
    let flex_direction = match reader.read_opt_u8()? {
        Some(code) => Some(flex_direction_from_code(code)?),
        None => None,
    };
    let justify_content = match reader.read_opt_u8()? {
        Some(code) => Some(justify_from_code(code)?),
        None => None,
    };
    let align_items = match reader.read_opt_u8()? {
        Some(code) => Some(align_from_code(code)?),
        None => None,
    };
    Ok(CookedStyleBlock {
        display,
        flex_direction,
        justify_content,
        align_items,
        flex_grow: reader.read_opt_f32()?,
        width: reader.read_opt_f32()?,
        height: reader.read_opt_f32()?,
        margin: reader.read_opt_box()?,
        padding: reader.read_opt_box()?,
        background_color: reader.read_opt_color()?,
        color: reader.read_opt_color()?,
        font_size: reader.read_opt_f32()?,
        border_width: reader.read_opt_f32()?,
        border_color: reader.read_opt_color()?,
        overflow_hidden: reader.read_opt_u8()?.map(|code| code != 0),
        opacity: reader.read_opt_f32()?,
    })
}

pub fn encode_cooked_visual_tree(asset: &CookedVisualTreeAsset) -> Vec<u8> {
    let mut writer = BinaryWriter::default();
    writer.bytes.extend_from_slice(&VISUAL_TREE_MAGIC);
    writer.write_u32(COOKED_VERSION);
    writer.write_u32(u32::try_from(asset.nodes.len()).unwrap_or(u32::MAX));
    for node in &asset.nodes {
        writer.write_u32(node.id);
        match node.parent {
            Some(parent) => {
                writer.write_u8(1);
                writer.write_u32(parent);
            }
            None => writer.write_u8(0),
        }
        writer.write_u8(kind_code(node.kind));
        writer.write_string(&node.name);
        writer.write_u32(u32::try_from(node.classes.len()).unwrap_or(u32::MAX));
        for class in &node.classes {
            writer.write_string(class);
        }
        writer.write_opt_string(&node.text);
        write_style_block(&mut writer, &node.inline_style);
    }
    writer.bytes
}

pub fn decode_cooked_visual_tree(bytes: &[u8]) -> Result<CookedVisualTreeAsset, CookError> {
    let mut reader = BinaryReader::new(bytes);
    if reader.take(8)? != VISUAL_TREE_MAGIC {
        return Err(malformed_cooked("unexpected magic"));
    }
    if reader.read_u32()? != COOKED_VERSION {
        return Err(malformed_cooked("unsupported version"));
    }
    let count = reader.read_u32()?;
    let total = match usize::try_from(count) {
        Ok(total) => total,
        Err(_) => return Err(malformed_cooked("node count overflows")),
    };
    if total > reader.remaining() {
        return Err(malformed_cooked("node count exceeds the payload"));
    }
    let mut nodes: Vec<CookedVisualNode> = Vec::with_capacity(total);
    for _ in 0..total {
        let id = reader.read_u32()?;
        let parent = match reader.read_u8()? {
            0 => None,
            1 => Some(reader.read_u32()?),
            _ => return Err(malformed_cooked("unknown parent tag")),
        };
        let kind = kind_from_code(reader.read_u8()?)?;
        let name = reader.read_string()?;
        let class_count = reader.read_u32()?;
        let class_total = match usize::try_from(class_count) {
            Ok(total) => total,
            Err(_) => return Err(malformed_cooked("class count overflows")),
        };
        if class_total > reader.remaining() {
            return Err(malformed_cooked("class count exceeds the payload"));
        }
        let mut classes: Vec<String> = Vec::with_capacity(class_total);
        for _ in 0..class_total {
            classes.push(reader.read_string()?);
        }
        let text = reader.read_opt_string()?;
        let inline_style = read_style_block(&mut reader)?;
        nodes.push(CookedVisualNode {
            id,
            parent,
            kind,
            name,
            classes,
            text,
            inline_style,
        });
    }
    if reader.remaining() != 0 {
        return Err(malformed_cooked("payload holds trailing bytes"));
    }
    Ok(CookedVisualTreeAsset { nodes })
}

pub fn encode_cooked_style_sheet(sheet: &CookedStyleSheet) -> Vec<u8> {
    let mut writer = BinaryWriter::default();
    writer.bytes.extend_from_slice(&STYLE_SHEET_MAGIC);
    writer.write_u32(COOKED_VERSION);
    writer.write_u32(u32::try_from(sheet.rules.len()).unwrap_or(u32::MAX));
    for rule in &sheet.rules {
        writer.write_u8(selector_code(&rule.selector));
        writer.write_string(selector_name(&rule.selector));
        writer.write_u16(rule.specificity);
        write_style_block(&mut writer, &rule.declarations);
    }
    writer.bytes
}

fn selector_name(selector: &CookedStyleSelector) -> &str {
    match selector {
        CookedStyleSelector::Type(name) => name,
        CookedStyleSelector::Class(name) => name,
        CookedStyleSelector::Name(name) => name,
    }
}

pub fn decode_cooked_style_sheet(bytes: &[u8]) -> Result<CookedStyleSheet, CookError> {
    let mut reader = BinaryReader::new(bytes);
    if reader.take(8)? != STYLE_SHEET_MAGIC {
        return Err(malformed_cooked("unexpected magic"));
    }
    if reader.read_u32()? != COOKED_VERSION {
        return Err(malformed_cooked("unsupported version"));
    }
    let count = reader.read_u32()?;
    let total = match usize::try_from(count) {
        Ok(total) => total,
        Err(_) => return Err(malformed_cooked("rule count overflows")),
    };
    if total > reader.remaining() {
        return Err(malformed_cooked("rule count exceeds the payload"));
    }
    let mut rules: Vec<CookedStyleRule> = Vec::with_capacity(total);
    for _ in 0..total {
        let code = reader.read_u8()?;
        let name = reader.read_string()?;
        let specificity = reader.read_u16()?;
        let declarations = read_style_block(&mut reader)?;
        rules.push(CookedStyleRule {
            selector: selector_from_code(code, name)?,
            specificity,
            declarations,
        });
    }
    if reader.remaining() != 0 {
        return Err(malformed_cooked("payload holds trailing bytes"));
    }
    Ok(CookedStyleSheet { rules })
}
