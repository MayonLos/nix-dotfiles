//! Grapheme-safe text measurement and clipping.
//!
//! Every helper works in terminal cells: a Han glyph occupies two cells and an
//! emoji cluster must never be split across the clip boundary. Applications and
//! widgets share this single implementation so a table cell, a card title and a
//! footer hint all truncate identically.

use ratatui::{
    layout::Alignment,
    text::{Line, Span},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Cell width of a string. Narrowing wrapper around [`UnicodeWidthStr`] so call
/// sites do not import the trait just to measure a label.
pub fn width(text: &str) -> usize {
    text.width()
}

/// Clip by terminal cells, never by UTF-8 bytes (a Han glyph occupies two).
///
/// The result is at most `width` cells wide; when clipping happens the last
/// cell is an ellipsis so the reader knows the value continues.
pub fn clip(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.into();
    }
    if width == 0 {
        return String::new();
    }
    let mut used = 0;
    let mut out = String::new();
    for grapheme in text.graphemes(true) {
        let cells = grapheme.width();
        if used + cells > width - 1 {
            break;
        }
        out.push_str(grapheme);
        used += cells;
    }
    out.push('…');
    out
}

/// Total cell width of a styled line.
pub fn line_width(line: &Line<'_>) -> usize {
    line.spans
        .iter()
        .map(|span| span.content.as_ref().width())
        .sum()
}

/// Clip a styled line to `width` cells. Styles and alignment are preserved and
/// only whole grapheme clusters are copied, so CJK text is never torn.
pub fn clip_line(line: Line<'static>, width: usize) -> Line<'static> {
    // Fitting rows are the norm while scrolling; skip rebuilding every span
    // String when nothing needs clipping.
    if line_width(&line) <= width {
        return line;
    }
    let mut remaining = width;
    let mut spans = Vec::new();
    for span in line.spans {
        let mut text = String::new();
        for grapheme in span.content.graphemes(true) {
            let cells = grapheme.width();
            if cells > remaining {
                break;
            }
            text.push_str(grapheme);
            remaining -= cells;
        }
        if !text.is_empty() {
            spans.push(Span::styled(text, span.style));
        }
        if remaining == 0 {
            break;
        }
    }
    Line {
        spans,
        style: line.style,
        alignment: line.alignment,
    }
}

/// Clip `text` to `width` cells and pad it according to `alignment` (`Left`
/// omits trailing padding). Used by manual column layouts where a widget cannot
/// apply alignment itself.
pub fn align(text: &str, width: usize, alignment: Alignment) -> String {
    let text = clip(text, width);
    let padding = width.saturating_sub(text.width());
    match alignment {
        Alignment::Right => format!("{}{text}", " ".repeat(padding)),
        Alignment::Center => {
            let left = padding / 2;
            format!("{}{text}{}", " ".repeat(left), " ".repeat(padding - left))
        }
        Alignment::Left => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::{Color, Style};

    #[test]
    fn emoji_clusters_are_never_split() {
        for text in ["🇭🇰 香港", "👩‍💻工程师", "e\u{301}xyz", "🏳️‍🌈节点"]
        {
            for width in 0..12 {
                let clipped = clip(text, width);
                assert!(clipped.width() <= width);
                if let Some(prefix) = clipped.strip_suffix('…') {
                    assert!(text.grapheme_indices(true).any(|(i, _)| i == prefix.len()));
                }
            }
        }
    }

    #[test]
    fn chinese_clipping() {
        assert_eq!(clip("香港 Tokyo", 6), "香港 …");
        assert_eq!(clip("上海", 1), "…");
        assert_eq!(clip("上海", 0), "");
        assert_eq!(clip("上海", 4), "上海");
    }

    #[test]
    fn styled_lines_clip_by_cells_and_keep_alignment() {
        let line = Line::from(vec![
            Span::styled("香港", Style::default().fg(Color::Red)),
            Span::raw(" Tokyo"),
        ])
        .right_aligned();
        let clipped = clip_line(line, 5);
        assert_eq!(clipped.to_string(), "香港 ");
        assert_eq!(clipped.alignment, Some(Alignment::Right));
        assert_eq!(clipped.spans[0].style.fg, Some(Color::Red));
        assert_eq!(clip_line(Line::raw("👩‍💻工程"), 2).to_string(), "👩‍💻");
        assert_eq!(clip_line(Line::raw("short"), 9).to_string(), "short");
    }

    #[test]
    fn alignment_pads_with_cell_width() {
        assert_eq!(align("香港", 6, Alignment::Left), "香港");
        assert_eq!(align("香港", 6, Alignment::Right), "  香港");
        assert_eq!(align("香港", 6, Alignment::Center), " 香港 ");
        // Clipping keeps the ellipsis in the last cell, then padding fills the rest.
        assert_eq!(align("很长很长的标题", 4, Alignment::Left), "很…");
        assert_eq!(align("", 3, Alignment::Right), "   ");
        assert_eq!(line_width(&Line::raw("香港a")), 5);
    }
}
