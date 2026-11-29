//! Shared application shell: title, underlined navigation tabs, context summary,
//! thin rules and a single hint/notice footer.
//!
//! Every tool draws the same frame so the desktop reads as one product:
//!
//! ```text
//!  Clash  1 概览  2 代理  3 订阅               ● 运行 · rule
//! ─────────────────────────────────────────────────────────
//!  代理状态与出口
//! ─────────────────────────────────────────────────────────
//!   ● 运行 · rule
//!
//!  最近 60 秒
//! ─────────────────────────────────────────────────────────
//!   上传 1.2 KiB/s        下载 3.4 KiB/s
//! ─────────────────────────────────────────────────────────
//!  j/k 移动  Enter 打开  / 过滤                          ✓ 已连接
//! ```
//!
//! The canvas is painted with [`Color::Reset`] so Kitty's translucent deep
//! background (the One Dark `deep` token at 0.96 opacity) shows through. No
//! widget paints a background surface: sections rely on titles, thin rules,
//! whitespace and, for the keyboard-focused section, a 1px blue outline.

use crate::{
    style::Tone,
    text::{clip, line_width, width},
    theme::*,
    widgets::{hint_bar, rule, tab_parts, tab_text_width},
};
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
    Frame,
};

/// Minimum terminal size in cells; smaller terminals get a centered hint instead
/// of a clipped layout.
pub const MIN_WIDTH: u16 = 72;
pub const MIN_HEIGHT: u16 = 18;

/// Below this width the shell hides tab numbers and the right-hand context so the
/// title and labels stay readable.
pub const COMPACT_WIDTH: u16 = 100;

/// One navigation tab. `number` is the printed shortcut hint (defaults to the
/// 1-based position); `enabled` keeps a tab visible but muted when the
/// application knows it cannot be selected right now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Tab<'a> {
    pub label: &'a str,
    pub number: Option<u8>,
    pub enabled: bool,
}

impl<'a> Tab<'a> {
    pub const fn new(label: &'a str) -> Self {
        Self {
            label,
            number: None,
            enabled: true,
        }
    }

    pub const fn numbered(number: u8, label: &'a str) -> Self {
        Self {
            label,
            number: Some(number),
            enabled: true,
        }
    }

    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// Application shell description. Build it once per frame; the owned context and
/// notice are the only allocations, and both are small.
#[derive(Clone, Debug)]
pub struct Shell<'a> {
    pub title: &'a str,
    pub tabs: &'a [Tab<'a>],
    pub active: usize,
    pub context: Vec<Span<'static>>,
    pub hint: &'a str,
    pub notice: Option<(Tone, String)>,
}

impl<'a> Shell<'a> {
    pub fn new(title: &'a str) -> Self {
        Self {
            title,
            tabs: &[],
            active: 0,
            context: Vec::new(),
            hint: "",
            notice: None,
        }
    }

    pub fn tabs(mut self, tabs: &'a [Tab<'a>], active: usize) -> Self {
        self.tabs = tabs;
        self.active = active;
        self
    }

    pub fn context(mut self, context: Vec<Span<'static>>) -> Self {
        self.context = context;
        self
    }

    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    pub fn notice(mut self, notice: Option<(Tone, String)>) -> Self {
        self.notice = notice;
        self
    }
}

/// Geometry returned by [`shell`]. Applications draw their content into `body`,
/// place inline filters over `footer`, and use [`ShellLayout::tab_at`] for mouse
/// hit testing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShellLayout {
    pub header: Rect,
    pub body: Rect,
    pub footer: Rect,
    /// Clickable tab rectangles, one per fully visible tab.
    pub tab_areas: Vec<Rect>,
    /// True when the terminal was below [`MIN_WIDTH`] × [`MIN_HEIGHT`]; `body` is
    /// then empty and the application must skip body/overlay drawing.
    pub too_small: bool,
}

impl ShellLayout {
    /// Index of the tab under `(column, row)`, for mouse navigation.
    pub fn tab_at(&self, column: u16, row: u16) -> Option<usize> {
        self.tab_areas
            .iter()
            .position(|area| area.contains((column, row).into()))
    }
}

/// Whether `area` is below the shared minimum size.
pub fn is_too_small(area: Rect) -> bool {
    area.width < MIN_WIDTH || area.height < MIN_HEIGHT
}

/// Draw the centered "window too small" hint and return true when `area` cannot
/// host the shared layout. Applications normally rely on [`shell`] returning an
/// empty body instead of calling this directly.
pub fn too_small(frame: &mut Frame, area: Rect) -> bool {
    if !is_too_small(area) {
        return false;
    }
    frame.render_widget(
        Block::default().style(Style::default().bg(Color::Reset)),
        area,
    );
    let title = clip("终端窗口太小", area.width as usize);
    let detail = clip(
        &format!(
            "至少需要 {MIN_WIDTH} × {MIN_HEIGHT} 格 · 当前 {} × {}",
            area.width, area.height
        ),
        area.width as usize,
    );
    let lines = vec![
        Line::styled(title, Style::default().fg(BRIGHTFG)),
        Line::styled(detail, Style::default().fg(MUTED)),
    ];
    let height = lines.len() as u16;
    let y = area.y + area.height.saturating_sub(height) / 2;
    frame.render_widget(
        Paragraph::new(lines).alignment(ratatui::layout::Alignment::Center),
        Rect::new(area.x, y, area.width, height.min(area.height)),
    );
    true
}

/// Paint the translucent canvas (`Color::Reset`) so the terminal's One Dark
/// background shows through. [`shell`] calls this itself; containers that
/// compose several shells (for example `mayon-tools`, which draws a tool strip
/// and then hands the body to a page shell) call it once for the whole frame.
/// No other widget paints a background, so a single canvas pass is enough.
pub fn canvas(frame: &mut Frame, area: Rect) {
    frame.render_widget(
        Block::default().style(Style::default().bg(Color::Reset)),
        area,
    );
}

/// Draw only the header strip (title, tabs, context) and return the clickable tab
/// areas. Used by launcher-style containers that hand the rest of the area to a
/// page which draws its own [`shell`].
pub fn header(frame: &mut Frame, area: Rect, shell: &Shell) -> Vec<Rect> {
    let mut tab_areas = Vec::new();
    if area.width > 0 && area.height > 0 {
        render_header(
            frame,
            Rect::new(area.x, area.y, area.width, 1),
            shell,
            &mut tab_areas,
        );
    }
    tab_areas
}

/// Draw the shell frame into `area` and return the geometry applications need.
///
/// Rows are fixed: header, separator, body, separator, footer. The body receives
/// no extra margin; cards own their padding so adjacent cards line up with the
/// header text.
pub fn shell(frame: &mut Frame, area: Rect, shell: &Shell) -> ShellLayout {
    canvas(frame, area);
    let mut layout = ShellLayout::default();
    if too_small(frame, area) {
        layout.too_small = true;
        return layout;
    }

    let header = Rect::new(area.x, area.y, area.width, 1);
    let footer = Rect::new(area.x, area.bottom() - 1, area.width, 1);
    let body = Rect::new(
        area.x,
        area.y + 2,
        area.width,
        area.height.saturating_sub(4),
    );
    layout.header = header;
    layout.footer = footer;

    render_header(frame, header, shell, &mut layout.tab_areas);
    frame.render_widget(
        Paragraph::new(rule(area.width)),
        Rect::new(area.x, area.y + 1, area.width, 1),
    );
    frame.render_widget(
        Paragraph::new(rule(area.width)),
        Rect::new(area.x, footer.y - 1, area.width, 1),
    );
    render_footer(frame, footer, shell);

    layout.body = body;
    layout
}

fn render_header(frame: &mut Frame, header: Rect, shell: &Shell, tab_areas: &mut Vec<Rect>) {
    let numbers = header.width >= COMPACT_WIDTH;
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut x = header.x;
    spans.push(Span::raw(" "));
    x += 1;
    if !shell.title.is_empty() {
        let title = clip(shell.title, header.width.saturating_sub(1) as usize);
        x += width(&title) as u16;
        spans.push(Span::styled(
            title,
            Style::default().fg(BRIGHTFG).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::raw("  "));
        x += 2;
    }
    for (index, tab) in shell.tabs.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
            x += 2;
        }
        let cells = tab_text_width(tab, index, numbers);
        if x.saturating_add(cells) > header.right() {
            // Tabs are atomic navigation targets; never draw a partial label.
            break;
        }
        spans.extend(tab_parts(tab, index, index == shell.active, numbers));
        tab_areas.push(Rect::new(x, header.y, cells, 1));
        x += cells;
    }
    frame.render_widget(
        Paragraph::new(crate::text::clip_line(
            Line::from(spans),
            header.width as usize,
        )),
        header,
    );
    if numbers && !shell.context.is_empty() {
        let context = Line::from(shell.context.clone());
        let cells = line_width(&context) as u16;
        let start = header.right().saturating_sub(cells + 1);
        if start >= x.saturating_add(2) {
            frame.render_widget(
                Paragraph::new(context).style(Style::default().fg(MUTED)),
                Rect::new(start, header.y, cells, 1),
            );
        }
    }
}

fn render_footer(frame: &mut Frame, footer: Rect, shell: &Shell) {
    let mut hint_cells = footer.width.saturating_sub(2);
    if let Some((tone, text)) = &shell.notice {
        // The notice keeps its complete tone symbol and wins over the hint; the
        // hint is fitted to whatever remains instead of being cut in half.
        let text = clip(text, footer.width.saturating_sub(6) as usize);
        let cells = width(tone.symbol()) + 1 + width(&text);
        let start = footer.right().saturating_sub(1 + cells as u16);
        frame.render_widget(
            // The tone symbol carries the semantics; the sentence stays in the
            // foreground ink so a notice never becomes a saturated text block.
            Paragraph::new(Line::from(vec![
                Span::styled(
                    format!("{} ", tone.symbol()),
                    Style::default().fg(tone.color()),
                ),
                Span::styled(text, Style::default().fg(FG)),
            ])),
            Rect::new(start, footer.y, cells as u16, 1),
        );
        hint_cells = start.saturating_sub(footer.x + 1).saturating_sub(2);
    }
    if hint_cells >= 4 && !shell.hint.is_empty() {
        frame.render_widget(
            Paragraph::new(hint_bar(shell.hint, hint_cells as usize)),
            Rect::new(footer.x + 1, footer.y, hint_cells, 1),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        style::Tone,
        test_support::{column_of, row as row_text, text as screen_text},
    };
    use ratatui::{backend::TestBackend, Terminal};

    fn tabs() -> [Tab<'static>; 3] {
        [
            Tab::numbered(1, "概览"),
            Tab::numbered(2, "代理"),
            Tab::numbered(3, "订阅"),
        ]
    }

    fn draw(
        area: Rect,
        tabs: &[Tab<'static>],
        context: Vec<Span<'static>>,
    ) -> Terminal<TestBackend> {
        let chrome = Shell::new("Clash")
            .tabs(tabs, 0)
            .context(context)
            .hint("j/k 移动  Enter 打开  ? 帮助")
            .notice(Some((Tone::Success, "已连接".into())));
        let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
        terminal
            .draw(|frame| {
                let layout = shell(frame, area, &chrome);
                assert!(!layout.too_small);
            })
            .unwrap();
        terminal
    }

    #[test]
    fn shell_rows_and_tab_areas_are_stable() {
        let tabs = tabs();
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
        let chrome = Shell::new("Clash")
            .tabs(&tabs, 0)
            .context(vec![crate::muted("rule · 1.2 MiB/s")])
            .hint("j/k 移动  Enter 打开  / 过滤")
            .notice(Some((Tone::Success, "已连接".into())));
        let mut geometry = None;
        terminal
            .draw(|frame| {
                geometry = Some(shell(frame, frame.area(), &chrome));
            })
            .unwrap();
        let layout = geometry.unwrap();
        assert_eq!(layout.header, Rect::new(0, 0, 120, 1));
        assert_eq!(layout.body, Rect::new(0, 2, 120, 26));
        assert_eq!(layout.footer, Rect::new(0, 29, 120, 1));
        assert_eq!(layout.tab_areas.len(), 3);
        // Title "Clash" is 5 cells: 1 leading space + 5 + 2 gap = column 8.
        assert_eq!(layout.tab_areas[0], Rect::new(8, 0, 6, 1));
        assert_eq!(layout.tab_areas[1], Rect::new(16, 0, 6, 1));
        assert_eq!(layout.tab_areas[2], Rect::new(24, 0, 6, 1));
        assert_eq!(layout.tab_at(8, 0), Some(0));
        assert_eq!(layout.tab_at(10, 0), Some(0));
        assert_eq!(layout.tab_at(14, 0), None);
        assert_eq!(layout.tab_at(16, 0), Some(1));
        assert_eq!(layout.tab_at(16, 1), None);
        // Active tab: blue number, bright underlined label.
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(8, 0)].fg, BLUE);
        assert_eq!(buffer[(10, 0)].fg, BRIGHTFG);
        assert!(buffer[(10, 0)].modifier.contains(Modifier::UNDERLINED));
        assert_eq!(buffer[(10, 0)].underline_color, BLUE);
        // Inactive tabs are muted.
        assert_eq!(buffer[(16, 0)].fg, MUTED);
        // Context "rule · 1.2 MiB/s" is 16 cells, right aligned with one cell of
        // trailing padding.
        let context = column_of(buffer, 0, "r").unwrap();
        assert_eq!(context, 120 - 16 - 1);
        assert_eq!(buffer[(context, 0)].fg, MUTED);
        // Footer: hint at the left, success notice at the right.
        assert_eq!(buffer[(1, 29)].fg, BLUE);
        let tick = column_of(buffer, 29, "✓").unwrap();
        // "✓ 已连接" is 1 + 1 + 6 cells, right aligned with one padding cell.
        assert_eq!(tick, 120 - 1 - 8);
        assert_eq!(buffer[(tick, 29)].fg, GREEN);
        // The notice sentence itself is neutral ink, not tone colored.
        assert_eq!(buffer[(tick + 2, 29)].fg, FG);
        // Separators are drawn with the low-saturation selection token.
        assert_eq!(buffer[(0, 1)].symbol(), "─");
        assert_eq!(buffer[(0, 1)].fg, SELECTION);
    }

    #[test]
    fn compact_width_hides_numbers_and_context() {
        let tabs = tabs();
        let terminal = draw(
            Rect::new(0, 0, 90, 24),
            &tabs,
            vec![crate::muted("rule · 1.2 MiB/s")],
        );
        let buffer = terminal.backend().buffer();
        let header = row_text(buffer, 0);
        assert!(header.contains("概览"), "{header}");
        assert!(!header.contains("1 概览"), "{header}");
        assert!(!header.contains("MiB"), "{header}");
    }

    #[test]
    fn minimum_size_boundary_and_too_small_hint() {
        assert!(!is_too_small(Rect::new(0, 0, MIN_WIDTH, MIN_HEIGHT)));
        assert!(is_too_small(Rect::new(0, 0, MIN_WIDTH - 1, MIN_HEIGHT)));
        assert!(is_too_small(Rect::new(0, 0, MIN_WIDTH, MIN_HEIGHT - 1)));

        let tabs = tabs();
        let mut terminal = Terminal::new(TestBackend::new(72, 18)).unwrap();
        let chrome = Shell::new("Clash").tabs(&tabs, 1).hint("q 退出");
        let mut geometry = None;
        terminal
            .draw(|frame| {
                geometry = Some(shell(frame, frame.area(), &chrome));
            })
            .unwrap();
        let layout = geometry.unwrap();
        assert!(!layout.too_small);
        assert_eq!(layout.body.height, 14);

        let mut terminal = Terminal::new(TestBackend::new(60, 12)).unwrap();
        let chrome = Shell::new("Clash").tabs(&tabs, 0);
        let mut geometry = None;
        terminal
            .draw(|frame| {
                geometry = Some(shell(frame, frame.area(), &chrome));
            })
            .unwrap();
        let layout = geometry.unwrap();
        assert!(layout.too_small);
        assert!(layout.body.is_empty());
        let buffer = terminal.backend().buffer();
        let screen = screen_text(buffer);
        assert!(screen.contains("太小"), "{screen}");
        assert!(screen.contains("72"), "{screen}");
    }

    #[test]
    fn header_strip_matches_the_shell_header_and_reports_tabs() {
        let tabs = tabs();
        let mut terminal = Terminal::new(TestBackend::new(100, 21)).unwrap();
        let chrome = Shell::new("Clash").tabs(&tabs, 1).hint("q 退出");
        let mut stripped = Vec::new();
        let mut full = None;
        terminal
            .draw(|frame| {
                super::canvas(frame, frame.area());
                stripped = header(frame, frame.area(), &chrome);
                full = Some(super::shell(frame, frame.area(), &chrome));
            })
            .unwrap();
        let full = full.unwrap();
        assert_eq!(stripped, full.tab_areas);
        assert_eq!(stripped[0].y, 0);
        assert_eq!(stripped.len(), 3);
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 0)].bg, Color::Reset);
    }

    #[test]
    fn canvas_first_cell_is_reset_even_after_an_opaque_frame() {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| {
                frame.render_widget(
                    Block::default().style(Style::default().bg(BG)),
                    frame.area(),
                );
            })
            .unwrap();
        assert_eq!(terminal.backend().buffer()[(0, 0)].bg, BG);
        let chrome = Shell::new("Clash").hint("q 退出");
        terminal
            .draw(|frame| {
                shell(frame, frame.area(), &chrome);
            })
            .unwrap();
        assert_eq!(terminal.backend().buffer()[(0, 0)].bg, Color::Reset);
        assert_eq!(terminal.backend().buffer()[(40, 12)].bg, Color::Reset);
    }
}
