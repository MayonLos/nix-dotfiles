//! One Dark building blocks: frameless sections, rules, navigation tabs, table
//! chrome, selection markers, hints, empty states, scrollbars and inline filters.
//!
//! No widget paints a background: every cell keeps the translucent canvas
//! ([`Color::Reset`](ratatui::style::Color::Reset)), so the terminal's One Dark
//! background shows through every section and overlay. Hierarchy comes from a
//! title row, a thin separator, whitespace and, for the keyboard-focused
//! section only, a 1px blue rounded outline. Text helpers never set a
//! background for the same reason.

use crate::{
    input::TextInput,
    shell::Tab,
    style::Tone,
    text::{clip, clip_line, width},
    theme::*,
};
use ratatui::{
    layout::{Alignment, Constraint, Layout, Position, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Cell, Clear, Paragraph, Row},
    Frame,
};

/// Foreground-only body style for content in overlays and isolated rows. Use it
/// instead of [`crate::base`] when a widget should not reset the background:
/// nothing paints a fill today, but keeping text styles foreground-only is the
/// invariant that guarantees the translucent canvas survives every widget.
pub fn body_style() -> Style {
    Style::default().fg(BRIGHTFG)
}

/// Body ink for section content: `BRIGHTFG` in the focused section, `FG`
/// elsewhere. The focus flag is what makes the current section read as "where
/// typing goes" without a second accent color.
pub fn body_style_for(focused: bool) -> Style {
    Style::default().fg(if focused { BRIGHTFG } else { FG })
}

/// One cell reserved on every side for the focus outline plus one cell of
/// content padding. Reserving the inset even when the section is unfocused keeps
/// the body geometry identical in both states, so gaining or losing focus never
/// moves text.
const SECTION_INSET: u16 = 1;
const SECTION_PADDING: u16 = 1;

/// Frameless section: a title row, a thin full-width rule and the body below.
/// Returns the content rect (below the title and rule, one cell of horizontal
/// padding, canvas background).
pub fn card(frame: &mut Frame, area: Rect, title: &str, focused: bool) -> Rect {
    card_titled(frame, area, title, focused, None)
}

/// [`card`] without the focus outline: the single-panel variant that keeps the
/// focused title ink but never draws a rectangle. See [`card_titled_flat`].
pub fn card_flat(frame: &mut Frame, area: Rect, title: &str, focused: bool) -> Rect {
    card_titled_flat(frame, area, title, focused, None)
}

/// [`card`] with an optional muted count at the right end of the title row.
///
/// A section has no filled surface and no rectangle: the title row plus the
/// `SELECTION` rule are the only chrome, and the body stays on the translucent
/// canvas. Only the focused section draws a 1px rounded `BLUE` outline; the
/// interior of that outline is still the canvas, never a fill.
pub fn card_titled(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    focused: bool,
    count: Option<Span<'static>>,
) -> Rect {
    card_impl(frame, area, title, focused, focused, count)
}

/// [`card_titled`] for a page whose only panel owns the keyboard focus but has no
/// sibling panel to switch to. The title and body keep the focused ink (and the
/// caller can still draw the blue selection marker), but the 1px focus outline
/// is never drawn: with no second panel there is no focus to advertise, so the
/// page stays completely frameless. The two-panel pages (Clash proxies) keep
/// using [`card_titled`] so exactly one blue outline marks the active side.
pub fn card_titled_flat(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    focused: bool,
    count: Option<Span<'static>>,
) -> Rect {
    card_impl(frame, area, title, focused, false, count)
}

fn card_impl(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    focused: bool,
    outline: bool,
    count: Option<Span<'static>>,
) -> Rect {
    // One inset cell, a title row and a rule row on top; below four rows there
    // is no room for content.
    if area.width < 5 || area.height < 4 {
        return Rect::default();
    }
    if outline {
        frame.render_widget(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(BLUE)),
            area,
        );
    }
    let inset = Rect::new(
        area.x + SECTION_INSET,
        area.y + SECTION_INSET,
        area.width - 2 * SECTION_INSET,
        area.height - 2 * SECTION_INSET,
    );
    let title_row = Rect::new(
        inset.x + SECTION_PADDING,
        inset.y,
        inset.width.saturating_sub(2 * SECTION_PADDING),
        1,
    );
    let count_cells = count
        .as_ref()
        .map_or(0, |span| width(span.content.as_ref()));
    let count_width = u16::try_from(count_cells).unwrap_or(u16::MAX);
    let title_width =
        title_row
            .width
            .saturating_sub(if count_cells == 0 { 0 } else { count_width + 1 });
    if !title.is_empty() && title_width > 0 {
        // Focused section titles gain weight as well as brightness: the section
        // owns the keyboard, and the bold step keeps that hierarchy readable
        // without adding a second accent color or a filled header.
        let style = if focused {
            Style::default().fg(BRIGHTFG).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(FG)
        };
        frame.render_widget(
            Paragraph::new(Span::styled(clip(title, title_width as usize), style)),
            Rect::new(title_row.x, title_row.y, title_width, 1),
        );
    }
    if let Some(span) = count {
        if count_cells > 0 && count_width <= title_row.width {
            let x = title_row.right().saturating_sub(count_width);
            frame.render_widget(
                Paragraph::new(Line::from(span)),
                Rect::new(x, title_row.y, count_width, 1),
            );
        }
    }
    // The rule closes the section header and aligns with the body measure.
    frame.render_widget(
        rule(inset.width),
        Rect::new(inset.x, inset.y + 1, inset.width, 1),
    );
    Rect::new(
        inset.x + SECTION_PADDING,
        inset.y + 2,
        inset.width.saturating_sub(2 * SECTION_PADDING),
        inset.height.saturating_sub(2),
    )
}

/// A thin horizontal separator in the low-saturation selection color.
pub fn rule(width: u16) -> Line<'static> {
    Line::styled("─".repeat(width as usize), Style::default().fg(SELECTION))
}

/// Numbered navigation tabs for standalone rows (the shell composes its own line
/// because it also records clickable areas). Active tabs use the desktop
/// workspace style: blue number, bright underlined label; inactive tabs are muted.
pub fn tabs_line(tabs: &[Tab], active: usize) -> Line<'static> {
    let mut spans = vec![Span::raw(" ")];
    for (index, tab) in tabs.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        spans.extend(tab_parts(tab, index, index == active, true));
    }
    Line::from(spans)
}

pub(crate) fn tab_parts(
    tab: &Tab,
    index: usize,
    active: bool,
    numbers: bool,
) -> Vec<Span<'static>> {
    let (number_style, label_style) = if !tab.enabled {
        (
            Style::default().fg(MUTED),
            Style::default().fg(MUTED).add_modifier(Modifier::DIM),
        )
    } else if active {
        (
            Style::default().fg(BLUE),
            // The desktop marks the current item with blue: the shortcut number
            // is blue and the label underline uses the same accent instead of
            // the default text color.
            Style::default()
                .fg(BRIGHTFG)
                .underline_color(BLUE)
                .add_modifier(Modifier::UNDERLINED),
        )
    } else {
        (Style::default().fg(MUTED), Style::default().fg(MUTED))
    };
    let mut spans = Vec::with_capacity(2);
    if numbers {
        spans.push(Span::styled(
            format!("{} ", tab_number(tab, index)),
            number_style,
        ));
    }
    spans.push(Span::styled(tab.label.to_owned(), label_style));
    spans
}

pub(crate) fn tab_text_width(tab: &Tab, index: usize, numbers: bool) -> u16 {
    let label = width(tab.label) as u16;
    if numbers {
        let digits = u16::try_from(tab_number(tab, index).to_string().len()).unwrap_or(3);
        digits + 1 + label
    } else {
        label
    }
}

fn tab_number(tab: &Tab, index: usize) -> u8 {
    tab.number
        .unwrap_or_else(|| u8::try_from(index + 1).unwrap_or(u8::MAX))
}

/// Table header row: muted labels, an optional blue sort arrow on one column.
/// Alignment is carried by each cell line; [`DataTable`] renders the same header
/// itself, so this widget is for hand-built tables.
pub fn table_header(cells: &[(&str, Alignment)], sort: Option<(usize, bool)>) -> Row<'static> {
    let cells = cells
        .iter()
        .enumerate()
        .map(|(index, (label, alignment))| {
            let mut spans = vec![Span::styled(
                (*label).to_owned(),
                Style::default().fg(MUTED),
            )];
            if let Some((sorted, ascending)) = sort {
                if sorted == index {
                    spans.push(Span::styled(
                        if ascending { " ▲" } else { " ▼" },
                        Style::default().fg(BLUE),
                    ));
                }
            }
            Cell::from(Line::from(spans).alignment(*alignment))
        })
        .collect::<Vec<_>>();
    Row::new(cells).style(Style::default().fg(MUTED))
}

/// Left marker for the selected row, or a blank cell that keeps columns aligned.
/// In the focused panel the marker is blue; in an unfocused panel it steps down
/// to `MUTED`. The marker plus bright bold ink is the whole selection affordance
/// on purpose: a row is never filled with a background band.
pub fn row_marker(selected: bool, focused: bool) -> Span<'static> {
    match (selected, focused) {
        (true, true) => Span::styled("▎", Style::default().fg(BLUE)),
        (true, false) => Span::styled("▎", Style::default().fg(MUTED)),
        (false, _) => Span::raw(" "),
    }
}

/// Ink of a selected row: bright and bold in the focused panel, unchanged (the
/// caller's `FG` body style) elsewhere. There is no background fill — selection
/// is carried by the [`row_marker`] and the weight/brightness step, so two
/// side-by-side lists never show two filled bands.
pub fn selected_row_style(focused: bool) -> Style {
    if focused {
        Style::default().fg(BRIGHTFG).add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    }
}

/// One keyboard key, blue and readable.
pub fn key_chip(key: &str) -> Span<'static> {
    Span::styled(key.to_owned(), Style::default().fg(BLUE))
}

/// Right aligned numeric cell.
pub fn numeric(text: impl Into<String>) -> Line<'static> {
    Line::raw(text.into()).right_aligned()
}

/// Footer hint line: keys blue, descriptions muted, complete pairs only, and a
/// `? 更多` fallback instead of a half-clipped pair.
pub fn hint_bar(hint: &str, width: usize) -> Line<'static> {
    let parts = fitted_parts(hint, width);
    let mut spans = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        let (key, description) = part.split_once(' ').unwrap_or((part.as_str(), ""));
        spans.push(Span::styled(key.to_owned(), Style::default().fg(BLUE)));
        if !description.is_empty() {
            spans.push(Span::styled(
                format!(" {description}"),
                Style::default().fg(MUTED),
            ));
        }
    }
    Line::from(spans)
}

fn fitted_parts(hint: &str, available: usize) -> Vec<String> {
    let parts = hint
        .split("  ")
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    if width(&parts.join("  ")) <= available {
        return parts.into_iter().map(str::to_owned).collect();
    }
    let more = "? 更多";
    let mut out = Vec::new();
    let mut used = 0usize;
    for part in parts {
        // The help action is absolute: keep it complete and reserve it last.
        if part.starts_with('?') {
            break;
        }
        let next = if out.is_empty() {
            width(part)
        } else {
            used + 2 + width(part)
        };
        if next + 2 + width(more) > available {
            break;
        }
        used = next;
        out.push(part.to_owned());
    }
    if out.is_empty() {
        out.push(clip(more, available));
    } else {
        out.push(more.to_owned());
    }
    out
}

/// Centered empty/loading/error state: tone symbol and title, then a muted detail
/// line. The pair is vertically centered in `area`.
pub fn empty_state(
    frame: &mut Frame,
    area: Rect,
    symbol: &str,
    title: &str,
    hint: &str,
    tone: Tone,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let cells = area.width as usize;
    let title = clip(title, cells.saturating_sub(width(symbol) + 1));
    let hint = clip(hint, cells);
    let lines = vec![
        Line::from(vec![
            Span::styled(format!("{symbol} "), Style::default().fg(tone.color())),
            Span::styled(title, Style::default().fg(BRIGHTFG)),
        ]),
        Line::styled(hint, Style::default().fg(MUTED)),
    ];
    let height = lines.len() as u16;
    let y = area.y + area.height.saturating_sub(height) / 2;
    frame.render_widget(
        Paragraph::new(lines).alignment(Alignment::Center),
        Rect::new(area.x, y, area.width, height),
    );
}

/// One-column scrollbar on the right edge of `area`: a `SELECTION` track glyph
/// and a thumb that is `BLUE` only in the focused panel, `mix(BLUE, SELECTION,
/// 0.55)` in an unfocused one. Only the glyph foreground is colored; no cell
/// background is painted, so the scrollbar never becomes a filled bar. Nothing
/// is drawn when the content fits the viewport.
pub fn scrollbar(
    frame: &mut Frame,
    area: Rect,
    offset: usize,
    content_len: usize,
    viewport: usize,
    focused: bool,
) {
    let area = area.intersection(frame.area());
    if area.width == 0 || area.height == 0 || viewport == 0 || content_len <= viewport {
        return;
    }
    let height = area.height as usize;
    let thumb = (viewport * height / content_len).max(1).min(height);
    let max_offset = content_len - viewport;
    let max_start = height - thumb;
    // String index arithmetic intentionally avoids checked_div: a zero range
    // leaves the thumb at the top.
    #[allow(clippy::manual_checked_ops)]
    let start = if max_offset == 0 {
        0
    } else {
        offset.min(max_offset) * max_start / max_offset
    };
    let x = area.right() - 1;
    let thumb_color = if focused {
        BLUE
    } else {
        mix(BLUE, SELECTION, 0.55)
    };
    let buffer = frame.buffer_mut();
    for row in 0..height {
        let y = area.y + u16::try_from(row).unwrap_or(u16::MAX);
        let selected = row >= start && row < start + thumb;
        let cell = &mut buffer[(x, y)];
        cell.set_symbol("▐");
        cell.set_style(if selected {
            Style::default().fg(thumb_color)
        } else {
            Style::default().fg(SELECTION)
        });
    }
}

/// Inline single-line filter for the shell footer: blue `▏` marker, muted label,
/// bright underlined value and a muted placeholder. No input surface is painted.
/// Returns the text rect.
pub fn filter_bar(
    frame: &mut Frame,
    area: Rect,
    label: &str,
    value: &TextInput,
    placeholder: &str,
) -> Rect {
    if area.width == 0 || area.height == 0 {
        return Rect::default();
    }
    let row = Rect::new(area.x, area.y, area.width, 1);
    frame.render_widget(Clear, row);
    frame.render_widget(
        Paragraph::new(Span::styled("▏", Style::default().fg(BLUE))),
        Rect::new(row.x, row.y, 1, 1),
    );
    let mut x = row.x + 1;
    if !label.is_empty() {
        let text = format!(" {label} ");
        let cells = u16::try_from(width(&text)).unwrap_or(u16::MAX);
        frame.render_widget(
            Paragraph::new(Span::styled(text, Style::default().fg(MUTED))),
            Rect::new(x, row.y, cells.min(row.right().saturating_sub(x)), 1),
        );
        x = x.saturating_add(cells);
    }
    let field = Rect::new(x, row.y, row.right().saturating_sub(x), 1);
    if field.width == 0 {
        return field;
    }
    // The value is read as an input line: bright ink over the canvas plus a blue
    // underline color on the glyphs, no filled field.
    let style = Style::default()
        .fg(BRIGHTFG)
        .add_modifier(Modifier::UNDERLINED)
        .underline_color(BLUE);
    value.render(frame, field, style);
    if value.is_empty() {
        let text = clip(placeholder, field.width as usize);
        frame.render_widget(
            Paragraph::new(Span::styled(
                text,
                Style::default()
                    .fg(MUTED)
                    .add_modifier(Modifier::UNDERLINED)
                    .underline_color(BLUE),
            )),
            field,
        );
    }
    field
}

/// Geometry of a rendered [`DataTable`], used for mouse hit testing and for
/// mouse-wheel scrolling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableGeometry {
    /// Full card rect.
    pub area: Rect,
    /// Row region below the header rule, spanning the whole card width.
    pub body: Rect,
    /// Index of the first visible row.
    pub offset: usize,
    /// Number of visible data rows.
    pub rows: usize,
    /// Number of data rows supplied.
    pub len: usize,
}

impl TableGeometry {
    /// Absolute row index under `(column, row)`, if the pointer is over a data row.
    pub fn row_at(&self, column: u16, row: u16) -> Option<usize> {
        if !self.body.contains(Position::new(column, row)) {
            return None;
        }
        let index = self.offset + usize::from(row.saturating_sub(self.body.y));
        (index < self.len && index < self.offset + self.rows).then_some(index)
    }
}

/// Card + muted header + selection rule + marked rows, with right-aligned numeric
/// cells and an optional sort arrow. This is the shared table used by every tool;
/// hand-built lists (logs, monitors, grouped cards) use the primitives above.
/// The selected row has no fill: it gains the blue `▎` marker and bright bold
/// ink in the focused panel, a muted marker in an unfocused one.
pub struct DataTable<'a> {
    pub title: &'a str,
    pub count: Option<Span<'static>>,
    pub focused: bool,
    /// Whether the focused table also draws the 1px blue focus outline. Pages
    /// with a single table keep keyboard ink (`focused`) but clear this so the
    /// page shows no frame; only pages that switch the keyboard focus between
    /// panels draw the outline. Defaults to `true` to preserve the two-panel
    /// behavior of [`Self::focused`].
    pub outline: bool,
    pub headers: &'a [(&'a str, Alignment)],
    pub rows: Vec<Vec<Line<'static>>>,
    pub widths: &'a [Constraint],
    pub selected: Option<usize>,
    pub sort: Option<(usize, bool)>,
}

impl<'a> DataTable<'a> {
    pub fn new(
        title: &'a str,
        headers: &'a [(&'a str, Alignment)],
        widths: &'a [Constraint],
        rows: Vec<Vec<Line<'static>>>,
    ) -> Self {
        Self {
            title,
            count: None,
            focused: true,
            outline: true,
            headers,
            rows,
            widths,
            selected: None,
            sort: None,
        }
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Draw the focused table without the blue focus outline. Used by pages with
    /// a single panel: selection stays bright with a blue marker, but the page
    /// has no frame because no panel can take the focus away.
    pub fn outline(mut self, outline: bool) -> Self {
        self.outline = outline;
        self
    }

    pub fn count(mut self, count: Option<Span<'static>>) -> Self {
        self.count = count;
        self
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn sort(mut self, sort: Option<(usize, bool)>) -> Self {
        self.sort = sort;
        self
    }

    pub fn draw(self, frame: &mut Frame, area: Rect) -> TableGeometry {
        let len = self.rows.len();
        let selected = self.selected.map(|index| index.min(len.saturating_sub(1)));
        let inner = card_impl(
            frame,
            area,
            self.title,
            self.focused,
            self.focused && self.outline,
            self.count.clone(),
        );
        let mut geometry = TableGeometry {
            area,
            body: Rect::default(),
            offset: 0,
            rows: 0,
            len,
        };
        if inner.width <= 2 || inner.height == 0 {
            return geometry;
        }
        let data_x = inner.x + 2;
        let data_width = inner.width - 2;
        let mut y = inner.y;
        if self.headers.iter().any(|(label, _)| !label.is_empty()) && y < inner.bottom() {
            let columns = Layout::horizontal(self.widths)
                .spacing(1)
                .split(Rect::new(data_x, y, data_width, 1));
            for (index, (label, alignment)) in self.headers.iter().enumerate() {
                let Some(column) = columns.get(index) else {
                    break;
                };
                if column.width == 0 {
                    continue;
                }
                let mut spans = vec![Span::styled(
                    (*label).to_owned(),
                    Style::default().fg(MUTED),
                )];
                if let Some((sorted, ascending)) = self.sort {
                    if sorted == index {
                        spans.push(Span::styled(
                            if ascending { " ▲" } else { " ▼" },
                            Style::default().fg(BLUE),
                        ));
                    }
                }
                let line =
                    clip_line(Line::from(spans), column.width as usize).alignment(*alignment);
                frame.render_widget(Paragraph::new(line), *column);
            }
            y += 1;
            if y < inner.bottom() {
                frame.render_widget(rule(inner.width), Rect::new(inner.x, y, inner.width, 1));
                y += 1;
            }
        }
        let visible = usize::from(inner.bottom().saturating_sub(y));
        if visible == 0 || data_width == 0 || len == 0 {
            geometry.body = Rect::new(area.x, y, area.width, u16::try_from(visible).unwrap_or(0));
            return geometry;
        }
        let offset = match selected {
            Some(index) if len > visible => index.saturating_sub(visible - 1).min(len - visible),
            _ => 0,
        };
        let shown = visible.min(len - offset);
        let columns = Layout::horizontal(self.widths)
            .spacing(1)
            .split(Rect::new(0, 0, data_width, 1));
        for visible_index in 0..shown {
            let index = offset + visible_index;
            let row_y = y + u16::try_from(visible_index).unwrap_or(u16::MAX);
            let is_selected = selected == Some(index);
            let cell_style = if is_selected {
                body_style_for(self.focused).patch(selected_row_style(self.focused))
            } else {
                body_style_for(self.focused)
            };
            frame.render_widget(
                Paragraph::new(row_marker(is_selected, self.focused)),
                Rect::new(inner.x, row_y, 1, 1),
            );
            for (column_index, column) in columns.iter().enumerate() {
                if column.width == 0 {
                    continue;
                }
                let Some(cell) = self.rows[index].get(column_index) else {
                    break;
                };
                let alignment = cell
                    .alignment
                    .or_else(|| self.headers.get(column_index).map(|header| header.1))
                    .unwrap_or(Alignment::Left);
                let line = clip_line(cell.clone(), column.width as usize).alignment(alignment);
                frame.render_widget(
                    Paragraph::new(line).style(cell_style),
                    Rect::new(data_x + column.x, row_y, column.width, 1),
                );
            }
        }
        geometry.body = Rect::new(
            area.x,
            y,
            area.width,
            u16::try_from(visible).unwrap_or(u16::MAX),
        );
        geometry.offset = offset;
        geometry.rows = shown;
        geometry
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{column_of, row as row_text};
    use ratatui::{backend::TestBackend, style::Color, Terminal};

    /// The frameless contract: no widget may paint a background, otherwise the
    /// translucent canvas turns into a block again.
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
    fn focused_section_draws_a_blue_outline_without_a_fill() {
        let mut terminal = Terminal::new(TestBackend::new(44, 10)).unwrap();
        let mut focused_inner = Rect::default();
        let mut plain_inner = Rect::default();
        terminal
            .draw(|frame| {
                focused_inner = card(frame, Rect::new(0, 0, 22, 8), "代理状态", true);
                plain_inner = card(frame, Rect::new(22, 0, 22, 8), "最近 60 秒", false);
                frame.render_widget(Paragraph::new("内容").style(body_style()), focused_inner);
            })
            .unwrap();
        // Focus only adds the outline: the body starts at the same offset.
        assert_eq!(focused_inner, Rect::new(2, 3, 18, 4));
        assert_eq!(plain_inner, Rect::new(24, 3, 18, 4));
        let buffer = terminal.backend().buffer();
        // Rounded outline and side border carry the focus token.
        assert_eq!(buffer[(0, 0)].symbol(), "╭");
        assert_eq!(buffer[(0, 0)].fg, BLUE);
        assert_eq!(buffer[(0, 1)].fg, BLUE);
        assert_eq!(buffer[(21, 0)].symbol(), "╮");
        // The interior stays on the canvas: nothing behind the text is filled.
        assert_eq!(buffer[(5, 3)].bg, Color::Reset);
        assert_eq!(buffer[(2, 3)].symbol(), "内");
        assert_eq!(buffer[(2, 3)].fg, BRIGHTFG);
        // The unfocused section paints no frame at all: the only four box
        // corners in the buffer belong to the focused outline.
        let corners = buffer
            .content
            .iter()
            .filter(|cell| matches!(cell.symbol(), "╭" | "╮" | "╰" | "╯"))
            .count();
        assert_eq!(corners, 4);
        assert_eq!(buffer[(22, 0)].symbol(), " ");
        assert_eq!(buffer[(22, 7)].symbol(), " ");
        assert_ne!(buffer[(22, 0)].symbol(), "╭");
        // Title on the first inner row, rule on the second. Only the focused
        // section title gains the bold step; the unfocused one stays regular.
        assert_eq!(buffer[(2, 1)].symbol(), "代");
        assert_eq!(buffer[(2, 1)].fg, BRIGHTFG);
        assert!(buffer[(2, 1)].modifier.contains(Modifier::BOLD));
        assert_eq!(buffer[(24, 1)].symbol(), "最");
        assert_eq!(buffer[(24, 1)].fg, FG);
        assert!(!buffer[(24, 1)].modifier.contains(Modifier::BOLD));
        assert_eq!(buffer[(1, 2)].symbol(), "─");
        assert_eq!(buffer[(20, 2)].fg, SELECTION);
        assert_canvas_background(buffer);
    }

    #[test]
    fn section_title_rule_and_muted_count_share_the_header_row() {
        let mut terminal = Terminal::new(TestBackend::new(30, 8)).unwrap();
        let mut inner = Rect::default();
        terminal
            .draw(|frame| {
                inner = card_titled(
                    frame,
                    Rect::new(0, 0, 30, 8),
                    "容器",
                    false,
                    Some(Span::styled("12 项", Style::default().fg(MUTED))),
                );
            })
            .unwrap();
        assert_eq!(inner, Rect::new(2, 3, 26, 4));
        let buffer = terminal.backend().buffer();
        let title_row = row_text(buffer, 1);
        assert!(title_row.contains("容器"), "{title_row}");
        assert!(title_row.contains("12 项"), "{title_row}");
        // The count is right aligned on the title row, muted ink, no fill.
        let count = column_of(buffer, 1, "1").unwrap();
        assert_eq!(count, 23);
        assert_eq!(buffer[(count, 1)].fg, MUTED);
        assert_eq!(buffer[(count, 1)].bg, Color::Reset);
        let rule_row = row_text(buffer, 2);
        assert_eq!(rule_row.matches('─').count(), 28, "{rule_row}");
        assert_eq!(buffer[(1, 2)].fg, SELECTION);
        assert_eq!(buffer[(29, 2)].bg, Color::Reset);
        assert_canvas_background(buffer);
    }

    #[test]
    fn sections_render_nothing_below_the_minimum_size() {
        let mut terminal = Terminal::new(TestBackend::new(10, 5)).unwrap();
        let mut inner = Rect::new(1, 1, 1, 1);
        terminal
            .draw(|frame| {
                inner = card(frame, Rect::new(0, 0, 4, 3), "标题", true);
            })
            .unwrap();
        assert_eq!(inner, Rect::default());
        assert_canvas_background(terminal.backend().buffer());
    }

    #[test]
    fn tabs_line_marks_the_active_tab_like_a_desktop_workspace() {
        let tabs = [Tab::numbered(1, "概览"), Tab::numbered(2, "代理")];
        let line = tabs_line(&tabs, 1);
        assert_eq!(line.to_string(), " 1 概览  2 代理");
        let active = line
            .spans
            .iter()
            .find(|span| span.content.contains("代理"))
            .unwrap();
        assert_eq!(active.style.fg, Some(BRIGHTFG));
        assert!(active.style.add_modifier.contains(Modifier::UNDERLINED));
        assert_eq!(active.style.underline_color, Some(BLUE));
        let inactive = line
            .spans
            .iter()
            .find(|span| span.content.contains("概览"))
            .unwrap();
        assert_eq!(inactive.style.fg, Some(MUTED));
    }

    #[test]
    fn table_header_carries_alignment_and_a_blue_sort_arrow() {
        let header = table_header(
            &[("名称", Alignment::Left), ("大小", Alignment::Right)],
            Some((1, true)),
        );
        let mut terminal = Terminal::new(TestBackend::new(24, 2)).unwrap();
        terminal
            .draw(|frame| {
                let table = ratatui::widgets::Table::new(
                    Vec::<Row>::new(),
                    [Constraint::Length(10), Constraint::Length(8)],
                )
                .header(header)
                .column_spacing(1);
                frame.render_widget(table, frame.area());
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let row = row_text(buffer, 0);
        assert!(row.contains("名称"), "{row}");
        assert!(row.contains("大小 ▲"), "{row}");
        let arrow = column_of(buffer, 0, "▲").unwrap();
        assert_eq!(buffer[(arrow, 0)].fg, BLUE);
        let label = column_of(buffer, 0, "名").unwrap();
        assert_eq!(buffer[(label, 0)].fg, MUTED);
        assert_canvas_background(buffer);
    }

    #[test]
    fn selected_marker_and_row_style_follow_panel_focus() {
        assert_eq!(row_marker(true, true).content, "▎");
        assert_eq!(row_marker(true, true).style.fg, Some(BLUE));
        assert_eq!(row_marker(true, false).style.fg, Some(MUTED));
        assert_eq!(row_marker(false, true).content, " ");
        // Selection is ink and a marker, never a background band.
        let focused = selected_row_style(true);
        assert_eq!(focused.bg, None);
        assert_eq!(focused.fg, Some(BRIGHTFG));
        assert!(focused.add_modifier.contains(Modifier::BOLD));
        let quiet = selected_row_style(false);
        assert_eq!(quiet.bg, None);
        assert_eq!(quiet.fg, None);
        assert_eq!(key_chip("Enter").style.fg, Some(BLUE));
        assert_eq!(numeric("12").alignment, Some(Alignment::Right));
    }

    #[test]
    fn hint_bar_truncates_complete_pairs_and_colors_keys() {
        let line = hint_bar(" j/k 移动  d 删除容器  ? 帮助", 23);
        assert_eq!(line.to_string(), "j/k 移动  ? 更多");
        assert!(!line.to_string().contains("d …"));
        assert_eq!(line.spans[0].style.fg, Some(BLUE));
        assert_eq!(line.spans[1].style.fg, Some(MUTED));
        // A fitting hint keeps every pair, including the help action.
        let full = hint_bar("j/k 移动  ? 帮助", 40);
        assert_eq!(full.to_string(), "j/k 移动  ? 帮助");
        assert_eq!(full.spans[0].style.fg, Some(BLUE));
        assert_eq!(hint_bar("", 10).to_string(), "");
    }

    #[test]
    fn empty_state_is_centered_with_tone_symbol() {
        let mut terminal = Terminal::new(TestBackend::new(40, 10)).unwrap();
        terminal
            .draw(|frame| {
                empty_state(
                    frame,
                    frame.area(),
                    "·",
                    "没有匹配项",
                    "/ 修改搜索 · Esc 清除过滤",
                    Tone::Info,
                );
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let title_row = (0..10)
            .find(|y| (0..40).any(|x| buffer[(x, *y)].symbol() == "没"))
            .unwrap();
        assert_eq!(title_row, 4);
        let hint_row = (0..10)
            .find(|y| (0..40).any(|x| buffer[(x, *y)].symbol() == "修"))
            .unwrap();
        assert_eq!(hint_row, 5);
        let symbol = (0..40).find(|x| buffer[(*x, 4)].symbol() == "·").unwrap();
        assert_eq!(symbol, 14);
        assert_eq!(buffer[(symbol, 4)].fg, MUTED);
        assert_eq!(buffer[(symbol + 2, 4)].fg, BRIGHTFG);
        assert_canvas_background(buffer);
    }

    #[test]
    fn scrollbar_tracks_content_without_a_filled_track() {
        let mut terminal = Terminal::new(TestBackend::new(20, 10)).unwrap();
        terminal
            .draw(|frame| {
                scrollbar(frame, Rect::new(0, 0, 20, 10), 45, 100, 10, true);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let x = 19;
        // Height 10, viewport 10 of 100 rows => one-cell thumb at 4/9.
        assert_eq!(buffer[(x, 0)].fg, SELECTION);
        assert_eq!(buffer[(x, 4)].fg, BLUE);
        assert_eq!(buffer[(x, 9)].fg, SELECTION);
        assert_eq!(buffer[(x, 4)].bg, Color::Reset);
        // An unfocused panel keeps the quiet thumb so only one panel competes.
        let mut terminal = Terminal::new(TestBackend::new(20, 10)).unwrap();
        terminal
            .draw(|frame| {
                scrollbar(frame, Rect::new(0, 0, 20, 10), 45, 100, 10, false);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(x, 4)].fg, mix(BLUE, SELECTION, 0.55));
        assert_ne!(buffer[(x, 4)].fg, BLUE);
        assert_canvas_background(buffer);
        // Fitting content draws nothing.
        let mut terminal = Terminal::new(TestBackend::new(20, 10)).unwrap();
        terminal
            .draw(|frame| {
                scrollbar(frame, Rect::new(0, 0, 20, 10), 0, 5, 10, true);
            })
            .unwrap();
        assert_eq!(terminal.backend().buffer()[(19, 0)].symbol(), " ");
    }

    #[test]
    fn filter_bar_uses_the_canvas_and_an_underlined_value() {
        let mut terminal = Terminal::new(TestBackend::new(30, 1)).unwrap();
        let input = TextInput::from("香港");
        let mut field = Rect::default();
        terminal
            .draw(|frame| {
                field = filter_bar(frame, frame.area(), "过滤", &input, "输入关键字…");
            })
            .unwrap();
        assert_eq!(field.x, 7);
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 0)].symbol(), "▏");
        assert_eq!(buffer[(0, 0)].fg, BLUE);
        let label = (0..30).find(|x| buffer[(*x, 0)].symbol() == "过").unwrap();
        assert_eq!(buffer[(label, 0)].fg, MUTED);
        assert_eq!(buffer[(field.x, 0)].symbol(), "香");
        assert_eq!(buffer[(field.x, 0)].fg, BRIGHTFG);
        assert!(buffer[(field.x, 0)].modifier.contains(Modifier::UNDERLINED));
        assert_eq!(buffer[(field.x, 0)].bg, Color::Reset);
        // Placeholder only when empty, still on the canvas.
        let empty = TextInput::default();
        terminal
            .draw(|frame| {
                filter_bar(frame, frame.area(), "过滤", &empty, "输入关键字…");
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert!(buffer.content.iter().any(|cell| cell.symbol() == "输"));
        assert!(buffer.content.iter().any(|cell| cell.symbol() == "…"));
        assert_canvas_background(buffer);
    }

    #[test]
    fn data_table_renders_header_rule_marker_and_geometry_without_a_fill() {
        let headers = [("状态", Alignment::Left), ("CPU", Alignment::Right)];
        let widths = [Constraint::Length(8), Constraint::Length(6)];
        let rows = vec![
            vec![Line::raw("运行中"), numeric("12.5%")],
            vec![Line::raw("已停止"), numeric("--")],
        ];
        let table = DataTable::new("容器", &headers, &widths, rows)
            .count(Some(Span::styled("2 项", Style::default().fg(MUTED))))
            .selected(Some(1))
            .sort(Some((1, false)));
        let mut terminal = Terminal::new(TestBackend::new(40, 10)).unwrap();
        let mut geometry = TableGeometry::default();
        terminal
            .draw(|frame| {
                geometry = table.draw(frame, frame.area());
            })
            .unwrap();
        assert_eq!(geometry.len, 2);
        assert_eq!(geometry.offset, 0);
        assert_eq!(geometry.rows, 2);
        let buffer = terminal.backend().buffer();
        // Title row, then flag header and rule, then data.
        let title_row = row_text(buffer, 1);
        assert!(title_row.contains("容器"), "{title_row}");
        assert!(title_row.contains("2 项"), "{title_row}");
        let header_row = row_text(buffer, 3);
        assert!(header_row.contains("状态"), "{header_row}");
        assert!(header_row.contains("CPU ▼"), "{header_row}");
        // Header rule under the header, in SELECTION.
        let rule_row = row_text(buffer, 4);
        assert!(rule_row.contains('─'), "{rule_row}");
        assert_eq!(buffer[(3, 4)].fg, SELECTION);
        // Selected row: blue marker and bold bright text, never a filled band.
        let data_y = geometry.body.y;
        assert_eq!(data_y, 5);
        assert_eq!(buffer[(2, data_y + 1)].symbol(), "▎");
        assert_eq!(buffer[(2, data_y + 1)].fg, BLUE);
        assert_eq!(buffer[(2, data_y + 1)].bg, Color::Reset);
        assert_eq!(buffer[(4, data_y + 1)].fg, BRIGHTFG);
        assert!(buffer[(4, data_y + 1)].modifier.contains(Modifier::BOLD));
        assert_eq!(buffer[(37, data_y + 1)].bg, Color::Reset);
        // Numeric column is right aligned and its header follows the arrow.
        let cpu_end = column_of(buffer, data_y, "%").unwrap();
        let arrow = column_of(buffer, 3, "▼").unwrap();
        assert_eq!(cpu_end, arrow);
        assert_eq!(cpu_end, 18);
        // Geometry hit testing maps cells back to rows.
        assert_eq!(geometry.row_at(10, data_y), Some(0));
        assert_eq!(geometry.row_at(10, data_y + 1), Some(1));
        assert_eq!(geometry.row_at(10, data_y + 2), None);
        assert_eq!(geometry.row_at(10, 0), None);
        assert_canvas_background(buffer);
    }

    #[test]
    fn unfocused_table_keeps_only_the_muted_marker() {
        let headers = [("名称", Alignment::Left)];
        let widths = [Constraint::Length(10)];
        let rows = vec![vec![Line::raw("第一行")], vec![Line::raw("第二行")]];
        let table = DataTable::new("列表", &headers, &widths, rows)
            .focused(false)
            .selected(Some(1));
        let mut terminal = Terminal::new(TestBackend::new(30, 8)).unwrap();
        let mut geometry = TableGeometry::default();
        terminal
            .draw(|frame| {
                geometry = table.draw(frame, frame.area());
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let data_y = geometry.body.y;
        assert_eq!(buffer[(2, data_y + 1)].bg, Color::Reset);
        assert_eq!(buffer[(2, data_y + 1)].symbol(), "▎");
        assert_eq!(buffer[(2, data_y + 1)].fg, MUTED);
        assert!(!buffer[(2, data_y + 1)].modifier.contains(Modifier::BOLD));
        let text = (0..30)
            .find(|x| buffer[(*x, data_y)].symbol() == "第")
            .unwrap();
        assert_eq!(buffer[(text, data_y)].fg, FG);
        // Unfocused sections have no outline.
        assert_eq!(buffer[(0, 0)].symbol(), " ");
        assert_eq!(buffer[(0, 0)].fg, Color::Reset);
        assert_canvas_background(buffer);
    }

    #[test]
    fn flat_table_keeps_focused_ink_without_an_outline() {
        // Single-panel pages keep the bright selection and the blue marker but
        // never draw a focus outline: there is no second panel to switch to.
        let headers = [("名称", Alignment::Left)];
        let widths = [Constraint::Length(10)];
        let rows = vec![vec![Line::raw("第一行")], vec![Line::raw("第二行")]];
        let table = DataTable::new("列表", &headers, &widths, rows)
            .outline(false)
            .selected(Some(1));
        let mut terminal = Terminal::new(TestBackend::new(30, 8)).unwrap();
        let mut geometry = TableGeometry::default();
        terminal
            .draw(|frame| {
                geometry = table.draw(frame, frame.area());
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        // Focus ink survives: bright bold text and a blue marker.
        let data_y = geometry.body.y;
        assert_eq!(buffer[(2, data_y + 1)].symbol(), "▎");
        assert_eq!(buffer[(2, data_y + 1)].fg, BLUE);
        let text = (0..30)
            .find(|x| buffer[(*x, data_y + 1)].symbol() == "第")
            .unwrap();
        assert_eq!(buffer[(text, data_y + 1)].fg, BRIGHTFG);
        assert!(buffer[(text, data_y + 1)].modifier.contains(Modifier::BOLD));
        // No outline: the four card corners stay blank canvas.
        let corners = buffer
            .content
            .iter()
            .filter(|cell| matches!(cell.symbol(), "╭" | "╮" | "╰" | "╯"))
            .count();
        assert_eq!(corners, 0);
        assert_eq!(buffer[(0, 0)].symbol(), " ");
        assert_canvas_background(buffer);
    }

    #[test]
    fn flat_section_keeps_focused_ink_without_a_frame() {
        let mut terminal = Terminal::new(TestBackend::new(30, 8)).unwrap();
        let mut inner = Rect::default();
        terminal
            .draw(|frame| {
                inner = card_titled_flat(frame, Rect::new(0, 0, 30, 8), "运行状态", true, None);
            })
            .unwrap();
        assert_eq!(inner, Rect::new(2, 3, 26, 4));
        let buffer = terminal.backend().buffer();
        // Bright title because the page owns the keyboard, but no rectangle.
        assert_eq!(buffer[(2, 1)].symbol(), "运");
        assert_eq!(buffer[(2, 1)].fg, BRIGHTFG);
        let corners = buffer
            .content
            .iter()
            .filter(|cell| matches!(cell.symbol(), "╭" | "╮" | "╰" | "╯"))
            .count();
        assert_eq!(corners, 0);
        assert_canvas_background(buffer);
    }

    #[test]
    fn data_table_scrolls_to_keep_the_selection_visible() {
        let headers = [("名称", Alignment::Left)];
        let widths = [Constraint::Length(10)];
        let rows = (0..10)
            .map(|index| vec![Line::raw(format!("第 {index} 行"))])
            .collect();
        let table = DataTable::new("列表", &headers, &widths, rows).selected(Some(9));
        let mut terminal = Terminal::new(TestBackend::new(30, 8)).unwrap();
        let mut geometry = TableGeometry::default();
        terminal
            .draw(|frame| {
                geometry = table.draw(frame, frame.area());
            })
            .unwrap();
        // Section: inset + title + rule, flag header + rule, leaving two data
        // rows in an 8-row terminal.
        assert_eq!(geometry.body.y, 5);
        assert_eq!(geometry.rows, 2);
        assert_eq!(geometry.offset, 8);
        assert_eq!(geometry.row_at(5, geometry.body.y + 1), Some(9));
        assert_canvas_background(terminal.backend().buffer());
    }

    #[test]
    fn data_table_clips_cjk_cells_by_cell_width() {
        let headers = [("名称", Alignment::Left)];
        let widths = [Constraint::Length(4)];
        let rows = vec![vec![Line::raw("香港特别行政区")]];
        let table = DataTable::new("地区", &headers, &widths, rows);
        let mut terminal = Terminal::new(TestBackend::new(24, 8)).unwrap();
        let mut geometry = TableGeometry::default();
        terminal
            .draw(|frame| {
                geometry = table.draw(frame, frame.area());
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let y = geometry.body.y;
        // 4-cell column holds two Han glyphs, never a half glyph plus garbage.
        assert_eq!(buffer[(4, y)].symbol(), "香");
        assert_eq!(buffer[(6, y)].symbol(), "港");
        assert_eq!(buffer[(8, y)].symbol(), " ");
        assert_canvas_background(buffer);
    }
}
