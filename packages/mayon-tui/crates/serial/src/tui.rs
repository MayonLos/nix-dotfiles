use crate::{
    app::{App, InputKind, BAUDS},
    codec,
    transport::Command,
};
use crossterm::event::{
    self, Event, KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M, MouseEventKind,
};
use mayon_ui::{
    self as ui, modal,
    search::Matcher,
    shell::{self, Shell, Tab},
    style::Tone,
    theme::*,
    widgets::{self, DataTable},
};
use ratatui::{
    layout::{Alignment, Constraint as C, Layout, Rect},
    style::{Modifier, Style},
    symbols::Marker,
    text::{Line, Span},
    widgets::{Axis, Chart, Dataset, GraphType, Paragraph, Wrap},
    Frame,
};

const HELP:&str="1 监视  2 端口  3 参数  4 命令  5 烧录   q 退出\n\nEnter / i 发送输入 · ↑↓ 输入历史 · Esc 取消输入\nx 发送 TEXT/HEX · e 行尾 · F 发送文件（原字节 ≤1MiB）\nt 定时重复上次发送（毫秒；0 停止）\n/ / f 过滤 · Ctrl+f 搜索 · n / N 下 / 上一条 · 空内容清除\np / Space 暂停跟随 · PgUp/PgDn / 滚轮 回滚 · End 跟随\nv 接收 TEXT/HEX/MIX · T 时间戳 · g UTF-8/GBK\nw 波形开关 · l 日志开关 · c CSV（下次开始日志生效）\nb 常用波特率 · B 自定义 · s 全部参数 · h 高亮词\nd DTR · r RTS · D / R 脉冲100ms（恢复原电平）\n4 命令页：a 收藏 · ↑↓ 选择 · Enter 载入（不立即发送）\n5 烧录页：o 命令 · O 工作目录 · F5 执行 · Esc 取消\n2 端口页：↑↓/鼠标选择 · Enter 连接 · u 主动断开\n\n暂停仍接收/记日志。回滚默认10万行，上限32MiB；满后淘汰最旧行。\n原始 .bin 保留日志开启后的全部接收字节；.log 带时间戳。";

pub fn event(app: &mut App, event: Event, size: ratatui::layout::Size) -> bool {
    match event {
        Event::Key(k) if k.kind != KeyEventKind::Release && key(app, k) => {
            return true;
        }
        Event::Paste(value) => paste(app, &value),
        Event::Mouse(mouse) => match mouse.kind {
            MouseEventKind::ScrollUp => {
                if app.page == 0 {
                    app.scroll_up(3);
                } else {
                    move_selection(app, -1);
                }
            }
            MouseEventKind::ScrollDown => {
                if app.page == 0 {
                    app.scroll = app.scroll.saturating_sub(3);
                } else {
                    move_selection(app, 1);
                }
            }
            MouseEventKind::Down(event::MouseButton::Left) => {
                if mouse.row == 0 {
                    if let Some(index) = header_tab(mouse.column, size.width) {
                        app.page = index;
                    }
                } else if matches!(app.page, 1 | 3) {
                    let (first, visible) = list_region(app.page, size);
                    let row = usize::from(mouse.row.saturating_sub(first));
                    if mouse.row >= first && row < visible {
                        let (selected, len) = if app.page == 1 {
                            (&mut app.selected, app.devices.len())
                        } else {
                            (&mut app.favorite_index, app.store.config.favorites.len())
                        };
                        let offset = selected.saturating_add(1).saturating_sub(visible);
                        *selected = offset.saturating_add(row).min(len.saturating_sub(1));
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
    false
}

fn paste(app: &mut App, value: &str) {
    if let Some(input) = &mut app.input {
        if input.text.paste(value) {
            match input.kind {
                InputKind::Filter => app.filter = input.text.to_string(),
                InputKind::Search => {
                    app.search = input.text.to_string();
                    app.found = None;
                }
                _ => {}
            }
        }
    }
}
fn move_selection(app: &mut App, delta: i32) {
    let (index, len) = match app.page {
        1 => (&mut app.selected, app.devices.len()),
        2 => (&mut app.settings_index, 8),
        3 => (&mut app.favorite_index, app.store.config.favorites.len()),
        _ => return,
    };
    *index = if delta > 0 {
        index
            .saturating_add(delta as usize)
            .min(len.saturating_sub(1))
    } else {
        index.saturating_sub(delta.unsigned_abs() as usize)
    };
}
fn key(app: &mut App, k: KeyEvent) -> bool {
    if k.code == K::Char('c') && k.modifiers.contains(M::CONTROL) {
        return true;
    }
    if app.help {
        if matches!(k.code, K::Esc | K::Char('?')) {
            app.help = false;
        }
        return false;
    }
    if let Some(mut input) = app.input.take() {
        match k.code {
            K::Esc => {
                match input.kind {
                    InputKind::Filter => app.filter = input.before,
                    InputKind::Search => app.search = input.before,
                    _ => {}
                }
                return false;
            }
            K::Enter => {
                if let Err(error) = app.submit(input.kind, input.text.to_string()) {
                    app.status = error;
                    app.input = Some(input);
                }
                return false;
            }
            K::Up if input.kind == InputKind::Send => {
                app.history_index = app.history_index.saturating_sub(1);
                if let Some(value) = app.store.history.get(app.history_index) {
                    input.text.set(value.clone());
                }
            }
            K::Down if input.kind == InputKind::Send => {
                app.history_index = (app.history_index + 1).min(app.store.history.len());
                input.text.set(
                    app.store
                        .history
                        .get(app.history_index)
                        .cloned()
                        .unwrap_or_default(),
                );
            }
            K::Up if matches!(input.kind, InputKind::Filter | InputKind::Search) => {
                if app.page == 0 {
                    app.scroll_up(1);
                } else {
                    move_selection(app, -1);
                }
            }
            K::Down if matches!(input.kind, InputKind::Filter | InputKind::Search) => {
                if app.page == 0 {
                    app.scroll = app.scroll.saturating_sub(1);
                } else {
                    move_selection(app, 1);
                }
            }
            _ => {
                if input.text.handle_key(k) {
                    match input.kind {
                        InputKind::Filter => app.filter = input.text.to_string(),
                        InputKind::Search => {
                            app.search = input.text.to_string();
                            app.found = None;
                        }
                        _ => {}
                    }
                }
            }
        }
        app.input = Some(input);
        return false;
    }
    match k.code {
        K::Char('q') => return true,
        K::Char('?') => app.help = true,
        K::Char(c @ '1'..='5') => app.page = (c as u8 - b'1') as usize,
        K::Up | K::Char('k') => move_selection(app, -1),
        K::Down | K::Char('j') => move_selection(app, 1),
        K::Enter if app.page == 1 => {
            if let Some(device) = app.devices.get(app.selected).cloned() {
                app.select(device, None);
            }
        }
        K::Enter if app.page == 2 => edit_setting(app),
        K::Enter if app.page == 3 => {
            if let Some(favorite) = app.store.config.favorites.get(app.favorite_index) {
                app.tx_hex = favorite.hex;
                app.open(InputKind::Send, favorite.value.clone());
            }
        }
        K::Enter | K::Char('i') => app.open(InputKind::Send, String::new()),
        K::Char('f') if k.modifiers.contains(M::CONTROL) => {
            app.open(InputKind::Search, app.search.clone())
        }
        K::Char('/' | 'f') => app.open(InputKind::Filter, app.filter.clone()),
        K::Char('n') => app.search_next(),
        K::Char('N') => app.search_previous(),
        K::Esc if !app.filter.is_empty() => app.filter.clear(),
        K::Esc if !app.search.is_empty() => {
            app.search.clear();
            app.found = None;
        }
        K::Char('p' | ' ') => app.pause(),
        K::PageUp if app.page != 0 => move_selection(app, -20),
        K::PageDown if app.page != 0 => move_selection(app, 20),
        K::Home | K::Char('g') if app.page != 0 => move_selection(app, i32::MIN + 1),
        K::End | K::Char('G') if app.page != 0 => move_selection(app, i32::MAX),
        K::PageUp => app.scroll_up(20),
        K::PageDown => app.scroll = app.scroll.saturating_sub(20),
        K::End => {
            app.anchor = None;
            app.wire_anchor = None;
            app.scroll = 0;
        }
        K::Char('v') => {
            app.mode = (app.mode + 1) % 3;
            app.anchor = None;
            app.wire_anchor = None;
            app.scroll = 0;
            app.found = None;
        }
        K::Char('T') => app.timestamp = (app.timestamp + 1) % 3,
        K::Char('w') => app.graph = !app.graph,
        K::Char('g') => app.toggle_encoding(),
        K::Char('x') => app.tx_hex = !app.tx_hex,
        K::Char('e') => {
            app.profile.ending = match app.profile.ending.as_str() {
                "CRLF" => "LF",
                "LF" => "CR",
                "CR" => "无",
                _ => "CRLF",
            }
            .into();
            app.persist();
        }
        K::Char('l') => app.logging(),
        K::Char('c') => {
            app.csv = !app.csv;
            app.status = format!(
                "CSV {}，下次开启日志生效",
                if app.csv { "开启" } else { "关闭" }
            );
        }
        K::Char('b') => {
            let current = BAUDS
                .iter()
                .position(|b| *b == app.profile.settings.baud)
                .unwrap_or(3);
            app.profile.settings.baud = BAUDS[(current + 1) % BAUDS.len()];
            app.apply();
        }
        K::Char('B') => app.open(InputKind::Baud, app.profile.settings.baud.to_string()),
        K::Char('s') => {
            let s = &app.profile.settings;
            app.open(
                InputKind::Settings,
                format!(
                    "baud={} bits={} parity={} stop={} flow={}",
                    s.baud, s.bits, s.parity, s.stop, s.flow
                ),
            );
        }
        K::Char('h') => app.open(InputKind::Highlights, app.store.config.highlights.join(",")),
        K::Char('d') => {
            app.profile.settings.dtr = !app.profile.settings.dtr;
            lines(app);
        }
        K::Char('r') => {
            app.profile.settings.rts = !app.profile.settings.rts;
            lines(app);
        }
        K::Char('D') => {
            app.command(Command::Pulse {
                dtr: true,
                millis: 100,
            });
        }
        K::Char('R') => {
            app.command(Command::Pulse {
                dtr: false,
                millis: 100,
            });
        }
        K::Char('u') if app.flash.is_none() => {
            app.repeat = None;
            app.command(Command::Disconnect);
        }
        K::Char('a') => app.open(InputKind::Favorite, String::new()),
        K::Char('F') => app.open(InputKind::File, String::new()),
        K::Char('t') => app.open(
            InputKind::Timer,
            app.repeat
                .as_ref()
                .map(|r| r.every.as_millis().to_string())
                .unwrap_or_else(|| "1000".into()),
        ),
        K::Char('o') => app.open(InputKind::FlashCommand, app.profile.flash.clone()),
        K::Char('O') => app.open(InputKind::FlashDir, app.profile.flash_dir.clone()),
        K::F(5) => app.request_flash(),
        K::Esc => app.cancel_flash(),
        _ => {}
    }
    false
}
fn lines(app: &mut App) {
    app.command(Command::Lines {
        dtr: app.profile.settings.dtr,
        rts: app.profile.settings.rts,
    });
    app.persist();
}
fn edit_setting(app: &mut App) {
    match app.settings_index {
        0 => app.open(InputKind::Baud, app.profile.settings.baud.to_string()),
        1 => {
            app.profile.settings.bits = if app.profile.settings.bits == 8 {
                5
            } else {
                app.profile.settings.bits + 1
            };
            app.apply();
        }
        2 => {
            app.profile.settings.parity = match app.profile.settings.parity.as_str() {
                "none" => "even",
                "even" => "odd",
                _ => "none",
            }
            .into();
            app.apply();
        }
        3 => {
            app.profile.settings.stop = if app.profile.settings.stop == 1 { 2 } else { 1 };
            app.apply();
        }
        4 => {
            app.profile.settings.flow = match app.profile.settings.flow.as_str() {
                "none" => "hardware",
                "hardware" => "software",
                _ => "none",
            }
            .into();
            app.apply();
        }
        5 => {
            app.profile.settings.dtr = !app.profile.settings.dtr;
            lines(app);
        }
        6 => {
            app.profile.settings.rts = !app.profile.settings.rts;
            lines(app);
        }
        _ => app.toggle_encoding(),
    }
}
/// Column spans of the page tabs. `draw_in` draws a fixed "Serial" title, so the
/// shell header geometry is deterministic; `draw_in` takes `&App` (the public
/// signature cannot return a layout), so mouse hit testing recomputes it here.
fn header_tab(column: u16, width: u16) -> Option<usize> {
    let numbers = width >= ui::shell::COMPACT_WIDTH;
    let mut x = 1 + ui::text::width("Serial") as u16 + 2;
    for (index, label) in ["监视", "端口", "参数", "命令", "烧录"].iter().enumerate() {
        if index > 0 {
            x = x.saturating_add(2);
        }
        let cells = if numbers {
            2 + ui::text::width(label) as u16
        } else {
            ui::text::width(label) as u16
        };
        if (x..x.saturating_add(cells)).contains(&column) {
            return Some(index);
        }
        x = x.saturating_add(cells);
    }
    None
}
/// First data row and visible row count for the two list pages. The shell frame
/// is fixed (header 0, rule 1, body 2) and every list is the first section in the
/// body (inset, title, rule, table header and header rule on rows 2..=6), so data
/// always starts at row 7.
fn list_region(page: usize, size: ratatui::layout::Size) -> (u16, usize) {
    let body_height = size.height.saturating_sub(4);
    let body = Rect::new(0, 2, size.width.max(1), body_height);
    // Mirror the card layout of the two list pages exactly: each keeps one blank
    // row between the list card and the card below it, so a click maps to the
    // row that is actually drawn.
    let card_height = match page {
        1 => Layout::vertical([C::Min(6), C::Length(1), C::Length(6)]).split(body)[0].height,
        3 => Layout::vertical([C::Percentage(55), C::Length(1), C::Min(4)]).split(body)[0].height,
        _ => body_height,
    };
    // Section chrome: 1-cell inset + title + rule + table header + header rule,
    // plus the bottom inset cell.
    (7, usize::from(card_height.saturating_sub(6)))
}
/// Convert plain table cells to lines; the serial tables have no per-cell styles.
fn table_rows(rows: Vec<Vec<String>>) -> Vec<Vec<Line<'static>>> {
    rows.into_iter()
        .map(|row| row.into_iter().map(Line::from).collect())
        .collect()
}
/// Below this width the tables drop secondary columns.
const WIDE_LAYOUT: u16 = 100;
static TABS: [Tab<'static>; 5] = [
    Tab::numbered(1, "监视"),
    Tab::numbered(2, "端口"),
    Tab::numbered(3, "参数"),
    Tab::numbered(4, "命令"),
    Tab::numbered(5, "烧录"),
];
#[cfg(test)]
fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    draw_in(f, app, area);
}
pub fn draw_in(f: &mut Frame, app: &App, viewport: Rect) {
    let chrome = Shell::new("Serial")
        .tabs(&TABS, app.page.min(TABS.len() - 1))
        .context(context(app, viewport.width))
        .hint("i 发送  / 过滤  Ctrl+f 搜索  p 暂停  l 日志  w 波形  F5 烧录  ? 帮助  q 退出")
        .notice((!app.status.is_empty()).then(|| (Tone::Info, app.status.clone())));
    let layout = shell::shell(f, viewport, &chrome);
    if layout.too_small {
        return;
    }
    match app.page {
        0 => monitor(f, layout.body, app),
        1 => devices(f, layout.body, app),
        2 => settings(f, layout.body, app),
        3 => commands(f, layout.body, app),
        _ => flash(f, layout.body, app),
    }
    if let Some(input) = &app.input {
        let label = input_label(&input.kind, app.tx_hex);
        modal::input(f, label, "输入", &input.text, "Enter 确认  Esc 取消");
    }
    if app.help {
        modal::help(f, HELP);
    }
}
/// Right-hand header summary: connection state, device and line parameters.
fn context(app: &App, width: u16) -> Vec<Span<'static>> {
    let full_device = app
        .device
        .as_ref()
        .map(|device| device.path.as_str())
        .unwrap_or("未选择端口");
    let device = if width < 125 {
        std::path::Path::new(full_device)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(full_device)
    } else {
        full_device
    };
    let (mark, color, state) = if app.flash.is_some() {
        ("◐", PURPLE, "烧录中")
    } else if app.connected {
        ("●", GREEN, "已连接")
    } else if app.device.is_some() {
        ("○", YELLOW, "已断开")
    } else {
        ("○", MUTED, "待连接")
    };
    let settings = &app.profile.settings;
    vec![
        Span::styled(mark.to_owned(), Style::default().fg(color)),
        Span::styled(format!(" {state}"), Style::default().fg(dim(color))),
        ui::muted(format!(
            " · {device} · {} {}{}{} · RX {:.1}kB/s  TX {:.1}kB/s",
            settings.baud,
            settings.bits,
            settings
                .parity
                .chars()
                .next()
                .unwrap_or('n')
                .to_ascii_uppercase(),
            settings.stop,
            app.rate / 1000.0,
            app.rate_tx / 1000.0
        )),
    ]
}
fn input_label(kind: &InputKind, tx_hex: bool) -> &'static str {
    match kind {
        InputKind::Send => {
            if tx_hex {
                "发送 HEX · 原字节，无附加行尾"
            } else {
                "发送文本 · ↑↓ 历史"
            }
        }
        InputKind::Search => "搜索 · 空内容清除 · n / N 下 / 上一条",
        InputKind::Filter => "过滤 · 空内容显示全部",
        InputKind::Baud => "自定义波特率",
        InputKind::Settings => "串口参数 · baud / bits / parity / stop / flow",
        InputKind::Favorite => "收藏 · 名称=命令",
        InputKind::File => "发送文件 · 原字节，无行尾 · 路径",
        InputKind::Timer => "重复发送 · 毫秒 · 0 停止",
        InputKind::FlashCommand => "烧录命令 · 由 shell 执行 · 不猜型号",
        InputKind::FlashDir => "烧录工作目录 · 空值为启动目录",
        InputKind::Highlights => "高亮词 · 逗号分隔",
    }
}
fn monitor(f: &mut Frame, area: Rect, app: &App) {
    // Cards always keep one blank row between them, matching the shared shell.
    let main = Layout::vertical([C::Min(3), C::Length(1), C::Length(5)]).split(area);
    let (capture, plot) = if app.graph && main[0].height >= 12 {
        if area.width >= 125 {
            let areas = Layout::horizontal([C::Percentage(67), C::Min(30)])
                .spacing(1)
                .split(main[0]);
            (areas[0], Some(areas[1]))
        } else {
            let areas = Layout::vertical([C::Min(6), C::Length(1), C::Length(12)]).split(main[0]);
            (areas[0], Some(areas[2]))
        }
    } else {
        (main[0], None)
    };
    let view = app.view_capture();
    let anchor = app.view_anchor();
    let matcher = Matcher::new(&app.filter);
    let total = view.records.len();
    let filtering = !app.filter.trim().is_empty();
    // One pass shares each row's plain-text conversion between the match count
    // and the visible set instead of converting every record twice per frame.
    let mut matching = 0;
    let mut records: Vec<&crate::app::Record> = Vec::new();
    for record in &view.records {
        let hit = record.kind != "RX"
            || !filtering
            || app
                .search_cache
                .matches(&matcher, &codec::plain(&record.text));
        if !hit {
            continue;
        }
        matching += 1;
        if anchor.is_none_or(|anchor| record.id <= anchor) {
            records.push(record);
        }
    }
    // The section chrome (inset, title, rule, bottom inset) is four rows tall;
    // the body below it is two cells narrower than the card (one cell padding).
    let height = capture.height.saturating_sub(4) as usize;
    let end = records.len().saturating_sub(app.scroll);
    let start = end.saturating_sub(height);
    records = records[start..end].to_vec();
    let width = capture.width.saturating_sub(4) as usize;
    let query = if app.search.is_empty() {
        &app.filter
    } else {
        &app.search
    };
    let query_matcher = Matcher::new(query);
    let search_matcher = (!app.search.is_empty()).then(|| Matcher::new(&app.search));
    let mut lines: Vec<Line> = records
        .iter()
        .map(|r| record_line(app, r, width, &query_matcher, search_matcher.as_ref()))
        .collect();
    if app.mode == 0 && app.anchor.is_none() && !app.framer.pending().is_empty() {
        let raw = app.framer.pending();
        let text = app.profile.encoding.decode(raw);
        let preview = match app.mode {
            1 => hex(raw, width.saturating_sub(7) / 3),
            2 => format!("{} │ {}", codec::plain(&text), hex(raw, 12)),
            _ => codec::plain(&text),
        };
        if matcher.matches(&preview) {
            if lines.len() >= height && !lines.is_empty() {
                lines.remove(0);
            }
            lines.push(Line::from(ui::muted(clip(
                &format!(
                    "  RX · {preview}{}",
                    if app.framer.truncated() {
                        " [行截断]"
                    } else {
                        " ▏"
                    }
                ),
                width,
            ))));
        }
    }
    let paused = if let Some(anchor) = anchor {
        let overwritten = view.records.front().is_some_and(|r| r.id > anchor);
        format!(
            "暂停 · 新增 {} 行{}",
            view.next.saturating_sub(anchor + 1),
            if overwritten {
                " · 暂停位置已被淘汰"
            } else {
                ""
            }
        )
    } else {
        "实时".into()
    };
    let mut title = format!(
        "{} · {} · {}/{} 行 · 淘汰 {} · 日志 {}",
        ["TEXT", "HEX", "MIX"][app.mode],
        paused,
        matching,
        total,
        view.evicted,
        if app.logger.is_some() { "ON" } else { "OFF" }
    );
    if !app.filter.is_empty() {
        title.push_str(&format!(" · 过滤 {}", app.filter));
    }
    if !app.search.is_empty() {
        let matches = app.search_matches();
        let position = app
            .found
            .and_then(|id| matches.iter().position(|n| *n == id))
            .map_or(0, |n| n + 1);
        title.push_str(&format!(
            " · 搜索 {} · 第 {}/共 {} 个",
            app.search,
            position,
            matches.len()
        ));
    }
    let inner = widgets::card_flat(f, capture, &title, true);
    if inner.width > 0 && inner.height > 0 {
        if lines.is_empty() {
            let (symbol, title, hint) = if app.filter.is_empty() {
                ("◌", "等待数据", "i 发送命令 · 2 选择串口")
            } else {
                ("·", "没有匹配 · Esc 清除过滤", "按 / 修改过滤 · Esc 清空")
            };
            widgets::empty_state(f, inner, symbol, title, hint, Tone::Info);
        } else {
            f.render_widget(Paragraph::new(lines).style(widgets::body_style()), inner);
        }
    }
    if let Some(plot) = plot {
        graph(f, plot, app);
    }
    let repeat = app
        .repeat
        .as_ref()
        .map(|r| format!(" · 每 {}ms", r.every.as_millis()))
        .unwrap_or_default();
    let inner = widgets::card(f, main[2], "发送 · x 模式 · e 行尾 · t 重复", false);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("▏i / Enter 输入", Style::default().fg(BLUE)),
            Span::raw(format!(
                " {} · 行尾 {} · {:?}{}",
                if app.tx_hex { "HEX" } else { "TEXT" },
                app.profile.ending,
                app.profile.encoding,
                repeat
            )),
            ui::muted(format!(" · RX {} B / TX {} B", app.rx_total, app.tx_total)),
        ]))
        .style(widgets::body_style_for(false)),
        inner,
    );
}
fn devices(f: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::vertical([C::Min(6), C::Length(1), C::Length(8)]).split(area);
    let wide = area.width >= WIDE_LAYOUT;
    let headers: &[(&str, Alignment)] = if wide {
        &[
            ("端口", Alignment::Left),
            ("VID:PID", Alignment::Left),
            ("产品 / 适配器", Alignment::Left),
            ("序列号", Alignment::Left),
        ]
    } else {
        &[
            ("端口", Alignment::Left),
            ("VID:PID", Alignment::Left),
            ("产品 / 适配器", Alignment::Left),
        ]
    };
    let widths: &[C] = if wide {
        &[C::Length(17), C::Length(9), C::Min(14), C::Fill(28)]
    } else {
        &[C::Length(16), C::Length(9), C::Fill(40)]
    };
    let rows = app
        .devices
        .iter()
        .map(|device| {
            let mut row = vec![
                device.path.clone(),
                format!("{:04x}:{:04x}", device.vid, device.pid),
                device.product.clone(),
            ];
            if wide {
                row.push(
                    device
                        .serial
                        .clone()
                        .unwrap_or_else(|| "无 · USB 位置匹配".into()),
                );
            }
            row
        })
        .collect();
    let geometry = DataTable::new(
        "端口 · Enter 连接 · 自动刷新",
        headers,
        widths,
        table_rows(rows),
    )
    .count(Some(ui::muted(format!("{} 个设备", app.devices.len()))))
    .selected(Some(app.selected))
    // Single panel page: bright selection, no focus frame.
    .outline(false)
    .draw(f, chunks[0]);
    if app.devices.is_empty() {
        widgets::empty_state(
            f,
            geometry.body,
            "·",
            "未发现 ttyACM / ttyUSB 设备",
            "插入开发板或 USB 转串口后自动刷新",
            Tone::Info,
        );
    }
    let inner = widgets::card(f, chunks[2], "连接说明", false);
    f.render_widget(
        Paragraph::new(vec![
            Line::from(ui::muted(
                "相同 VID:PID + 序列号 + 接口自动重连；无序列号按物理 USB 位置。",
            )),
            Line::from(ui::muted("当前未打开任何设备；按 Enter 选择后才会连接。")),
            Line::from(ui::muted(
                "也可：mayon-tools serial /dev/serial/by-id/… -b 115200",
            )),
        ])
        .style(widgets::body_style_for(false)),
        inner,
    );
}
fn settings(f: &mut Frame, area: Rect, app: &App) {
    let settings = &app.profile.settings;
    let chunks = Layout::vertical([C::Length(14), C::Length(1), C::Min(3)]).split(area);
    let headers = [
        ("参数", Alignment::Left),
        ("值", Alignment::Left),
        ("快捷键", Alignment::Left),
    ];
    let widths = [C::Length(12), C::Length(16), C::Min(20)];
    let rows = vec![
        vec![
            "波特率".into(),
            settings.baud.to_string(),
            "b 常用 / B 自定义".into(),
        ],
        vec![
            "数据位".into(),
            settings.bits.to_string(),
            "Enter 循环 5–8".into(),
        ],
        vec![
            "校验".into(),
            settings.parity.clone(),
            "Enter none/even/odd".into(),
        ],
        vec![
            "停止位".into(),
            settings.stop.to_string(),
            "Enter 1/2".into(),
        ],
        vec![
            "流控".into(),
            settings.flow.clone(),
            "Enter none/hardware/software".into(),
        ],
        vec![
            "DTR".into(),
            settings.dtr.to_string(),
            "d 切换 / D 100ms脉冲".into(),
        ],
        vec![
            "RTS".into(),
            settings.rts.to_string(),
            "r 切换 / R 100ms脉冲".into(),
        ],
        vec![
            "编码".into(),
            format!("{:?}", app.profile.encoding),
            "g UTF-8 / GBK".into(),
        ],
    ];
    let len = rows.len();
    let geometry = DataTable::new(
        "参数 · Enter 修改 · 按设备自动保存",
        &headers,
        &widths,
        table_rows(rows),
    )
    .count(Some(ui::muted(format!("{len} 项"))))
    .selected(Some(app.settings_index))
    .outline(false)
    .draw(f, chunks[0]);
    if geometry.len == 0 {
        widgets::empty_state(f, geometry.body, "·", "没有参数", "", Tone::Info);
    }
    let inner = widgets::card(f, chunks[2], "设备配置", false);
    let lines = vec![
        Line::from("常用波特率：9600 · 19200 · 38400 · 57600 · 115200 · 230400"),
        Line::from("            460800 · 921600 · 1000000 · 2000000"),
        Line::from(""),
        Line::from(format!(
            "行尾 {} · e 切换 CR / LF / CRLF / 无",
            app.profile.ending
        )),
        Line::from(format!("配置：{}", app.store.config_path.display())),
        Line::from(""),
        Line::from(ui::muted(
            "DTR/RTS 的电平与复位极性取决于接线；不支持的驱动会报告错误。",
        )),
    ];
    f.render_widget(
        Paragraph::new(lines)
            .style(widgets::body_style_for(false))
            .wrap(Wrap { trim: false }),
        inner,
    );
}
fn commands(f: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::vertical([C::Percentage(55), C::Length(1), C::Min(4)]).split(area);
    let headers = [
        ("名称", Alignment::Left),
        ("模式", Alignment::Left),
        ("命令", Alignment::Left),
    ];
    let widths = [C::Length(18), C::Length(6), C::Min(20)];
    let rows = app
        .store
        .config
        .favorites
        .iter()
        .map(|command| {
            vec![
                command.name.clone(),
                if command.hex {
                    "HEX".into()
                } else {
                    "TEXT".into()
                },
                command.value.clone(),
            ]
        })
        .collect();
    let len = app.store.config.favorites.len();
    let geometry = DataTable::new(
        "收藏 · a 添加 名称=命令 · Enter 载入",
        &headers,
        &widths,
        table_rows(rows),
    )
    .count(Some(ui::muted(format!("{len} 项"))))
    .selected(Some(app.favorite_index))
    .outline(false)
    .draw(f, chunks[0]);
    if geometry.len == 0 {
        widgets::empty_state(
            f,
            geometry.body,
            "·",
            "收藏为空",
            "a 添加 名称=命令 · Enter 载入而不立即发送",
            Tone::Info,
        );
    }
    let inner = widgets::card(
        f,
        chunks[2],
        "历史 · i 输入 · ↑↓ 调用 · F 发送文件 · t 定时",
        false,
    );
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let lines: Vec<Line> = app
        .store
        .history
        .iter()
        .rev()
        .take(inner.height as usize)
        .map(|line| Line::from(ui::muted(line.clone())))
        .collect();
    if lines.is_empty() {
        widgets::empty_state(f, inner, "·", "暂无历史", "i 输入 · t 定时", Tone::Info);
    } else {
        f.render_widget(
            Paragraph::new(lines).style(widgets::body_style_for(false)),
            inner,
        );
    }
}
fn flash(f: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::vertical([C::Length(11), C::Length(1), C::Min(3)]).split(area);
    let detected = crate::app::detected_flash().join(" / ");
    let lines = vec![
        Line::from(ui::muted(format!(
            "检测到：{}",
            if detected.is_empty() {
                "未发现烧录工具"
            } else {
                &detected
            }
        ))),
        Line::from(format!(
            "命令：{}",
            if app.profile.flash.is_empty() {
                "尚未配置 · o 编辑（不自动推断芯片型号）"
            } else {
                &app.profile.flash
            }
        )),
        Line::from(format!(
            "目录：{}",
            if app.profile.flash_dir.is_empty() {
                "当前启动目录"
            } else {
                &app.profile.flash_dir
            }
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("o ", Style::default().fg(BLUE)),
            Span::styled("编辑命令   ", Style::default().fg(MUTED)),
            Span::styled("O ", Style::default().fg(BLUE)),
            Span::styled("工作目录   ", Style::default().fg(MUTED)),
            Span::styled("F5 ", Style::default().fg(BLUE)),
            Span::styled("释放串口并执行   ", Style::default().fg(MUTED)),
            Span::styled("Esc ", Style::default().fg(BLUE)),
            Span::styled("取消", Style::default().fg(MUTED)),
        ]),
        Line::from(ui::muted(
            "先确认端口关闭 → 运行命令 → 保留输出 → 按设备身份重连。",
        )),
    ];
    let inner = widgets::card(f, chunks[0], "烧录联动", false);
    f.render_widget(
        Paragraph::new(lines).style(widgets::body_style_for(false)),
        inner,
    );
    let title = if app.flash.is_some() {
        "执行中 · Esc 取消"
    } else {
        "烧录输出"
    };
    let inner = widgets::card(f, chunks[2], title, false);
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let skip = app.flash_lines.len().saturating_sub(inner.height as usize);
    let lines: Vec<Line> = app
        .flash_lines
        .iter()
        .skip(skip)
        .map(|line| Line::from(line.clone()))
        .collect();
    if lines.is_empty() {
        widgets::empty_state(
            f,
            inner,
            "·",
            "尚无烧录输出",
            "F5 释放串口并执行 · o 编辑命令",
            Tone::Info,
        );
    } else {
        f.render_widget(
            Paragraph::new(lines).style(widgets::body_style_for(false)),
            inner,
        );
    }
}
fn hex(raw: &[u8], limit: usize) -> String {
    use std::fmt::Write as _;
    let shown = raw.len().min(limit);
    let mut text = String::with_capacity(shown * 3 + 2);
    for (index, byte) in raw[..shown].iter().enumerate() {
        if index > 0 {
            text.push(' ');
        }
        let _ = write!(text, "{byte:02X}");
    }
    if raw.len() > limit {
        text.push_str(" …");
    }
    text
}
/// Quiet tone of the log-line kind column. The direction/status word carries a
/// dim hue; the payload stays foreground ink so a log never becomes a colored
/// paragraph. RX is the neutral default and stays muted.
fn record_kind_color(kind: &str) -> ratatui::style::Color {
    match kind {
        "TX" => dim(CYAN),
        "错误" => dim(RED),
        "断开" => dim(YELLOW),
        _ => MUTED,
    }
}

fn record_line(
    app: &App,
    r: &crate::app::Record,
    width: usize,
    query_matcher: &Matcher,
    search_matcher: Option<&Matcher>,
) -> Line<'static> {
    let timestamp = match app.timestamp {
        0 => r.at.format("%H:%M:%S%.3f").to_string(),
        1 => format!("+{:9.3}", r.elapsed),
        _ => String::new(),
    };
    let prefix_width = ui::text::width(&format!("{timestamp} {:>2} │ ", r.kind));
    let kind_color = record_kind_color(r.kind);
    let plain = codec::plain(&r.text);
    let body = if r.kind == "RX" {
        match app.mode {
            1 => hex(&r.raw, width.saturating_sub(prefix_width) / 3),
            2 => format!(
                "{:<47} │ {}",
                hex(&r.raw, 16),
                r.raw
                    .iter()
                    .map(|b| if (32..127).contains(b) {
                        *b as char
                    } else {
                        '.'
                    })
                    .collect::<String>()
            ),
            _ => r.text.clone(),
        }
    } else {
        r.text.clone()
    };
    let mut spans = vec![
        ui::muted(timestamp),
        Span::raw(" "),
        Span::styled(format!("{:>2}", r.kind), Style::default().fg(kind_color)),
        ui::muted(" │ "),
    ];
    let remaining = width.saturating_sub(prefix_width);
    let prefix_spans = spans.len();
    let mode0_rx = app.mode == 0 && r.kind == "RX";
    // Rows rendered from raw text can share one plain conversion between the
    // visible span and the highlight ranges.
    let plain_body = (!mode0_rx).then(|| codec::plain(&body));
    if mode0_rx {
        let ansi = codec::ansi_line(&body);
        let mut used = 0;
        for mut span in ansi.spans {
            if used >= remaining {
                break;
            }
            let clipped = clip(&span.content, remaining - used);
            used += Span::raw(&clipped).width();
            span.content = clipped.into();
            spans.push(span);
        }
    } else {
        spans.push(Span::styled(
            clip(plain_body.as_deref().unwrap_or_default(), remaining),
            Style::default().fg(FG),
        ));
    }
    let query = if !app.search.is_empty() {
        &app.search
    } else {
        &app.filter
    };
    if !query.is_empty() {
        let text = match &plain_body {
            Some(plain_body) => clip(plain_body, remaining),
            None => clip(&codec::plain(&body), remaining),
        };
        let mut highlighted = query_matcher.highlight(&text).spans;
        spans.truncate(prefix_spans);
        spans.append(&mut highlighted);
    }
    let mut line = Line::from(spans);
    let is_match = search_matcher
        .is_some_and(|matcher| app.search_cache.matches(matcher, &codec::plain(&r.text)));
    if app.found == Some(r.id) {
        // Frameless selection: the current search hit is bright blue and bold
        // ink, never a filled band.
        line = line.style(Style::default().fg(BLUE).add_modifier(Modifier::BOLD));
    } else if is_match {
        line = line.style(Style::default().add_modifier(Modifier::UNDERLINED));
    }
    if !app.store.config.highlights.is_empty() {
        let plain_upper = plain.to_uppercase();
        if app
            .store
            .config
            .highlights
            .iter()
            .any(|needle| !needle.is_empty() && plain_upper.contains(&needle.to_uppercase()))
        {
            line = line.style(
                Style::default()
                    .fg(dim(if plain.contains("WARN") { YELLOW } else { RED }))
                    .add_modifier(Modifier::BOLD),
            );
        }
    }
    line
}
fn graph(f: &mut Frame, area: Rect, app: &App) {
    let inner = widgets::card(f, area, "波形 · 最近1024点/通道", false);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    if app.series.is_empty() {
        widgets::empty_state(
            f,
            inner,
            "◌",
            "等待数值行",
            "a=1.2,b=3 或 1.2,3,4 · w 收起波形",
            Tone::Info,
        );
        return;
    }
    let colors = [BLUE, GREEN, YELLOW, CYAN, RED];
    let colors = colors.map(dim);
    let data: Vec<_> = app
        .series
        .iter()
        .map(|(name, values)| (name, values.iter().copied().collect::<Vec<_>>()))
        .collect();
    let all = data.iter().flat_map(|(_, values)| values.iter());
    let min = all.clone().map(|(_, v)| *v).fold(f64::INFINITY, f64::min);
    let max = all.map(|(_, v)| *v).fold(f64::NEG_INFINITY, f64::max);
    let pad = ((max - min) * 0.1).max(0.1);
    let x_end = data
        .iter()
        .filter_map(|(_, v)| v.last().map(|(x, _)| *x))
        .fold(1.0, f64::max);
    let x_start = data
        .iter()
        .filter_map(|(_, v)| v.first().map(|(x, _)| *x))
        .fold(x_end, f64::min)
        .min(x_end - 1.0);
    let sets = data
        .iter()
        .enumerate()
        .map(|(i, (name, values))| {
            Dataset::default()
                .name(format!(
                    "{} {:.2}",
                    name,
                    values.last().map(|(_, v)| *v).unwrap_or_default()
                ))
                .marker(Marker::Braille)
                .graph_type(GraphType::Line)
                .style(Style::default().fg(colors[i % colors.len()]))
                .data(values)
        })
        .collect();
    let legend = Line::from(
        data.iter()
            .enumerate()
            .flat_map(|(i, (name, values))| {
                [Span::styled(
                    format!(
                        " {name} {:.3} ",
                        values.last().map(|(_, v)| *v).unwrap_or_default()
                    ),
                    Style::default().fg(colors[i % colors.len()]),
                )]
            })
            .collect::<Vec<_>>(),
    );
    let chunks = Layout::vertical([C::Min(1), C::Length(1)]).split(inner);
    let chart = Chart::new(sets)
        .style(widgets::body_style_for(false))
        .x_axis(
            Axis::default()
                .title("秒")
                .style(Style::default().fg(MUTED))
                .bounds([x_start, x_end])
                .labels([format!("{x_start:.0}"), format!("{x_end:.0}")]),
        )
        .y_axis(
            Axis::default()
                .style(Style::default().fg(MUTED))
                .bounds([min - pad, max + pad])
                .labels([format!("{min:.1}"), format!("{max:.1}")]),
        );
    f.render_widget(chart, chunks[0]);
    f.render_widget(Paragraph::new(legend), chunks[1]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{store::Store, transport::Device};
    use ratatui::{backend::TestBackend, Terminal};

    fn app(root: &std::path::Path) -> App {
        let mut app = App::new(Store::at(root.join("config"), root.join("data")).unwrap());
        app.page = 0;
        app.graph = false;
        app
    }
    fn press(app: &mut App, code: K) {
        assert!(!key(app, KeyEvent::new(code, M::NONE)));
    }
    fn screen(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        let mut output = String::new();
        for row in terminal.backend().buffer().content().chunks(width as usize) {
            let mut skip = 0;
            for cell in row {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                output.push_str(cell.symbol());
                skip = Span::raw(cell.symbol()).width().saturating_sub(1);
            }
            output.push('\n');
        }
        output
    }
    #[test]
    fn every_page_renders_at_wide_narrow_and_tiny_sizes() {
        let root = tempfile::tempdir().unwrap();
        let mut app = app(root.path());
        app.receive(b"value=1.5,2.5\n".to_vec());
        app.devices = vec![Device {
            path: "/dev/ttyUSB0".into(),
            vid: 1,
            pid: 2,
            serial: Some("first".into()),
            product: "测试串口".into(),
            interface: "0".into(),
            topology: String::new(),
        }];
        app.store.history.push("previous".into());
        for (width, height) in [(120, 30), (90, 20), (72, 18), (60, 12)] {
            for page in 0..5 {
                app.page = page;
                screen(&app, width, height);
            }
        }
        app.page = 0;
        app.help = true;
        screen(&app, 100, 24);
        app.help = false;
        app.input = Some(crate::app::Input {
            kind: InputKind::Send,
            text: "hello".into(),
            before: String::new(),
        });
        screen(&app, 100, 24);
    }
    #[test]
    fn header_tabs_and_list_rows_follow_the_shell_geometry() {
        use crossterm::event::MouseEvent;
        // Header: one leading space, the fixed "Serial" title, a two-cell gap.
        assert_eq!(header_tab(9, 120), Some(0));
        assert_eq!(header_tab(17, 120), Some(1));
        assert_eq!(header_tab(33, 120), Some(3));
        // Below 100 columns the numbers are dropped, so tabs shift left.
        assert_eq!(header_tab(9, 90), Some(0));
        assert_eq!(header_tab(15, 90), Some(1));
        assert_eq!(header_tab(8, 90), None);
        let root = tempfile::tempdir().unwrap();
        let mut app = app(root.path());
        app.page = 1;
        app.devices = (0..20)
            .map(|index| Device {
                path: format!("/dev/ttyUSB{index}"),
                vid: 1,
                pid: 2,
                serial: Some(format!("serial{index}")),
                product: "测试串口".into(),
                interface: "0".into(),
                topology: String::new(),
            })
            .collect();
        app.selected = 19;
        let size = ratatui::layout::Size::new(120, 29);
        let (first, visible) = list_region(1, size);
        // Inset + title + rule + table header + header rule above the data.
        assert_eq!(first, 7);
        assert!(visible > 0);
        event(
            &mut app,
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(event::MouseButton::Left),
                column: header_tab(33, size.width).map_or(0, |_| 33),
                row: 0,
                modifiers: M::NONE,
            }),
            size,
        );
        assert_eq!(app.page, 3);
        app.page = 1;
        event(
            &mut app,
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(event::MouseButton::Left),
                column: 10,
                row: first,
                modifiers: M::NONE,
            }),
            size,
        );
        // Clicking the first visible row selects the row at the top of the
        // current viewport, `selected + 1 - visible` clamped to zero.
        assert_eq!(
            app.selected,
            19usize.saturating_add(1).saturating_sub(visible)
        );
        // Frameless single-panel page: no focus outline at all, and the
        // selected row is drawn on the row list_region predicts.
        let rendered = screen(&app, 120, 29);
        let rows: Vec<&str> = rendered.lines().collect();
        assert_eq!(rows.iter().filter(|line| line.contains('╭')).count(), 0);
        assert_eq!(rows.iter().filter(|line| line.contains('╰')).count(), 0);
        let marker_row = rows
            .iter()
            .position(|line| line.contains('▎'))
            .expect("selected row marker");
        assert_eq!(marker_row, usize::from(first) + app.selected);
    }
    #[test]
    fn local_filter_is_live_cancelable_and_has_empty_state() {
        let root = tempfile::tempdir().unwrap();
        let mut app = app(root.path());
        app.receive("Apple 香港\n北京\n".as_bytes().to_vec());
        app.filter = "apple".into();
        press(&mut app, K::Char('/'));
        key(&mut app, KeyEvent::new(K::Char('u'), M::CONTROL));
        for c in "xianggang".chars() {
            press(&mut app, K::Char(c));
        }
        assert_eq!(app.filter, "xianggang");
        let text = screen(&app, 110, 24);
        assert!(text.contains("1/2 行"));
        press(&mut app, K::Esc);
        assert_eq!(app.filter, "apple");
        press(&mut app, K::Char('/'));
        key(&mut app, KeyEvent::new(K::Char('u'), M::CONTROL));
        paste(&mut app, "不存在\nqq");
        assert_eq!(app.filter, "不存在 qq");
        assert!(!app.connected);
        assert!(app.capture.records.iter().all(|r| r.kind == "RX"));
        press(&mut app, K::Enter);
        let text = screen(&app, 110, 24);
        assert!(text.contains("没有匹配 · Esc 清除过滤"));
        assert!(text.contains("0/2 行"));
        press(&mut app, K::Esc);
        assert!(app.filter.is_empty());
        let before = app.filter.clone();
        paste(&mut app, "q\n");
        assert_eq!(app.filter, before);
        for (width, height) in [(1, 1), (10, 3), (40, 10)] {
            screen(&app, width, height);
        }
    }
    #[test]
    fn record_kind_tones_are_quiet_and_payload_stays_neutral() {
        assert_eq!(record_kind_color("TX"), dim(CYAN));
        assert_eq!(record_kind_color("错误"), dim(RED));
        assert_eq!(record_kind_color("断开"), dim(YELLOW));
        assert_eq!(record_kind_color("RX"), MUTED);
    }

    #[test]
    fn n_and_uppercase_n_cycle_both_ways_and_keep_record_id() {
        let root = tempfile::tempdir().unwrap();
        let mut app = app(root.path());
        app.receive("Apple 香港\n其他\nAPPLE 香港\n".as_bytes().to_vec());
        key(&mut app, KeyEvent::new(K::Char('f'), M::CONTROL));
        paste(&mut app, "apple xg");
        key(&mut app, KeyEvent::new(K::Char('x'), M::CONTROL));
        assert_eq!(app.search, "apple xg");
        press(&mut app, K::Enter);
        assert_eq!(app.found, Some(0));
        press(&mut app, K::Char('n'));
        assert_eq!(app.found, Some(2));
        assert!(app.status.contains("第 2/共 2 个"));
        press(&mut app, K::Char('N'));
        assert_eq!(app.found, Some(0));
        press(&mut app, K::Char('N'));
        assert_eq!(app.found, Some(2));
        app.receive("Apple 香港\n".as_bytes().to_vec());
        assert_eq!(app.found, Some(2));
        assert!(screen(&app, 150, 24).contains("第 2/共 3 个"));
        let record = &app.capture.records[0];
        let query = if app.search.is_empty() {
            &app.filter
        } else {
            &app.search
        };
        let search_matcher = (!app.search.is_empty()).then(|| Matcher::new(&app.search));
        let line = record_line(
            &app,
            record,
            100,
            &Matcher::new(query),
            search_matcher.as_ref(),
        );
        assert!(line
            .spans
            .iter()
            .any(|span| span.content == "香港" && span.style.fg == Some(YELLOW)));
    }
    #[test]
    fn preview_matches_case_insensitively_and_device_refresh_keeps_identity() {
        let root = tempfile::tempdir().unwrap();
        let mut app = app(root.path());
        app.receive(b"Apple preview".to_vec());
        app.filter = "apple".into();
        assert!(screen(&app, 110, 24).contains("Apple preview"));
        let device = |path: &str, serial: &str| Device {
            path: path.into(),
            vid: 1,
            pid: 2,
            serial: Some(serial.into()),
            product: "测试串口".into(),
            interface: "0".into(),
            topology: String::new(),
        };
        app.devices = vec![
            device("/dev/ttyUSB0", "first"),
            device("/dev/ttyUSB1", "second"),
        ];
        app.selected = 1;
        app.replace_devices(vec![
            device("/dev/ttyUSB2", "second"),
            device("/dev/ttyUSB0", "first"),
        ]);
        assert_eq!(app.selected, 0);
        assert_eq!(app.devices[app.selected].path, "/dev/ttyUSB2");
        app.page = 1;
        press(&mut app, K::PageDown);
        assert_eq!(app.selected, 1);
        press(&mut app, K::PageUp);
        assert_eq!(app.selected, 0);
        press(&mut app, K::Char('/'));
        press(&mut app, K::Down);
        assert_eq!(app.selected, 1);
        assert!(app.input.is_some());
    }
}
