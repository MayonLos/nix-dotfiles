//! Frameless mayon-ui rendering for the vault list, markdown preview and
//! transient overlays.
//!
//! Every page follows the shared design contract: `Color::Reset` canvas, one
//! inline title + rule section, a blue `▎` selection marker without a filled
//! row, muted secondary text and a single footer hint. The list and preview are
//! single-panel pages, so neither draws a focus outline.

use crate::{
    app::App,
    capture,
    markdown::{Kind, PreviewLine},
    vault::Note,
};
use mayon_ui::{
    self as ui,
    shell::{self, Shell},
    style::{ListState, Tone},
    text::clip,
    theme::*,
    widgets::{self, body_style_for, card_titled_flat, filter_bar, scrollbar, DataTable},
};
use ratatui::{
    layout::{Alignment, Constraint, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

pub use mayon_ui::terminal;
pub use mayon_ui::Terminal;

/// Search bar placeholder: states the Matcher capabilities and both exits.
const SEARCH_PLACEHOLDER: &str = "输入标题/路径、中文、拼音或首字母 · Enter 保留 · Esc 清除";

pub const HELP: &str = "\
笔记列表
  j/k 或 ↑/↓     移动选择
  Enter          预览当前笔记
  /              增量搜索（标题/路径、中文、拼音、首字母）
  n              写一条到 inbox 日记
  r              重新扫描 vault
  ?              本帮助
  q              退出

搜索输入
  ↑/↓            仍可选择条目
  Enter          保留查询
  Esc            清除查询

预览
  j/k PgUp/PgDn Home/End  滚动
  o              用 $EDITOR 打开（退出后自动刷新）
  b              查看反向链接
  Esc            返回列表

反向链接
  j/k 滚动   Esc 或 b 关闭

说明：除写入 inbox 日记外，本工具不修改 vault 或配置。";

/// Draw one frame.
pub fn draw(app: &mut App, frame: &mut Frame) {
    let notice = app
        .notice
        .visible()
        .map(|(text, tone)| (tone, text.to_owned()));
    let chrome = Shell::new("笔记")
        .context(header_context(app))
        .hint(app.hint())
        .notice(notice);
    let layout = shell::shell(frame, frame.area(), &chrome);
    if layout.too_small {
        return;
    }
    if let Some(error) = &app.load_error {
        draw_load_error(frame, layout.body, error);
    } else if app.preview.is_some() {
        draw_preview(app, frame, layout.body);
    } else {
        draw_list(app, frame, layout.body);
    }
    if app.searching {
        filter_bar(frame, layout.footer, "搜索", &app.query, SEARCH_PLACEHOLDER);
    }
    if app.help {
        ui::modal::help(frame, HELP);
    }
    if app.backlinks.is_some() {
        draw_backlinks(app, frame);
    }
    if app.capture.is_some() {
        draw_capture(app, frame);
    }
}

fn header_context(app: &App) -> Vec<Span<'static>> {
    vec![
        ui::muted(app.vault_label()),
        ui::muted("  ·  "),
        ui::muted(app.hits_label()),
    ]
}

fn section_title(app: &App) -> String {
    match app.config.vault.file_name() {
        Some(name) => format!("笔记 · {}", name.to_string_lossy()),
        None => "笔记".to_owned(),
    }
}

fn draw_list(app: &mut App, frame: &mut Frame, area: Rect) {
    const HEADERS: [(&str, Alignment); 3] = [
        ("笔记", Alignment::Left),
        ("路径", Alignment::Left),
        ("修改", Alignment::Right),
    ];
    const WIDTHS: [Constraint; 3] = [
        Constraint::Percentage(46),
        Constraint::Percentage(38),
        Constraint::Length(12),
    ];
    let title = section_title(app);
    let table = DataTable::new(&title, &HEADERS, &WIDTHS, list_rows(app))
        .count(Some(ui::muted(app.hits_label())))
        .selected(Some(app.selected))
        .outline(false);
    let geometry = table.draw(frame, area);
    if geometry.len == 0 {
        let body = if geometry.body.height > 0 {
            geometry.body
        } else {
            area
        };
        let detail = if app.query.is_empty() {
            "vault 中没有 .md 笔记 · r 重新扫描"
        } else {
            "Esc 清除搜索 · / 修改查询"
        };
        ui::style::list_state(frame, body, ListState::Empty, detail);
        return;
    }
    scrollbar(
        frame,
        area,
        geometry.offset,
        geometry.len,
        geometry.rows,
        true,
    );
}

fn list_rows(app: &App) -> Vec<Vec<Line<'static>>> {
    let Some(vault) = &app.vault else {
        return Vec::new();
    };
    app.filtered
        .iter()
        .map(|&index| {
            let note = &vault.notes[index];
            vec![
                note_line(app, note),
                path_line(app, note),
                Line::raw(note.short_modified()),
            ]
        })
        .collect()
}

/// Title cell with the Matcher's yellow hit ranges. The `DataTable` selection
/// style brightens the non-hit spans while hit spans keep their yellow.
fn note_line(app: &App, note: &Note) -> Line<'static> {
    if app.matcher.matches(&note.title) {
        app.matcher.highlight(&note.title)
    } else {
        Line::raw(note.title.clone())
    }
}

/// Secondary path cell: muted ink, but highlighted when the query matched the
/// vault-relative path instead of the title.
fn path_line(app: &App, note: &Note) -> Line<'static> {
    if !app.matcher.matches(&note.title) && app.matcher.matches(&note.rel_stem) {
        mute_unstyled(app.matcher.highlight(&note.rel_stem))
    } else {
        Line::styled(note.rel_stem.clone(), Style::default().fg(MUTED))
    }
}

fn mute_unstyled(line: Line<'static>) -> Line<'static> {
    Line::from(
        line.spans
            .into_iter()
            .map(|span| {
                let style = if span.style.fg.is_some() {
                    span.style
                } else {
                    Style::default().fg(MUTED)
                };
                Span::styled(span.content, style)
            })
            .collect::<Vec<_>>(),
    )
}

fn draw_preview(app: &mut App, frame: &mut Frame, area: Rect) {
    let Some(preview) = app.preview.as_mut() else {
        return;
    };
    let title = format!("预览 · {}", preview.title);
    let inner = card_titled_flat(
        frame,
        area,
        &title,
        true,
        Some(ui::muted(preview.rel.clone())),
    );
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let meta = format!("{} · {}", preview.rel, preview.modified);
    frame.render_widget(
        Paragraph::new(Span::styled(
            clip(&meta, inner.width as usize),
            Style::default().fg(MUTED),
        )),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );
    let content = Rect::new(
        inner.x,
        inner.y.saturating_add(2),
        inner.width,
        inner.height.saturating_sub(2),
    );
    preview.viewport = content.height;
    if content.width == 0 || content.height == 0 {
        return;
    }
    let lines = if preview.lines.is_empty() {
        vec![Line::styled("（空文件）", Style::default().fg(MUTED))]
    } else {
        preview
            .lines
            .iter()
            .map(|line| preview_line(line, content.width))
            .collect::<Vec<_>>()
    };
    let total = preview.lines.len();
    let max_scroll = lines.len().saturating_sub(content.height as usize);
    if usize::from(preview.scroll) > max_scroll {
        preview.scroll = u16::try_from(max_scroll).unwrap_or(u16::MAX);
    }
    frame.render_widget(Paragraph::new(lines).scroll((preview.scroll, 0)), content);
    scrollbar(
        frame,
        content,
        usize::from(preview.scroll),
        total,
        content.height as usize,
        true,
    );
}

/// One preview block as plain text with structural ink: heading markers are
/// muted `#` runs, lists use a muted bullet, code is dimmer `FG`, rules use the
/// `SELECTION` token. No syntax highlighting is attempted.
fn preview_line(line: &PreviewLine, width: u16) -> Line<'static> {
    let body = body_style_for(true);
    let muted = Style::default().fg(MUTED);
    match line.kind {
        Kind::Heading(level) => Line::from(vec![
            Span::styled(format!("{} ", "#".repeat(level as usize)), muted),
            Span::styled(line.text.clone(), body.add_modifier(Modifier::BOLD)),
        ]),
        Kind::Body => Line::styled(line.text.clone(), body),
        Kind::Quote => Line::from(vec![
            Span::styled("│ ", Style::default().fg(SELECTION)),
            Span::styled(line.text.clone(), Style::default().fg(FG)),
        ]),
        Kind::List => Line::from(vec![
            Span::styled("• ", muted),
            Span::styled(line.text.clone(), body),
        ]),
        Kind::Task(done) => Line::from(vec![
            Span::styled(if done { "[x] " } else { "[ ] " }, muted),
            Span::styled(line.text.clone(), body),
        ]),
        Kind::Code => Line::styled(format!("  {}", line.text), Style::default().fg(FG)),
        Kind::Rule => widgets::rule(width),
    }
}

fn draw_backlinks(app: &mut App, frame: &mut Frame) {
    let Some(state) = app.backlinks.as_mut() else {
        return;
    };
    let max_scroll = ui::modal::scroll_dialog(
        frame,
        "反向链接",
        &state.body,
        Tone::Info,
        state.scroll,
        "j/k 滚动  Esc 关闭",
    );
    state.max_scroll = max_scroll;
    if state.scroll > max_scroll {
        state.scroll = max_scroll;
    }
}

fn draw_capture(app: &App, frame: &mut Frame) {
    let Some(input) = &app.capture else {
        return;
    };
    let target = capture::daily_file(&app.config.inbox_path(), &capture::local_now());
    let label = target
        .strip_prefix(&app.config.vault)
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| target.display().to_string());
    let title = format!("日记捕捉 · {label}");
    ui::modal::input(frame, &title, "内容", input, "Enter 写入 · Esc 取消");
}

fn draw_load_error(frame: &mut Frame, area: Rect, error: &str) {
    let inner = card_titled_flat(frame, area, "无法读取 vault", true, None);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    frame.render_widget(
        Paragraph::new(format!("{error}\n\n检查路径后按 r 重新扫描。"))
            .style(body_style_for(true))
            .wrap(Wrap { trim: false }),
        inner,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, test_support::TempDir};
    use ratatui::{backend::TestBackend, Terminal};
    use std::path::PathBuf;

    /// Visible text of a buffer, one row per line, skipping wide-glyph
    /// continuation cells (the shared helper in `mayon-ui` is crate-private).
    fn buffer_text(buffer: &ratatui::buffer::Buffer) -> String {
        let mut text = String::new();
        for y in buffer.area.y..buffer.area.bottom() {
            let mut x = buffer.area.x;
            while x < buffer.area.right() {
                let symbol = buffer[(x, y)].symbol();
                text.push_str(symbol);
                let cells = u16::try_from(ui::text::width(symbol)).unwrap_or(1).max(1);
                x = x.saturating_add(cells);
            }
            text.push('\n');
        }
        text
    }

    fn app_for(fixture: &TempDir) -> App {
        App::new(
            Config {
                vault: fixture.path().to_path_buf(),
                inbox: PathBuf::from("Inbox"),
            },
            Vec::new(),
        )
    }

    fn draw_to_text(app: &mut App, width: u16, height: u16) -> String {
        let buffer = terminal_buffer(app, width, height);
        buffer_text(&buffer)
    }

    #[test]
    fn list_renders_titles_paths_and_the_hit_count() {
        let fixture = TempDir::new("ui-list");
        fixture.write_with_mtime("alpha.md", "", 300);
        fixture.write_with_mtime("nested/beta.md", "", 200);
        fixture.write_with_mtime("gamma.md", "", 100);
        let mut app = app_for(&fixture);
        let screen = draw_to_text(&mut app, 120, 24);
        assert!(screen.contains("alpha"), "{screen}");
        assert!(screen.contains("nested/beta"), "{screen}");
        assert!(screen.contains("3 篇"), "{screen}");
        // Newest note is selected: blue marker in the first data column.
        let buffer = terminal_buffer(&mut app, 120, 24);
        let marker = (0..120)
            .find(|x| (0..24).any(|y| buffer[(*x, y)].symbol() == "▎"))
            .expect("selection marker");
        let marker_row = (0..24)
            .find(|y| buffer[(marker, *y)].symbol() == "▎")
            .unwrap();
        assert_eq!(buffer[(marker, marker_row)].fg, BLUE);
    }

    fn terminal_buffer(app: &mut App, width: u16, height: u16) -> ratatui::buffer::Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(app, frame)).unwrap();
        terminal.backend().buffer().clone()
    }

    #[test]
    fn search_highlights_hits_and_shows_the_filter_bar() {
        let fixture = TempDir::new("ui-search");
        fixture.write_with_mtime("香港笔记.md", "", 300);
        fixture.write_with_mtime("other.md", "", 200);
        let mut app = app_for(&fixture);
        app.key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('/'),
            crossterm::event::KeyModifiers::NONE,
        ));
        for character in "xg".chars() {
            app.key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(character),
                crossterm::event::KeyModifiers::NONE,
            ));
        }
        let screen = draw_to_text(&mut app, 120, 24);
        assert!(screen.contains("命中 1 / 2"), "{screen}");
        let buffer = terminal_buffer(&mut app, 120, 24);
        let yellow = buffer.content.iter().any(|cell| cell.fg == YELLOW);
        assert!(yellow, "matched characters must be highlighted");
    }

    #[test]
    fn preview_renders_heading_metadata_and_plain_body() {
        use crate::markdown;
        let fixture = TempDir::new("ui-preview");
        fixture.write_with_mtime("note.md", "# 标题\n\n**正文** 与 `代码`\n\n- 列表\n", 300);
        let mut app = app_for(&fixture);
        app.key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ));
        assert!(app.preview.is_some());
        let expected = markdown::render("# 标题\n\n**正文** 与 `代码`\n\n- 列表\n");
        assert_eq!(app.preview.as_ref().unwrap().lines, expected);
        let screen = draw_to_text(&mut app, 120, 24);
        assert!(screen.contains("预览 · note"), "{screen}");
        assert!(screen.contains("note.md"), "{screen}");
        assert!(screen.contains("# 标题"), "{screen}");
        assert!(screen.contains("正文 与 代码"), "{screen}");
    }

    #[test]
    fn too_small_terminal_gets_the_shared_hint() {
        let fixture = TempDir::new("ui-small");
        fixture.write_with_mtime("note.md", "", 100);
        let mut app = app_for(&fixture);
        let screen = draw_to_text(&mut app, 60, 12);
        assert!(screen.contains("太小"), "{screen}");
    }
}
