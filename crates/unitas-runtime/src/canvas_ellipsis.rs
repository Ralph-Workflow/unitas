//! Ellipsis overflow for canvas text.
//!
//! A rect overflows on its width edge, on its height edge, or on both. The
//! runtime resolves both edges here, so the drawn text always carries the
//! ellipsis at the last visible position instead of the overflowing content.

use unitas_render::glyphs::strip_rich_tags;

use super::helpers::measure_text_preferred;
use super::{HorizontalWrapMode, TextLayoutConfig, measure_text_line_width};

/// The glyph that marks the truncated end of the text.
pub const ELLIPSIS: &str = "\u{2026}";

/// The font the text is shaped with.
struct Shaping<'a> {
    font_size: f32,
    family: Option<&'a str>,
    rich_text: bool,
}

impl Shaping<'_> {
    /// The width of the text as it is drawn, with the rich-text tags removed.
    fn visible_width(&self, content: &str) -> f32 {
        if self.rich_text {
            measure_text_line_width(&strip_rich_tags(content), self.font_size, self.family)
        } else {
            measure_text_line_width(content, self.font_size, self.family)
        }
    }

    /// The largest prefix of `content` that leaves room for the ellipsis
    /// inside `available_width`.
    fn prefix_within<'a>(&self, content: &'a str, available_width: f32) -> &'a str {
        let ellipsis_width = measure_text_line_width(ELLIPSIS, self.font_size, self.family);
        let budget = available_width - ellipsis_width;
        if budget <= 0.0 {
            // The rect is narrower than the ellipsis itself, so the ellipsis is
            // the only text that can mark the truncation.
            return "";
        }
        let boundaries = ellipsis_boundaries(content, self.rich_text);
        let mut low = 0usize;
        let mut high = boundaries.len();
        while low + 1 < high {
            let mid = (low + high) / 2;
            let prefix = &content[..boundaries[mid]];
            if self.visible_width(prefix) <= budget {
                low = mid;
            } else {
                high = mid;
            }
        }
        &content[..boundaries[low]]
    }

    /// Truncates the content to the largest prefix that fits `available_width`
    /// and appends the ellipsis. `None` means the content already fits.
    fn truncate(&self, content: &str, available_width: f32) -> Option<String> {
        if content.is_empty() {
            return None;
        }
        if self.visible_width(content) <= available_width {
            return None;
        }
        Some(self.mark_truncated(content, available_width))
    }

    /// Truncates the content to the largest prefix that fits `available_width`
    /// with room for the ellipsis and appends the ellipsis even when the
    /// content already fits the width.
    fn mark_truncated(&self, content: &str, available_width: f32) -> String {
        let prefix = self.prefix_within(content, available_width);
        format!("{prefix}{ELLIPSIS}")
    }
}

/// Resolves the text drawn for a rect whose overflow mode is ellipsis.
pub(super) fn ellipsize_text(
    content: &str,
    font_size: f32,
    family: Option<&str>,
    rich_text: bool,
    rect_px: [f32; 4],
    layout: &TextLayoutConfig,
) -> String {
    if content.is_empty() {
        return String::new();
    }
    let shaping = Shaping {
        font_size,
        family,
        rich_text,
    };
    let shaped = shaped_size(&shaping, content, layout, rect_px);
    if shaped[1] > rect_px[3] {
        return height_truncated_text(&shaping, content, layout, rect_px);
    }
    if layout.horizontal_overflow == HorizontalWrapMode::Wrap {
        // Wrapped lines each fit the rect width, so only the height can overflow.
        return content.to_string();
    }
    truncate_with_ellipsis(content, font_size, family, rich_text, rect_px[2])
        .unwrap_or_else(|| content.to_string())
}

/// Truncates `content` to the largest prefix that fits `available_width` and
/// appends the ellipsis. `None` means the content already fits.
pub(super) fn truncate_with_ellipsis(
    content: &str,
    font_size: f32,
    family: Option<&str>,
    rich_text: bool,
    available_width: f32,
) -> Option<String> {
    let shaping = Shaping {
        font_size,
        family,
        rich_text,
    };
    shaping.truncate(content, available_width)
}

/// Keeps the lines that fit the rect height and marks the last kept line.
fn height_truncated_text(
    shaping: &Shaping<'_>,
    content: &str,
    layout: &TextLayoutConfig,
    rect_px: [f32; 4],
) -> String {
    let line_height = (shaping.font_size * layout.line_spacing).max(1.0);
    let fitting_lines = ((rect_px[3] / line_height).floor() as usize).max(1);
    let bounds = word_bounds(content, shaping.rich_text);
    let head_end = last_bound_within(
        shaping,
        content,
        layout,
        rect_px,
        &bounds,
        fitting_lines - 1,
    );
    let kept_end = last_bound_within(shaping, content, layout, rect_px, &bounds, fitting_lines);
    let head = &content[..head_end];
    let cut = if kept_end > head_end {
        kept_end
    } else {
        // No whole word fits the kept lines, so the text is cut inside a word.
        largest_prefix_within_height(
            shaping,
            content,
            layout,
            rect_px,
            fitting_lines as f32 * line_height,
        )
    };
    let last_line = content[head_end..cut.max(head_end)].trim_end_matches([' ', '\n', '\r', '\t']);
    let marked = shaping.mark_truncated(last_line, rect_px[2]);
    format!("{head}{marked}")
}

/// The end of the largest prefix that shapes within `limit` pixels of height.
fn largest_prefix_within_height(
    shaping: &Shaping<'_>,
    content: &str,
    layout: &TextLayoutConfig,
    rect_px: [f32; 4],
    limit: f32,
) -> usize {
    let boundaries = ellipsis_boundaries(content, shaping.rich_text);
    let mut low = 0usize;
    let mut high = boundaries.len();
    while low + 1 < high {
        let mid = (low + high) / 2;
        let prefix = &content[..boundaries[mid]];
        if shaped_size(shaping, prefix, layout, rect_px)[1] <= limit {
            low = mid;
        } else {
            high = mid;
        }
    }
    boundaries[low]
}

/// The largest word boundary whose prefix shapes within `max_lines` lines.
fn last_bound_within(
    shaping: &Shaping<'_>,
    content: &str,
    layout: &TextLayoutConfig,
    rect_px: [f32; 4],
    bounds: &[usize],
    max_lines: usize,
) -> usize {
    let line_height = (shaping.font_size * layout.line_spacing).max(1.0);
    let limit = max_lines as f32 * line_height;
    let mut low = 0usize;
    let mut high = bounds.len();
    while low < high {
        let mid = (low + high) / 2;
        let prefix = &content[..bounds[mid]];
        if shaped_size(shaping, prefix, layout, rect_px)[1] <= limit {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    bounds[low.saturating_sub(1)]
}

/// The size the content shapes to inside the rect.
fn shaped_size(
    shaping: &Shaping<'_>,
    content: &str,
    layout: &TextLayoutConfig,
    rect_px: [f32; 4],
) -> [f32; 2] {
    measure_text_preferred(
        content,
        shaping.font_size,
        [1.0, 1.0, 1.0, 1.0],
        shaping.family,
        shaping.rich_text,
        *layout,
        [rect_px[2], rect_px[3]],
    )
}

/// The byte offsets at which the text breaks into words.
fn word_bounds(content: &str, rich_text: bool) -> Vec<usize> {
    let mut bounds = vec![0];
    let mut in_tag = false;
    for (index, ch) in content.char_indices() {
        if rich_text {
            if ch == '<' {
                in_tag = true;
            } else if ch == '>' {
                in_tag = false;
            }
        }
        if !in_tag && (ch == ' ' || ch == '\n') {
            bounds.push(index + ch.len_utf8());
        }
    }
    bounds.push(content.len());
    bounds
}

/// The byte offsets at which the text can be cut without splitting a tag.
fn ellipsis_boundaries(content: &str, rich_text: bool) -> Vec<usize> {
    if !rich_text {
        let mut boundaries = Vec::with_capacity(content.chars().count() + 1);
        boundaries.push(0);
        boundaries.extend(
            content
                .char_indices()
                .map(|(index, ch)| index + ch.len_utf8()),
        );
        return boundaries;
    }
    let mut boundaries = Vec::with_capacity(content.chars().count() + 1);
    let mut in_tag = false;
    for (index, ch) in content.char_indices() {
        if !in_tag {
            boundaries.push(index);
        }
        if ch == '<' {
            in_tag = true;
        } else if ch == '>' {
            in_tag = false;
        }
    }
    boundaries.push(content.len());
    boundaries
}
