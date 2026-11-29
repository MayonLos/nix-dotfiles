//! Draw the Clash screens on the shared One Dark shell: translucent canvas,
//! rounded cards, short blue selection markers and centered overlays.
//!
//! Geometry helpers (`body_area`, `proxy_columns`, `list_window`, `tab_at`,
//! `edit_rect`, `import_rect`, `dialog_click`) are shared with `app::mouse` so
//! hit testing always uses exactly the rectangles that were drawn: a click must
//! never select a row other than the one under the pointer.
use crate::{
    app::{visible_start, App, Dialog, EditAction, Page, Sort},
    profiles::Usage,
    theme::*,
};
use mayon_ui::{
    self as ui,
    input::TextInput,
    modal,
    search::Matcher,
    shell::{self, Tab},
    widgets::{self, body_style_for},
    ListState, Tone,
};
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect, Size},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Sparkline},
    Frame,
};
use std::ops::Range;

pub const TABS: [&str; 7] = ["概览", "代理", "订阅", "连接", "规则", "日志", "工具"];

const TAB_ITEMS: [Tab<'static>; 7] = [
    Tab::numbered(1, "概览"),
    Tab::numbered(2, "代理"),
    Tab::numbered(3, "订阅"),
    Tab::numbered(4, "连接"),
    Tab::numbered(5, "规则"),
    Tab::numbered(6, "日志"),
    Tab::numbered(7, "工具"),
];

/// Rows a list card spends on its column header and the rule below it.
const TABLE_CHROME: u16 = 2;

/// Height of the two-field import dialog, shared by drawing and hit testing:
/// URL row, blank row, name row, blank row, two note rows and the hint row, plus
/// the two outline rows. Taller than the content would float a spare blank row.
const IMPORT_HEIGHT: u16 = 9;

/// Fixed height of the overview traffic card: two 7-row charts plus the section
/// title, rule and inset stay proportional to the 60 one-second samples.
const TRAFFIC_HEIGHT: u16 = 12;

/// Height of the overview subscription card: five content rows plus the hint
/// row and the section chrome (inset, title, rule, bottom inset). The section
/// keeps its natural height instead of stretching to the bottom of a tall
/// window, which would leave a large empty block floating on the canvas.
const SUBSCRIPTION_HEIGHT: u16 = 10;

pub fn draw(frame: &mut Frame, app: &App) {
    let chrome = ui::Shell::new("Clash")
        .tabs(&TAB_ITEMS, app.page as usize)
        .context(context(app))
        .hint(hint(app))
        .notice(
            app.notice
                .visible()
                .map(|(text, tone)| (tone, text.to_owned())),
        );
    let layout = shell::shell(frame, frame.area(), &chrome);
    if layout.too_small {
        return;
    }
    if !app.online && app.page != Page::Profiles && app.page != Page::Tools {
        offline(frame, app, layout.body);
    } else {
        match app.page {
            Page::Overview => overview(frame, app, layout.body),
            Page::Proxies if app.provider_mode => providers(frame, app, layout.body),
            Page::Proxies => proxies(frame, app, layout.body),
            Page::Profiles => profiles(frame, app, layout.body),
            Page::Connections => connections(frame, app, layout.body),
            Page::Rules if app.provider_mode => providers(frame, app, layout.body),
            Page::Rules => rules(frame, app, layout.body),
            Page::Logs => logs(frame, app, layout.body),
            Page::Tools => tools(frame, app, layout.body),
        }
    }
    if app.filtering {
        widgets::filter_bar(
            frame,
            layout.footer,
            "过滤",
            &app.filters[app.page as usize],
            "输入后 Enter 保留 · Esc 取消",
        );
    }
    if app.help {
        help(frame, app);
    }
    if let Some(dialog) = &app.dialog {
        dialog_view(frame, dialog, app.detail_scroll);
    }
}

/// Run state split into a strong symbol, a dimmed word and the tone token. The
/// symbol keeps the saturated color; the word next to it is quieted so the
/// header does not read as a colored sentence.
fn phase(app: &App) -> (&'static str, &'static str, Tone) {
    if app.online {
        ("●", "运行", Tone::Success)
    } else if app.loading() {
        ("◌", "连接中", Tone::Info)
    } else {
        ("○", "未运行", Tone::Warning)
    }
}

/// Right-hand summary: run state, routing mode and the live traffic rate. The
/// shell hides it entirely on narrow terminals, where the overview card still
/// carries the same state.
fn context(app: &App) -> Vec<Span<'static>> {
    let (mark, label, tone) = phase(app);
    let (up, down) = app
        .traffic
        .as_ref()
        .map(|traffic| {
            (
                format!("{}/s", bytes(traffic.up)),
                format!("{}/s", bytes(traffic.down)),
            )
        })
        .unwrap_or_else(|| ("--".into(), "--".into()));
    let mode = if app.online {
        app.config.mode.as_str()
    } else {
        "s 启动"
    };
    // Arrows name the direction (so hue is not the only cue) and stay muted;
    // the numbers carry the value in foreground ink.
    vec![
        Span::styled(mark.to_owned(), Style::default().fg(tone.color())),
        Span::styled(format!(" {label}  "), Style::default().fg(tone.dim_color())),
        ui::muted(mode.to_owned()),
        Span::raw("  "),
        Span::styled("↑", Style::default().fg(MUTED)),
        Span::styled(up, Style::default().fg(FG)),
        Span::raw(" "),
        Span::styled("↓", Style::default().fg(MUTED)),
        Span::styled(down, Style::default().fg(FG)),
    ]
}

fn hint(app: &App) -> &'static str {
    if app.dialog.is_some() {
        "Enter 确认  Esc 取消"
    } else if app.help {
        "1–7 切页  ←/→ 切页  Esc 返回"
    } else if app.filtering {
        "↑/↓ 选择  Enter 保留  Esc 恢复"
    } else if !app.online && app.page != Page::Profiles && app.page != Page::Tools {
        "3 订阅  i 添加  s 启动  ? 帮助  q 退出"
    } else {
        match app.page {
            Page::Overview => "2 选节点  3 订阅  7 设置  m 模式  X 关闭  ? 帮助  q 退出",
            Page::Proxies if app.provider_mode => {
                "j/k 移动  t 健康检查  u 更新  p 返回节点  / 过滤  ? 帮助"
            }
            Page::Proxies => "j/k 移动  Tab 面板  Enter 选节点  t/T 测速  S 排序  / 过滤  ? 帮助",
            Page::Profiles => {
                "j/k 移动  i 添加  f 刷新用量  u 更新  Enter 切换  n 改名  e URL  d 删除  ? 帮助"
            }
            Page::Connections => {
                "j/k 移动  Enter 详情  S 排序  / 过滤  x 关闭  d 关闭过滤  D 全关  ? 帮助"
            }
            Page::Rules => "j/k 移动  / 过滤  Enter 命中详情  p 规则源  u 更新源  ? 帮助",
            Page::Logs => "j/k 滚动  / 搜索  L 级别  空格 暂停  g/G 首尾  ? 帮助",
            Page::Tools => "j/k 移动  Enter 执行 / 编辑  m 模式  ? 帮助",
        }
    }
}

fn filter_suffix(app: &App) -> String {
    let filter = app.filter();
    if filter.is_empty() && !app.filtering {
        String::new()
    } else {
        format!(" · /{filter}")
    }
}

fn empty(kind: ListState, title: &'static str, hint: &'static str) -> Empty {
    Empty {
        symbol: kind.symbol(),
        title,
        hint,
        tone: kind.tone(),
    }
}

// ---------------------------------------------------------------------------
// Shell body
// ---------------------------------------------------------------------------

fn offline(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::card(frame, area, "服务状态", false);
    if inner.width < 8 || inner.height < 4 {
        return;
    }
    let (symbol, title, tone) = if app.loading() {
        (ListState::Loading.symbol(), "正在连接内核…", Tone::Info)
    } else if app.native_error.is_some() {
        (ListState::Error.symbol(), "Clash 未运行", Tone::Error)
    } else {
        ("○", "Clash 未运行", Tone::Warning)
    };
    let progress = app.launch_progress();
    let width = inner.width as usize;
    let guidance = [
        "手动开、手动关；服务不随开机启动。".to_owned(),
        if app.store.items.is_empty() {
            "首次使用：i 添加订阅。".into()
        } else {
            "订阅已就绪；s 启动后由 TUN 接管流量，X 关闭后直连。".into()
        },
    ];
    // Keep the empty state, its key hints and the guidance together as one
    // vertically centered block: a disconnected overview must not look like
    // content pinned to the top of a very tall card.
    let state_height = 3.min(inner.height);
    let block_height = state_height + 3 + u16::try_from(guidance.len()).unwrap_or(0);
    let start = if inner.height >= block_height {
        inner.y + (inner.height - block_height) / 2
    } else {
        inner.y
    };
    widgets::empty_state(
        frame,
        Rect::new(inner.x, start, inner.width, state_height),
        symbol,
        title,
        &progress,
        tone,
    );
    let mut y = start + state_height + 1;
    if y < inner.bottom() {
        let keys = widgets::hint_bar("s 启动服务  3 订阅  7 设置  ? 新手指引", width);
        frame.render_widget(
            Paragraph::new(keys).style(body_style_for(false)),
            Rect::new(inner.x, y, inner.width, 1),
        );
        y += 2;
    }
    for line in guidance {
        if y >= inner.bottom() {
            break;
        }
        frame.render_widget(
            Paragraph::new(ui::muted(clip(&line, width))).style(body_style_for(false)),
            Rect::new(inner.x, y, inner.width, 1),
        );
        y += 1;
    }
}

fn overview(frame: &mut Frame, app: &App, area: Rect) {
    // The status section spends four rows on its inset, title and rule; keeping
    // the card height two rows above the old bordered card gives the same five
    // body lines (phase, TUN, connections, rule mode, reference group).
    let status_height = 9.min(area.height);
    status_card(
        frame,
        app,
        Rect::new(area.x, area.y, area.width, status_height),
    );
    let rest_y = area.y + status_height + 1;
    if rest_y >= area.bottom() {
        return;
    }
    let rest = Rect::new(area.x, rest_y, area.width, area.bottom() - rest_y);
    if rest.height < 5 || rest.width < 16 {
        return;
    }
    // Stacked full-width sections keep the 60-second chart readable: the history
    // holds 60 one-second samples, so a narrow chart is denser than a tall one.
    // Both sections need 23 rows for their natural heights; on a 150x36 window
    // the chart gives up one row so the subscription keeps its metadata line.
    // When the body is too short, the subscription section keeps priority.
    let traffic_height = if rest.height >= TRAFFIC_HEIGHT + 1 + SUBSCRIPTION_HEIGHT {
        TRAFFIC_HEIGHT
    } else {
        TRAFFIC_HEIGHT - 1
    };
    if rest.height >= traffic_height + 1 + 6 {
        traffic_card(
            frame,
            app,
            Rect::new(rest.x, rest.y, rest.width, traffic_height),
        );
        let subscription_y = rest.y + traffic_height + 1;
        subscription_card(
            frame,
            app,
            Rect::new(
                rest.x,
                subscription_y,
                rest.width,
                (rest.bottom() - subscription_y).min(SUBSCRIPTION_HEIGHT),
            ),
        );
    } else {
        let height = rest.height.min(SUBSCRIPTION_HEIGHT);
        subscription_card(frame, app, Rect::new(rest.x, rest.y, rest.width, height));
    }
}

fn status_card(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::card(frame, area, "代理状态与出口", false);
    if inner.width < 8 || inner.height == 0 {
        return;
    }
    let width = inner.width as usize;
    let (mark, label, tone) = phase(app);
    let mut lines = vec![
        Line::from(vec![
            Span::styled(mark.to_owned(), Style::default().fg(tone.color())),
            Span::styled(format!(" {label}"), Style::default().fg(tone.dim_color())),
            ui::muted(format!("  {} · {}", app.version, app.config.mode)),
        ]),
        Line::from(clip(
            &format!(
                "TUN {}    系统代理未设置 · 7 工具 / 设置",
                if app.config.tun.enable {
                    "开启"
                } else {
                    "关闭"
                }
            ),
            width,
        )),
        Line::from(clip(
            &format!(
                "{} 条连接{}    内核连接内存 {}",
                app.connections.len(),
                if app.connections_live {
                    ""
                } else {
                    "（流已断开）"
                },
                bytes(app.memory)
            ),
            width,
        )),
        Line::from(clip(&app.chain(), width)),
    ];
    if app.config.mode == "rule" {
        if let Some(group) = app
            .group_names
            .iter()
            .find(|name| name.as_str() != "GLOBAL")
        {
            let now = app
                .proxies
                .get(group)
                .and_then(|proxy| proxy.now.as_deref())
                .unwrap_or("按策略选择");
            lines.push(Line::from(ui::muted(clip(
                &format!("参考组：{group} → {now}"),
                width,
            ))));
        }
    }
    frame.render_widget(Paragraph::new(lines).style(body_style_for(false)), inner);
}

fn traffic_card(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::card(frame, area, "最近 60 秒 · 独立纵轴", false);
    if inner.width < 10 || inner.height < 3 {
        return;
    }
    // Two side-by-side charts: each sample is one cell wide, so a wide-and-short
    // chart stays dense instead of drawing tall single-cell columns.
    let sections: Vec<Rect> = if inner.width >= 40 {
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
            .spacing(2)
            .split(inner)
            .to_vec()
    } else {
        Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(inner)
            .to_vec()
    };
    for (index, section) in sections.iter().enumerate() {
        traffic_series(frame, app, *section, index == 0);
    }
}

fn traffic_series(frame: &mut Frame, app: &App, area: Rect, upload: bool) {
    if area.width < 4 || area.height < 2 {
        return;
    }
    let (arrow, label, color) = if upload {
        ("↑", "上传", BLUE)
    } else {
        ("↓", "下载", GREEN)
    };
    let speed = app
        .traffic
        .as_ref()
        .map(|traffic| {
            let value = if upload { traffic.up } else { traffic.down };
            format!("{}/s", bytes(value))
        })
        .unwrap_or_else(|| "--".into());
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(format!("{arrow} "), Style::default().fg(MUTED)),
            Span::styled(format!("{label} "), Style::default().fg(MUTED)),
            Span::styled(speed, Style::default().fg(FG)),
        ]))
        .style(body_style_for(false)),
        Rect::new(area.x, area.y, area.width, 1),
    );
    let spark = Rect::new(
        area.x,
        area.y + 1,
        area.width,
        area.height.saturating_sub(2),
    );
    if spark.height > 0 {
        let data: Vec<u64> = app
            .history
            .iter()
            .map(|(up, down)| if upload { *up } else { *down })
            .collect();
        frame.render_widget(
            // Charts are large areas: use the quiet tone so the overview stays a
            // dark surface with a hint of hue instead of two neon lines.
            Sparkline::default()
                .data(&data)
                .style(Style::default().fg(dim(color))),
            spark,
        );
    }
    let total = if upload { app.totals.0 } else { app.totals.1 };
    frame.render_widget(
        Paragraph::new(ui::muted(format!("本次内核累计 {}", bytes(total))))
            .style(body_style_for(false)),
        Rect::new(area.x, area.y + area.height - 1, area.width, 1),
    );
}

fn subscription_card(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::card(frame, area, "当前订阅 · 3 查看所有订阅", false);
    if inner.width < 6 || inner.height < 2 {
        return;
    }
    let Some(item) = app
        .store
        .items
        .iter()
        .find(|item| item.uid == app.store.current)
    else {
        widgets::empty_state(
            frame,
            inner,
            ListState::Empty.symbol(),
            "尚无当前订阅",
            "3 订阅 → i 导入 · 粘贴服务商订阅链接",
            Tone::Info,
        );
        return;
    };
    let width = inner.width as usize;
    let usage = item
        .uid
        .as_ref()
        .and_then(|id| app.usage.get(id))
        .copied()
        .or(item.extra);
    let mut lines = vec![Line::from(Span::styled(
        item.name.as_deref().unwrap_or("未命名订阅").to_owned(),
        Style::default().fg(FG),
    ))];
    lines.extend(usage_lines(usage, width));
    // Anchor the tall card: subscription metadata above the bottom border and a
    // shortcut line on it, so the card reads as intentional whitespace.
    if let Some(index) = app
        .store
        .items
        .iter()
        .position(|candidate| candidate.uid == item.uid)
    {
        let nodes = app
            .native_store
            .items
            .get(index)
            .map(|stored| format!("{}（配置内）", stored.nodes))
            .unwrap_or_else(|| "未知".into());
        let updated = item
            .updated_at()
            .map(|date| date.format("%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "未知".into());
        lines.push(Line::from(ui::muted(clip(
            &format!("节点 {nodes} · 上次更新 {updated}"),
            width,
        ))));
    }
    let lines_height = inner.height.saturating_sub(1);
    frame.render_widget(
        Paragraph::new(lines).style(body_style_for(false)),
        Rect::new(inner.x, inner.y, inner.width, lines_height),
    );
    if inner.height >= 3 {
        frame.render_widget(
            Paragraph::new(widgets::hint_bar(
                "3 查看所有订阅  u 更新  f 刷新用量",
                width,
            ))
            .style(body_style_for(false)),
            Rect::new(inner.x, inner.bottom() - 1, inner.width, 1),
        );
    }
}

// ---------------------------------------------------------------------------
// Lists
// ---------------------------------------------------------------------------

fn proxies(frame: &mut Frame, app: &App, area: Rect) {
    let columns = proxy_columns(area);
    let groups = CardList {
        title: "代理组",
        count: Some(app.group_names.len()),
        focused: !app.nodes_focus,
        framed: true,
        headers: None,
        sort: None,
        row_height: 2,
        selected: app.group,
        len: app.group_names.len(),
        empty: empty(ListState::Empty, "暂无代理组", "s 启动服务后自动载入"),
    }
    .draw(frame, columns[0]);
    let group_width = groups.width() as usize;
    let mut rows = Rows::default();
    for index in groups.range() {
        let Some(name) = app.group_names.get(index) else {
            continue;
        };
        let Some(proxy) = app.proxies.get(name) else {
            continue;
        };
        let selected = index == app.group;
        let y = groups.y(index, 2);
        rows.push(
            y,
            selected,
            Line::from(vec![
                widgets::row_marker(selected, groups.focused),
                Span::raw(clip(name, group_width.saturating_sub(1))),
            ]),
        );
        rows.push(
            y + 1,
            selected,
            Line::from(ui::muted(clip(
                &format!(
                    " {} · {}",
                    group_label(&proxy.kind),
                    proxy.now.as_deref().unwrap_or("按策略")
                ),
                group_width,
            ))),
        );
    }
    rows.draw(frame, &groups, app);

    let node_total = app
        .group_name()
        .and_then(|group| app.proxies.get(group))
        .map_or(0, |proxy| proxy.all.len());
    let measuring = app
        .measuring
        .map(|(done, total)| format!(" · 测速 {done}/{total}"))
        .unwrap_or_default();
    let nodes_title = format!(
        "节点 {}/{} · {}{}{}{}",
        app.node_names.len(),
        node_total,
        app.sort.label(),
        if app.hide_timeout {
            " · 隐藏超时"
        } else {
            ""
        },
        measuring,
        filter_suffix(app),
    );
    let nodes = CardList {
        title: &nodes_title,
        count: None,
        focused: app.nodes_focus,
        framed: true,
        headers: Some(("  节点", "延迟")),
        sort: match app.sort {
            Sort::Default => None,
            Sort::Delay => Some((1, true)),
            Sort::Name => Some((0, true)),
        },
        row_height: 1,
        selected: app.node,
        len: app.node_names.len(),
        empty: if app.filter().is_empty() {
            empty(ListState::Empty, "暂无节点", "r 刷新或 3 检查订阅")
        } else {
            empty(ListState::Empty, "无匹配节点", "Esc 清除过滤")
        },
    }
    .draw(frame, columns[1]);
    let node_width = nodes.width() as usize;
    let mut rows = Rows::default();
    for index in nodes.range() {
        let Some(name) = app.node_names.get(index) else {
            continue;
        };
        let selected = index == app.node;
        let current = app.current_node() == Some(name.as_str());
        let line = aligned_spans(
            selected,
            nodes.focused,
            name,
            delay_spans(app, name),
            node_width,
            if current { "●" } else { " " },
            dim(CYAN),
        );
        rows.push(nodes.y(index, 1), selected, line);
    }
    rows.draw(frame, &nodes, app);
}

fn profiles(frame: &mut Frame, app: &App, area: Rect) {
    let title = if app.native_busy {
        "订阅 · 下载 / 校验 / 应用中…"
    } else {
        "订阅 · ● 当前 · 仅保存在本机私有目录"
    };
    let empty_state = if app.native_busy {
        empty(
            ListState::Loading,
            "正在应用订阅…",
            "下载、校验与热重载完成后自动刷新",
        )
    } else {
        empty(
            ListState::Empty,
            "还没有订阅",
            "i 导入 · 粘贴服务商提供的订阅链接",
        )
    };
    let window = CardList {
        title,
        count: Some(app.store.items.len()),
        focused: true,
        framed: false,
        headers: None,
        sort: None,
        row_height: 5,
        selected: app.profile,
        len: app.store.items.len(),
        empty: empty_state,
    }
    .draw(frame, area);
    let width = window.width() as usize;
    let mut rows = Rows::default();
    for index in window.range() {
        let Some(item) = app.store.items.get(index) else {
            continue;
        };
        let selected = index == app.profile;
        let y = window.y(index, 5);
        let current = item
            .uid
            .as_ref()
            .is_some_and(|id| Some(id) == app.store.current.as_ref());
        rows.push(
            y,
            selected,
            Line::from(vec![
                widgets::row_marker(selected, window.focused),
                Span::styled(
                    if current { "● " } else { "  " },
                    Style::default().fg(GREEN),
                ),
                Span::raw(clip(
                    item.name.as_deref().unwrap_or("未命名订阅"),
                    width.saturating_sub(3),
                )),
            ]),
        );
        let usage = item
            .uid
            .as_ref()
            .and_then(|id| app.usage.get(id))
            .copied()
            .or(item.extra);
        for (offset, line) in usage_lines(usage, width).into_iter().enumerate() {
            rows.push(y + 1 + offset as u16, selected, line);
        }
        let nodes = app
            .native_store
            .items
            .get(index)
            .map(|stored| format!("{}（配置内）", stored.nodes))
            .unwrap_or_else(|| "未知".into());
        let updated = item
            .updated_at()
            .map(|date| date.format("%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "未知".into());
        rows.push(
            y + 4,
            selected,
            Line::from(ui::muted(clip(
                &format!("节点 {nodes} · 上次更新 {updated}"),
                width,
            ))),
        );
    }
    rows.draw(frame, &window, app);
}

fn connections(frame: &mut Frame, app: &App, area: Rect) {
    let title = format!(
        "活动连接 {}/{} · {} · {}{}",
        app.connection_view.len(),
        app.connections.len(),
        ["速率", "总量", "时长", "主机"][app.connection_sort],
        if app.connections_live {
            "实时"
        } else {
            "流已断开"
        },
        filter_suffix(app),
    );
    let window = CardList {
        title: &title,
        count: None,
        focused: true,
        framed: false,
        headers: Some(("目标", "速率 / 时长")),
        sort: None,
        row_height: 2,
        selected: app.connection,
        len: app.connection_view.len(),
        empty: if app.filter().is_empty() {
            empty(
                ListState::Empty,
                "暂无活动连接",
                "4 连接 · 内核在线后自动刷新",
            )
        } else {
            empty(ListState::Empty, "没有匹配连接", "Esc 清除过滤")
        },
    }
    .draw(frame, area);
    let width = window.width() as usize;
    let mut rows = Rows::default();
    for index in window.range() {
        let Some(connection) = app
            .connection_view
            .get(index)
            .and_then(|row| app.connections.get(*row))
        else {
            continue;
        };
        let selected = index == app.connection;
        let y = window.y(index, 2);
        let host = if connection.metadata.host.is_empty() {
            &connection.metadata.destination_ip
        } else {
            &connection.metadata.host
        };
        let rate = app
            .rates
            .get(&connection.id)
            .copied()
            .map(bytes)
            .unwrap_or_else(|| "--".into());
        let right = format!("{} /s  {}", rate, age(&connection.start));
        rows.push(
            y,
            selected,
            aligned_line(
                window.focused,
                selected,
                &format!("{host}:{}", connection.metadata.destination_port),
                Span::styled(right, Style::default().fg(FG)),
                width,
            ),
        );
        rows.push(
            y + 1,
            selected,
            Line::from(ui::muted(clip(&connection_detail(connection), width))),
        );
    }
    rows.draw(frame, &window, app);
}

/// Second line of a connection row: process, rule, chain and byte totals with no
/// dangling separators when the kernel leaves a field empty.
fn connection_detail(connection: &crate::api::Connection) -> String {
    let mut parts = Vec::with_capacity(3);
    if !connection.metadata.process.is_empty() {
        parts.push(connection.metadata.process.as_str());
    }
    if !connection.rule.is_empty() {
        parts.push(connection.rule.as_str());
    }
    let chains = connection.chains.join(" → ");
    if !chains.is_empty() {
        parts.push(chains.as_str());
    }
    format!(
        " {} · ↑{} ↓{}",
        parts.join(" · "),
        bytes(connection.upload),
        bytes(connection.download)
    )
}

fn providers(frame: &mut Frame, app: &App, area: Rect) {
    let rules_mode = app.page == Page::Rules;
    let map = if rules_mode {
        &app.rule_providers
    } else {
        &app.providers
    };
    let title = if rules_mode {
        format!(
            "规则源 {}/{} · u 更新 / p 返回{}",
            app.provider_view.len(),
            map.len(),
            filter_suffix(app),
        )
    } else {
        format!(
            "节点源 {}/{} · t 健康检查 / u 更新 / p 返回{}",
            app.provider_view.len(),
            map.len(),
            filter_suffix(app),
        )
    };
    let window = CardList {
        title: &title,
        count: Some(map.len()),
        focused: true,
        framed: false,
        headers: None,
        sort: None,
        row_height: 2,
        selected: app.provider,
        len: app.provider_view.len(),
        empty: if app.filter().is_empty() {
            empty(
                ListState::Empty,
                if rules_mode {
                    "暂无规则源"
                } else {
                    "暂无节点源"
                },
                "u 更新 · p 返回",
            )
        } else {
            empty(ListState::Empty, "无匹配 provider", "Esc 清除过滤")
        },
    }
    .draw(frame, area);
    let width = window.width() as usize;
    let mut rows = Rows::default();
    for index in window.range() {
        let Some(name) = app.provider_view.get(index) else {
            continue;
        };
        let Some(provider) = map.get(name) else {
            continue;
        };
        let selected = index == app.provider;
        let y = window.y(index, 2);
        rows.push(
            y,
            selected,
            Line::from(vec![
                widgets::row_marker(selected, window.focused),
                Span::raw(clip(
                    &format!("{name} · {} · {}", provider.vehicle_type, provider.kind),
                    width.saturating_sub(1),
                )),
            ]),
        );
        let count = if rules_mode {
            provider.rule_count as usize
        } else {
            provider.proxies.len()
        };
        let updated = if provider.updated_at.is_empty() || provider.updated_at.starts_with("0001-")
        {
            "内核未提供"
        } else {
            &provider.updated_at
        };
        rows.push(
            y + 1,
            selected,
            Line::from(ui::muted(clip(
                &format!(" {count} 项 · 更新 {updated}"),
                width,
            ))),
        );
    }
    rows.draw(frame, &window, app);
}

fn rules(frame: &mut Frame, app: &App, area: Rect) {
    let title = format!(
        "规则 {}/{} · p 规则源{}",
        app.rule_view.len(),
        app.rules.len(),
        filter_suffix(app),
    );
    let window = CardList {
        title: &title,
        count: None,
        focused: true,
        framed: false,
        headers: None,
        sort: None,
        row_height: 2,
        selected: app.rule,
        len: app.rule_view.len(),
        empty: if !app.filter().is_empty() {
            empty(ListState::Empty, "没有匹配规则", "Esc 清除过滤")
        } else if app.resources_loading() {
            empty(ListState::Loading, "正在加载规则…", "u 更新规则源")
        } else {
            empty(ListState::Empty, "暂无规则", "r 刷新或检查当前订阅")
        },
    }
    .draw(frame, area);
    let width = window.width() as usize;
    let mut rows = Rows::default();
    for index in window.range() {
        let Some(rule) = app.rule_view.get(index).and_then(|row| app.rules.get(*row)) else {
            continue;
        };
        let selected = index == app.rule;
        let y = window.y(index, 2);
        rows.push(
            y,
            selected,
            Line::from(vec![
                widgets::row_marker(selected, window.focused),
                Span::raw(clip(
                    &format!("{}  {}", rule.kind, rule.payload),
                    width.saturating_sub(1),
                )),
            ]),
        );
        let hits = rule
            .extra
            .as_ref()
            .map(|extra| format!("命中 {} 次", extra.hit_count))
            .unwrap_or_else(|| {
                let count = app
                    .connections
                    .iter()
                    .filter(|connection| {
                        connection.rule == rule.kind && connection.rule_payload == rule.payload
                    })
                    .count();
                format!("当前匹配连接 {count}（非累计命中）")
            });
        rows.push(
            y + 1,
            selected,
            Line::from(ui::muted(clip(
                &format!(" → {} · {hits}", rule.proxy),
                width,
            ))),
        );
    }
    rows.draw(frame, &window, app);
}

fn logs(frame: &mut Frame, app: &App, area: Rect) {
    let level = ["debug", "info", "warning", "error"][app.log_level];
    let state = if app.logs_paused {
        "已暂停（丢弃新日志）"
    } else if app.logs_live {
        "实时 · 最多 2000 条"
    } else {
        "等待日志流"
    };
    let title = format!(
        "日志 {}/{} · {level}+ · {state}{}",
        app.log_view.len(),
        app.logs.len(),
        filter_suffix(app),
    );
    let window = CardList {
        title: &title,
        count: None,
        focused: true,
        framed: false,
        headers: Some(("级别", "内容")),
        sort: None,
        row_height: 1,
        selected: app.log,
        len: app.log_view.len(),
        empty: if !app.filter().is_empty() {
            empty(ListState::Empty, "没有匹配日志", "Esc 清除过滤 · L 切级别")
        } else if !app.logs_live && !app.logs_paused {
            empty(
                ListState::Loading,
                "正在等待日志流…",
                "L 切级别 · 空格 暂停",
            )
        } else {
            empty(ListState::Empty, "暂无日志", "L 切级别 · 空格 暂停/恢复")
        },
    }
    .draw(frame, area);
    let width = window.width() as usize;
    let mut rows = Rows::default();
    for index in window.range() {
        let Some(entry) = app.log_view.get(index).and_then(|row| app.logs.get(*row)) else {
            continue;
        };
        let selected = index == app.log;
        // The level word is the status; only warning/error keep a hue and even
        // those are dimmed so the column never becomes a saturated wall.
        let color = match entry.level.as_str() {
            "error" => dim(RED),
            "warning" | "warn" => dim(YELLOW),
            _ => MUTED,
        };
        rows.push(
            window.y(index, 1),
            selected,
            Line::from(vec![
                widgets::row_marker(selected, window.focused),
                Span::styled(
                    format!("{:<7}", clip(&entry.level, 7)),
                    Style::default().fg(color),
                ),
                Span::raw(clip(&entry.payload, width.saturating_sub(8))),
            ]),
        );
    }
    rows.draw(frame, &window, app);
}

fn tools(frame: &mut Frame, app: &App, area: Rect) {
    let entries = tool_entries(app);
    let window = CardList {
        title: "工具 / 设置 · Enter 应用 · 保存后重启仍保留",
        count: None,
        focused: true,
        framed: false,
        headers: None,
        sort: None,
        row_height: 3,
        selected: app.tool,
        len: entries.len(),
        empty: empty(ListState::Empty, "没有可用工具", "r 刷新"),
    }
    .draw(frame, area);
    let width = window.width() as usize;
    let mut rows = Rows::default();
    for index in window.range() {
        let Some((name, detail)) = entries.get(index) else {
            continue;
        };
        let selected = index == app.tool;
        let y = window.y(index, 3);
        let (label, value) = split_tool_name(name);
        let line = match value {
            Some(value) => aligned_line(
                window.focused,
                selected,
                label,
                Span::styled(value.to_owned(), Style::default().fg(FG)),
                width,
            ),
            None => Line::from(vec![
                widgets::row_marker(selected, window.focused),
                Span::raw(clip(label, width.saturating_sub(1))),
            ]),
        };
        rows.push(y, selected, line);
        rows.push(
            y + 1,
            selected,
            Line::from(ui::muted(clip(&format!(" {detail}"), width))),
        );
    }
    rows.draw(frame, &window, app);
}

fn tool_entries(app: &App) -> Vec<(String, String)> {
    let mut entries = vec![
        (
            "清空 fake-ip 缓存".to_string(),
            "移除 DNS 虚拟地址映射".to_string(),
        ),
        ("清空 DNS 缓存".into(), "下次解析时重新查询".into()),
        (
            "更新 GeoIP / GeoSite".into(),
            "通过 mihomo 下载并重载，数据保存在私有目录".into(),
        ),
    ];
    let settings = &app.native_settings;
    entries.extend([
        (
            format!(
                "TUN                 {}",
                if settings.tun { "开启" } else { "关闭" }
            ),
            "接管流量；关闭后只保留显式代理端口".into(),
        ),
        (
            format!("模式                {}", settings.mode),
            "rule / global / direct".into(),
        ),
        (
            format!("IPv6                {}", settings.ipv6),
            "同时调整 DNS IPv6".into(),
        ),
        (
            format!("allow-lan           {}", settings.allow_lan),
            "默认 false，仅本机访问；开启将监听所有地址".into(),
        ),
        (
            format!("日志级别            {}", settings.log_level),
            "Enter 循环 info / debug / warning / error / silent".into(),
        ),
        (
            format!("mixed-port          {}", settings.mixed_port),
            "Enter 编辑；设置持久保存并立即重载".into(),
        ),
    ]);
    entries
}

/// Split a tool label from its padded value (`"TUN                 true"`).
fn split_tool_name(name: &str) -> (&str, Option<&str>) {
    match name.find("  ") {
        Some(index) => (&name[..index], Some(name[index..].trim())),
        None => (name, None),
    }
}

// ---------------------------------------------------------------------------
// Shared list chrome
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Empty {
    symbol: &'static str,
    title: &'static str,
    hint: &'static str,
    tone: Tone,
}

#[derive(Clone, Copy, Default)]
struct ListWindow {
    rows: Rect,
    offset: usize,
    count: usize,
    /// Whether the owning card is the focused panel. Drives the body ink, the
    /// selection fill and the marker strength.
    focused: bool,
}

impl ListWindow {
    fn range(&self) -> Range<usize> {
        self.offset..self.offset + self.count
    }

    fn y(&self, index: usize, row_height: usize) -> u16 {
        let local = index.saturating_sub(self.offset) * row_height;
        self.rows
            .y
            .saturating_add(u16::try_from(local).unwrap_or(u16::MAX))
    }

    fn width(&self) -> u16 {
        self.rows.width
    }
}

/// Card chrome for a selectable list: rounded card, optional column header and
/// rule, selected-row window, scrollbar and centered empty/loading/error state.
struct CardList<'a> {
    title: &'a str,
    count: Option<usize>,
    /// Keyboard focus: bright ink, blue selection marker and scrollbar thumb.
    focused: bool,
    /// Whether `focused` also draws the 1px blue outline. Only the proxies page
    /// has two panels that can take the focus; every other page keeps the focus
    /// ink but no frame, so no single-panel page shows a rectangle.
    framed: bool,
    headers: Option<(&'a str, &'a str)>,
    /// Sorted column index and ascending flag for the blue header arrow.
    sort: Option<(usize, bool)>,
    row_height: usize,
    selected: usize,
    len: usize,
    empty: Empty,
}

impl CardList<'_> {
    fn draw(self, frame: &mut Frame, area: Rect) -> ListWindow {
        let count = self.count.map(|len| ui::muted(format!("{len} 项")));
        let inner = if self.framed {
            widgets::card_titled(frame, area, self.title, self.focused, count)
        } else {
            widgets::card_titled_flat(frame, area, self.title, self.focused, count)
        };
        let mut window = ListWindow::default();
        if inner.width < 3 || inner.height == 0 {
            return window;
        }
        if self.len == 0 {
            widgets::empty_state(
                frame,
                inner,
                self.empty.symbol,
                self.empty.title,
                self.empty.hint,
                self.empty.tone,
            );
            return window;
        }
        let row_height = self.row_height.max(1);
        let header = self.headers.filter(|_| inner.height > TABLE_CHROME);
        let header_height = if header.is_some() { TABLE_CHROME } else { 0 };
        let data_height = inner.height - header_height;
        let visible = data_height as usize / row_height;
        let offset = visible_start(self.selected, self.len, visible);
        let rows = visible.min(self.len.saturating_sub(offset));
        // Reserve the last content column for the scrollbar before laying out
        // the header so column labels stay aligned with the row values.
        let scrollbar = self.len > visible && inner.width > 4;
        let width = inner.width.saturating_sub(u16::from(scrollbar));
        if let Some((left, right)) = header {
            draw_table_header(
                frame,
                Rect::new(inner.x, inner.y, width, 1),
                left,
                right,
                self.sort,
            );
            frame.render_widget(
                Paragraph::new(widgets::rule(inner.width)),
                Rect::new(inner.x, inner.y + 1, inner.width, 1),
            );
        }
        let data_y = inner.y + header_height;
        window.rows = Rect::new(
            inner.x,
            data_y,
            width,
            u16::try_from(rows * row_height)
                .unwrap_or(u16::MAX)
                .min(data_height),
        );
        window.offset = offset;
        window.count = rows;
        window.focused = self.focused;
        if scrollbar {
            widgets::scrollbar(
                frame,
                Rect::new(inner.right() - 1, data_y, 1, data_height),
                offset,
                self.len,
                visible,
                self.focused,
            );
        }
        window
    }
}

fn draw_table_header(
    frame: &mut Frame,
    inner: Rect,
    left: &str,
    right: &str,
    sort: Option<(usize, bool)>,
) {
    let width = inner.width as usize;
    let arrow = |column: usize| -> Option<Span<'static>> {
        sort.filter(|(sorted, _)| *sorted == column)
            .map(|(_, ascending)| {
                Span::styled(
                    if ascending { " ▲" } else { " ▼" },
                    Style::default().fg(BLUE),
                )
            })
    };
    let arrow_width = |column: usize| {
        arrow(column)
            .map(|span| ui::text::width(span.content.as_ref()))
            .unwrap_or(0)
    };
    let right_width = (ui::text::width(right) + arrow_width(1)).min(width.saturating_sub(2));
    let left = clip(left, width.saturating_sub(right_width + 2));
    let left_used = 1 + ui::text::width(&left) + arrow_width(0);
    let pad = width.saturating_sub(left_used + right_width);
    let mut spans = vec![
        Span::raw(" "),
        Span::styled(left, Style::default().fg(MUTED)),
    ];
    if let Some(arrow) = arrow(0) {
        spans.push(arrow);
    }
    spans.push(Span::raw(" ".repeat(pad)));
    spans.push(Span::styled(right.to_owned(), Style::default().fg(MUTED)));
    if let Some(arrow) = arrow(1) {
        spans.push(arrow);
    }
    frame.render_widget(
        Paragraph::new(ui::text::clip_line(Line::from(spans), width)).style(body_style_for(false)),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );
    frame.render_widget(
        Paragraph::new(widgets::rule(inner.width)),
        Rect::new(inner.x, inner.y + 1, inner.width, 1),
    );
}

#[derive(Default)]
struct Rows {
    lines: Vec<(u16, bool, Line<'static>)>,
}

/// Muted text on the current row is lifted one step so the row reads as the
/// active item without a filled band behind it. Unfocused rows keep `muted`
/// because the muted marker alone shows the selection there.
fn selected_text(mut line: Line<'static>) -> Line<'static> {
    for span in &mut line.spans {
        if span.style.fg == Some(MUTED) {
            span.style.fg = Some(FG);
        }
    }
    line
}

impl Rows {
    fn push(&mut self, y: u16, selected: bool, line: Line<'static>) {
        self.lines.push((y, selected, line));
    }

    fn draw(self, frame: &mut Frame, window: &ListWindow, app: &App) {
        let matcher = if app.filter().trim().is_empty() {
            None
        } else {
            Some(Matcher::new(app.filter()))
        };
        for (y, selected, line) in self.lines {
            // Only the focused panel gets bright bold ink; an unfocused panel
            // keeps just its muted marker so two side-by-side lists never both
            // light up.
            if selected && window.focused {
                frame.buffer_mut().set_style(
                    Rect::new(window.rows.x, y, window.rows.width, 1),
                    widgets::selected_row_style(true),
                );
            }
            let line = match &matcher {
                Some(matcher) => highlight(app, matcher, line),
                None => line,
            };
            let line = if selected && window.focused {
                selected_text(line)
            } else {
                line
            };
            frame.render_widget(
                Paragraph::new(ui::text::clip_line(line, window.rows.width as usize))
                    .style(body_style_for(window.focused)),
                Rect::new(window.rows.x, y, window.rows.width, 1),
            );
        }
    }
}

/// Reuse the search index cache for per-frame highlighting, exactly like the
/// filter views do, instead of rebuilding the pinyin index for every span.
fn highlight(app: &App, matcher: &Matcher, line: Line<'static>) -> Line<'static> {
    let spans = line
        .spans
        .into_iter()
        .flat_map(|span| {
            let style = span.style;
            app.search_cache
                .highlight(matcher, &span.content)
                .spans
                .into_iter()
                .map(move |mut hit| {
                    hit.style = style.patch(hit.style);
                    hit
                })
                .collect::<Vec<_>>()
        })
        .collect();
    Line {
        spans,
        style: line.style,
        alignment: line.alignment,
    }
}

/// A row whose right-hand value stays flush even when the left label is clipped.
fn aligned_line(
    focused: bool,
    selected: bool,
    left: &str,
    right: Span<'static>,
    width: usize,
) -> Line<'static> {
    let available = width.saturating_sub(1);
    let right_width = ui::text::width(right.content.as_ref()).min(available);
    let left = clip(left, available.saturating_sub(right_width + 1));
    let pad = available.saturating_sub(ui::text::width(&left) + right_width);
    let mut spans = vec![widgets::row_marker(selected, focused), Span::raw(left)];
    if pad > 0 {
        spans.push(Span::raw(" ".repeat(pad)));
    }
    spans.push(right);
    Line::from(spans)
}

/// Node row: marker, current-node dot, name and a right-aligned latency. The
/// dot always occupies two cells (glyph plus separator) so the name column does
/// not shift when a node is selected.
fn aligned_spans(
    selected: bool,
    focused: bool,
    name: &str,
    value: Vec<Span<'static>>,
    width: usize,
    dot: &str,
    dot_color: ratatui::style::Color,
) -> Line<'static> {
    const DOT_WIDTH: usize = 2;
    let available = width.saturating_sub(1);
    let value_width = value
        .iter()
        .map(|span| ui::text::width(span.content.as_ref()))
        .sum::<usize>();
    let name = clip(name, available.saturating_sub(DOT_WIDTH + value_width + 1));
    let used = ui::text::width(&name) + DOT_WIDTH + value_width;
    let pad = available.saturating_sub(used);
    let mut spans = vec![widgets::row_marker(selected, focused)];
    spans.push(Span::styled(
        format!("{dot} "),
        Style::default().fg(dot_color),
    ));
    spans.push(Span::raw(name));
    if pad > 0 {
        spans.push(Span::raw(" ".repeat(pad)));
    }
    spans.extend(value);
    Line::from(spans)
}

/// Right-aligned latency value. Numbers follow the delay threshold but dimmed;
/// a timeout is a dim red `×` plus a muted word instead of a red `超时` word, so
/// a column of timeouts no longer paints the list red.
fn delay_spans(app: &App, node: &str) -> Vec<Span<'static>> {
    match app.delay(node) {
        Some(Some(delay)) => {
            let color = if delay >= app.opts.settings.timeout_ms {
                RED
            } else {
                delay_color(Some(delay))
            };
            vec![Span::styled(
                format!("{delay}ms"),
                Style::default().fg(dim(color)),
            )]
        }
        Some(None) => vec![
            Span::styled("×", Style::default().fg(dim(RED))),
            Span::styled(" 超时", Style::default().fg(MUTED)),
        ],
        None => vec![Span::styled("--", Style::default().fg(MUTED))],
    }
}

/// Three usage lines (bar, totals, expiry) shared by the overview card and the
/// subscription list; unknown usage still occupies three rows so list geometry
/// stays fixed.
fn usage_lines(usage: Option<Usage>, width: usize) -> Vec<Line<'static>> {
    let Some(usage) = usage else {
        return vec![
            Line::from(ui::muted(clip("用量未知 · f 读取用量响应头", width))),
            Line::from(""),
            Line::from(""),
        ];
    };
    let bar_width = width.saturating_sub(12).clamp(4, 36);
    let progress = usage.progress().unwrap_or(0.0);
    let fill = (bar_width as f64 * progress).round() as usize;
    let total = if usage.total == 0 {
        "未知".into()
    } else {
        bytes(usage.total)
    };
    let expiry = usage
        .expires_at()
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "未知 / 不限".into());
    let days = usage
        .expires_at()
        .map(|date| (date - chrono::Local::now()).num_days());
    let warning = days.is_some_and(|days| days <= 7);
    let percent = if usage.total > 0 {
        format!(" {:>3.0}% 已用", progress * 100.0)
    } else {
        " 配额未知".into()
    };
    let remaining = usage
        .remaining_bytes()
        .map(bytes)
        .unwrap_or_else(|| "未知".into());
    let expiry_text = days
        .map(|days| {
            if days < 0 {
                " · 已到期".into()
            } else {
                format!(" · 剩余 {days} 天")
            }
        })
        .unwrap_or_default();
    vec![
        Line::from(vec![
            Span::styled(
                format!("{}{}", "━".repeat(fill), "─".repeat(bar_width - fill)),
                Style::default().fg(dim(if progress >= 0.9 { YELLOW } else { BLUE })),
            ),
            ui::muted(percent),
        ]),
        Line::from(ui::muted(clip(
            &format!(
                "已用 {} / {total} · 剩余 {remaining}",
                bytes(usage.used_bytes())
            ),
            width,
        ))),
        Line::from(Span::styled(
            clip(&format!("到期 {expiry}{expiry_text}"), width),
            Style::default().fg(if warning { dim(YELLOW) } else { MUTED }),
        )),
    ]
}

pub fn group_label(kind: &str) -> &'static str {
    match kind {
        "Selector" => "↦ 手动选择",
        "URLTest" => "↯ 自动选择",
        "Fallback" => "↪ 故障转移",
        "LoadBalance" => "⇄ 负载均衡",
        "Relay" => "⇢ 串联",
        _ => "◇ 代理组",
    }
}

fn age(start: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(start)
        .ok()
        .map(|date| {
            let seconds = (chrono::Utc::now() - date.with_timezone(&chrono::Utc))
                .num_seconds()
                .max(0);
            if seconds < 60 {
                format!("{seconds}s")
            } else if seconds < 3600 {
                format!("{}m", seconds / 60)
            } else {
                format!("{}h", seconds / 3600)
            }
        })
        .unwrap_or_else(|| "--".into())
}

// ---------------------------------------------------------------------------
// Overlays
// ---------------------------------------------------------------------------

fn help(frame: &mut Frame, app: &App) {
    let page = Page::ALL[app.help_page];
    let body = match page {
        Page::Overview => "mayon-clash.service 运行 mihomo，TUI 管配置与启停。\n服务不随开机启动：先 3 → i 添加，再 s 启动；X 确认关闭。\nTUN 接管 IP 流量，DNS hijack 交给内核；7 工具可调整并持久保存。\n不设置系统代理：TUN 已接管流量；显式程序可用本机 mixed-port。\nrule 按规则分流；global 全部走 GLOBAL；direct 绕过代理。\n关闭服务后 TUN 消失、网络直连；退出 TUI 本身不会关闭服务。",
        Page::Proxies => "组是节点的选择策略。Tab / h/l 切组与节点面板，Enter 选中。\n↦ Selector 手动；↯ URLTest 自动最快；↪ Fallback 首个可用。\nURLTest/Fallback 允许临时手动指定；T 整组测速会恢复自动选择。\n⇄ LoadBalance 按连接分配，⇢ Relay 串联；无固定节点，不能手动选。\nt 单测 · T 内核组测 · b 测过滤列表（配置并发）· Esc 取消本地队列。\nS 默认/延迟/名称排序 · H 隐藏超时 · c 跳当前 · / 拼音首字母/中英模糊过滤。\np 节点源：t 健康检查，u 更新（源内并发与测试 URL 由内核管理）。",
        Page::Profiles => "i 添加：粘贴 URL（仅显示脱敏地址），Tab 可选名称，Enter 下载校验。\nEnter 切换 · u 单个更新 · U 全部更新 · n 重命名 · e 编辑 URL。\nd 确认删除；当前项须先切换。用量、到期、配置内节点数显示于列表。\n先直连，失败且内核运行时经 mixed-port 重试；默认每 24h 更新。\nTUI 打开且内核运行时后台检查更新间隔；链接只存在私有 0600 索引。",
        Page::Connections => "连接是应用访问目标的一次会话；规则决定它走哪个组与节点。\nS 按速率/总量/时长/主机排序 · / 主机、IP、进程、规则、链路过滤。\nEnter 查看目标、规则、链路、进程、开始时间；j/k 可滚动详情。\nx 关闭单个 · d 关闭过滤结果快照 · D 全部关闭，均先确认。\n速率由连续快照差值得到，首帧和断流时未知；WebSocket 每秒更新。",
        Page::Rules => "规则从上至下决定目标的出站策略；/ 搜索类型、内容或策略。\nEnter 看完整规则及命中；内核提供累计命中时优先显示。\n否则显示当前连接匹配数，并非历史累计。p 查看规则源，u 更新。\n规则源属于当前内核配置。",
        Page::Logs => "日志流来自当前内核，最多保留 2000 条，仅在进程内存。\nL 循环 debug/info/warning/error 最低级别 · / 搜索。\n空格暂停（丢弃新日志，界面停止追随）；再次空格恢复。\nj/k、PageUp/PageDown、g/G 滚动；G 回到追随。\n链接与常见凭据字段会隐藏；本程序不将日志写盘。",
        Page::Tools => "Enter 选择工具并确认，Esc 取消；联网与文件错误会显示在底部。\nfake-ip 缓存存虚拟地址映射，DNS 缓存存解析结果。\nGeoIP/GeoSite 更新由内核处理；Nix store 资源只读时可能失败。\nm 循环 rule/global/direct。TUN 设置可在本页修改。",
    };
    let text = format!(
        "第 {}/7 页 · {}\n\n{body}\n\n1–7 / ←→ 分页 · j/k / 方向键移动 · g/G 首尾 · PgUp/PgDn 翻页\nTab 下一页 · ? / Esc 返回 · 鼠标滚轮可切帮助页",
        app.help_page + 1,
        TABS[app.help_page],
    );
    modal::dialog(
        frame,
        "新手指引与按页帮助",
        &text,
        Tone::Action,
        "1–7 / ←→ 切页  Tab 下一页  ? / Esc 返回",
    );
}

fn dialog_view(frame: &mut Frame, dialog: &Dialog, scroll: u16) {
    match dialog {
        Dialog::Confirm { body, .. } => modal::dialog(
            frame,
            "确认操作",
            body,
            Tone::Warning,
            "Enter / y 确认 · Esc / n 取消",
        ),
        Dialog::Detail(text) => {
            modal::scroll_dialog(
                frame,
                "详情",
                text,
                Tone::Action,
                scroll,
                "j/k 滚动 · Esc 返回",
            );
        }
        Dialog::Edit {
            title,
            value,
            action,
        } => edit_dialog(frame, title, value, action),
        Dialog::Import { url, name, field } => import_dialog(frame, url, name, *field),
    }
}

fn edit_dialog(frame: &mut Frame, title: &str, value: &TextInput, action: &EditAction) {
    let rect = edit_rect(frame.area());
    let content = modal::panel(frame, rect, title, Tone::Action);
    if content.height < 2 || content.width < 8 {
        return;
    }
    let (label, masked) = match action {
        EditAction::Rename(_) => ("名称", false),
        EditAction::Url(_) => ("URL", true),
        EditAction::Setting(_) => ("值", false),
    };
    // Tight overlay: the field is the first content row and the hint the last.
    let row = Rect::new(content.x, content.y, content.width, 1);
    if masked {
        modal::field_masked(frame, row, label, true, value);
    } else {
        modal::field(frame, row, label, true, value);
    }
    hint_line(frame, content, "Enter 保存 · Esc 取消");
}

fn import_dialog(frame: &mut Frame, url: &TextInput, name: &TextInput, field: bool) {
    let rect = import_rect(frame.area());
    let content = modal::panel(frame, rect, "导入订阅", Tone::Action);
    if content.height < 7 || content.width < 8 {
        return;
    }
    let url_row = Rect::new(content.x, content.y, content.width, 1);
    if field {
        // URL inactive: show only the redacted scheme and host; credentials are
        // never drawn even when the value is already known.
        let label_width = u16::try_from(ui::text::width("URL ")).unwrap_or(4);
        frame.render_widget(
            Paragraph::new(Span::styled("URL ", Style::default().fg(MUTED))),
            Rect::new(url_row.x, url_row.y, label_width.min(url_row.width), 1),
        );
        let field_area = Rect::new(
            url_row.x + label_width,
            url_row.y,
            url_row.width.saturating_sub(label_width),
            1,
        );
        // The inactive field is read-only text on the canvas; the frameless
        // overlay has no field surface, so only the label and value ink remain.
        let redacted = crate::native::redact_url(url.as_str());
        frame.render_widget(
            Paragraph::new(Span::styled(
                clip(&redacted, field_area.width as usize),
                Style::default().fg(FG),
            )),
            field_area,
        );
    } else {
        modal::field_masked(frame, url_row, "URL", true, url);
    }
    modal::field(
        frame,
        Rect::new(content.x, content.y + 2, content.width, 1),
        "名称",
        field,
        name,
    );
    let notes = [content.y + 4, content.y + 5];
    for (row, note) in notes.into_iter().zip([
        "名称留空：响应头标题 / 文件名，再回退主机名。",
        "URL 仅保存到私有索引，不写日志。",
    ]) {
        if row < content.bottom().saturating_sub(1) {
            frame.render_widget(
                Paragraph::new(Span::styled(
                    clip(note, content.width as usize),
                    Style::default().fg(FG),
                )),
                Rect::new(content.x, row, content.width, 1),
            );
        }
    }
    hint_line(frame, content, "Tab 切字段 · Enter 下载并校验 · Esc 取消");
}

fn hint_line(frame: &mut Frame, content: Rect, hint: &str) {
    if content.height < 2 || content.width == 0 {
        return;
    }
    frame.render_widget(
        Paragraph::new(clip(hint, content.width as usize))
            .style(Style::default().fg(FG))
            .alignment(Alignment::Right),
        Rect::new(content.x, content.bottom() - 1, content.width, 1),
    );
}

// ---------------------------------------------------------------------------
// Geometry shared with `app::mouse`
// ---------------------------------------------------------------------------

/// Shell body for a terminal of `size`: the shell spends two rows above (header
/// and rule) and two below (rule and footer).
pub fn body_area(size: Size) -> Rect {
    Rect::new(0, 2, size.width, size.height.saturating_sub(4))
}

/// Groups (left) and nodes (right) cards of the proxies page.
pub fn proxy_columns(body: Rect) -> [Rect; 2] {
    let columns = Layout::horizontal([Constraint::Percentage(32), Constraint::Percentage(68)])
        .spacing(1)
        .split(body);
    [columns[0], columns[1]]
}

/// First mouse-selectable row and number of data rows of the primary list on
/// `page`; mirrors [`CardList::draw`] so a click maps to the drawn row.
pub fn list_window(
    page: Page,
    size: Size,
    provider_mode: bool,
    nodes_focus: bool,
) -> Option<(u16, u16)> {
    let body = body_area(size);
    let (card, chrome) = match page {
        Page::Overview => return None,
        Page::Proxies if !provider_mode => {
            let columns = proxy_columns(body);
            if nodes_focus {
                (columns[1], TABLE_CHROME)
            } else {
                (columns[0], 0)
            }
        }
        Page::Connections | Page::Logs => (body, TABLE_CHROME),
        _ => (body, 0),
    };
    // Section content starts three rows below the card area (inset, title and
    // rule) and keeps the bottom inset; both list pages mirror this chrome.
    Some((card.y + 3 + chrome, card.height.saturating_sub(4 + chrome)))
}

/// Page shortcut under `column` on the shell header row. Mirrors the tab layout
/// of `mayon_ui::shell`: title then two-space gaps, numbers hidden below 100
/// columns.
pub fn tab_at(terminal_width: u16, column: u16) -> Option<char> {
    let numbers = terminal_width >= shell::COMPACT_WIDTH;
    let mut x = 1 + u16::try_from(ui::text::width("Clash")).unwrap_or(5) + 2;
    for (index, label) in TABS.iter().enumerate() {
        let label = u16::try_from(ui::text::width(label)).unwrap_or(u16::MAX);
        let cells = if numbers { label + 2 } else { label };
        if x.saturating_add(cells) > terminal_width {
            return None;
        }
        if (x..x + cells).contains(&column) {
            return Some(char::from(b'1' + u8::try_from(index).unwrap_or(0)));
        }
        x = x.saturating_add(cells + 2);
    }
    None
}

/// Overlay width: capped for readability and always inside the terminal.
fn dialog_width(area: Rect) -> u16 {
    modal::MAX_WIDTH
        .min(area.width.saturating_sub(8))
        .max(10)
        .min(area.width.saturating_sub(2).max(1))
}

/// Rectangle of the single-field edit dialog: one field row and the hint row
/// between two outline rows, no spare blank line.
pub fn edit_rect(area: Rect) -> Rect {
    modal::centered(area, dialog_width(area), 4)
}

/// Rectangle of the two-field import dialog.
pub fn import_rect(area: Rect) -> Rect {
    modal::centered(area, dialog_width(area).min(72), IMPORT_HEIGHT)
}

pub fn dialog_click(
    size: Size,
    dialog: &Dialog,
    x: u16,
    y: u16,
) -> Option<crossterm::event::KeyCode> {
    use crossterm::event::KeyCode;
    let area = Rect::new(0, 0, size.width, size.height);
    let rect = match dialog {
        Dialog::Confirm { body, .. } => modal::dialog_rect(area, body),
        Dialog::Detail(text) => modal::scroll_rect(area, text),
        Dialog::Edit { .. } => edit_rect(area),
        Dialog::Import { .. } => import_rect(area),
    };
    let inside = x > rect.x && x < rect.right().saturating_sub(1);
    if let Dialog::Import { field, .. } = dialog {
        // Clicking the inactive field switches focus, exactly like Tab.
        let url_row = rect.y + 1;
        let name_row = rect.y + 3;
        if inside && ((y == url_row && *field) || (y == name_row && !*field)) {
            return Some(KeyCode::Tab);
        }
    }
    let buttons = rect.bottom().saturating_sub(2);
    if y == buttons && inside {
        return Some(if x < rect.x + rect.width / 2 {
            KeyCode::Enter
        } else {
            KeyCode::Esc
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Action;
    use crossterm::event::KeyCode;
    use ratatui::Terminal;

    #[test]
    fn tabs_map_to_the_rendered_header() {
        for (index, _) in TABS.iter().enumerate() {
            let start = 8 + u16::try_from(index).unwrap() * 8;
            assert_eq!(tab_at(160, start), Some(char::from(b'1' + index as u8)));
            assert_eq!(tab_at(160, start + 3), Some(char::from(b'1' + index as u8)));
        }
        // Below 100 columns the shell hides numbers: labels start at the same
        // column but the stride shrinks from 8 to 6 cells.
        for (index, _) in TABS.iter().enumerate() {
            let start = 8 + u16::try_from(index).unwrap() * 6;
            assert_eq!(tab_at(90, start), Some(char::from(b'1' + index as u8)));
        }
        assert_eq!(tab_at(160, 0), None);
        assert_eq!(tab_at(160, 8 + 7 * 8), None);
    }

    #[test]
    fn list_window_matches_the_drawn_cards() {
        let size = Size::new(160, 40);
        let body = body_area(size);
        assert_eq!(body, Rect::new(0, 2, 160, 36));
        let columns = proxy_columns(body);
        assert_eq!(
            list_window(Page::Proxies, size, false, false),
            Some((columns[0].y + 3, columns[0].height - 4))
        );
        assert_eq!(
            list_window(Page::Proxies, size, false, true),
            Some((
                columns[1].y + 3 + TABLE_CHROME,
                columns[1].height - 4 - TABLE_CHROME
            ))
        );
        assert_eq!(
            list_window(Page::Proxies, size, true, true),
            Some((body.y + 3, body.height - 4))
        );
        assert_eq!(
            list_window(Page::Connections, size, false, false),
            Some((body.y + 3 + TABLE_CHROME, body.height - 4 - TABLE_CHROME))
        );
        assert_eq!(
            list_window(Page::Logs, size, false, false),
            Some((body.y + 3 + TABLE_CHROME, body.height - 4 - TABLE_CHROME))
        );
        assert_eq!(
            list_window(Page::Rules, size, false, true),
            Some((body.y + 3, body.height - 4))
        );
        assert_eq!(list_window(Page::Overview, size, false, false), None);
    }

    #[test]
    fn dialog_clicks_match_the_drawn_buttons_and_fields() {
        let area = Rect::new(0, 0, 120, 40);
        let size = Size::new(120, 40);
        for dialog in [
            Dialog::Confirm {
                action: Action::Tool(0),
                body: "test".into(),
            },
            Dialog::Edit {
                title: "重命名订阅",
                value: TextInput::default(),
                action: EditAction::Rename("id".into()),
            },
            Dialog::Detail("test".into()),
            Dialog::Import {
                url: TextInput::default(),
                name: TextInput::default(),
                field: false,
            },
        ] {
            let rect = match &dialog {
                Dialog::Confirm { body, .. } => modal::dialog_rect(area, body),
                Dialog::Detail(text) => modal::scroll_rect(area, text),
                Dialog::Edit { .. } => edit_rect(area),
                Dialog::Import { .. } => import_rect(area),
            };
            let buttons = rect.bottom() - 2;
            assert_eq!(
                dialog_click(size, &dialog, rect.x + 2, buttons),
                Some(KeyCode::Enter)
            );
            assert_eq!(
                dialog_click(size, &dialog, rect.right() - 2, buttons),
                Some(KeyCode::Esc)
            );
            if matches!(&dialog, Dialog::Import { field: false, .. }) {
                // URL focused: clicking the name field switches focus.
                assert_eq!(
                    dialog_click(size, &dialog, rect.x + 6, rect.y + 3),
                    Some(KeyCode::Tab)
                );
                // A different row, or a click outside, is not a button.
                assert_eq!(dialog_click(size, &dialog, rect.x + 6, rect.y + 1), None);
            }
        }
    }

    #[test]
    fn table_header_marks_the_sorted_column_in_blue() {
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(40, 2)).unwrap();
        terminal
            .draw(|frame| {
                draw_table_header(
                    frame,
                    Rect::new(0, 0, 40, 1),
                    "  节点",
                    "延迟",
                    Some((1, true)),
                );
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        // Wide glyphs leave a continuation cell; skip it when rebuilding the row.
        use unicode_width::UnicodeWidthStr;
        let mut text = String::new();
        let mut x = 0u16;
        while x < 40 {
            let symbol = buffer[(x, 0)].symbol();
            text.push_str(symbol);
            x += u16::try_from(symbol.width()).unwrap_or(1).max(1);
        }
        assert!(text.contains("延迟 ▲"), "{text}");
        let arrow = (0..40).find(|x| buffer[(*x, 0)].symbol() == "▲").unwrap();
        assert_eq!(buffer[(arrow, 0)].fg, BLUE);
    }

    #[test]
    fn selected_rows_lift_muted_text_without_a_fill() {
        let line = Line::from(vec![
            Span::styled("主", Style::default().fg(BRIGHTFG)),
            Span::styled("次", Style::default().fg(MUTED)),
        ]);
        let lifted = selected_text(line.clone());
        assert_eq!(lifted.spans[0].style.fg, Some(BRIGHTFG));
        assert_eq!(lifted.spans[1].style.fg, Some(FG));
        // Unselected rows keep the lower-emphasis token.
        assert_eq!(line.spans[1].style.fg, Some(MUTED));
    }

    #[test]
    fn aligned_rows_keep_values_flush_for_cjk_labels() {
        let line = aligned_line(
            true,
            true,
            "香港特别行政区节点",
            Span::styled("123ms", Style::default().fg(BLUE)),
            20,
        );
        assert!(line.to_string().ends_with("123ms"));
        assert!(ui::text::line_width(&line) <= 20);
        let (label, value) = split_tool_name("mixed-port          32100");
        assert_eq!(label, "mixed-port");
        assert_eq!(value, Some("32100"));
        assert_eq!(split_tool_name("清空 DNS 缓存"), ("清空 DNS 缓存", None));
    }
}
