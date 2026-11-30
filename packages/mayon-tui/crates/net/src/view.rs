//! Drawing for the overview and listening-port pages.
//!
//! Both pages are single-panel pages, so they follow the shared frameless rule:
//! title, rule and focus ink but no rectangle (`card_flat` / `outline(false)`).
//! The only colors are the shared palette tokens; selection is a blue `▎` plus
//! bright ink, never a filled row.

use mayon_ui::{
    self as ui,
    style::Tone,
    text::clip_line,
    theme::*,
    widgets::{self, body_style_for, card_flat, empty_state, DataTable},
};
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::{
    app::{App, Latency},
    model::{Family, Interface, PortEntry, PortsReport},
};

impl App {
    pub(crate) fn draw_overview(&self, frame: &mut Frame, area: Rect) {
        let interfaces = interface_lines(self);
        let network = network_lines(self);
        // Below ten rows two sections cannot keep the body offset stable; fall
        // back to the link list only (the shell already hides < 72 × 18).
        if area.height < 10 {
            section(frame, area, "链路与地址", interfaces);
            return;
        }
        // Leave at least one interface row visible when warnings grow the
        // second section past the viewport.
        let max_second = area.height.saturating_sub(5);
        let wanted = u16::try_from(network.len())
            .unwrap_or(u16::MAX)
            .saturating_add(4);
        let second_height = wanted.min(max_second).max(4);
        let chunks = Layout::vertical([
            Constraint::Length(area.height - second_height),
            Constraint::Length(second_height),
        ])
        .split(area);
        section(frame, chunks[0], "链路与地址", interfaces);
        section(frame, chunks[1], "默认路由与 DNS", network);
    }

    pub(crate) fn draw_ports(&self, frame: &mut Frame, area: Rect) {
        match &self.ports {
            None => empty_state(
                frame,
                area,
                "·",
                "正在读取监听端口",
                "mayon-tools ports --json 读取中…",
                Tone::Info,
            ),
            Some(report) if !report.available => {
                let hint = format!(
                    "{}  ·  r 重试",
                    report.error.as_deref().unwrap_or("未知错误")
                );
                empty_state(frame, area, "×", "监听端口不可用", &hint, Tone::Error);
            }
            Some(report) if report.listeners.is_empty() => empty_state(
                frame,
                area,
                "·",
                "没有监听端口",
                "mayon-tools ports --json 返回空列表",
                Tone::Info,
            ),
            Some(report) => draw_ports_table(self, frame, area, report),
        }
    }
}

fn section(frame: &mut Frame, area: Rect, title: &str, lines: Vec<Line<'static>>) {
    let inner = card_flat(frame, area, title, true);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let width = inner.width as usize;
    let visible = usize::from(inner.height);
    let total = lines.len();
    let mut shown: Vec<Line<'static>> = lines
        .into_iter()
        .take(visible)
        .map(|line| clip_line(line, width))
        .collect();
    if total > visible {
        shown.truncate(visible.saturating_sub(1));
        shown.push(clip_line(
            Line::from(ui::muted(format!("… 另有 {} 项", total - visible + 1))),
            width,
        ));
    }
    frame.render_widget(Paragraph::new(shown), inner);
}

fn interface_lines(app: &App) -> Vec<Line<'static>> {
    if app.snapshot.interfaces.is_empty() {
        return vec![Line::from(ui::muted(
            "未发现网络接口（检查 /sys/class/net）",
        ))];
    }
    app.snapshot.interfaces.iter().map(interface_line).collect()
}

fn interface_line(interface: &Interface) -> Line<'static> {
    let mut spans = vec![
        Span::styled(
            if interface.up { "●" } else { "○" },
            Style::default().fg(if interface.up { GREEN } else { MUTED }),
        ),
        Span::raw(" "),
        Span::styled(interface.name.clone(), body_style_for(true)),
        ui::muted(format!("  {}", interface.kind.label())),
    ];
    if !interface.up {
        spans.push(ui::muted(" · 未连接"));
    }
    if interface.addresses.is_empty() {
        spans.push(ui::muted("  ·  无地址"));
    } else {
        for (index, address) in interface.addresses.iter().enumerate() {
            spans.push(ui::muted(if index == 0 { "  ·  " } else { " · " }));
            spans.push(Span::styled(address.clone(), body_style_for(true)));
        }
    }
    if let Some(wifi) = &interface.wifi {
        if let Some(dbm) = wifi.signal_dbm {
            spans.push(ui::muted("  ·  "));
            spans.push(Span::styled(
                format!("{dbm} dBm"),
                Style::default().fg(dim(signal_tone(dbm).color())),
            ));
            spans.push(ui::muted(format!(" {}", signal_word(dbm))));
        } else {
            spans.push(ui::muted("  ·  信号 —"));
        }
        match &wifi.ssid {
            Some(ssid) => {
                spans.push(ui::muted("  ·  SSID "));
                spans.push(Span::styled(ssid.clone(), body_style_for(true)));
            }
            None if wifi.error.is_some() => {
                spans.push(ui::muted("  ·  SSID —（需要 iw）"));
            }
            None => spans.push(ui::muted("  ·  SSID —")),
        }
    }
    Line::from(spans)
}

/// Signal strength tone; the thresholds mirror the usual Wi-Fi quality bands.
fn signal_tone(dbm: i32) -> Tone {
    if dbm >= -60 {
        Tone::Success
    } else if dbm >= -75 {
        Tone::Warning
    } else {
        Tone::Error
    }
}

fn signal_word(dbm: i32) -> &'static str {
    if dbm >= -60 {
        "好"
    } else if dbm >= -75 {
        "一般"
    } else {
        "弱"
    }
}

fn network_lines(app: &App) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if app.snapshot.routes.is_empty() {
        lines.push(Line::from(vec![
            ui::muted("默认路由  "),
            Span::styled("无", Style::default().fg(dim(YELLOW))),
            ui::muted("（/proc/net/route 没有默认项）"),
        ]));
    } else {
        for (index, route) in app.snapshot.routes.iter().enumerate() {
            let label = if route.family == Family::Ipv4 {
                "默认网关  "
            } else {
                "IPv6 网关 "
            };
            let mut spans = vec![ui::muted(label)];
            match &route.gateway {
                Some(gateway) => spans.push(Span::styled(gateway.clone(), body_style_for(true))),
                None => spans.push(ui::muted("无网关")),
            }
            spans.push(ui::muted(format!(" · {}", route.interface)));
            if index == 0 {
                spans.extend(latency_spans(app));
            }
            lines.push(Line::from(spans));
        }
    }
    match &app.snapshot.dns.error {
        Some(error) => lines.push(Line::from(vec![
            Span::styled(
                format!("{} ", Tone::Error.symbol()),
                Style::default().fg(Tone::Error.color()),
            ),
            ui::muted(format!("DNS 读取失败：{error}")),
        ])),
        None => {
            let nameservers = if app.snapshot.dns.nameservers.is_empty() {
                "—".to_owned()
            } else {
                app.snapshot.dns.nameservers.join(" · ")
            };
            lines.push(Line::from(vec![
                ui::muted("DNS  "),
                Span::styled(nameservers, body_style_for(true)),
            ]));
            // systemd's stub resolver lists the root domain as "."; that is
            // not useful information on screen (the JSON keeps the raw list).
            let search: Vec<&str> = app
                .snapshot
                .dns
                .search
                .iter()
                .map(String::as_str)
                .filter(|domain| *domain != ".")
                .collect();
            if !search.is_empty() {
                lines.push(Line::from(vec![
                    ui::muted("搜索域  "),
                    Span::styled(search.join(" · "), body_style_for(true)),
                ]));
            }
        }
    }
    for warning in app.snapshot.warnings.iter().take(2) {
        lines.push(Line::from(vec![
            Span::styled(
                format!("{} ", Tone::Warning.symbol()),
                Style::default().fg(Tone::Warning.color()),
            ),
            ui::muted(warning.clone()),
        ]));
    }
    lines
}

fn latency_spans(app: &App) -> Vec<Span<'static>> {
    match &app.latency {
        Latency::Idle => vec![ui::muted("  ·  按 p 探测延迟")],
        Latency::Probing => vec![ui::muted("  ·  探测中…")],
        Latency::Done { millis } => vec![
            ui::muted("  ·  延迟 "),
            Span::styled(
                format!("{millis} ms"),
                Style::default().fg(dim(delay_color(Some(*millis)))),
            ),
        ],
        Latency::Failed { message } => vec![
            Span::styled(
                format!("  {} ", Tone::Error.symbol()),
                Style::default().fg(Tone::Error.color()),
            ),
            ui::muted(message.clone()),
        ],
    }
}

fn draw_ports_table(app: &App, frame: &mut Frame, area: Rect, report: &PortsReport) {
    let headers = [
        ("协议", Alignment::Left),
        ("端口", Alignment::Right),
        ("地址", Alignment::Left),
        ("进程", Alignment::Left),
    ];
    let widths = [
        Constraint::Length(5),
        Constraint::Length(7),
        Constraint::Fill(3),
        Constraint::Fill(2),
    ];
    let rows: Vec<Vec<Line<'static>>> = report
        .listeners
        .iter()
        .map(|listener| {
            vec![
                Line::raw(listener.protocol.clone()),
                widgets::numeric(listener.port.to_string()),
                Line::raw(listener.address.clone()),
                Line::raw(if listener.process.is_empty() {
                    "—".to_owned()
                } else {
                    listener.process.clone()
                }),
            ]
        })
        .collect();
    let selected = (!rows.is_empty()).then(|| app.selected.min(rows.len() - 1));
    let tcp = report
        .listeners
        .iter()
        .filter(|listener| listener.protocol == "TCP")
        .count();
    let udp = report
        .listeners
        .iter()
        .filter(|listener| listener.protocol == "UDP")
        .count();
    DataTable::new("监听端口", &headers, &widths, rows)
        .count(Some(ui::muted(format!(
            "{} 项 · TCP {tcp} · UDP {udp}",
            report.total
        ))))
        .focused(true)
        .outline(false)
        .selected(selected)
        .draw(frame, area);
}

/// Body of the listening-port detail overlay.
pub(crate) fn port_detail_body(listener: &PortEntry) -> String {
    let pid = listener
        .pid
        .map_or_else(|| "—".to_owned(), |pid| pid.to_string());
    let docker = listener.docker.as_deref().unwrap_or("—");
    let command = if listener.command.is_empty() {
        "—"
    } else {
        listener.command.as_str()
    };
    format!(
        "{} {}:{}\nPID     {}\n进程    {}\n用户    {}\nDocker  {}\n命令    {}",
        listener.protocol,
        listener.address,
        listener.port,
        pid,
        listener.process,
        listener.user,
        docker,
        command
    )
}
