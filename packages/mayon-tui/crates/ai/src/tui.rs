//! Drawing for `mayon-ai` using the shared `mayon-ui` One Dark design system.
//!
//! The page is a single-panel frameless layout: the shell header carries the
//! connection state, the body is a section titled `对话` (title row + thin rule),
//! the message stream above an input row, and a footer-like status row with the
//! elapsed time and token usage. Nothing paints a background; only the blue
//! focus markers, role markers and semantic symbols carry color.

use crate::{
    app::{App, Connection, Overlay},
    chat::{Message, MessageStatus, Role},
};
use mayon_ui::{
    self as ui,
    shell::{self, Shell},
    style::Tone,
    text,
    theme::*,
    widgets,
};
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use std::time::Instant;

const TITLE: &str = "mayon-ai";

/// Render one full frame. Mutates only scroll geometry, never conversation data.
pub fn draw(frame: &mut Frame, app: &mut App) {
    let hint = match &app.connection {
        Connection::Failed(_) => "R 重试  ? 帮助  Ctrl+C 退出",
        Connection::Connecting => "? 帮助  Ctrl+C 退出",
        Connection::Ready { .. } => {
            "Enter 发送  ↑↓ 滚动  PgUp/PgDn 翻页  Esc 取消  c 复制  ? 帮助  Ctrl+C 退出"
        }
    };
    let shell = Shell::new(TITLE)
        .context(context_spans(app))
        .hint(hint)
        .notice(
            app.notice()
                .visible()
                .map(|(text, tone)| (tone, text.to_owned())),
        );
    let layout = shell::shell(frame, frame.area(), &shell);
    if layout.too_small {
        return;
    }
    match body_kind(app) {
        BodyKind::Failed => draw_failure(frame, layout.body, app),
        BodyKind::Connecting => draw_connecting(frame, layout.body, app),
        BodyKind::Chat => draw_chat(frame, layout.body, app),
    }
    match app.overlay() {
        Overlay::Help => {
            let help = app.help_text();
            ui::modal::help(frame, &help);
        }
        Overlay::Quit => {
            let body = if app.streaming() {
                "当前回答正在生成，退出将中断本次请求。\n对话记录只保存在内存中，退出后不保留。"
            } else {
                "对话记录只保存在内存中，退出后不保留。"
            };
            ui::modal::confirm(frame, "退出 mayon-ai？", body);
        }
        Overlay::None => {}
    }
}

#[derive(Clone, Copy)]
enum BodyKind {
    Failed,
    Connecting,
    Chat,
}

fn body_kind(app: &App) -> BodyKind {
    match app.connection {
        Connection::Failed(_) => BodyKind::Failed,
        Connection::Connecting => BodyKind::Connecting,
        Connection::Ready { .. } => BodyKind::Chat,
    }
}

/// Right end of the shell header: connection dot and active model.
fn context_spans(app: &App) -> Vec<Span<'static>> {
    match &app.connection {
        Connection::Connecting => vec![
            Span::styled("◌", Style::default().fg(MUTED)),
            Span::styled(" 连接中", Style::default().fg(MUTED)),
        ],
        Connection::Failed(_) => vec![
            Span::styled("×", Style::default().fg(RED)),
            Span::styled(" 未连接", Style::default().fg(MUTED)),
        ],
        Connection::Ready { models } => {
            let mut spans = vec![Span::styled("●", Style::default().fg(GREEN))];
            let model = app.model().unwrap_or("未选择模型");
            spans.push(Span::styled(
                format!(" {}", text::clip(model, 48)),
                Style::default().fg(FG),
            ));
            if models.len() > 1 {
                spans.push(Span::styled(
                    format!(" 等 {} 个", models.len()),
                    Style::default().fg(MUTED),
                ));
            }
            spans
        }
    }
}

fn draw_chat(frame: &mut Frame, area: Rect, app: &mut App) {
    let inner = inset_horizontal(area, 1);
    if inner.width < 20 || inner.height < 6 {
        return;
    }
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .split(inner);
    draw_section_title(frame, rows[0], app);
    frame.render_widget(Paragraph::new(widgets::rule(inner.width)), rows[1]);
    if app.chat().is_empty() {
        draw_welcome(frame, rows[2], app);
    } else {
        draw_messages(frame, rows[2], app);
    }
    frame.render_widget(Paragraph::new(widgets::rule(inner.width)), rows[3]);
    draw_input(frame, rows[4], app);
    draw_status(frame, rows[5], app);
}

fn draw_section_title(frame: &mut Frame, area: Rect, app: &App) {
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "对话",
            Style::default().fg(BRIGHTFG).add_modifier(Modifier::BOLD),
        ))),
        area,
    );
    let count = app.chat().messages().len();
    let detail = match (count, app.streaming()) {
        (0, _) => String::new(),
        (count, true) => format!("{count} 条消息 · 生成中"),
        (count, false) => format!("{count} 条消息"),
    };
    if detail.is_empty() || text::width(&detail) + 2 >= area.width as usize {
        return;
    }
    frame.render_widget(
        Paragraph::new(Line::styled(detail, Style::default().fg(MUTED)))
            .alignment(Alignment::Right),
        area,
    );
}

/// Welcome screen before the first message: connection facts and the loaded
/// model list, so `GET /v1/models` is visible to the user.
fn draw_welcome(frame: &mut Frame, area: Rect, app: &App) {
    let mut lines: Vec<Line<'static>> = vec![
        Line::from(vec![
            Span::styled(
                TITLE,
                Style::default().fg(BLUE).add_modifier(Modifier::BOLD),
            ),
            Span::styled(" · 本地 llama.cpp 对话", Style::default().fg(MUTED)),
        ]),
        Line::raw(""),
        Line::from(vec![
            Span::styled("✓ ", Style::default().fg(GREEN)),
            Span::styled("已连接 llama-server", Style::default().fg(BRIGHTFG)),
        ]),
        Line::from(vec![
            Span::styled("  endpoint  ", Style::default().fg(MUTED)),
            Span::styled(app.config().endpoint().to_owned(), Style::default().fg(FG)),
        ]),
    ];
    if let Some(path) = app.loaded().path() {
        lines.push(Line::from(vec![
            Span::styled("  配置文件  ", Style::default().fg(MUTED)),
            Span::styled(path.display().to_string(), Style::default().fg(FG)),
        ]));
    }
    let models = app.models();
    if models.len() == 1 {
        lines.push(Line::from(vec![
            Span::styled("  模型      ", Style::default().fg(MUTED)),
            Span::styled(models[0].clone(), Style::default().fg(FG)),
        ]));
    } else {
        lines.push(Line::styled(
            format!("  模型（{} 个）", models.len()),
            Style::default().fg(MUTED),
        ));
        for model in models {
            let active = app.model() == Some(model.as_str());
            lines.push(Line::from(vec![
                widgets::row_marker(active, true),
                Span::styled(
                    format!(" {model}"),
                    Style::default().fg(if active { BRIGHTFG } else { FG }),
                ),
            ]));
        }
    }
    if !app.context_files().is_empty() {
        lines.push(Line::styled(
            format!("  上下文文件  {} 个", app.context_files().len()),
            Style::default().fg(MUTED),
        ));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        "直接输入问题，Enter 发送。",
        Style::default().fg(BRIGHTFG),
    ));
    lines.push(Line::styled(
        "Esc 取消生成 · c 复制最后回答 · ? 查看帮助",
        Style::default().fg(MUTED),
    ));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

fn draw_messages(frame: &mut Frame, area: Rect, app: &mut App) {
    let paragraph = Paragraph::new(message_lines(app)).wrap(Wrap { trim: false });
    let total = paragraph.line_count(area.width);
    let viewport = area.height.max(1) as usize;
    app.page_height = viewport;
    app.max_scroll = total.saturating_sub(viewport);
    if app.follow {
        app.scroll = app.max_scroll;
    } else {
        app.scroll = app.scroll.min(app.max_scroll);
    }
    let offset = u16::try_from(app.scroll).unwrap_or(u16::MAX);
    frame.render_widget(paragraph.scroll((offset, 0)), area);
    widgets::scrollbar(frame, area, app.scroll, total, viewport, true);
}

fn message_lines(app: &App) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for (index, message) in app.chat().messages().iter().enumerate() {
        if index > 0 {
            lines.push(Line::raw(""));
        }
        lines.push(label_line(message));
        let content_style = match message.role {
            Role::User => Style::default().fg(BRIGHTFG),
            Role::Assistant => Style::default().fg(FG),
        };
        if message.content.is_empty() {
            if message.status.is_streaming() {
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled("▌", Style::default().fg(BLUE)),
                ]));
            }
        } else {
            let content: Vec<&str> = message.content.split('\n').collect();
            let last = content.len().saturating_sub(1);
            for (line_index, line) in content.iter().enumerate() {
                let mut spans = vec![
                    Span::raw("  "),
                    Span::styled((*line).to_owned(), content_style),
                ];
                if message.status.is_streaming() && line_index == last {
                    spans.push(Span::styled("▌", Style::default().fg(BLUE)));
                }
                lines.push(Line::from(spans));
            }
        }
        if let MessageStatus::Failed(error) = &message.status {
            for detail in error.lines() {
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(
                        format!("{} {detail}", Tone::Error.symbol()),
                        Style::default().fg(dim(RED)),
                    ),
                ]));
            }
        }
    }
    lines
}

fn label_line(message: &Message) -> Line<'static> {
    let marker = match message.role {
        Role::User => BLUE,
        Role::Assistant => GREEN,
    };
    let mut spans = vec![
        Span::styled("▎", Style::default().fg(marker)),
        Span::styled(
            format!(" {}", message.role.label()),
            Style::default().fg(MUTED),
        ),
    ];
    let status = match &message.status {
        MessageStatus::Streaming => Some(("生成中…", dim(CYAN))),
        MessageStatus::Cancelled => Some(("已取消", dim(YELLOW))),
        MessageStatus::Failed(_) => Some(("失败", dim(RED))),
        MessageStatus::Complete => None,
    };
    if let Some((text, color)) = status {
        spans.push(Span::styled(
            format!("  {text}"),
            Style::default().fg(color),
        ));
    }
    Line::from(spans)
}

fn draw_input(frame: &mut Frame, area: Rect, app: &mut App) {
    if area.width < 4 || area.height == 0 {
        return;
    }
    frame.render_widget(
        Paragraph::new(Span::styled("▏", Style::default().fg(BLUE))),
        Rect::new(area.x, area.y, 1, 1),
    );
    let field = Rect::new(
        area.x.saturating_add(2),
        area.y,
        area.width.saturating_sub(2),
        1,
    );
    if app.overlay() == Overlay::None {
        // The real terminal cursor marks the insertion point; `TextInput::render`
        // owns the horizontal scrolling.
        app.input
            .render(frame, field, Style::default().fg(BRIGHTFG));
    } else {
        let value = text::clip(app.input().as_str(), field.width as usize);
        frame.render_widget(
            Paragraph::new(Line::styled(value, Style::default().fg(BRIGHTFG))),
            field,
        );
    }
}

fn draw_status(frame: &mut Frame, area: Rect, app: &App) {
    let (tone, status) = app.footer_status(Instant::now());
    let usage = app.footer_usage();
    let usage_width = usage.as_deref().map(text::width).unwrap_or(0);
    let left_width = (area.width as usize).saturating_sub(usage_width.saturating_add(2));
    let status = text::clip(&status, left_width.saturating_sub(2));
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                format!("{} ", tone.symbol()),
                Style::default().fg(tone.color()),
            ),
            Span::styled(status, Style::default().fg(FG)),
        ])),
        area,
    );
    if let Some(usage) = usage {
        if usage_width + 2 <= area.width as usize {
            frame.render_widget(
                Paragraph::new(Line::styled(usage, Style::default().fg(MUTED)))
                    .alignment(Alignment::Right),
                area,
            );
        }
    }
}

fn draw_connecting(frame: &mut Frame, area: Rect, app: &App) {
    let inner = inset_horizontal(area, 1);
    let detail = format!("endpoint：{}", app.config().endpoint());
    ui::empty_state(
        frame,
        inner,
        "◌",
        "正在连接 llama-server…",
        &detail,
        Tone::Action,
    );
}

fn draw_failure(frame: &mut Frame, area: Rect, app: &App) {
    let Connection::Failed(error) = &app.connection else {
        return;
    };
    let inner = inset_horizontal(area, 1);
    let rows = Layout::vertical([Constraint::Length(7), Constraint::Min(0)]).split(inner);
    ui::empty_state(
        frame,
        rows[0],
        "×",
        "无法连接 llama-server",
        "R 重试  ? 帮助  Ctrl+C 退出",
        Tone::Error,
    );
    let mut lines: Vec<Line<'static>> = vec![Line::raw("")];
    for line in error.message().lines() {
        lines.push(Line::styled(line.to_owned(), Style::default().fg(FG)));
    }
    if let Some(suggestion) = error.suggestion() {
        lines.push(Line::raw(""));
        for line in suggestion.lines() {
            lines.push(Line::styled(line.to_owned(), Style::default().fg(MUTED)));
        }
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        Span::styled("endpoint  ", Style::default().fg(MUTED)),
        Span::styled(app.config().endpoint().to_owned(), Style::default().fg(FG)),
    ]));
    if let Some(path) = app.loaded().path() {
        lines.push(Line::from(vec![
            Span::styled("配置文件  ", Style::default().fg(MUTED)),
            Span::styled(path.display().to_string(), Style::default().fg(FG)),
        ]));
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), rows[1]);
}

fn inset_horizontal(area: Rect, amount: u16) -> Rect {
    Rect::new(
        area.x.saturating_add(amount),
        area.y,
        area.width.saturating_sub(amount.saturating_mul(2)),
        area.height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::App,
        config::{Config, ConfigSource, LoadedConfig},
        error::ChatError,
    };
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{backend::TestBackend, buffer::Buffer, Terminal};

    fn app_with(model: &str) -> App {
        let loaded = LoadedConfig {
            config: Config::default(),
            source: ConfigSource::Defaults,
        };
        let mut app = App::new(loaded, Vec::new(), Vec::new());
        app.connection = Connection::Ready {
            models: vec![model.to_owned()],
        };
        app.model = Some(model.to_owned());
        app
    }

    fn buffer_of(app: &mut App, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal.backend().buffer().clone()
    }

    /// Flatten the buffer into rows. Wide glyphs occupy two cells: the second
    /// cell keeps the default space, so advance by the glyph width to avoid
    /// inserting a fake space between CJK characters.
    fn screen_text(buffer: &Buffer) -> String {
        let area = buffer.area;
        let mut text = String::new();
        for y in area.y..area.bottom() {
            let mut x = area.x;
            while x < area.right() {
                let symbol = buffer[(x, y)].symbol();
                text.push_str(symbol);
                let cells = text::width(symbol).max(1) as u16;
                x = x.saturating_add(cells);
            }
            text.push('\n');
        }
        text
    }

    #[test]
    fn welcome_screen_shows_connection_and_models() {
        let mut app = app_with("Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf");
        let text = screen_text(&buffer_of(&mut app, 100, 24));
        assert!(text.contains("mayon-ai"), "{text}");
        assert!(text.contains("已连接 llama-server"), "{text}");
        assert!(
            text.contains("Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf"),
            "{text}"
        );
        assert!(text.contains("Enter 发送"), "{text}");
    }

    #[test]
    fn failure_screen_shows_error_suggestion_and_retry_keys() {
        let loaded = LoadedConfig {
            config: Config::default(),
            source: ConfigSource::Defaults,
        };
        let mut app = App::new(loaded, Vec::new(), Vec::new());
        app.connection = Connection::Failed(ChatError::Connect {
            endpoint: "http://127.0.0.1:8080".to_owned(),
            detail: "connection refused".to_owned(),
        });
        let text = screen_text(&buffer_of(&mut app, 100, 26));
        assert!(text.contains("无法连接 llama-server"), "{text}");
        assert!(text.contains("llama-server -m"), "{text}");
        assert!(text.contains("R 重试"), "{text}");
        assert!(text.contains("http://127.0.0.1:8080"), "{text}");
    }

    #[test]
    fn long_messages_wrap_and_the_view_follows_the_bottom() {
        let mut app = app_with("m.gguf");
        app.chat.push_user("长消息 ".repeat(40));
        let index = app.chat.push_assistant();
        app.chat.stream_delta(index, &"换行测试".repeat(200));
        let buffer = buffer_of(&mut app, 80, 24);
        let text = screen_text(&buffer);
        assert!(text.contains("换行测试"), "streamed content is rendered");
        assert!(app.max_scroll > 0, "a long answer must scroll");
        assert!(app.follow, "streaming keeps following the newest text");
        assert_eq!(app.scroll, app.max_scroll);
        // No torn CJK glyph: the buffer contains complete speech characters.
        assert!(text.contains('换') && text.contains('行'));
    }

    #[test]
    fn footer_shows_elapsed_time_and_token_usage() {
        let mut app = app_with("m.gguf");
        app.chat.push_user("问");
        let index = app.chat.push_assistant();
        app.chat.stream_delta(index, "答");
        app.chat.finish(
            index,
            Some(crate::api::Usage {
                prompt_tokens: Some(12),
                completion_tokens: Some(3),
                total_tokens: Some(15),
            }),
            std::time::Duration::from_millis(2300),
        );
        let text = screen_text(&buffer_of(&mut app, 100, 24));
        assert!(text.contains("完成 · 2.3s"), "{text}");
        assert!(text.contains("12+3 tok（共 15）"), "{text}");
    }

    #[test]
    fn quit_confirmation_is_a_centered_overlay() {
        let mut app = app_with("m.gguf");
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        app.handle_key(
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            &tx,
        );
        let text = screen_text(&buffer_of(&mut app, 100, 24));
        assert!(text.contains("退出 mayon-ai？"), "{text}");
        assert!(text.contains("Enter 确认"), "{text}");
    }

    #[test]
    fn tiny_terminal_draws_the_shared_minimum_size_hint() {
        let mut app = app_with("m.gguf");
        let text = screen_text(&buffer_of(&mut app, 60, 10));
        assert!(text.contains("终端窗口太小"), "{text}");
    }
}
