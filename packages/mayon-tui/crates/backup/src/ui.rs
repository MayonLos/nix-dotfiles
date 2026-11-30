//! Drawing for `mayon-backup` with the shared `mayon-ui` One Dark system.
//!
//! The page is a single frameless section: the shell header carries the
//! repository state, the body has summary lines above the snapshot table, and
//! overlays are only used for help and one-snapshot details. Nothing paints a
//! background. When the repository cannot be queried the body explains why in
//! Chinese, shows the exact command that was run and, for a missing config, the
//! full example the user can copy.

use crate::{
    app::App,
    config::CONFIG_EXAMPLE,
    report::{self, Overview, Status},
};
use mayon_ui::{
    self as ui, modal,
    shell::{self, Shell},
    style::{self, Tone},
    text,
    theme::*,
    widgets::{self, empty_state, DataTable},
};
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

const TITLE: &str = "Backup";

const HINT_DATA: &str = "j/k 选择  Enter 详情  r 刷新  ? 帮助  q 退出";
const HINT_EMPTY: &str = "r 重新检测  ? 帮助  q 退出";
const HINT_LOADING: &str = "? 帮助  q 退出";

const HELP: &str = "\
mayon-backup 是 restic 备份的只读概览。它读取一个归用户所有、程序只读且不会
创建的配置文件，执行 restic snapshots --json 与 restic stats --json（附加
--no-lock --no-cache，避免写仓库锁或本地缓存），展示快照数量、最新/最旧快照、
数据量、超过阈值的告警和仓库所在文件系统的剩余空间。

绝不执行 backup、restore、forget、prune、check 等写操作，也不写配置、缓存、
历史或状态。restic 缺失或仓库不可达时显示具体命令与错误摘要，r 重新检测。

配置文件：${XDG_CONFIG_HOME:-~/.config}/mayon-backup/config.toml
  repo = \"/mnt/backup/restic\"        # 必填：本地路径或 sftp:/rest:/s3: URL
  password_file = \"...\"              # 可选：restic --password-file
  host = \"nixos-btw\"                 # 可选：只统计该主机名的快照
  newest_max_age_hours = 48          # 可选：最新快照超过该小时数告警

mayon-backup --json              输出稳定 JSON（不退化为 TUI）
mayon-backup --restic PATH       指定 restic 可执行文件
mayon-backup --config PATH       指定配置文件

  j/k ↑/↓      移动选中快照
  PgUp/PgDn    翻页        Home/End 或 g/G 首尾
  Enter        快照详情（j/k 滚动，Esc 关闭）
  r            重新读取配置并查询
  ? / q / Esc  帮助 / 退出 / 关闭浮层后退出
";

const SNAPSHOT_HEADERS: [(&str, Alignment); 4] = [
    ("时间", Alignment::Left),
    ("主机", Alignment::Left),
    ("标签", Alignment::Left),
    ("距今", Alignment::Right),
];
const SNAPSHOT_WIDTHS: [Constraint; 4] = [
    Constraint::Length(17),
    Constraint::Length(16),
    Constraint::Fill(1),
    Constraint::Length(8),
];

/// Render one full frame. Mutates only overlay scroll geometry.
pub fn draw(frame: &mut Frame, app: &mut App) {
    let hint = if app.loading && app.overview.is_none() {
        HINT_LOADING
    } else {
        match app.overview.as_ref().map(|overview| overview.status) {
            Some(Status::Ok) => HINT_DATA,
            _ => HINT_EMPTY,
        }
    };
    let chrome = Shell::new(TITLE)
        .context(header_context(app))
        .hint(hint)
        .notice(
            app.notice
                .visible()
                .map(|(text, tone)| (tone, text.to_owned())),
        );
    let layout = shell::shell(frame, frame.area(), &chrome);
    if layout.too_small {
        return;
    }
    let overview = app.overview.clone();
    let loading = app.loading;
    let selected = app.selected;
    match &overview {
        None => draw_loading(frame, layout.body, app),
        Some(overview) if overview.status == Status::Ok => {
            draw_repository(frame, layout.body, overview, selected, loading);
        }
        Some(overview) => draw_guidance(frame, layout.body, overview, app),
    }
    if let Some(detail) = app.detail.clone() {
        let maximum = modal::scroll_dialog(
            frame,
            &detail.title,
            &detail.body,
            Tone::Action,
            app.detail_scroll,
            "j/k 滚动  Enter / Esc 关闭",
        );
        app.detail_scroll = app.detail_scroll.min(maximum);
    }
    if app.help {
        modal::help(frame, HELP);
    }
}

fn header_context(app: &App) -> Vec<Span<'static>> {
    if app.loading {
        return vec![
            Span::styled("◌", Style::default().fg(MUTED)),
            Span::styled(" 读取中", Style::default().fg(MUTED)),
        ];
    }
    let Some(overview) = &app.overview else {
        return Vec::new();
    };
    let now = report::now_epoch();
    match overview.status {
        Status::Ok => {
            let repository = overview.repository.as_ref();
            let count = repository.map_or(0, |repository| repository.snapshot_count);
            let mut spans = vec![
                Span::styled("●", Style::default().fg(GREEN)),
                Span::styled(format!(" {count} 个快照"), Style::default().fg(FG)),
            ];
            let stale = repository.is_some_and(|repository| {
                report::freshness_warning(repository, overview.config.newest_max_age_hours, now)
                    .is_some()
            });
            if stale {
                spans.push(Span::styled(" !", Style::default().fg(YELLOW)));
                spans.push(Span::styled(" 快照过期", Style::default().fg(dim(YELLOW))));
            } else if let Some(age) = repository
                .and_then(|repository| repository.newest.as_ref())
                .and_then(|newest| report::live_age(newest.epoch, now))
            {
                spans.push(Span::styled(
                    format!(" · 最新 {}", report::age_label(Some(age))),
                    Style::default().fg(MUTED),
                ));
            }
            spans
        }
        status => vec![
            Span::styled("×", Style::default().fg(RED)),
            Span::styled(format!(" {}", status.label()), Style::default().fg(FG)),
        ],
    }
}

fn draw_loading(frame: &mut Frame, area: Rect, app: &App) {
    let detail = if app.loaded.is_configured() {
        format!(
            "仓库 {}（只读查询）",
            text::clip(&app.loaded.config.repo, 80)
        )
    } else {
        let path = app.loaded.path().map_or_else(
            || "（未找到配置文件）".to_owned(),
            |path| path.display().to_string(),
        );
        format!("配置文件 {path}")
    };
    empty_state(
        frame,
        area,
        "◌",
        "正在查询 restic（只读）…",
        &detail,
        Tone::Info,
    );
}

fn draw_repository(
    frame: &mut Frame,
    area: Rect,
    overview: &Overview,
    selected: usize,
    loading: bool,
) {
    let now = report::now_epoch();
    let table_area = draw_summary(frame, area, summary_lines(overview, now));
    if overview.snapshots.is_empty() {
        empty_state(
            frame,
            table_area,
            Tone::Info.symbol(),
            "仓库里还没有快照",
            "运行 restic backup 创建快照；本工具只读，不会执行备份",
            Tone::Info,
        );
        return;
    }
    let rows = overview
        .snapshots
        .iter()
        .map(|snapshot| {
            vec![
                Line::raw(snapshot.time_label()),
                Line::raw(snapshot.host_label()),
                Line::styled(snapshot.tags_label(), Style::default().fg(MUTED)),
                widgets::numeric(report::age_label(report::live_age(snapshot.epoch, now))),
            ]
        })
        .collect::<Vec<_>>();
    let count = if loading {
        format!("{} 个 · 刷新中", overview.snapshots.len())
    } else {
        format!("{} 个", overview.snapshots.len())
    };
    DataTable::new("快照", &SNAPSHOT_HEADERS, &SNAPSHOT_WIDTHS, rows)
        .count(Some(ui::muted(count)))
        .selected(Some(selected))
        .focused(true)
        .outline(false)
        .draw(frame, table_area);
}

fn summary_lines(overview: &Overview, now: i64) -> Vec<Line<'static>> {
    let config = &overview.config;
    let host = config.host.as_deref().unwrap_or("全部主机");
    let repo = config.repo.as_deref().unwrap_or("—");
    let mut lines = vec![Line::from(vec![
        label("仓库 "),
        Span::styled(text::clip(repo, 72), Style::default().fg(FG)),
        label(" · 主机 "),
        Span::raw(host.to_owned()),
        label(" · 阈值 "),
        Span::raw(format!("{} 小时", config.newest_max_age_hours)),
    ])];
    let Some(repository) = overview.repository.as_ref() else {
        return lines;
    };
    let newest = repository.newest.as_ref().map_or_else(
        || "—".to_owned(),
        |newest| {
            format!(
                "{}（{} · {}）",
                report::age_label(report::live_age(newest.epoch, now)),
                newest.host_label(),
                newest.tags_label()
            )
        },
    );
    let oldest = repository.oldest.as_ref().map_or_else(
        || "—".to_owned(),
        |oldest| report::age_label(report::live_age(oldest.epoch, now)),
    );
    let mut counts = vec![
        label("快照 "),
        Span::raw(repository.snapshot_count.to_string()),
        Span::raw(format!(" 个 · 最新 {newest} · 最旧 {oldest}")),
    ];
    if let Some(host_count) = repository.host_snapshot_count {
        counts.push(label("（本机 "));
        counts.push(Span::raw(host_count.to_string()));
        counts.push(Span::raw(" 个）"));
    }
    lines.push(Line::from(counts));
    lines.push(Line::from(vec![
        label("数据 "),
        Span::raw(report::size_label(repository.total_bytes)),
        label(" · 文件 "),
        Span::raw(
            repository
                .total_file_count
                .map_or_else(|| "—".to_owned(), |count| count.to_string()),
        ),
    ]));
    lines.push(free_space_line(overview, repository));
    if let Some(warning) = report::freshness_warning(repository, config.newest_max_age_hours, now) {
        lines.push(style::message(warning, Tone::Warning));
    }
    for warning in &overview.warnings {
        lines.push(style::message(warning.clone(), Tone::Warning));
    }
    lines
}

fn free_space_line(overview: &Overview, repository: &report::Repository) -> Line<'static> {
    match &repository.free_space {
        Some(free_space) => Line::from(vec![
            label("剩余空间 "),
            Span::raw(bytes(free_space.available_bytes)),
            label("（"),
            Span::raw(free_space.mount.clone()),
            label("）"),
        ]),
        None => {
            let remote = overview
                .config
                .repo
                .as_deref()
                .is_some_and(|repo| crate::restic::local_repo_path(repo).is_none());
            let detail = if remote {
                "—（远程仓库不适用）"
            } else if overview
                .warnings
                .iter()
                .any(|warning| warning.contains("剩余空间"))
            {
                "—（读取失败，见下方警告）"
            } else {
                "—"
            };
            Line::from(vec![label("剩余空间 "), Span::raw(detail.to_owned())])
        }
    }
}

fn draw_guidance(frame: &mut Frame, area: Rect, overview: &Overview, app: &App) {
    let inner = Rect::new(
        area.x.saturating_add(2),
        area.y,
        area.width.saturating_sub(4),
        area.height,
    );
    let (symbol, title, hint, tone) = match overview.status {
        Status::Unconfigured => (
            Tone::Info.symbol(),
            "备份尚未配置",
            "创建下面的配置文件后按 r 重新检测；程序只读，不会创建它",
            Tone::Info,
        ),
        Status::ResticMissing => (
            Tone::Error.symbol(),
            "未找到 restic",
            "安装 restic 后按 r 重新检测；也可用 --restic PATH 指定",
            Tone::Error,
        ),
        Status::RepoUnreachable => (
            Tone::Error.symbol(),
            "无法访问 restic 仓库",
            "检查 repo 与密码配置，或手动运行下面的命令",
            Tone::Error,
        ),
        Status::QueryFailed | Status::Ok => (
            Tone::Error.symbol(),
            "restic 查询失败",
            "查看下面的错误摘要，按 r 重试",
            Tone::Error,
        ),
    };
    let rows = Layout::vertical([Constraint::Length(4), Constraint::Min(0)]).split(inner);
    empty_state(frame, rows[0], symbol, title, hint, tone);
    frame.render_widget(
        Paragraph::new(guidance_lines(overview, app)).wrap(Wrap { trim: false }),
        rows[1],
    );
}

fn guidance_lines(overview: &Overview, app: &App) -> Vec<Line<'static>> {
    let mut lines = vec![Line::raw("")];
    match overview.config.path.as_deref() {
        Some(path) => lines.push(Line::from(vec![
            label("配置文件  "),
            Span::styled(path.to_owned(), Style::default().fg(FG)),
            ui::muted("（用户所有，程序只读；不存在时不会创建）"),
        ])),
        None => lines.push(Line::from(vec![
            label("配置文件  "),
            Span::styled(
                "无法定位（HOME 与 XDG_CONFIG_HOME 均未设置）",
                Style::default().fg(FG),
            ),
        ])),
    }
    if let Some(error) = &overview.config.error {
        lines.push(style::message(format!("配置错误：{error}"), Tone::Error));
    }
    if let Some(error) = &overview.error {
        lines.push(Line::raw(""));
        lines.push(Line::from(vec![
            label("执行的命令  "),
            Span::styled(text::clip(&error.command, 100), Style::default().fg(FG)),
        ]));
        lines.push(Line::from(vec![
            label("错误摘要    "),
            Span::styled(
                text::clip(&error.summary, 100),
                Style::default().fg(dim(RED)),
            ),
        ]));
        lines.push(Line::from(vec![
            label("建议        "),
            Span::styled(error.suggestion.clone(), Style::default().fg(FG)),
        ]));
        if app.loaded.is_configured() {
            lines.push(Line::from(vec![
                label("repo        "),
                Span::styled(app.loaded.config.repo.clone(), Style::default().fg(FG)),
            ]));
        }
    }
    for warning in &overview.warnings {
        lines.push(style::message(warning.clone(), Tone::Warning));
    }
    if overview.status == Status::Unconfigured {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            "配置示例（写入上方路径后按 r）：",
            Style::default().fg(BRIGHTFG),
        ));
        for line in CONFIG_EXAMPLE.lines() {
            let style = if line.trim_start().starts_with('#') {
                Style::default().fg(MUTED)
            } else {
                Style::default().fg(FG)
            };
            lines.push(Line::styled(line.to_owned(), style));
        }
    } else {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            "只读边界：只执行 restic snapshots / stats 与 df，绝不执行 backup / restore / forget / prune / check，也不写配置或缓存。",
            Style::default().fg(MUTED),
        ));
    }
    lines
}

fn label(text: &str) -> Span<'static> {
    Span::styled(text.to_owned(), Style::default().fg(MUTED))
}

/// Two-ish summary lines above the table. The table keeps at least five rows; on
/// very short terminals the summary is dropped instead of squeezing the list.
fn draw_summary(frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>) -> Rect {
    let wanted = u16::try_from(lines.len()).unwrap_or(u16::MAX);
    let height = wanted.min(area.height.saturating_sub(5));
    if height == 0 {
        return area;
    }
    frame.render_widget(
        Paragraph::new(lines.into_iter().take(height as usize).collect::<Vec<_>>()),
        Rect::new(
            area.x.saturating_add(2),
            area.y,
            area.width.saturating_sub(4),
            height,
        ),
    );
    Rect::new(area.x, area.y + height, area.width, area.height - height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::App,
        config::{Config, ConfigState, LoadedConfig},
        report,
        test_support::{output_failed, output_ok, snapshots_json, FixtureRunner, DF_OUTPUT},
    };
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{backend::TestBackend, buffer::Buffer, style::Color, Terminal};
    use std::path::PathBuf;

    fn loaded(repo: &str, host: Option<&str>) -> LoadedConfig {
        LoadedConfig {
            config: Config {
                repo: repo.to_owned(),
                password_file: None,
                host: host.map(str::to_owned),
                newest_max_age_hours: 48,
            },
            state: ConfigState::Loaded(PathBuf::from(
                "/home/mayon/.config/mayon-backup/config.toml",
            )),
        }
    }

    fn fixture_runner(snapshots: String) -> FixtureRunner {
        FixtureRunner::ok(
            snapshots,
            r#"{"total_size":5368709120,"total_file_count":123456}"#.to_owned(),
            DF_OUTPUT.to_owned(),
        )
    }

    fn app_with(entries: &[(i64, &str, &[&str])], host: Option<&str>) -> App {
        let now = report::now_epoch();
        let loaded = loaded("/mnt/backup/restic", host);
        let runner = fixture_runner(snapshots_json(entries));
        let overview = report::collect(&loaded, "restic", &runner, now);
        App::with_overview(loaded, "restic", overview)
    }

    fn screen(app: &mut App, width: u16, height: u16) -> String {
        let buffer = buffer_of(app, width, height);
        screen_text(&buffer)
    }

    fn buffer_of(app: &mut App, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn screen_text(buffer: &Buffer) -> String {
        let mut text = String::new();
        for y in buffer.area.y..buffer.area.bottom() {
            let mut x = buffer.area.x;
            while x < buffer.area.right() {
                let symbol = buffer[(x, y)].symbol();
                text.push_str(symbol);
                let cells = text::width(symbol).max(1) as u16;
                x = x.saturating_add(cells);
            }
            text.push('\n');
        }
        text
    }

    fn key(app: &mut App, code: KeyCode) {
        app.key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    #[test]
    fn a_healthy_repository_shows_counts_ages_data_and_free_space() {
        let now = report::now_epoch();
        let mut app = app_with(
            &[
                (now - 7_200, "nixos-btw", &["home", "daily"]),
                (now - 172_800, "nixos-btw", &["home"]),
            ],
            None,
        );
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("Backup"), "{text}");
        assert!(text.contains("2 个快照"), "{text}");
        assert!(text.contains("/mnt/backup/restic"), "{text}");
        assert!(text.contains("快照 2 个"), "{text}");
        assert!(text.contains("最新 2 小时前"), "{text}");
        assert!(text.contains("最旧 2 天前"), "{text}");
        assert!(text.contains("5.0 GiB"), "{text}");
        assert!(text.contains("123456"), "{text}");
        assert!(text.contains("剩余空间"), "{text}");
        assert!(text.contains("nixos-btw"), "{text}");
        assert!(text.contains("home, daily"), "{text}");
        assert!(text.contains("j/k 选择"), "{text}");
        assert!(!text.contains("超过阈值"), "{text}");
    }

    #[test]
    fn a_stale_repository_shows_the_threshold_warning_in_the_header_and_body() {
        let now = report::now_epoch();
        let mut app = app_with(&[(now - 72 * 3600, "nixos-btw", &["home"])], None);
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("超过阈值 48 小时"), "{text}");
        assert!(text.contains("快照过期"), "{text}");
        assert!(text.contains("!"), "{text}");
    }

    #[test]
    fn an_unconfigured_repository_shows_the_example_and_read_only_hint() {
        let temp = crate::test_support::TempDir::new("ui-unconfigured");
        let path = temp.child("mayon-backup/config.toml");
        let loaded = LoadedConfig::load_from_parts(Some(path), None);
        let runner = FixtureRunner::with_snapshots(Ok(output_ok("[]")));
        let overview = report::collect(&loaded, "restic", &runner, report::now_epoch());
        let mut app = App::with_overview(loaded, "restic", overview);
        let text = screen(&mut app, 120, 34);
        assert!(text.contains("备份尚未配置"), "{text}");
        assert!(text.contains("不会创建"), "{text}");
        assert!(text.contains("配置示例"), "{text}");
        assert!(text.contains("repo ="), "{text}");
        assert!(text.contains("newest_max_age_hours = 48"), "{text}");
        assert!(text.contains("r 重新检测"), "{text}");
    }

    #[test]
    fn a_missing_restic_shows_the_install_hint_and_exact_command() {
        let loaded = loaded("/mnt/backup/restic", None);
        let runner = FixtureRunner::with_snapshots(Err(crate::runner::RunError::NotFound));
        let overview = report::collect(&loaded, "restic", &runner, report::now_epoch());
        let mut app = App::with_overview(loaded, "restic", overview);
        let text = screen(&mut app, 120, 34);
        assert!(text.contains("未找到 restic"), "{text}");
        assert!(text.contains("执行的命令"), "{text}");
        assert!(text.contains("restic --repo /mnt/backup/restic"), "{text}");
        assert!(text.contains("snapshots --json"), "{text}");
        assert!(text.contains("nix"), "{text}");
        assert!(text.contains("--restic PATH"), "{text}");
        assert!(text.contains("绝不执行 backup"), "{text}");
    }

    #[test]
    fn an_unreachable_repository_shows_the_error_summary_and_command() {
        let loaded = loaded("/mnt/backup/restic", None);
        let runner = FixtureRunner::with_snapshots(Ok(output_failed(
            1,
            "Fatal: unable to open config file: no such file or directory",
        )));
        let overview = report::collect(&loaded, "restic", &runner, report::now_epoch());
        let mut app = App::with_overview(loaded, "restic", overview);
        let text = screen(&mut app, 140, 34);
        assert!(text.contains("无法访问 restic 仓库"), "{text}");
        assert!(text.contains("unable to open config file"), "{text}");
        assert!(text.contains("错误摘要"), "{text}");
        assert!(text.contains("--no-lock"), "{text}");
    }

    #[test]
    fn a_reachable_but_empty_repository_says_so() {
        let mut app = app_with(&[], None);
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("仓库里还没有快照"), "{text}");
        assert!(text.contains("不会执行备份"), "{text}");
    }

    #[test]
    fn a_remote_repository_explains_why_there_is_no_free_space() {
        let loaded = loaded("sftp:backup@nas:/srv/restic", None);
        let runner = fixture_runner(snapshots_json(&[(
            report::now_epoch() - 600,
            "nixos-btw",
            &["home"],
        )]));
        let overview = report::collect(&loaded, "restic", &runner, report::now_epoch());
        let mut app = App::with_overview(loaded, "restic", overview);
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("远程仓库不适用"), "{text}");
    }

    #[test]
    fn a_host_filter_is_visible_in_the_summary() {
        let now = report::now_epoch();
        let mut app = app_with(
            &[
                (now - 600, "other-host", &["home"]),
                (now - 200_000, "nixos-btw", &["home"]),
            ],
            Some("nixos-btw"),
        );
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("主机 nixos-btw"), "{text}");
        assert!(text.contains("本机 1 个"), "{text}");
    }

    #[test]
    fn enter_opens_and_escape_closes_the_detail_overlay() {
        let now = report::now_epoch();
        let mut app = app_with(&[(now - 7_200, "nixos-btw", &["home", "daily"])], None);
        key(&mut app, KeyCode::Enter);
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("快照"), "{text}");
        assert!(text.contains("完整 ID"), "{text}");
        assert!(text.contains("主机      nixos-btw"), "{text}");
        key(&mut app, KeyCode::Esc);
        let text = screen(&mut app, 120, 30);
        assert!(!text.contains("完整 ID"), "{text}");
    }

    #[test]
    fn help_overlay_documents_the_read_only_boundary_and_config() {
        let mut app = app_with(&[(report::now_epoch(), "nixos-btw", &["home"])], None);
        key(&mut app, KeyCode::Char('?'));
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("帮助"), "{text}");
        assert!(text.contains("只读"), "{text}");
        assert!(text.contains("newest_max_age_hours"), "{text}");
        assert!(text.contains("绝不执行"), "{text}");
    }

    #[test]
    fn the_loading_state_is_shown_before_the_first_result() {
        let loaded = loaded("/mnt/backup/restic", None);
        let mut app = App::new(loaded, "restic");
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("正在查询 restic"), "{text}");
        assert!(text.contains("/mnt/backup/restic"), "{text}");
    }

    #[test]
    fn no_cell_paints_a_background_in_any_state() {
        let now = report::now_epoch();
        let mut states = vec![
            app_with(&[(now - 7_200, "nixos-btw", &["home"])], None),
            app_with(&[(now - 72 * 3600, "nixos-btw", &["home"])], None),
            app_with(&[], None),
        ];
        let missing = {
            let temp = crate::test_support::TempDir::new("ui-canvas");
            let loaded = LoadedConfig::load_from_parts(Some(temp.child("config.toml")), None);
            let runner = FixtureRunner::with_snapshots(Ok(output_ok("[]")));
            let overview = report::collect(&loaded, "restic", &runner, now);
            App::with_overview(loaded, "restic", overview)
        };
        states.push(missing);
        for app in &mut states {
            let buffer = buffer_of(app, 120, 30);
            for cell in &buffer.content {
                assert_eq!(cell.bg, Color::Reset);
            }
        }
    }

    #[test]
    fn tiny_terminal_draws_the_shared_minimum_size_hint() {
        let mut app = app_with(&[(report::now_epoch(), "nixos-btw", &["home"])], None);
        let text = screen(&mut app, 60, 10);
        assert!(text.contains("终端窗口太小"), "{text}");
    }

    #[test]
    fn failed_reports_still_draw_their_config_path() {
        let loaded = loaded("/mnt/backup/restic", None);
        let runner = FixtureRunner::with_snapshots(Err(crate::runner::RunError::NotFound));
        let overview = report::collect(&loaded, "restic", &runner, report::now_epoch());
        let mut app = App::with_overview(loaded, "restic", overview);
        let text = screen(&mut app, 140, 34);
        assert!(
            text.contains("/home/mayon/.config/mayon-backup/config.toml"),
            "{text}"
        );
    }
}
