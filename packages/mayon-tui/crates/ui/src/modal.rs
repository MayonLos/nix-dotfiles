//! Unified centered overlays: help, confirmation, error, detail and input modals.
//!
//! Every overlay is `Clear`ed and then framed by a single 1px rounded outline in
//! the tone color; nothing is filled, so the translucent canvas shows through
//! the body just like it does behind a section. The title is inline on the top
//! border, the body has one cell of horizontal padding, and a right-aligned `FG`
//! hint sits on the last content row. Dialog height is tight: wrapped body lines
//! plus the hint row plus the two border rows, with no spare blank line. Width is
//! capped at 72 cells. Overlay hints and labels stay `FG` instead of `MUTED` so
//! overlay copy keeps the same readable secondary-text step as the rest of the
//! canvas regardless of the terminal background behind the floating rect.

use crate::{
    input::TextInput,
    style::Tone,
    text::{clip, width},
    theme::*,
};
use ratatui::{
    layout::{Alignment, Rect},
    style::{Modifier, Style},
    text::Span,
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
    Frame,
};

/// Maximum overlay width in cells; wider terminals keep the body measure
/// readable instead of stretching text across the screen.
pub const MAX_WIDTH: u16 = 72;

/// Center a `width` × `height` rectangle inside `area`, clamped to fit.
pub fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

/// Draw the overlay outline itself and return its content rect (inside the
/// border, with one cell of horizontal padding). The area is `Clear`ed but never
/// filled: the interior stays on the canvas and only the 1px outline marks the
/// floating layer. Use this for custom dialogs that need mixed content; the
/// functions below cover the common text cases.
pub fn panel(frame: &mut Frame, area: Rect, title: &str, tone: Tone) -> Rect {
    if area.width < 2 || area.height < 2 {
        return Rect::default();
    }
    frame.render_widget(Clear, area);
    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(tone.color()));
    if !title.is_empty() {
        let title = clip(title, area.width.saturating_sub(6) as usize);
        block = block.title(Span::styled(
            format!(" {} {title} ", tone.symbol()),
            Style::default().fg(tone.color()),
        ));
    }
    frame.render_widget(block, area);
    let inner = Rect::new(area.x + 1, area.y + 1, area.width - 2, area.height - 2);
    Rect::new(
        inner.x + 1,
        inner.y,
        inner.width.saturating_sub(2),
        inner.height,
    )
}

fn dialog_width(area: Rect) -> u16 {
    let capped = MAX_WIDTH.min(area.width.saturating_sub(8));
    capped.max(10).min(area.width.saturating_sub(2).max(1))
}

/// Number of rows `body` occupies with Ratatui's word wrapping. CJK text has no
/// spaces and is split by cells; Latin text is placed word by word so a wide
/// word does not silently add a clipped line below the dialog body.
fn wrapped_lines(body: &str, usable: usize) -> usize {
    let usable = usable.max(1);
    body.lines()
        .map(|line| wrapped_line(line, usable))
        .sum::<usize>()
        .max(1)
}

fn wrapped_line(text: &str, usable: usize) -> usize {
    if width(text) <= usable {
        return 1;
    }
    let mut lines = 1usize;
    let mut used = 0usize;
    for word in text.split(' ') {
        let cells = width(word);
        if cells == 0 {
            continue;
        }
        if used > 0 && used + 1 + cells <= usable {
            used += 1 + cells;
        } else if cells > usable {
            if used > 0 {
                lines += 1;
            }
            lines += cells.div_ceil(usable) - 1;
            let rest = cells % usable;
            used = if rest == 0 { usable } else { rest };
        } else {
            if used > 0 {
                lines += 1;
            }
            used = cells;
        }
    }
    lines
}

/// Rectangle [`dialog`] would occupy, for mouse hit testing. The height is the
/// wrapped body plus the hint row plus the two border rows: a dialog never
/// carries a spare blank line under the body.
pub fn dialog_rect(area: Rect, body: &str) -> Rect {
    let width = dialog_width(area);
    let usable = width.saturating_sub(4).max(1) as usize;
    let lines = u16::try_from(wrapped_lines(body, usable)).unwrap_or(u16::MAX);
    let height = lines
        .saturating_add(3)
        .min(area.height.saturating_sub(2).max(1));
    centered(area, width, height)
}

/// Rectangle [`scroll_dialog`] would occupy, for mouse hit testing. Like the
/// plain dialog the height follows the wrapped body, so a short detail dialog
/// does not float a tall empty box; long bodies clamp at 22 rows and scroll.
pub fn scroll_rect(area: Rect, body: &str) -> Rect {
    let width = dialog_width(area);
    let usable = width.saturating_sub(4).max(1) as usize;
    let height = u16::try_from(wrapped_lines(body, usable))
        .unwrap_or(u16::MAX)
        .saturating_add(3)
        .clamp(4, 22)
        .min(area.height.saturating_sub(2).max(1));
    centered(area, width, height)
}

/// Rectangle the [`input`] modal would occupy, for mouse hit testing.
pub fn input_rect(area: Rect) -> Rect {
    let width = dialog_width(area);
    let height = 7.min(area.height.saturating_sub(2).max(3));
    centered(area, width, height)
}

fn draw_text(
    frame: &mut Frame,
    rect: Rect,
    title: &str,
    body: &str,
    tone: Tone,
    hint: &str,
    scroll: u16,
) -> u16 {
    let content = panel(frame, rect, title, tone);
    if content.height == 0 || content.width == 0 {
        return 0;
    }
    let body_height = content.height.saturating_sub(1);
    // Clamp here as well: callers keep their own scroll state but a stale or
    // oversized value must never overflow Paragraph's line offset.
    let lines = wrapped_lines(body, content.width as usize);
    let max_scroll =
        u16::try_from(lines.saturating_sub(usize::from(body_height))).unwrap_or(u16::MAX);
    let scroll = scroll.min(max_scroll);
    frame.render_widget(
        Paragraph::new(body.to_owned())
            .style(Style::default().fg(BRIGHTFG))
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0)),
        Rect::new(content.x, content.y, content.width, body_height),
    );
    if content.height > 1 && !hint.is_empty() {
        frame.render_widget(
            Paragraph::new(clip(hint, content.width as usize))
                .style(Style::default().fg(FG))
                .alignment(Alignment::Right),
            Rect::new(content.x, content.y + content.height - 1, content.width, 1),
        );
    }
    max_scroll
}

/// Centered text dialog with an automatic height. `tone` colors the border,
/// title symbol and title text; `hint` is the right-aligned footer line.
pub fn dialog(frame: &mut Frame, title: &str, body: &str, tone: Tone, hint: &str) {
    let area = dialog_rect(frame.area(), body);
    draw_text(frame, area, title, body, tone, hint, 0);
}

/// Paginated help overlay (the caller supplies the page text).
pub fn help(frame: &mut Frame, body: &str) {
    dialog(frame, "帮助", body, Tone::Action, "? / Esc 关闭");
}

/// Confirmation dialog: warning tone, Enter confirms, Esc cancels.
pub fn confirm(frame: &mut Frame, title: &str, body: &str) {
    dialog(frame, title, body, Tone::Warning, "Enter 确认  Esc 取消");
}

/// Error dialog: red marker and border, Enter or Esc closes.
pub fn error(frame: &mut Frame, title: &str, body: &str) {
    dialog(frame, title, body, Tone::Error, "Enter / Esc 关闭");
}

/// Scrollable detail dialog, tightened to the wrapped body and clamped at 22
/// rows. Returns the maximum scroll offset so the caller can clamp its own
/// state (zero when the body fits).
pub fn scroll_dialog(
    frame: &mut Frame,
    title: &str,
    body: &str,
    tone: Tone,
    scroll: u16,
    hint: &str,
) -> u16 {
    let area = scroll_rect(frame.area(), body);
    draw_text(frame, area, title, body, tone, hint, scroll)
}

/// Single-line input overlay with a label and a marker/underline-focused field.
pub fn input(frame: &mut Frame, title: &str, label: &str, value: &TextInput, hint: &str) {
    let rect = input_rect(frame.area());
    let content = panel(frame, rect, title, Tone::Action);
    if content.height == 0 || content.width == 0 {
        return;
    }
    let field_y = content
        .y
        .saturating_add(1)
        .min(content.bottom().saturating_sub(1));
    field(
        frame,
        Rect::new(content.x, field_y, content.width, 1),
        label,
        true,
        value,
    );
    if content.height >= 2 && !hint.is_empty() {
        frame.render_widget(
            Paragraph::new(clip(hint, content.width as usize))
                .style(Style::default().fg(FG))
                .alignment(Alignment::Right),
            Rect::new(content.x, content.bottom() - 1, content.width, 1),
        );
    }
}

/// A labelled one-line field inside a modal. Returns the editable text rect.
/// Focus is shown by a blue `▏` marker and blue-underlined value ink plus the
/// real cursor; the field never paints a surface, so the overlay interior stays
/// the canvas. Unfocused fields are read-only `FG` text.
pub fn field(frame: &mut Frame, area: Rect, label: &str, focused: bool, value: &TextInput) -> Rect {
    field_impl(frame, area, label, focused, value, false)
}

/// [`field`] with credential masking (one `*` per character).
pub fn field_masked(
    frame: &mut Frame,
    area: Rect,
    label: &str,
    focused: bool,
    value: &TextInput,
) -> Rect {
    field_impl(frame, area, label, focused, value, true)
}

fn field_impl(
    frame: &mut Frame,
    area: Rect,
    label: &str,
    focused: bool,
    value: &TextInput,
    masked: bool,
) -> Rect {
    if area.width == 0 || area.height == 0 {
        return Rect::default();
    }
    let prefix = if label.is_empty() {
        String::new()
    } else {
        format!("{label} ")
    };
    let label_width = u16::try_from(width(&prefix))
        .unwrap_or(u16::MAX)
        .min(area.width);
    if label_width > 0 {
        frame.render_widget(
            Paragraph::new(Span::styled(
                prefix,
                Style::default().fg(if focused { FG } else { MUTED }),
            )),
            Rect::new(area.x, area.y, label_width, 1),
        );
    }
    let field = Rect::new(area.x + label_width, area.y, area.width - label_width, 1);
    if field.width == 0 {
        return field;
    }
    // Keep one cell for the focus marker in both states so the value never
    // shifts when the dialog moves focus between fields.
    let marker = if focused { "▏" } else { " " };
    frame.render_widget(
        Paragraph::new(Span::styled(marker, Style::default().fg(BLUE))),
        Rect::new(field.x, field.y, 1, 1),
    );
    let text = Rect::new(field.x + 1, field.y, field.width.saturating_sub(1), 1);
    if text.width == 0 {
        return text;
    }
    let style = if focused {
        Style::default()
            .fg(BRIGHTFG)
            .add_modifier(Modifier::UNDERLINED)
            .underline_color(BLUE)
    } else {
        Style::default().fg(FG)
    };
    if focused {
        if masked {
            value.render_masked(frame, text, style);
        } else {
            value.render(frame, text, style);
        }
    } else {
        let visible = if masked {
            "*".repeat(value.len())
        } else {
            value.as_str().to_owned()
        };
        frame.render_widget(
            Paragraph::new(Span::styled(clip(&visible, text.width as usize), style)),
            text,
        );
    }
    field
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{column_of, row as row_text, text as screen_text};
    use ratatui::{backend::TestBackend, style::Color, Terminal};

    fn screen(terminal: &Terminal<TestBackend>) -> String {
        screen_text(terminal.backend().buffer())
    }

    /// Overlays are frameless: only the 1px outline and the text ink are
    /// painted, never a filled surface.
    fn assert_canvas_background(buffer: &ratatui::buffer::Buffer) {
        let width = usize::from(buffer.area.width).max(1);
        for (index, cell) in buffer.content.iter().enumerate() {
            assert_eq!(
                cell.bg,
                Color::Reset,
                "cell ({}, {}) paints a background",
                index % width,
                index / width
            );
        }
    }

    #[test]
    fn dialog_width_and_height_clamp_to_the_terminal() {
        let wide = Rect::new(0, 0, 160, 40);
        assert_eq!(dialog_rect(wide, "短文本").width, MAX_WIDTH);
        assert_eq!(dialog_rect(wide, "短文本").x, (160 - MAX_WIDTH) / 2);
        // A one-line body is exactly body + hint + two borders, no spare row.
        assert_eq!(dialog_rect(wide, "短文本").height, 4);
        let narrow = Rect::new(0, 0, 40, 10);
        let rect = dialog_rect(narrow, "第一行\n第二行");
        assert_eq!(rect.width, 32);
        assert_eq!(rect.height, 5);
        assert!(rect.right() <= 40 && rect.bottom() <= 10);
        // Long body grows the card but never past the terminal.
        let long = "很长的说明文字".repeat(40);
        let rect = dialog_rect(Rect::new(0, 0, 80, 24), &long);
        assert!(rect.height <= 22);
        assert_eq!(rect.width, MAX_WIDTH);
        // Tiny areas stay inside the frame.
        for (width, height) in [(8, 4), (3, 3), (1, 1)] {
            let rect = dialog_rect(Rect::new(0, 0, width, height), "内容");
            assert!(rect.right() <= width && rect.bottom() <= height);
            let mut terminal =
                Terminal::new(TestBackend::new(width.max(1), height.max(1))).unwrap();
            terminal
                .draw(|frame| dialog(frame, "错误", "内容", Tone::Error, "Esc"))
                .unwrap();
            assert_canvas_background(terminal.backend().buffer());
        }
    }

    #[test]
    fn dialog_height_accounts_for_word_wrapping() {
        // 20 columns => 12-cell modal => 8 usable cells. "aaaa bbbb cccc" wraps
        // to three lines but a naive cell/size estimate says two.
        let rect = dialog_rect(Rect::new(0, 0, 20, 20), "aaaa bbbb cccc");
        assert_eq!(rect.height, 3 + 3, "wrapped lines must fit: {rect:?}");
        let mut terminal = Terminal::new(TestBackend::new(20, 20)).unwrap();
        terminal
            .draw(|frame| dialog(frame, "测试", "aaaa bbbb cccc", Tone::Info, "Esc"))
            .unwrap();
        let text = screen_text(terminal.backend().buffer());
        assert!(text.contains("cccc"), "{text}");
    }

    #[test]
    fn panel_is_a_single_clear_outline_without_fill() {
        let mut terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
        terminal
            .draw(|frame| {
                let rect = centered(frame.area(), 40, 9);
                let content = panel(frame, rect, "确认操作", Tone::Warning);
                assert_eq!(content, Rect::new(rect.x + 2, rect.y + 1, 36, 7));
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let rect = centered(Rect::new(0, 0, 60, 20), 40, 9);
        assert_eq!(buffer[(rect.x, rect.y)].symbol(), "╭");
        assert_eq!(buffer[(rect.x, rect.y)].fg, YELLOW);
        assert_eq!(buffer[(rect.x, rect.y)].bg, Color::Reset);
        // Interior is cleared canvas, not an opaque surface.
        assert_eq!(buffer[(rect.x + 2, rect.y + 1)].symbol(), " ");
        assert_eq!(buffer[(rect.x + 2, rect.y + 1)].bg, Color::Reset);
        let title = row_text(buffer, rect.y);
        assert!(title.contains("确认操作"), "{title}");
        assert!(title.contains('!'), "{title}");
        assert_canvas_background(buffer);
    }

    #[test]
    fn dialog_centers_body_and_hint_in_a_tight_frame() {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| {
                error(frame, "操作失败", "连接超时，请稍后重试。");
            })
            .unwrap();
        let text = screen(&terminal);
        assert!(text.contains("操作失败"), "{text}");
        assert!(text.contains("连接超时"), "{text}");
        assert!(text.contains("Enter / Esc 关闭"), "{text}");
        let buffer = terminal.backend().buffer();
        let rect = dialog_rect(Rect::new(0, 0, 80, 24), "连接超时，请稍后重试。");
        assert_eq!(rect.height, 4);
        // Body on the first content row, hint on the last one: no blank rows.
        let body_row = (0..24)
            .find(|y| column_of(buffer, *y, "连").is_some())
            .unwrap();
        let hint_row = (0..24)
            .find(|y| column_of(buffer, *y, "E").is_some())
            .unwrap();
        assert_eq!(body_row, rect.y + 1);
        assert_eq!(hint_row, rect.bottom() - 2);
        assert_eq!(hint_row, body_row + 1);
        let hint_start = column_of(buffer, hint_row, "E").unwrap();
        assert!(hint_start > 40, "hint is right aligned");
        assert_eq!(buffer[(hint_start, hint_row)].fg, FG);
        assert_eq!(buffer[(hint_start, hint_row)].bg, Color::Reset);
        assert_canvas_background(buffer);
    }

    #[test]
    fn scroll_dialog_reports_max_scroll_and_scrolls_body() {
        let body = (0..40)
            .map(|index| format!("第 {index} 行"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let mut max_scroll = 0;
        terminal
            .draw(|frame| {
                max_scroll = scroll_dialog(frame, "详情", &body, Tone::Action, 0, "j/k 滚动");
            })
            .unwrap();
        assert!(max_scroll > 0);
        let first = screen(&terminal);
        assert!(first.contains("第 0 行"), "{first}");
        terminal
            .draw(|frame| {
                scroll_dialog(frame, "详情", &body, Tone::Action, max_scroll, "j/k 滚动");
            })
            .unwrap();
        let last = screen(&terminal);
        assert!(last.contains("第 39 行"), "{last}");
        assert!(!last.contains("第 0 行"), "{last}");
        assert_canvas_background(terminal.backend().buffer());
    }

    #[test]
    fn short_detail_dialog_tightens_to_its_body() {
        // Two wrapped lines + hint + outline rows, no fixed empty viewport.
        let rect = scroll_rect(Rect::new(0, 0, 80, 40), "第一行\n第二行");
        assert_eq!(rect.height, 5);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let mut max_scroll = 1;
        terminal
            .draw(|frame| {
                max_scroll =
                    scroll_dialog(frame, "详情", "第一行\n第二行", Tone::Action, 0, "Esc 返回");
            })
            .unwrap();
        assert_eq!(max_scroll, 0);
        let text = screen(&terminal);
        assert!(text.contains("第一行"), "{text}");
        assert!(text.contains("Esc 返回"), "{text}");
        assert_canvas_background(terminal.backend().buffer());
    }

    #[test]
    fn input_modal_uses_a_marker_and_underline_instead_of_a_filled_field() {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let value = TextInput::from("香港");
        terminal
            .draw(|frame| {
                input(frame, "导入订阅", "名称", &value, "Enter 确认  Esc 取消");
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let rect = input_rect(Rect::new(0, 0, 80, 24));
        assert_eq!(rect.width, MAX_WIDTH);
        assert_eq!(buffer[(rect.x, rect.y)].symbol(), "╭");
        assert_eq!(buffer[(rect.x, rect.y)].fg, BLUE);
        assert_eq!(buffer[(rect.x, rect.y)].bg, Color::Reset);
        let text = screen(&terminal);
        assert!(text.contains("名称"), "{text}");
        assert!(text.contains("香港"), "{text}");
        assert!(text.contains("Enter 确认  Esc 取消"), "{text}");
        // Content starts one row inside the outline, with one cell of padding;
        // the field sits on the second content row and starts with a blue `▏`.
        let content = Rect::new(rect.x + 2, rect.y + 1, rect.width - 4, rect.height - 2);
        let field_row = content.y + 1;
        let marker = (0..80)
            .find(|x| buffer[(*x, field_row)].symbol() == "▏")
            .unwrap();
        assert_eq!(buffer[(marker, field_row)].fg, BLUE);
        let glyph_row = (0..24)
            .find(|y| column_of(buffer, *y, "香").is_some())
            .unwrap();
        let glyph = column_of(buffer, glyph_row, "香").unwrap();
        assert_eq!(glyph, marker + 1);
        assert_eq!(buffer[(glyph, glyph_row)].fg, BRIGHTFG);
        assert!(buffer[(glyph, glyph_row)]
            .modifier
            .contains(Modifier::UNDERLINED));
        assert_eq!(buffer[(glyph, glyph_row)].bg, Color::Reset);
        assert_canvas_background(buffer);
    }

    #[test]
    fn field_masks_credentials() {
        let mut terminal = Terminal::new(TestBackend::new(30, 2)).unwrap();
        let value = TextInput::from("secret");
        terminal
            .draw(|frame| {
                field_masked(frame, Rect::new(0, 0, 20, 1), "令牌", false, &value);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let masked = row_text(buffer, 0);
        assert!(masked.contains("******"), "{masked}");
        assert!(!masked.contains("secret"), "{masked}");
        assert_canvas_background(buffer);
    }
}
