use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub use cosmic_text::SwashCache;
use cosmic_text::fontdb;
use cosmic_text::{Attrs, Buffer, CacheKey, FontSystem, Metrics, Shaping, Style, Weight, Wrap};

use crate::image::{Rgba8, mip_level_count};

const ATLAS_PADDING: u32 = 1;

pub const BUNDLED_FONT: &[u8] = include_bytes!("../assets/NotoSans-Regular.ttf");

pub const BUNDLED_FONT_FAMILY: &str = "Noto Sans";

static PROJECT_FONTS: OnceLock<Mutex<Vec<ProjectFont>>> = OnceLock::new();
static ACTIVE_FONT_FAMILY: OnceLock<Mutex<Option<String>>> = OnceLock::new();

struct ProjectFont {
    families: Vec<String>,
    bytes: Vec<u8>,
}

fn project_fonts() -> &'static Mutex<Vec<ProjectFont>> {
    PROJECT_FONTS.get_or_init(|| Mutex::new(Vec::new()))
}

fn active_family_slot() -> &'static Mutex<Option<String>> {
    ACTIVE_FONT_FAMILY.get_or_init(|| Mutex::new(None))
}

/// Registers the raw font bytes of a project font under its family name. The
/// font is also reachable under the family names the font itself declares.
pub fn register_project_font(family: &str, bytes: Vec<u8>) -> bool {
    if family.trim().is_empty() || bytes.is_empty() {
        return false;
    }
    let mut scratch = fontdb::Database::new();
    scratch.load_font_data(bytes.clone());
    let mut families: Vec<String> = scratch
        .faces()
        .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
        .collect();
    families.sort();
    families.dedup();
    if families.is_empty() {
        return false;
    }
    if !families.iter().any(|name| name == family) {
        families.push(family.to_string());
    }
    let Ok(mut fonts) = project_fonts().lock() else {
        return false;
    };
    fonts.retain(|font| !font.families.iter().any(|name| name == family));
    fonts.push(ProjectFont { families, bytes });
    true
}

/// The family names the project fonts registered so far answer to.
pub fn project_font_families() -> Vec<String> {
    let Ok(fonts) = project_fonts().lock() else {
        return Vec::new();
    };
    let mut names: Vec<String> = fonts
        .iter()
        .flat_map(|font| font.families.iter().cloned())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The family the text pipeline shapes with when no family is requested.
pub fn set_active_font_family(family: &str) {
    let Ok(mut slot) = active_family_slot().lock() else {
        return;
    };
    *slot = if family.trim().is_empty() {
        None
    } else {
        Some(family.to_string())
    };
}

/// The family the text pipeline shapes with when no family is requested.
pub fn active_font_family() -> Option<String> {
    let Ok(slot) = active_family_slot().lock() else {
        return None;
    };
    slot.clone()
}

#[derive(Debug)]
pub struct FontLibrary {
    system: FontSystem,
    family: Option<String>,
    loaded: Vec<String>,
    diagnostic: Option<String>,
}

impl FontLibrary {
    pub fn new() -> Self {
        let mut library = Self {
            system: FontSystem::new_with_locale_and_db(
                "en-US".to_string(),
                fontdb::Database::new(),
            ),
            family: active_font_family(),
            loaded: Vec::new(),
            diagnostic: None,
        };
        if let Some(family) = library.family.clone() {
            library.ingest_project_font(&family);
        }
        library
    }

    pub fn add_font(&mut self, bytes: Vec<u8>) -> bool {
        let had_fonts = !self.system.db().is_empty();
        self.system.db_mut().load_font_data(bytes);
        had_fonts || !self.system.db().is_empty()
    }

    pub fn load_bundled_font(&mut self) -> bool {
        self.system
            .db_mut()
            .set_sans_serif_family(BUNDLED_FONT_FAMILY);
        self.add_font(BUNDLED_FONT.to_vec())
    }

    pub fn load_system_fonts(&mut self) -> bool {
        let had_fonts = !self.system.db().is_empty();
        // fontdb only exposes system-font discovery on the std/fontconfig
        // build; the wasm targets ship the bundled project font instead.
        #[cfg(not(target_arch = "wasm32"))]
        self.system.db_mut().load_system_fonts();
        had_fonts || !self.system.db().is_empty()
    }

    pub fn has_fonts(&self) -> bool {
        !self.system.db().is_empty()
    }

    /// The family the library shapes with, `None` while the database default holds.
    pub fn family(&self) -> Option<&str> {
        self.family.as_deref()
    }

    /// Sets the family the library shapes with.
    pub fn set_family(&mut self, family: Option<&str>) {
        self.family = family.map(str::to_string);
    }

    /// Adopts the globally active family when it changed after construction.
    ///
    /// Long-lived text libraries (the GPU text state) are built once, while
    /// font activation happens later at runtime; this keeps them in step.
    /// A cleared global family leaves an already-resolved library alone.
    pub fn sync_active_family(&mut self) {
        let Some(active) = active_font_family() else {
            return;
        };
        if self.family.as_deref() == Some(active.as_str()) {
            return;
        }
        self.resolve_family(&active);
    }

    /// The diagnostic of the last family that the database did not hold.
    pub fn diagnostic(&self) -> Option<&str> {
        self.diagnostic.as_deref()
    }

    /// Whether the database holds a face of that family.
    pub fn has_family(&self, family: &str) -> bool {
        self.system.db().faces().any(|face| {
            face.families
                .iter()
                .any(|(name, _)| name.as_str() == family)
        })
    }

    /// Resolves a family name against the database, falling back to the bundled
    /// font and naming the missing family in a diagnostic when it is absent.
    pub fn resolve_family(&mut self, family: &str) -> bool {
        if !self.has_family(family) {
            self.ingest_project_font(family);
        }
        if let Some(effective) = self.effective_family(family) {
            self.family = Some(effective);
            self.diagnostic = None;
            return true;
        }
        if !self.has_family(BUNDLED_FONT_FAMILY) {
            self.load_bundled_font();
        }
        let message = format!(
            "font family \"{family}\" is not registered; the text falls back to \"{BUNDLED_FONT_FAMILY}\""
        );
        eprintln!("{message}");
        self.diagnostic = Some(message);
        self.family = Some(BUNDLED_FONT_FAMILY.to_string());
        false
    }

    fn effective_family(&self, family: &str) -> Option<String> {
        if self.has_family(family) {
            return Some(family.to_string());
        }
        let Ok(fonts) = project_fonts().lock() else {
            return None;
        };
        let entry = fonts
            .iter()
            .find(|font| font.families.iter().any(|name| name == family))?;
        entry
            .families
            .iter()
            .find(|name| self.has_family(name))
            .cloned()
    }

    fn ingest_project_font(&mut self, family: &str) -> bool {
        if self.loaded.iter().any(|name| name == family) {
            return true;
        }
        let entry = {
            let Ok(fonts) = project_fonts().lock() else {
                return false;
            };
            let mut found = None;
            for font in fonts.iter() {
                if font.families.iter().any(|name| name == family) {
                    found = Some((font.families.clone(), font.bytes.clone()));
                    break;
                }
            }
            found
        };
        let Some((families, bytes)) = entry else {
            return false;
        };
        self.add_font(bytes);
        for name in families {
            if !self.loaded.iter().any(|loaded| loaded == &name) {
                self.loaded.push(name);
            }
        }
        true
    }
}

impl Default for FontLibrary {
    fn default() -> Self {
        Self::new()
    }
}

/// Restores the family the library shaped with when the scoped selection ends.
struct FamilyScope<'a> {
    fonts: &'a mut FontLibrary,
    previous: Option<String>,
}

impl Drop for FamilyScope<'_> {
    fn drop(&mut self) {
        self.fonts.set_family(self.previous.as_deref());
    }
}

/// Shapes one text item with the family the item carries.
///
/// The family is resolved against the font database - a missing family falls
/// back to the bundled font and names itself in the library diagnostic - and
/// the previous selection is restored when the scope ends, so one item's
/// family never reaches the next item or the global renderer state. An item
/// without a family keeps the family the library already shapes with.
pub fn with_item_font_family<T>(
    fonts: &mut FontLibrary,
    family: Option<&str>,
    shape: impl FnOnce(&mut FontLibrary) -> T,
) -> T {
    let Some(family) = family.map(str::trim).filter(|name| !name.is_empty()) else {
        return shape(fonts);
    };
    if std::env::var("UNITAS_DISABLE_ITEM_FAMILY").is_ok() {
        return shape(fonts);
    }
    let previous = fonts.family().map(str::to_string);
    let scope = FamilyScope { fonts, previous };
    scope.fonts.resolve_family(family);
    shape(&mut *scope.fonts)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HorizontalAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VerticalAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextLayoutBox {
    pub rect: Rect,
    pub horizontal_align: HorizontalAlign,
    pub vertical_align: VerticalAlign,
    pub wrap: bool,
    pub max_width: Option<f32>,
    pub line_spacing: f32,
}

impl Default for TextLayoutBox {
    fn default() -> Self {
        Self {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            },
            horizontal_align: HorizontalAlign::Left,
            vertical_align: VerticalAlign::Top,
            wrap: false,
            max_width: None,
            line_spacing: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub font_size: f32,
    pub line_height: f32,
    pub color: [f32; 4],
}

impl TextStyle {
    pub const fn new(font_size: f32, line_height: f32, color: [f32; 4]) -> Self {
        Self {
            font_size,
            line_height,
            color,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct AtlasKey {
    font_id: fontdb::ID,
    glyph_id: u16,
    font_size_bits: u32,
}

impl AtlasKey {
    fn from_cache_key(key: CacheKey) -> Self {
        Self {
            font_id: key.font_id,
            glyph_id: key.glyph_id,
            font_size_bits: key.font_size_bits,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapedGlyph {
    pub cache_key: CacheKey,
    pub x: i32,
    pub y: i32,
    pub baseline_y: f32,
    pub width: f32,
    pub color: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextLayout {
    pub width: f32,
    pub height: f32,
    pub glyphs: Vec<ShapedGlyph>,
}

/// Style attributes a rich-text span carries (`<b>`, `<i>`, `<color=#RRGGBB[AA]>`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RichSpanStyle {
    pub bold: bool,
    pub italic: bool,
    pub color: Option<[f32; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum RichTag {
    BoldOpen,
    BoldClose,
    ItalicOpen,
    ItalicClose,
    ColorOpen([f32; 4]),
    ColorClose,
}

fn scan_rich_tag(text: &str) -> Option<(usize, RichTag)> {
    for (pattern, tag) in [
        ("<b>", RichTag::BoldOpen),
        ("</b>", RichTag::BoldClose),
        ("<i>", RichTag::ItalicOpen),
        ("</i>", RichTag::ItalicClose),
        ("</color>", RichTag::ColorClose),
    ] {
        if let Some(rest) = text.strip_prefix(pattern) {
            return Some((text.len() - rest.len(), tag));
        }
    }
    let hex = text.strip_prefix("<color=#")?;
    let hex_len = hex
        .as_bytes()
        .iter()
        .take_while(|byte| byte.is_ascii_hexdigit())
        .count();
    if (hex_len != 6 && hex_len != 8) || hex.as_bytes().get(hex_len) != Some(&b'>') {
        return None;
    }
    let value = u32::from_str_radix(&hex[..hex_len], 16).ok()?;
    let bytes: [u8; 4] = if hex_len == 6 {
        [(value >> 16) as u8, (value >> 8) as u8, value as u8, 255]
    } else {
        [
            (value >> 24) as u8,
            (value >> 16) as u8,
            (value >> 8) as u8,
            value as u8,
        ]
    };
    let color: [f32; 4] = std::array::from_fn(|index| f32::from(bytes[index]) / 255.0);
    Some((8 + hex_len + 1, RichTag::ColorOpen(color)))
}

fn flush_rich_run(
    spans: &mut Vec<(String, RichSpanStyle)>,
    run: &mut String,
    style: RichSpanStyle,
) {
    if run.is_empty() {
        return;
    }
    match spans.last_mut() {
        Some((last, last_style)) if *last_style == style => last.push_str(run),
        _ => spans.push((std::mem::take(run), style)),
    }
    run.clear();
}

/// Splits `text` into plain runs plus the active rich style, honoring
/// `<b>`, `<i>` and `<color=#RRGGBB[AA]>` spans. Unknown markup stays literal.
pub fn parse_rich_spans(text: &str) -> Vec<(String, RichSpanStyle)> {
    let mut spans = Vec::new();
    let mut bold = 0usize;
    let mut italic = 0usize;
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut run = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        run.push_str(&rest[..open]);
        let after = &rest[open..];
        match scan_rich_tag(after) {
            Some((len, tag)) => {
                flush_rich_run(
                    &mut spans,
                    &mut run,
                    RichSpanStyle {
                        bold: bold > 0,
                        italic: italic > 0,
                        color: colors.last().copied(),
                    },
                );
                match tag {
                    RichTag::BoldOpen => bold += 1,
                    RichTag::BoldClose => bold = bold.saturating_sub(1),
                    RichTag::ItalicOpen => italic += 1,
                    RichTag::ItalicClose => italic = italic.saturating_sub(1),
                    RichTag::ColorOpen(color) => colors.push(color),
                    RichTag::ColorClose => {
                        colors.pop();
                    }
                }
                rest = &after[len..];
            }
            None => {
                run.push('<');
                rest = &after[1..];
            }
        }
    }
    run.push_str(rest);
    flush_rich_run(
        &mut spans,
        &mut run,
        RichSpanStyle {
            bold: bold > 0,
            italic: italic > 0,
            color: colors.last().copied(),
        },
    );
    spans
}

/// Removes rich markup, leaving the visible characters.
pub fn strip_rich_tags(text: &str) -> String {
    parse_rich_spans(text)
        .into_iter()
        .map(|(run, _)| run)
        .collect()
}

fn rich_span_attrs<'a>(span: &RichSpanStyle, family: Option<&'a str>) -> Attrs<'a> {
    let mut attrs = family_attrs(family);
    if span.bold {
        attrs = attrs.weight(Weight::BOLD);
    }
    if span.italic {
        attrs = attrs.style(Style::Italic);
    }
    if let Some([r, g, b, a]) = span.color {
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        attrs = attrs.color(cosmic_text::Color::rgba(
            channel(r),
            channel(g),
            channel(b),
            channel(a),
        ));
    }
    attrs
}

fn family_attrs(family: Option<&str>) -> Attrs<'_> {
    match family {
        Some(name) => Attrs::new().family(fontdb::Family::Name(name)),
        None => Attrs::new(),
    }
}

/// Builds span attrs, degrading bold/italic to the closest faces the font
/// database actually has — cosmic-text panics when a run matches no font at
/// all (e.g. bold spans with only the bundled regular font).
fn span_attrs_for<'a>(
    system: &FontSystem,
    span: &RichSpanStyle,
    family: Option<&'a str>,
) -> Attrs<'a> {
    let mut supported = *span;
    if supported.bold || supported.italic {
        let available = system.db().faces().any(|face| {
            (!supported.bold || face.weight >= Weight::BOLD)
                && (!supported.italic || face.style == Style::Italic)
        });
        if !available {
            supported.bold = false;
            supported.italic = false;
        }
    }
    rich_span_attrs(&supported, family)
}

fn set_rich_spans<'a>(
    buffer: &mut Buffer,
    system: &mut FontSystem,
    spans: &[(String, RichSpanStyle)],
    family: Option<&'a str>,
) {
    let default_attrs = rich_span_attrs(&RichSpanStyle::default(), family);
    let span_attrs: Vec<(&str, Attrs<'a>)> = spans
        .iter()
        .map(|(text, style)| (text.as_str(), span_attrs_for(system, style, family)))
        .collect();
    buffer.set_rich_text(system, span_attrs, default_attrs, Shaping::Advanced);
}

pub fn layout_rich_text(
    fonts: &mut FontLibrary,
    spans: &[(String, RichSpanStyle)],
    max_width: Option<f32>,
    style: &TextStyle,
) -> TextLayout {
    let font_size = if style.font_size > 0.0 {
        style.font_size
    } else {
        1.0
    };
    let mut buffer = Buffer::new(
        &mut fonts.system,
        Metrics::new(font_size, style.line_height),
    );
    buffer.set_size(&mut fonts.system, max_width, None);
    let family = fonts.family.clone();
    set_rich_spans(&mut buffer, &mut fonts.system, spans, family.as_deref());
    extract_buffer_layout(&buffer, style.color, (0.0, 0.0))
}

pub fn layout_rich_text_in_box(
    fonts: &mut FontLibrary,
    spans: &[(String, RichSpanStyle)],
    layout_box: &TextLayoutBox,
    style: &TextStyle,
) -> TextLayout {
    let font_size = if style.font_size > 0.0 {
        style.font_size
    } else {
        1.0
    };
    let line_spacing = if layout_box.line_spacing > 0.0 {
        layout_box.line_spacing
    } else {
        1.0
    };
    let line_height = (style.line_height * line_spacing).max(1.0);
    let mut buffer = Buffer::new(&mut fonts.system, Metrics::new(font_size, line_height));
    buffer.set_wrap(
        &mut fonts.system,
        if layout_box.wrap {
            Wrap::WordOrGlyph
        } else {
            Wrap::None
        },
    );
    let effective_width = if layout_box.wrap {
        layout_box
            .max_width
            .or_else(|| (layout_box.rect.width > 0.0).then_some(layout_box.rect.width))
    } else {
        None
    };
    buffer.set_size(&mut fonts.system, effective_width, None);
    let family = fonts.family.clone();
    set_rich_spans(&mut buffer, &mut fonts.system, spans, family.as_deref());
    for line in &mut buffer.lines {
        line.set_align(None);
    }
    buffer.shape_until_scroll(&mut fonts.system, false);
    collect_boxed_runs(&buffer, layout_box, style.color)
}

pub fn layout_text(
    fonts: &mut FontLibrary,
    text: &str,
    max_width: Option<f32>,
    style: &TextStyle,
) -> TextLayout {
    let font_size = if style.font_size > 0.0 {
        style.font_size
    } else {
        1.0
    };
    let mut buffer = Buffer::new(
        &mut fonts.system,
        Metrics::new(font_size, style.line_height),
    );
    buffer.set_size(&mut fonts.system, max_width, None);
    let family = fonts.family.clone();
    buffer.set_text(
        &mut fonts.system,
        text,
        family_attrs(family.as_deref()),
        Shaping::Advanced,
    );
    extract_buffer_layout(&buffer, style.color, (0.0, 0.0))
}

pub fn layout_text_in_box(
    fonts: &mut FontLibrary,
    text: &str,
    layout_box: &TextLayoutBox,
    style: &TextStyle,
) -> TextLayout {
    let font_size = if style.font_size > 0.0 {
        style.font_size
    } else {
        1.0
    };
    let line_spacing = if layout_box.line_spacing > 0.0 {
        layout_box.line_spacing
    } else {
        1.0
    };
    let line_height = (style.line_height * line_spacing).max(1.0);
    let mut buffer = Buffer::new(&mut fonts.system, Metrics::new(font_size, line_height));
    let wrap_mode = if layout_box.wrap {
        Wrap::WordOrGlyph
    } else {
        Wrap::None
    };
    buffer.set_wrap(&mut fonts.system, wrap_mode);
    let effective_width = if layout_box.wrap {
        layout_box
            .max_width
            .or_else(|| (layout_box.rect.width > 0.0).then_some(layout_box.rect.width))
    } else {
        None
    };
    buffer.set_size(&mut fonts.system, effective_width, None);
    let family = fonts.family.clone();
    buffer.set_text(
        &mut fonts.system,
        text,
        family_attrs(family.as_deref()),
        Shaping::Advanced,
    );
    for line in &mut buffer.lines {
        line.set_align(None);
    }
    buffer.shape_until_scroll(&mut fonts.system, false);
    collect_boxed_runs(&buffer, layout_box, style.color)
}

fn collect_boxed_runs(
    buffer: &Buffer,
    layout_box: &TextLayoutBox,
    default_color: [f32; 4],
) -> TextLayout {
    let mut total_height = 0.0f32;
    let mut max_line_width = 0.0f32;
    for run in buffer.layout_runs() {
        total_height = total_height.max(run.line_top + run.line_height);
        max_line_width = max_line_width.max(run.line_w);
    }
    let dy = match layout_box.vertical_align {
        VerticalAlign::Top => 0.0,
        VerticalAlign::Middle => (layout_box.rect.height - total_height) * 0.5,
        VerticalAlign::Bottom => layout_box.rect.height - total_height,
    };

    let mut layout = TextLayout {
        width: max_line_width,
        height: total_height,
        glyphs: Vec::new(),
    };
    for run in buffer.layout_runs() {
        let dx = match layout_box.horizontal_align {
            HorizontalAlign::Left => 0.0,
            HorizontalAlign::Center => (layout_box.rect.width - run.line_w) * 0.5,
            HorizontalAlign::Right => layout_box.rect.width - run.line_w,
        };
        for glyph in run.glyphs {
            let physical = glyph.physical((layout_box.rect.x + dx, layout_box.rect.y + dy), 1.0);
            layout.glyphs.push(ShapedGlyph {
                cache_key: physical.cache_key,
                x: physical.x,
                y: physical.y,
                baseline_y: run.line_y,
                width: glyph.w,
                color: resolve_glyph_color(glyph.color_opt, default_color),
            });
        }
    }
    layout
}

fn extract_buffer_layout(
    buffer: &Buffer,
    default_color: [f32; 4],
    offset: (f32, f32),
) -> TextLayout {
    let mut layout = TextLayout::default();
    for run in buffer.layout_runs() {
        layout.height = layout.height.max(run.line_top + run.line_height);
        for glyph in run.glyphs {
            let physical = glyph.physical(offset, 1.0);
            layout.width = layout.width.max(glyph.x + glyph.w);
            layout.glyphs.push(ShapedGlyph {
                cache_key: physical.cache_key,
                x: physical.x,
                y: physical.y,
                baseline_y: run.line_y,
                width: glyph.w,
                color: resolve_glyph_color(glyph.color_opt, default_color),
            });
        }
    }
    layout
}

fn resolve_glyph_color(color_opt: Option<cosmic_text::Color>, fallback: [f32; 4]) -> [f32; 4] {
    color_opt
        .map(|c| {
            let [r, g, b, a] = c.as_rgba();
            [
                f32::from(r) / 255.0,
                f32::from(g) / 255.0,
                f32::from(b) / 255.0,
                f32::from(a) / 255.0,
            ]
        })
        .unwrap_or(fallback)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlyphAtlas {
    pub image: Rgba8,
    regions: HashMap<AtlasKey, AtlasRegion>,
    cursor_x: u32,
    cursor_y: u32,
    row_height: u32,
}

impl GlyphAtlas {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            image: Rgba8::new(width, height),
            regions: HashMap::new(),
            cursor_x: 0,
            cursor_y: 0,
            row_height: 0,
        }
    }

    pub fn pack(&mut self, width: u32, height: u32) -> Option<AtlasRegion> {
        if width == 0 || height == 0 || width > self.image.width || height > self.image.height {
            return None;
        }
        if self.cursor_x + width > self.image.width {
            self.cursor_x = 0;
            self.cursor_y += self.row_height + ATLAS_PADDING;
            self.row_height = 0;
        }
        if self.cursor_y + height > self.image.height {
            return None;
        }
        let region = AtlasRegion {
            x: self.cursor_x,
            y: self.cursor_y,
            width,
            height,
        };
        self.cursor_x += width + ATLAS_PADDING;
        self.row_height = self.row_height.max(height);
        Some(region)
    }

    pub fn blit_mask(&mut self, region: AtlasRegion, mask: &[u8]) {
        for row in 0..region.height {
            for col in 0..region.width {
                let Some(&alpha) = mask.get((row * region.width + col) as usize) else {
                    break;
                };
                let offset = ((region.y + row) * self.image.width + region.x + col) as usize * 4;
                self.image.pixels[offset] = 255;
                self.image.pixels[offset + 1] = 255;
                self.image.pixels[offset + 2] = 255;
                self.image.pixels[offset + 3] = alpha;
            }
        }
    }

    pub fn uv(&self, region: AtlasRegion) -> [f32; 4] {
        let width = self.image.width as f32;
        let height = self.image.height as f32;
        [
            region.x as f32 / width,
            region.y as f32 / height,
            (region.x + region.width) as f32 / width,
            (region.y + region.height) as f32 / height,
        ]
    }

    pub fn region(&self, key: &CacheKey) -> Option<AtlasRegion> {
        self.regions.get(&AtlasKey::from_cache_key(*key)).copied()
    }

    pub fn region_count(&self) -> usize {
        self.regions.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TexturedQuad {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub uv: [f32; 4],
    pub color: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

pub fn shape_glyph_quads(
    fonts: &mut FontLibrary,
    cache: &mut SwashCache,
    atlas: &mut GlyphAtlas,
    layout: &TextLayout,
) -> Vec<TexturedQuad> {
    let mut quads = Vec::new();
    for glyph in &layout.glyphs {
        let key = AtlasKey::from_cache_key(glyph.cache_key);
        let Some(image) = cache.get_image(&mut fonts.system, glyph.cache_key).clone() else {
            continue;
        };
        if image.placement.width == 0 || image.placement.height == 0 {
            continue;
        }
        let region = match atlas.regions.get(&key) {
            Some(region) => *region,
            None => {
                let Some(region) = atlas.pack(image.placement.width, image.placement.height) else {
                    continue;
                };
                atlas.blit_mask(region, &image.data);
                atlas.regions.insert(key, region);
                region
            }
        };
        quads.push(TexturedQuad {
            x: (glyph.x + image.placement.left) as f32,
            y: glyph.baseline_y + glyph.y as f32 - image.placement.top as f32,
            width: image.placement.width as f32,
            height: image.placement.height as f32,
            uv: atlas.uv(region),
            color: glyph.color,
        });
    }
    quads
}

pub fn draw_text(frame: &mut Rgba8, atlas: &GlyphAtlas, quads: &[TexturedQuad], clip: Rect) {
    draw_image_quads(frame, &atlas.image, quads, clip);
}

pub fn draw_image_quads(frame: &mut Rgba8, image: &Rgba8, quads: &[TexturedQuad], clip: Rect) {
    if frame.width == 0 || frame.height == 0 || image.width == 0 || image.height == 0 {
        return;
    }
    let clip_right = clip.x + clip.width;
    let clip_bottom = clip.y + clip.height;
    for quad in quads {
        if quad.width <= 0.0 || quad.height <= 0.0 {
            continue;
        }
        let x0 = quad.x.max(clip.x);
        let y0 = quad.y.max(clip.y);
        let x1 = (quad.x + quad.width).min(clip_right);
        let y1 = (quad.y + quad.height).min(clip_bottom);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let start_x = x0.max(0.0).ceil() as u32;
        let start_y = y0.max(0.0).ceil() as u32;
        let end_x = x1.min(frame.width as f32).floor() as u32;
        let end_y = y1.min(frame.height as f32).floor() as u32;
        for py in start_y..end_y {
            let v = (py as f32 + 0.5 - quad.y) / quad.height;
            let src_y = ((quad.uv[1] + v * (quad.uv[3] - quad.uv[1])) * image.height as f32)
                .clamp(0.0, (image.height - 1) as f32) as u32;
            for px in start_x..end_x {
                let u = (px as f32 + 0.5 - quad.x) / quad.width;
                let src_x = ((quad.uv[0] + u * (quad.uv[2] - quad.uv[0])) * image.width as f32)
                    .clamp(0.0, (image.width - 1) as f32) as u32;
                let src = image.get_pixel(src_x, src_y);
                let alpha = (f32::from(src[3]) / 255.0) * quad.color[3];
                if alpha <= 0.0 {
                    continue;
                }
                let dst_offset = ((py * frame.width + px) as usize) * 4;
                for (channel, src_byte) in src.iter().enumerate().take(3) {
                    let src_channel = (f32::from(*src_byte) / 255.0) * quad.color[channel] * alpha;
                    let dst = f32::from(frame.pixels[dst_offset + channel]) / 255.0;
                    let blended = src_channel + dst * (1.0 - alpha);
                    frame.pixels[dst_offset + channel] = (blended * 255.0).round() as u8;
                }
                frame.pixels[dst_offset + 3] = 255;
            }
        }
    }
}

const TEXT_SHADER_SOURCE: &str = r"
struct Globals {
    resolution: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(0) @binding(1) var atlas_sampler: sampler;
@group(0) @binding(2) var<uniform> globals: Globals;

struct VertexIn {
    @location(0) position: vec2<f32>,
    @location(1) texcoord: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) texcoord: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(vertex: VertexIn) -> VertexOut {
    var out: VertexOut;
    let clip_x = vertex.position.x / globals.resolution.x * 2.0 - 1.0;
    let clip_y = 1.0 - vertex.position.y / globals.resolution.y * 2.0;
    out.clip_position = vec4<f32>(clip_x, clip_y, 0.0, 1.0);
    out.texcoord = vertex.texcoord;
    out.color = vertex.color;
    return out;
}

@fragment
fn fs_main(fs_in: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(atlas, atlas_sampler, fs_in.texcoord);
    let alpha = texel.a * fs_in.color.a;
    return vec4<f32>(fs_in.color.rgb * texel.rgb * alpha, alpha);
}
";

const TEXT_VERTEX_FLOATS: usize = 8;

const TEXT_VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 3] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 0,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 8,
        shader_location: 1,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x4,
        offset: 16,
        shader_location: 2,
    },
];

const TEXT_VERTEX_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: (TEXT_VERTEX_FLOATS * 4) as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &TEXT_VERTEX_ATTRIBUTES,
};

#[derive(Clone)]
pub struct GlyphResources {
    pub texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
    pub uniform: wgpu::Buffer,
}

const MIPMAP_SHADER_SOURCE: &str = r"
struct MipmapVertex {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@group(0) @binding(0) var source_tex: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;
@vertex
fn vs_mipmap(@builtin(vertex_index) index: u32) -> MipmapVertex {
    var corners = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: MipmapVertex;
    let corner = corners[index];
    out.clip_position = vec4<f32>(corner, 0.0, 1.0);
    out.uv = vec2<f32>((corner.x + 1.0) * 0.5, (1.0 - corner.y) * 0.5);
    return out;
}
@fragment
fn fs_mipmap(vertex: MipmapVertex) -> @location(0) vec4<f32> {
    return textureSampleLevel(source_tex, source_sampler, vertex.uv, 0.0);
}
";

fn lock_mipmap<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub(crate) struct MipmapResources {
    pipeline_layout: wgpu::PipelineLayout,
    bind_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipelines: Mutex<HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>>,
}

impl MipmapResources {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mipmap"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mipmap"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("mipmap"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline_layout,
            bind_layout,
            sampler,
            pipelines: Mutex::new(HashMap::new()),
        }
    }

    fn pipeline(&self, device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        let mut pipelines = lock_mipmap(&self.pipelines);
        if let Some(pipeline) = pipelines.get(&format) {
            return pipeline.clone();
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mipmap"),
            source: wgpu::ShaderSource::Wgsl(MIPMAP_SHADER_SOURCE.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mipmap"),
            layout: Some(&self.pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_mipmap"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_mipmap"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        pipelines.insert(format, pipeline.clone());
        pipeline
    }

    pub(crate) fn generate(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        format: wgpu::TextureFormat,
        levels: u32,
    ) {
        if levels <= 1 {
            return;
        }
        let pipeline = self.pipeline(device, format);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("mipmaps"),
        });
        for level in 1..levels {
            let source = texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some("mipmap-source"),
                base_mip_level: level - 1,
                mip_level_count: Some(1),
                ..Default::default()
            });
            let target = texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some("mipmap-target"),
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mipmap"),
                layout: &self.bind_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&source),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("mipmap"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bind_group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        queue.submit(Some(encoder.finish()));
    }
}

pub(crate) fn ui_color_sampler_descriptor() -> wgpu::SamplerDescriptor<'static> {
    wgpu::SamplerDescriptor {
        label: Some("ui-color"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    }
}

pub(crate) fn atlas_sampler_descriptor() -> wgpu::SamplerDescriptor<'static> {
    wgpu::SamplerDescriptor {
        label: Some("glyph_atlas"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    }
}

pub struct TextFrame<'a> {
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub view: &'a wgpu::TextureView,
    pub frame: Rect,
    pub clip: Rect,
}

pub struct TextPipeline {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    mipmaps: MipmapResources,
}

impl TextPipeline {
    fn create_text_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("text"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(16),
                    },
                    count: None,
                },
            ],
        })
    }

    fn text_blend_state() -> wgpu::BlendState {
        wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        }
    }

    fn create_text_pipeline(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        shader: &wgpu::ShaderModule,
        pipeline_layout: &wgpu::PipelineLayout,
        blend: wgpu::BlendState,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("text"),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(TEXT_VERTEX_LAYOUT)],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("text"),
            source: wgpu::ShaderSource::Wgsl(TEXT_SHADER_SOURCE.into()),
        });
        let bind_group_layout = Self::create_text_bind_group_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("text"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let blend = Self::text_blend_state();
        let pipeline = Self::create_text_pipeline(device, format, &shader, &pipeline_layout, blend);
        Self {
            pipeline,
            bind_group_layout,
            mipmaps: MipmapResources::new(device),
        }
    }

    pub fn upload_image(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        image: &Rgba8,
    ) -> GlyphResources {
        let resources = self.create_resources(device, image.width, image.height, "image");
        self.write_image(device, queue, &resources, image);
        resources
    }

    pub fn write_image(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        resources: &GlyphResources,
        image: &Rgba8,
    ) {
        if image.width == 0 || image.height == 0 {
            return;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &resources.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &image.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(image.width * 4),
                rows_per_image: Some(image.height),
            },
            wgpu::Extent3d {
                width: image.width,
                height: image.height,
                depth_or_array_layers: 1,
            },
        );
        let levels = resources.texture.mip_level_count();
        self.mipmaps.generate(
            device,
            queue,
            &resources.texture,
            wgpu::TextureFormat::Rgba8Unorm,
            levels,
        );
    }

    fn create_resources(
        &self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
        label: &str,
    ) -> GlyphResources {
        let width = width.max(1);
        let height = height.max(1);
        let levels = mip_level_count(width, height);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut sampler_desc = ui_color_sampler_descriptor();
        sampler_desc.label = Some(label);
        let sampler = device.create_sampler(&sampler_desc);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("image_globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        GlyphResources {
            texture,
            bind_group,
            uniform,
        }
    }

    fn upload_atlas_texture(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        atlas: &GlyphAtlas,
    ) -> wgpu::Texture {
        let width = atlas.image.width.max(1);
        let height = atlas.image.height.max(1);
        let levels = mip_level_count(width, height);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glyph_atlas"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        for row in 0..atlas.image.height {
            let start = (row * atlas.image.width) as usize * 4;
            let end = start + (atlas.image.width as usize) * 4;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: row, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &atlas.image.pixels[start..end],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: None,
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: atlas.image.width,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
        }
        self.mipmaps.generate(
            device,
            queue,
            &texture,
            wgpu::TextureFormat::Rgba8Unorm,
            levels,
        );
        texture
    }

    fn create_atlas_sampler(device: &wgpu::Device) -> wgpu::Sampler {
        device.create_sampler(&atlas_sampler_descriptor())
    }

    fn create_atlas_uniform(device: &wgpu::Device) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("text_globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn create_atlas_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        uniform: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glyph_atlas"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
            ],
        })
    }

    pub fn upload_atlas(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        atlas: &GlyphAtlas,
    ) -> GlyphResources {
        let texture = self.upload_atlas_texture(device, queue, atlas);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = Self::create_atlas_sampler(device);
        let uniform = Self::create_atlas_uniform(device);
        let bind_group = Self::create_atlas_bind_group(
            device,
            &self.bind_group_layout,
            &view,
            &sampler,
            &uniform,
        );
        GlyphResources {
            texture,
            bind_group,
            uniform,
        }
    }

    fn create_text_vertex_buffer(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vertices: &[f32],
    ) -> wgpu::Buffer {
        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("text_vertices"),
            size: ((vertices.len().max(1)) * 4) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !vertices.is_empty() {
            queue.write_buffer(&vertex_buffer, 0, bytemuck::cast_slice(vertices));
        }
        vertex_buffer
    }

    fn create_text_index_buffer(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        indices: &[u32],
    ) -> wgpu::Buffer {
        let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("text_indices"),
            size: ((indices.len().max(1)) * 4) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !indices.is_empty() {
            queue.write_buffer(&index_buffer, 0, bytemuck::cast_slice(indices));
        }
        index_buffer
    }

    fn text_scissor(clip: &Rect, frame_w: f32, frame_h: f32) -> Option<(u32, u32, u32, u32)> {
        let scissor_x = clip.x.max(0.0).min(frame_w) as u32;
        let scissor_y = clip.y.max(0.0).min(frame_h) as u32;
        let scissor_w = (clip.x + clip.width)
            .max(0.0)
            .min(frame_w)
            .max(scissor_x as f32) as u32
            - scissor_x;
        let scissor_h = (clip.y + clip.height)
            .max(0.0)
            .min(frame_h)
            .max(scissor_y as f32) as u32
            - scissor_y;
        if scissor_w == 0 || scissor_h == 0 {
            return None;
        }
        Some((scissor_x, scissor_y, scissor_w, scissor_h))
    }

    pub fn draw(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        resources: &GlyphResources,
        target: &mut TextFrame<'_>,
        quads: &[TexturedQuad],
    ) {
        let frame_w = target.frame.width;
        let frame_h = target.frame.height;
        if frame_w <= 0.0 || frame_h <= 0.0 {
            return;
        }
        let resolution = [frame_w, frame_h];
        queue.write_buffer(&resources.uniform, 0, bytemuck::cast_slice(&resolution));
        let (vertices, indices) = build_geometry(quads);
        let vertex_buffer = Self::create_text_vertex_buffer(device, queue, &vertices);
        let index_buffer = Self::create_text_index_buffer(device, queue, &indices);
        let Some((scissor_x, scissor_y, scissor_w, scissor_h)) =
            Self::text_scissor(&target.clip, frame_w, frame_h)
        else {
            return;
        };
        let mut pass = target
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("text"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target.view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &resources.bind_group, &[]);
        pass.set_scissor_rect(scissor_x, scissor_y, scissor_w, scissor_h);
        if !indices.is_empty() {
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
        }
    }
}

pub fn build_geometry(quads: &[TexturedQuad]) -> (Vec<f32>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(quads.len() * 4 * TEXT_VERTEX_FLOATS);
    let mut indices = Vec::with_capacity(quads.len() * 6);
    for (quad_index, quad) in quads.iter().enumerate() {
        let base = (quad_index * 4) as u32;
        let corners = [
            (quad.x, quad.y, quad.uv[0], quad.uv[1]),
            (quad.x + quad.width, quad.y, quad.uv[2], quad.uv[1]),
            (
                quad.x + quad.width,
                quad.y + quad.height,
                quad.uv[2],
                quad.uv[3],
            ),
            (quad.x, quad.y + quad.height, quad.uv[0], quad.uv[3]),
        ];
        for (x, y, u, v) in corners {
            vertices.extend_from_slice(&[x, y, u, v]);
            vertices.extend_from_slice(&quad.color);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_mask(width: u32, height: u32, alpha: u8) -> Vec<u8> {
        vec![alpha; (width * height) as usize]
    }

    #[test]
    fn atlas_pack_fills_rows_then_wraps() {
        let mut atlas = GlyphAtlas::new(16, 16);
        let first = atlas.pack(8, 4);
        let second = atlas.pack(7, 6);
        let third = atlas.pack(8, 4);
        assert_eq!(
            first,
            Some(AtlasRegion {
                x: 0,
                y: 0,
                width: 8,
                height: 4
            })
        );
        assert_eq!(
            second,
            Some(AtlasRegion {
                x: 9,
                y: 0,
                width: 7,
                height: 6
            })
        );
        assert_eq!(
            third,
            Some(AtlasRegion {
                x: 0,
                y: 7,
                width: 8,
                height: 4
            })
        );
        assert_eq!(atlas.pack(17, 1), None);
        assert_eq!(atlas.pack(1, 17), None);
    }

    #[test]
    fn atlas_pack_reports_overflow() {
        let mut atlas = GlyphAtlas::new(8, 4);
        assert!(atlas.pack(8, 4).is_some());
        assert_eq!(atlas.pack(1, 1), None);
        assert_eq!(atlas.pack(0, 1), None);
    }

    #[test]
    fn atlas_blit_writes_alpha_mask() -> Result<(), Box<dyn std::error::Error>> {
        let mut atlas = GlyphAtlas::new(4, 4);
        let region = atlas.pack(2, 2).ok_or("pack failed")?;
        atlas.blit_mask(region, &solid_mask(2, 2, 128));
        let pixel = atlas.image.get_pixel(1, 1);
        assert_eq!(pixel, [255, 255, 255, 128]);
        let outside = atlas.image.get_pixel(3, 3);
        assert_eq!(outside, [0, 0, 0, 0]);
        Ok(())
    }

    #[test]
    fn atlas_uv_maps_region() {
        let atlas = GlyphAtlas::new(8, 4);
        let uv = atlas.uv(AtlasRegion {
            x: 2,
            y: 1,
            width: 2,
            height: 2,
        });
        assert_eq!(uv, [0.25, 0.25, 0.5, 0.75]);
    }

    fn synthetic_atlas() -> Result<(GlyphAtlas, AtlasRegion), Box<dyn std::error::Error>> {
        let mut atlas = GlyphAtlas::new(4, 4);
        let region = atlas.pack(2, 2).ok_or("pack failed")?;
        atlas.blit_mask(region, &solid_mask(2, 2, 255));
        Ok((atlas, region))
    }

    fn solid_quad(x: f32, y: f32, size: f32, uv: [f32; 4], color: [f32; 4]) -> TexturedQuad {
        TexturedQuad {
            x,
            y,
            width: size,
            height: size,
            uv,
            color,
        }
    }

    #[test]
    fn draw_text_applies_quad_color() -> Result<(), Box<dyn std::error::Error>> {
        let (atlas, region) = synthetic_atlas()?;
        let uv = atlas.uv(region);
        let quad = solid_quad(0.0, 0.0, 2.0, uv, [1.0, 0.0, 0.0, 1.0]);
        let mut frame = Rgba8::new(2, 2);
        draw_text(
            &mut frame,
            &atlas,
            &[quad],
            Rect {
                x: 0.0,
                y: 0.0,
                width: 2.0,
                height: 2.0,
            },
        );
        assert_eq!(frame.get_pixel(0, 0), [255, 0, 0, 255]);
        assert_eq!(frame.get_pixel(1, 1), [255, 0, 0, 255]);
        Ok(())
    }

    #[test]
    fn draw_text_honors_clip_rect() -> Result<(), Box<dyn std::error::Error>> {
        let (atlas, region) = synthetic_atlas()?;
        let uv = atlas.uv(region);
        let quad = solid_quad(0.0, 0.0, 4.0, uv, [0.0, 0.0, 1.0, 1.0]);
        let mut frame = Rgba8::new(4, 4);
        for y in 0..4 {
            for x in 0..4 {
                let offset = ((y * 4 + x) * 4) as usize;
                frame.pixels[offset] = 10;
                frame.pixels[offset + 1] = 20;
                frame.pixels[offset + 2] = 30;
                frame.pixels[offset + 3] = 255;
            }
        }
        draw_text(
            &mut frame,
            &atlas,
            &[quad],
            Rect {
                x: 1.0,
                y: 1.0,
                width: 1.0,
                height: 1.0,
            },
        );
        assert_eq!(frame.get_pixel(1, 1), [0, 0, 255, 255]);
        assert_eq!(frame.get_pixel(0, 0), [10, 20, 30, 255]);
        assert_eq!(frame.get_pixel(3, 3), [10, 20, 30, 255]);
        assert_eq!(frame.get_pixel(2, 1), [10, 20, 30, 255]);
        Ok(())
    }

    #[test]
    fn draw_text_alpha_blends_over_background() -> Result<(), Box<dyn std::error::Error>> {
        let mut atlas = GlyphAtlas::new(4, 4);
        let region = atlas.pack(2, 2).ok_or("pack failed")?;
        atlas.blit_mask(region, &solid_mask(2, 2, 128));
        let uv = atlas.uv(region);
        let quad = solid_quad(0.0, 0.0, 2.0, uv, [1.0, 1.0, 1.0, 1.0]);
        let mut frame = Rgba8::new(2, 2);
        for y in 0..2 {
            for x in 0..2 {
                let offset = ((y * 2 + x) * 4) as usize;
                frame.pixels[offset] = 100;
                frame.pixels[offset + 1] = 100;
                frame.pixels[offset + 2] = 100;
                frame.pixels[offset + 3] = 255;
            }
        }
        draw_text(
            &mut frame,
            &atlas,
            &[quad],
            Rect {
                x: 0.0,
                y: 0.0,
                width: 2.0,
                height: 2.0,
            },
        );
        let pixel = frame.get_pixel(0, 0);
        assert_eq!(pixel[0], 178);
        Ok(())
    }

    #[test]
    fn layout_of_empty_text_has_no_glyphs() {
        let mut fonts = FontLibrary::new();
        let style = TextStyle::new(16.0, 20.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_text(&mut fonts, "", Some(100.0), &style);
        assert!(layout.glyphs.is_empty());
        assert_eq!(layout.width, 0.0);
        assert_eq!(layout.height, 20.0);
    }

    #[test]
    fn shaping_layout_and_atlas_are_deterministic() {
        let mut fonts = FontLibrary::new();
        if !fonts.load_system_fonts() {
            return;
        }
        let style = TextStyle::new(24.0, 30.0, [1.0, 1.0, 1.0, 1.0]);
        let first = layout_text(&mut fonts, "Hello, world!", None, &style);
        let second = layout_text(&mut fonts, "Hello, world!", None, &style);
        assert_eq!(first, second);
        assert!(!first.glyphs.is_empty());
        assert!(first.width > 0.0);
        assert!(first.height > 0.0);

        let wide = layout_text(&mut fonts, "hello world hello", Some(10000.0), &style);
        let narrow = layout_text(&mut fonts, "hello world hello", Some(60.0), &style);
        let wide_lines = wide
            .glyphs
            .iter()
            .map(|g| g.baseline_y.to_bits())
            .collect::<std::collections::BTreeSet<_>>();
        let narrow_lines = narrow
            .glyphs
            .iter()
            .map(|g| g.baseline_y.to_bits())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(wide_lines.len(), 1);
        assert!(narrow_lines.len() > 1);

        let mut cache = SwashCache::new();
        let mut atlas_a = GlyphAtlas::new(256, 256);
        let quads_a = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas_a, &first);
        let mut atlas_b = GlyphAtlas::new(256, 256);
        let quads_b = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas_b, &first);
        assert!(!quads_a.is_empty());
        assert_eq!(quads_a, quads_b);
        assert_eq!(atlas_a, atlas_b);
        assert!(atlas_a.image.pixels.chunks_exact(4).any(|px| px[3] > 0));
    }

    #[test]
    fn smoke_packs_one_glyph_into_atlas() -> Result<(), Box<dyn std::error::Error>> {
        let mut fonts = FontLibrary::new();
        if !fonts.load_system_fonts() {
            return Ok(());
        }
        let style = TextStyle::new(32.0, 40.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_text(&mut fonts, "A", None, &style);
        assert_eq!(layout.glyphs.len(), 1);
        let mut cache = SwashCache::new();
        let mut atlas = GlyphAtlas::new(64, 64);
        let quads = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas, &layout);
        assert_eq!(quads.len(), 1);
        let region = atlas
            .region(&layout.glyphs[0].cache_key)
            .ok_or("the atlas holds no region for the shaped glyph")?;
        assert!(region.width > 0 && region.height > 0);
        assert!(atlas.image.pixels.chunks_exact(4).any(|px| px[3] > 0));
        Ok(())
    }

    fn measure_phrase_ink(
        quads: &[TexturedQuad],
        atlas: &GlyphAtlas,
        columns: usize,
    ) -> (usize, usize, usize, Vec<bool>) {
        let mut inked_columns = vec![false; columns];
        let mut inked = 0usize;
        let mut blank = 0usize;
        let mut partial = 0usize;
        for quad in quads {
            let region_x = (quad.uv[0] * atlas.image.width as f32).round() as u32;
            let region_y = (quad.uv[1] * atlas.image.height as f32).round() as u32;
            let region_width =
                ((quad.uv[2] - quad.uv[0]) * atlas.image.width as f32).round() as u32;
            let region_height =
                ((quad.uv[3] - quad.uv[1]) * atlas.image.height as f32).round() as u32;
            for row in 0..region_height {
                for col in 0..region_width {
                    let alpha = atlas.image.get_pixel(region_x + col, region_y + row)[3];
                    let column = (quad.x + col as f32).floor() as usize;
                    if column >= inked_columns.len() {
                        continue;
                    }
                    if alpha == 0 {
                        blank += 1;
                    } else {
                        inked_columns[column] = true;
                        if alpha == 255 {
                            inked += 1;
                        } else {
                            partial += 1;
                        }
                    }
                }
            }
        }
        (inked, blank, partial, inked_columns)
    }

    #[test]
    fn shaped_phrase_coverage_is_letterform_like() -> Result<(), Box<dyn std::error::Error>> {
        let mut fonts = FontLibrary::new();
        if !fonts.load_system_fonts() {
            return Err("no system fonts are available to shape the HUD phrase".into());
        }
        let style = TextStyle::new(28.0, 28.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_text(&mut fonts, "Score: 0/4", None, &style);
        let mut cache = SwashCache::new();
        let mut atlas = GlyphAtlas::new(1024, 1024);
        let quads = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas, &layout);
        assert!(!quads.is_empty(), "the phrase produced no glyph quads");
        let columns = layout.width.ceil() as usize;
        let (inked, blank, partial, inked_columns) = measure_phrase_ink(&quads, &atlas, columns);
        assert!(inked + partial > 0, "the shaped phrase carries no ink");
        assert!(
            blank > 0,
            "the shaped phrase fills every glyph pixel, which means solid blocks"
        );
        assert!(
            partial > 0,
            "the shaped mask is uniformly opaque, which means solid blocks"
        );
        assert!(
            inked_columns.iter().any(|column| *column),
            "no text column carries ink"
        );
        assert!(
            inked_columns.iter().any(|column| !*column),
            "every text column carries ink, which means solid blocks"
        );
        Ok(())
    }

    fn is_bundled_face(db: &fontdb::Database, id: fontdb::ID) -> bool {
        db.with_face_data(id, |data, _index| data == BUNDLED_FONT)
            .unwrap_or(false)
    }

    fn shapes_with_the_bundled_font(fonts: &FontLibrary, layout: &TextLayout) -> bool {
        layout
            .glyphs
            .iter()
            .all(|glyph| is_bundled_face(fonts.system.db(), glyph.cache_key.font_id))
    }

    #[test]
    fn bundled_font_shapes_text_without_system_fonts() -> Result<(), Box<dyn std::error::Error>> {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        fonts.set_family(Some(BUNDLED_FONT_FAMILY));
        assert!(
            fonts
                .system
                .db()
                .faces()
                .all(|face| matches!(&face.source, fontdb::Source::Binary(_))),
            "the library must hold the bundled font alone"
        );
        let style = TextStyle::new(28.0, 28.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_text(&mut fonts, "Score: 0/4", None, &style);
        assert!(
            !layout.glyphs.is_empty(),
            "the phrase shaped into no glyphs"
        );
        assert!(
            shapes_with_the_bundled_font(&fonts, &layout),
            "the phrase was not shaped with the bundled font"
        );
        let mut cache = SwashCache::new();
        let mut atlas = GlyphAtlas::new(1024, 1024);
        let quads = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas, &layout);
        assert!(!quads.is_empty(), "the phrase produced no glyph quads");
        assert!(atlas.image.pixels.chunks_exact(4).any(|px| px[3] > 0));
        Ok(())
    }

    #[test]
    fn bundled_font_wins_over_the_system_fonts() -> Result<(), Box<dyn std::error::Error>> {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        fonts.set_family(Some(BUNDLED_FONT_FAMILY));
        let faces_before = fonts.system.db().faces().count();
        fonts.load_system_fonts();
        if fonts.system.db().faces().count() == faces_before {
            return Ok(());
        }
        let style = TextStyle::new(28.0, 28.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_text(&mut fonts, "Score: 0/4", None, &style);
        assert!(
            !layout.glyphs.is_empty(),
            "the phrase shaped into no glyphs"
        );
        assert!(
            shapes_with_the_bundled_font(&fonts, &layout),
            "a system font won the glyphs the bundled font has"
        );
        Ok(())
    }

    #[test]
    fn glyph_packing_reuses_atlas_regions() {
        let mut fonts = FontLibrary::new();
        if !fonts.load_system_fonts() {
            return;
        }
        let style = TextStyle::new(18.0, 24.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_text(&mut fonts, "aaaa", None, &style);
        let mut cache = SwashCache::new();
        let mut atlas = GlyphAtlas::new(256, 256);
        let quads_first = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas, &layout);
        let region_count = atlas.regions.len();
        let quads_second = shape_glyph_quads(&mut fonts, &mut cache, &mut atlas, &layout);
        assert_eq!(quads_first, quads_second);
        assert_eq!(atlas.regions.len(), region_count);
        assert!(region_count < quads_first.len() || quads_first.len() <= 4);
    }

    #[test]
    fn default_layout_box_matches_legacy_layout_text_glyph_for_glyph() {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let legacy = layout_text(&mut fonts, "Score 0", None, &style);
        let boxed = layout_text_in_box(
            &mut fonts,
            "Score 0",
            &TextLayoutBox {
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 320.0,
                    height: 28.0,
                },
                ..TextLayoutBox::default()
            },
            &style,
        );
        assert_eq!(legacy.glyphs, boxed.glyphs);
    }

    #[test]
    fn layout_box_wraps_lines_when_wrap_is_enabled() {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let phrase = "Score 1000 Combo x4 Time 12.3";
        let unwrapped = layout_text_in_box(
            &mut fonts,
            phrase,
            &TextLayoutBox {
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 80.0,
                    height: 80.0,
                },
                wrap: false,
                ..TextLayoutBox::default()
            },
            &style,
        );
        let wrapped = layout_text_in_box(
            &mut fonts,
            phrase,
            &TextLayoutBox {
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 80.0,
                    height: 80.0,
                },
                wrap: true,
                max_width: Some(80.0),
                ..TextLayoutBox::default()
            },
            &style,
        );
        let unwrapped_baselines = unwrapped
            .glyphs
            .iter()
            .map(|g| g.baseline_y.to_bits())
            .collect::<std::collections::BTreeSet<_>>();
        let wrapped_baselines = wrapped
            .glyphs
            .iter()
            .map(|g| g.baseline_y.to_bits())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(unwrapped_baselines.len(), 1);
        assert!(wrapped_baselines.len() >= 2);
    }

    #[test]
    fn layout_box_aligns_horizontally_and_vertically() {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            width: 200.0,
            height: 100.0,
        };
        let top_left = layout_text_in_box(
            &mut fonts,
            "PLAY",
            &TextLayoutBox {
                rect,
                horizontal_align: HorizontalAlign::Left,
                vertical_align: VerticalAlign::Top,
                ..TextLayoutBox::default()
            },
            &style,
        );
        let center_middle = layout_text_in_box(
            &mut fonts,
            "PLAY",
            &TextLayoutBox {
                rect,
                horizontal_align: HorizontalAlign::Center,
                vertical_align: VerticalAlign::Middle,
                ..TextLayoutBox::default()
            },
            &style,
        );
        let bottom_right = layout_text_in_box(
            &mut fonts,
            "PLAY",
            &TextLayoutBox {
                rect,
                horizontal_align: HorizontalAlign::Right,
                vertical_align: VerticalAlign::Bottom,
                ..TextLayoutBox::default()
            },
            &style,
        );
        assert!(top_left.glyphs[0].x < center_middle.glyphs[0].x);
        assert!(center_middle.glyphs[0].x < bottom_right.glyphs[0].x);
        assert!(top_left.glyphs[0].y < center_middle.glyphs[0].y);
        assert!(center_middle.glyphs[0].y < bottom_right.glyphs[0].y);
    }

    #[test]
    fn layout_box_scales_line_height_by_line_spacing() {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        let style = TextStyle::new(16.0, 16.0, [1.0, 1.0, 1.0, 1.0]);
        let single_spaced = layout_text_in_box(
            &mut fonts,
            "Line A\nLine B",
            &TextLayoutBox {
                line_spacing: 1.0,
                ..TextLayoutBox::default()
            },
            &style,
        );
        let double_spaced = layout_text_in_box(
            &mut fonts,
            "Line A\nLine B",
            &TextLayoutBox {
                line_spacing: 2.0,
                ..TextLayoutBox::default()
            },
            &style,
        );
        let max_y_single = single_spaced
            .glyphs
            .iter()
            .map(|g| g.baseline_y)
            .fold(0.0f32, f32::max);
        let max_y_double = double_spaced
            .glyphs
            .iter()
            .map(|g| g.baseline_y)
            .fold(0.0f32, f32::max);
        assert!(max_y_double > max_y_single * 1.4);
    }
}

#[cfg(test)]
mod rich_text_tests {
    use super::*;

    fn test_fonts() -> FontLibrary {
        let mut fonts = FontLibrary::new();
        assert!(fonts.load_bundled_font());
        fonts
    }

    #[test]
    fn parse_splits_bold_italic_and_color_spans() {
        let spans =
            parse_rich_spans("plain <b>bold <i>both</i></b> <color=#FF8800>warm</color> end");
        assert_eq!(spans.len(), 6);
        assert_eq!(spans[0].0, "plain ");
        assert_eq!(spans[0].1, RichSpanStyle::default());
        assert_eq!(spans[1].0, "bold ");
        assert!(spans[1].1.bold && !spans[1].1.italic);
        assert_eq!(spans[2].0, "both");
        assert!(spans[2].1.bold && spans[2].1.italic);
        assert_eq!(spans[3].0, " ");
        assert_eq!(spans[3].1, RichSpanStyle::default());
        assert_eq!(spans[4].0, "warm");
        let expected = [1.0, 0x88 as f32 / 255.0, 0.0, 1.0];
        assert_eq!(spans[4].1.color, Some(expected));
        assert_eq!(spans[5].0, " end");
        assert_eq!(spans[5].1, RichSpanStyle::default());
    }

    #[test]
    fn parse_leaves_unknown_tags_literal() {
        let spans = parse_rich_spans("a<size=12>b</size><color=red>c");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].0, "a<size=12>b</size><color=red>c");
    }

    #[test]
    fn parse_supports_eight_digit_color_alpha() {
        let spans = parse_rich_spans("<color=#00FF0080>x</color>");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].1.color, Some([0.0, 1.0, 0.0, 0x80 as f32 / 255.0]));
    }

    #[test]
    fn strip_rich_tags_removes_markup_only() {
        assert_eq!(
            strip_rich_tags("<b>bold</b> <color=#FF0000>x</color>"),
            "bold x"
        );
        assert_eq!(strip_rich_tags("plain"), "plain");
    }

    #[test]
    fn color_spans_yield_distinct_glyph_colors_in_layout() {
        let mut fonts = test_fonts();
        let spans = parse_rich_spans("ab <color=#00FF00>cd</color>");
        let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_rich_text(&mut fonts, &spans, None, &style);
        assert!(!layout.glyphs.is_empty());
        let has_green = layout
            .glyphs
            .iter()
            .any(|glyph| glyph.color == [0.0, 1.0, 0.0, 1.0]);
        let has_default = layout
            .glyphs
            .iter()
            .any(|glyph| glyph.color == [1.0, 1.0, 1.0, 1.0]);
        assert!(has_green, "green span color missing");
        assert!(has_default, "default color missing");
    }

    #[test]
    fn bold_and_italic_spans_shape_into_runs() {
        let mut fonts = test_fonts();
        let spans = parse_rich_spans("<b>bold</b><i>it</i>plain");
        assert!(spans[0].1.bold && !spans[0].1.italic);
        assert!(spans[1].1.italic && !spans[1].1.bold);
        assert!(!spans[2].1.bold && !spans[2].1.italic);
        let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_rich_text(&mut fonts, &spans, None, &style);
        assert_eq!(layout.glyphs.len(), "bolditplain".len());
        let boxed = layout_rich_text_in_box(
            &mut fonts,
            &spans,
            &TextLayoutBox {
                wrap: true,
                max_width: Some(40.0),
                ..TextLayoutBox::default()
            },
            &style,
        );
        assert!(!boxed.glyphs.is_empty());
        assert!(boxed.height > style.line_height);
    }
}

#[cfg(test)]
mod font_family_tests {
    use super::*;

    #[test]
    fn named_font_family_resolves_and_shapes_with_that_family() {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        assert!(fonts.resolve_family(BUNDLED_FONT_FAMILY));
        assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
        assert!(fonts.diagnostic().is_none());
        let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_text(&mut fonts, "Hello", None, &style);
        assert!(!layout.glyphs.is_empty());
        let face = fonts.system.db().face(layout.glyphs[0].cache_key.font_id);
        assert!(
            face.is_some_and(|face| face
                .families
                .iter()
                .any(|(name, _)| name == BUNDLED_FONT_FAMILY)),
            "the glyphs were not shaped with the resolved family"
        );
    }

    #[test]
    fn missing_font_family_falls_back_to_the_bundled_font_with_a_diagnostic() {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        assert!(!fonts.resolve_family("No Such Project Font"));
        assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
        let diagnostic = fonts.diagnostic().unwrap_or_default();
        assert!(
            diagnostic.contains("No Such Project Font"),
            "the diagnostic must name the missing font: {diagnostic}"
        );
        let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_text(&mut fonts, "Hello", None, &style);
        assert!(!layout.glyphs.is_empty());
    }

    #[test]
    fn registered_project_font_resolves_under_its_declared_family() {
        assert!(register_project_font("Project Sans", BUNDLED_FONT.to_vec()));
        let mut fonts = FontLibrary::new();
        assert!(fonts.resolve_family("Project Sans"));
        assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
        assert!(fonts.has_family(BUNDLED_FONT_FAMILY));
        let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_text(&mut fonts, "Hello", None, &style);
        assert!(!layout.glyphs.is_empty());
    }

    #[test]
    fn text_libraries_adopt_a_family_activated_after_construction() {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        assert!(register_project_font(
            "Late Project Font",
            BUNDLED_FONT.to_vec()
        ));
        set_active_font_family("Late Project Font");
        fonts.sync_active_family();
        // The alias resolves to the effective face family the library holds.
        assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
        assert!(fonts.has_family(BUNDLED_FONT_FAMILY));
        let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = layout_text(&mut fonts, "Hello", None, &style);
        assert!(!layout.glyphs.is_empty());

        // Clearing the active family must not reset an already-resolved library.
        set_active_font_family("");
        fonts.sync_active_family();
        assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
        set_active_font_family("");
    }

    #[test]
    fn per_item_font_family_restores_the_previous_selection() {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        fonts.set_family(Some(BUNDLED_FONT_FAMILY));
        let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let layout = with_item_font_family(&mut fonts, Some("No Such Project Font"), |fonts| {
            layout_text(fonts, "Hello", None, &style)
        });
        assert!(!layout.glyphs.is_empty());
        assert_eq!(
            fonts.family(),
            Some(BUNDLED_FONT_FAMILY),
            "the scoped selection must not leak into the library"
        );
        let diagnostic = fonts.diagnostic().unwrap_or_default();
        assert!(
            diagnostic.contains("No Such Project Font"),
            "the diagnostic must name the missing font: {diagnostic}"
        );
    }

    #[test]
    fn items_without_a_font_family_keep_the_library_family() {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        fonts.set_family(Some(BUNDLED_FONT_FAMILY));
        let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
        let before = layout_text(&mut fonts, "Hello", None, &style);
        let after = with_item_font_family(&mut fonts, None, |fonts| {
            layout_text(fonts, "Hello", None, &style)
        });
        assert_eq!(
            before, after,
            "an item without a family must shape exactly as before"
        );
        assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
    }
}
