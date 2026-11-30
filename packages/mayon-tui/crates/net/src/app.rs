//! Event-driven TUI for the read-only network diagnostics.
//!
//! The first frame only needs the cheap file snapshot; the listening-port scan
//! runs as one background job through a channel and the latency probe starts
//! only when the user presses `p`. Drawing happens only when state changed,
//! background work is aborted on focus loss, and completion is awaited with
//! `tokio::select!` — there is no fixed frame-rate loop and nothing touches the
//! network at startup.

use std::{collections::VecDeque, io, sync::Arc};

use crossterm::event::{
    Event, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use futures_util::StreamExt;
use mayon_ui::{
    self as ui, modal,
    shell::{self, Shell, Tab},
    style::Tone,
    theme::*,
};
use ratatui::{layout::Rect, style::Style, text::Span, Frame};
use tokio::{sync::mpsc, task::JoinHandle};

use crate::{
    cli::Options,
    model::PortsReport,
    probe,
    runner::{Runner, SystemRunner},
};

const HINT: &str = "1/2 Tab 切页  j/k 选择  Enter 详情  p 探测网关  r 刷新  ? 帮助  q 退出";

const HELP: &str = "\
mayon-net 是只读的本机网络诊断：只读取 /proc、/sys、/etc/resolv.conf 和
`mayon-tools ports --json`，不写配置、不需要 root，启动时不联系网络。

  1 / 2 / Tab      概览、监听端口页
  j/k ↑/↓          在端口表移动
  PgUp/PgDn        快速移动
  Enter            打开选中监听详情
  p                探测一次默认网关延迟（有界 ping -c 1 -W 2）
  r                重新读取链路、路由、DNS 与监听端口
  ?                本帮助
  q / Esc          退出（浮层打开时先关闭浮层）

只有按 p 才会执行一次 ping（IPv4 为 `ping -c 1 -W 2`，5 秒上限）；
--json 模式不发送任何数据包。
Wi‑Fi 信号来自 /proc/net/wireless；SSID 需要可选的 iw，缺失时显示 —，
并在 JSON 的 wifi.error 里说明原因。";

static TABS: [Tab<'static>; 2] = [Tab::numbered(1, "概览"), Tab::numbered(2, "端口")];

/// Which page of the shell is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Overview,
    Ports,
}

impl Page {
    const ALL: [Self; 2] = [Self::Overview, Self::Ports];

    fn index(self) -> usize {
        match self {
            Self::Overview => 0,
            Self::Ports => 1,
        }
    }
}

/// State of the one-shot gateway latency probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Latency {
    Idle,
    Probing,
    Done { millis: u64 },
    Failed { message: String },
}

/// A background probe completion. Carries the epoch so a result started before
/// a refresh/focus change can never overwrite fresher state.
enum WorkerMessage {
    Ports {
        epoch: u64,
        report: PortsReport,
    },
    Latency {
        epoch: u64,
        result: Result<u64, String>,
    },
}

/// Open detail overlay body (listening port).
pub(crate) struct Detail {
    pub(crate) body: String,
}

/// TUI state. Public only so `main` can own it; all behavior stays in this crate.
pub struct App {
    options: Options,
    runner: Arc<dyn Runner>,
    pub(crate) snapshot: crate::model::Snapshot,
    pub(crate) ports: Option<PortsReport>,
    pub(crate) latency: Latency,
    pub(crate) page: Page,
    pub(crate) selected: usize,
    detail: Option<Detail>,
    detail_scroll: u16,
    help: bool,
    quit: bool,
    dirty: bool,
    active: bool,
    ports_loading: bool,
    tab_areas: Vec<Rect>,
    received: VecDeque<WorkerMessage>,
    sender: mpsc::UnboundedSender<WorkerMessage>,
    receiver: mpsc::UnboundedReceiver<WorkerMessage>,
    ports_job: Option<JoinHandle<()>>,
    latency_job: Option<JoinHandle<()>>,
    epoch: u64,
}

impl App {
    pub fn new(options: Options) -> Self {
        Self::with_runner(options, Arc::new(SystemRunner))
    }

    /// Test/embedding constructor: every command goes through `runner`.
    pub fn with_runner(options: Options, runner: Arc<dyn Runner>) -> Self {
        let snapshot = probe::collect(&options.paths, runner.as_ref());
        let (sender, receiver) = mpsc::unbounded_channel();
        Self {
            options,
            runner,
            snapshot,
            ports: None,
            latency: Latency::Idle,
            page: Page::Overview,
            selected: 0,
            detail: None,
            detail_scroll: 0,
            help: false,
            quit: false,
            dirty: true,
            active: false,
            ports_loading: false,
            tab_areas: Vec::new(),
            received: VecDeque::new(),
            sender,
            receiver,
            ports_job: None,
            latency_job: None,
            epoch: 0,
        }
    }

    /// Start (or resume) background work and request the next frame.
    pub fn start(&mut self) {
        self.active = true;
        self.dirty = true;
        self.request_ports();
    }

    /// Focus lost: stop background work and drop results that can no longer be
    /// shown. Nothing is drawn until the window gets focus back.
    pub fn suspend(&mut self) {
        self.active = false;
        self.epoch = self.epoch.wrapping_add(1);
        if let Some(job) = self.ports_job.take() {
            job.abort();
        }
        if let Some(job) = self.latency_job.take() {
            job.abort();
        }
        self.ports_loading = false;
        self.received.clear();
        while self.receiver.try_recv().is_ok() {}
        if self.latency == Latency::Probing {
            self.latency = Latency::Idle;
        }
    }

    /// Apply completed background results; called once per event-loop turn.
    pub fn tick(&mut self) {
        while let Some(message) = self.received.pop_front() {
            match message {
                WorkerMessage::Ports { epoch, report } => {
                    if epoch != self.epoch {
                        continue;
                    }
                    self.ports = Some(report);
                    self.ports_loading = false;
                    self.clamp_selection();
                    self.dirty = true;
                }
                WorkerMessage::Latency { epoch, result } => {
                    if epoch != self.epoch {
                        continue;
                    }
                    self.latency = match result {
                        Ok(millis) => Latency::Done { millis },
                        Err(message) => Latency::Failed { message },
                    };
                    self.dirty = true;
                }
            }
        }
    }

    /// Await the next background completion; the result is applied by `tick`.
    /// Never draw from a worker.
    pub async fn wait_worker(&mut self) {
        if let Some(message) = self.receiver.recv().await {
            self.received.push_back(message);
        }
    }

    pub fn key(&mut self, key: KeyEvent) {
        if self.help {
            if matches!(
                key.code,
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter
            ) {
                self.help = false;
                self.dirty = true;
            }
            return;
        }
        if self.detail.is_some() {
            match key.code {
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => self.close_detail(),
                KeyCode::Char('j') | KeyCode::Down => self.scroll_detail(1),
                KeyCode::Char('k') | KeyCode::Up => self.scroll_detail(-1),
                KeyCode::PageDown => self.scroll_detail(8),
                KeyCode::PageUp => self.scroll_detail(-8),
                _ => {}
            }
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('?') => {
                self.help = true;
                self.dirty = true;
            }
            KeyCode::Tab => self.set_page(next_page(self.page, 1)),
            KeyCode::BackTab => self.set_page(next_page(self.page, -1)),
            KeyCode::Char('1') => self.set_page(Page::Overview),
            KeyCode::Char('2') => self.set_page(Page::Ports),
            KeyCode::Char('j') | KeyCode::Down => self.move_selection(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_selection(-1),
            KeyCode::PageDown => self.move_selection(8),
            KeyCode::PageUp => self.move_selection(-8),
            KeyCode::Home => self.select(0),
            KeyCode::End => self.select(usize::MAX),
            KeyCode::Char('r') => self.refresh(),
            KeyCode::Char('p') => self.probe_latency(),
            KeyCode::Enter => self.open_detail(),
            _ => {}
        }
    }

    pub fn mouse(&mut self, mouse: MouseEvent) {
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let Some(index) = self
                    .tab_areas
                    .iter()
                    .position(|area| area.contains((mouse.column, mouse.row).into()))
                else {
                    return;
                };
                if let Some(page) = Page::ALL.get(index) {
                    self.set_page(*page);
                }
            }
            MouseEventKind::ScrollUp => self.move_selection(-3),
            MouseEventKind::ScrollDown => self.move_selection(3),
            _ => {}
        }
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        let chrome = Shell::new("网络")
            .tabs(&TABS, self.page.index())
            .context(self.header_context())
            .hint(HINT);
        let layout = shell::shell(frame, frame.area(), &chrome);
        self.tab_areas = layout.tab_areas.clone();
        if layout.too_small {
            return;
        }
        match self.page {
            Page::Overview => self.draw_overview(frame, layout.body),
            Page::Ports => self.draw_ports(frame, layout.body),
        }
        if let Some(detail) = &self.detail {
            let maximum = modal::scroll_dialog(
                frame,
                "监听详情",
                &detail.body,
                Tone::Action,
                self.detail_scroll,
                "j/k 滚动  Enter / Esc 关闭",
            );
            self.detail_scroll = self.detail_scroll.min(maximum);
        }
        if self.help {
            modal::help(frame, HELP);
        }
    }

    fn header_context(&self) -> Vec<Span<'static>> {
        let mut spans = Vec::new();
        if let Some(hostname) = &self.snapshot.hostname {
            spans.push(Span::styled(
                hostname.clone(),
                Style::default().fg(BRIGHTFG),
            ));
        }
        let up = self
            .snapshot
            .interfaces
            .iter()
            .filter(|interface| interface.up)
            .count();
        spans.push(ui::muted(format!(" · {up} 链路在线")));
        if let Some(clock) = clock_label(self.snapshot.captured_at) {
            spans.push(ui::muted(format!(" · 更新 {clock}")));
        }
        spans
    }

    // ---- state transitions -------------------------------------------------

    fn set_page(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        self.page = page;
        self.detail = None;
        self.detail_scroll = 0;
        self.dirty = true;
    }

    fn clamp_selection(&mut self) {
        let rows = self
            .ports
            .as_ref()
            .map_or(0, |report| report.listeners.len());
        self.selected = self.selected.min(rows.saturating_sub(1));
    }

    fn move_selection(&mut self, delta: i32) {
        if self.page != Page::Ports {
            return;
        }
        let rows = self
            .ports
            .as_ref()
            .map_or(0, |report| report.listeners.len());
        if rows == 0 {
            return;
        }
        let current = i64::try_from(self.selected).unwrap_or(0);
        let next = (current + i64::from(delta)).clamp(0, rows as i64 - 1);
        self.selected = usize::try_from(next).unwrap_or(0);
        self.dirty = true;
    }

    fn select(&mut self, index: usize) {
        if self.page != Page::Ports {
            return;
        }
        let rows = self
            .ports
            .as_ref()
            .map_or(0, |report| report.listeners.len());
        if rows == 0 {
            return;
        }
        self.selected = index.min(rows - 1);
        self.dirty = true;
    }

    fn open_detail(&mut self) {
        if self.page != Page::Ports {
            return;
        }
        let Some(listener) = self
            .ports
            .as_ref()
            .and_then(|report| report.listeners.get(self.selected))
        else {
            return;
        };
        self.detail = Some(Detail {
            body: crate::view::port_detail_body(listener),
        });
        self.detail_scroll = 0;
        self.dirty = true;
    }

    fn close_detail(&mut self) {
        self.detail = None;
        self.detail_scroll = 0;
        self.dirty = true;
    }

    fn scroll_detail(&mut self, delta: i32) {
        let next = i64::from(self.detail_scroll) + i64::from(delta);
        self.detail_scroll = u16::try_from(next.max(0)).unwrap_or(u16::MAX);
        self.dirty = true;
    }

    fn refresh(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        if let Some(job) = self.ports_job.take() {
            job.abort();
        }
        if let Some(job) = self.latency_job.take() {
            job.abort();
        }
        self.received.clear();
        while self.receiver.try_recv().is_ok() {}
        self.snapshot = probe::collect(&self.options.paths, self.runner.as_ref());
        self.ports = None;
        self.ports_loading = false;
        self.latency = Latency::Idle;
        self.clamp_selection();
        self.dirty = true;
        self.request_ports();
    }

    // ---- background probes -------------------------------------------------

    fn request_ports(&mut self) {
        if !self.active || self.ports_loading {
            return;
        }
        self.ports_loading = true;
        self.ports = None;
        let epoch = self.epoch;
        let sender = self.sender.clone();
        let runner = Arc::clone(&self.runner);
        let ports_json = self.options.ports_json.clone();
        self.ports_job = Some(tokio::spawn(async move {
            let report = tokio::task::spawn_blocking(move || {
                probe::read_ports(ports_json.as_deref(), runner.as_ref())
            })
            .await
            .unwrap_or_else(|error| {
                PortsReport::unavailable(
                    "mayon-tools ports --json",
                    format!("后台读取失败：{error}"),
                )
            });
            let _ = sender.send(WorkerMessage::Ports { epoch, report });
        }));
    }

    fn probe_latency(&mut self) {
        if self.latency == Latency::Probing {
            return;
        }
        let Some(route) = self
            .snapshot
            .routes
            .iter()
            .find(|route| route.gateway.is_some())
            .cloned()
        else {
            self.latency = Latency::Failed {
                message: "没有带网关的默认路由，无法探测".to_owned(),
            };
            self.dirty = true;
            return;
        };
        self.latency = Latency::Probing;
        self.dirty = true;
        let epoch = self.epoch;
        let sender = self.sender.clone();
        let runner = Arc::clone(&self.runner);
        self.latency_job = Some(tokio::spawn(async move {
            let result =
                tokio::task::spawn_blocking(move || probe::ping_gateway(runner.as_ref(), &route))
                    .await
                    .unwrap_or_else(|error| Err(format!("后台探测失败：{error}")));
            let _ = sender.send(WorkerMessage::Latency { epoch, result });
        }));
    }
}

/// Run the interactive TUI until the user quits.
pub async fn run(options: Options) -> io::Result<()> {
    let mut app = App::new(options);
    let (mut terminal, _guard) = ui::terminal()?;
    let mut events = EventStream::new();
    let mut focused = true;
    app.start();
    while !app.quit {
        app.tick();
        if app.dirty && focused {
            terminal.draw(|frame| app.draw(frame))?;
            app.dirty = false;
        }
        if app.quit {
            break;
        }
        tokio::select! {
            event = events.next() => match event.transpose()? {
                Some(Event::Key(key)) if focused && key.kind != KeyEventKind::Release => app.key(key),
                Some(Event::Resize(_, _)) => app.dirty = true,
                Some(Event::Mouse(mouse)) if focused => app.mouse(mouse),
                Some(Event::FocusLost) => {
                    focused = false;
                    app.suspend();
                }
                Some(Event::FocusGained) if !focused => {
                    focused = true;
                    app.start();
                }
                None => break,
                _ => {}
            },
            _ = app.wait_worker() => {}
        }
    }
    Ok(())
}

fn next_page(page: Page, step: i32) -> Page {
    let index = i64::try_from(page.index()).unwrap_or(0) + i64::from(step);
    let wrapped = index.rem_euclid(Page::ALL.len() as i64);
    Page::ALL[usize::try_from(wrapped).unwrap_or(0)]
}

fn clock_label(epoch: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(epoch, 0).map(|time| {
        time.with_timezone(&chrono::Local)
            .format("%H:%M:%S")
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{network_fixture, FakeRunner, NetworkFixture};
    use crossterm::event::KeyEvent;
    use ratatui::{backend::TestBackend, buffer::Buffer, style::Color, Terminal};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn app_from(fixture: &NetworkFixture, ports_json: bool) -> (App, Arc<FakeRunner>) {
        let runner = Arc::new(FakeRunner::default());
        fixture.install_iw(runner.as_ref());
        let mut options = fixture.options();
        if ports_json {
            options.ports_json = Some(fixture.write_ports_json());
        }
        let app = App::with_runner(options, runner.clone() as Arc<dyn Runner>);
        (app, runner)
    }

    async fn loaded_app(fixture: &NetworkFixture, ports_json: bool) -> (App, Arc<FakeRunner>) {
        let (mut app, runner) = app_from(fixture, ports_json);
        app.start();
        app.wait_worker().await;
        app.tick();
        (app, runner)
    }

    /// Ratatui resets the cell after a wide glyph to a plain space; drop
    /// whitespace so CJK labels match, as the shared test helper does.
    fn compact(text: &str) -> String {
        text.chars()
            .filter(|character| !character.is_whitespace())
            .collect()
    }

    fn render(app: &mut App, width: u16, height: u16) -> (String, Buffer) {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).expect("test backend");
        terminal
            .draw(|frame| app.draw(frame))
            .expect("draw must not fail");
        let buffer = terminal.backend().buffer().clone();
        let mut text = String::new();
        for y in buffer.area.y..buffer.area.bottom() {
            for x in buffer.area.x..buffer.area.right() {
                text.push_str(buffer[(x, y)].symbol());
            }
            text.push('\n');
        }
        (text, buffer)
    }

    fn assert_frameless(buffer: &Buffer) {
        for y in buffer.area.y..buffer.area.bottom() {
            for x in buffer.area.x..buffer.area.right() {
                assert_eq!(
                    buffer[(x, y)].bg,
                    Color::Reset,
                    "cell ({x}, {y}) must stay on the translucent canvas"
                );
            }
        }
    }

    #[tokio::test]
    async fn startup_loads_ports_without_pinging() {
        let fixture = network_fixture();
        let (app, runner) = loaded_app(&fixture, true).await;
        let report = app.ports.as_ref().expect("ports are loaded after the job");
        assert!(report.available);
        assert_eq!(report.total, 2);
        assert_eq!(app.latency, Latency::Idle);
        assert!(
            runner.calls().iter().all(|call| call.program != "ping"),
            "startup must not probe the network"
        );
    }

    #[tokio::test]
    async fn pressing_p_runs_one_bounded_ping_and_shows_the_latency() {
        let fixture = network_fixture();
        let (mut app, runner) = loaded_app(&fixture, true).await;
        runner.respond(
            "ping",
            Ok(crate::runner::CommandOutput::success(
                "64 bytes from 192.168.1.1: icmp_seq=1 ttl=64 time=4.2 ms\n",
            )),
        );
        app.key(key(KeyCode::Char('p')));
        assert_eq!(app.latency, Latency::Probing);
        app.wait_worker().await;
        app.tick();
        assert_eq!(app.latency, Latency::Done { millis: 4 });
        assert_eq!(
            runner
                .calls()
                .iter()
                .filter(|call| call.program == "ping")
                .count(),
            1
        );
    }

    #[test]
    fn probing_without_a_gateway_fails_in_chinese_without_running_ping() {
        let fixture = crate::test_support::TempDir::new("no-routes");
        let paths = crate::cli::Paths {
            proc_root: fixture.dir("proc"),
            sys_root: fixture.dir("sys"),
            resolv_conf: fixture.child("resolv.conf"),
        };
        let runner = Arc::new(FakeRunner::default());
        let mut app = App::with_runner(
            Options {
                json: false,
                paths,
                ports_json: None,
            },
            runner.clone() as Arc<dyn Runner>,
        );
        app.key(key(KeyCode::Char('p')));
        let Latency::Failed { message } = &app.latency else {
            panic!("expected a failed probe, got {:?}", app.latency);
        };
        assert!(message.contains("没有带网关的默认路由"), "got: {message}");
        assert!(runner.calls().iter().all(|call| call.program != "ping"));
    }

    #[tokio::test]
    async fn keys_switch_pages_open_details_and_quit() {
        let fixture = network_fixture();
        let (mut app, _runner) = loaded_app(&fixture, true).await;
        app.key(key(KeyCode::Char('2')));
        assert_eq!(app.page, Page::Ports);
        assert_eq!(app.selected, 0);
        app.key(key(KeyCode::Char('j')));
        assert_eq!(app.selected, 1);
        app.key(key(KeyCode::Enter));
        let detail = app.detail.as_ref().expect("a port detail is open");
        assert!(detail.body.contains("cupsd"), "got: {}", detail.body);
        assert!(detail.body.contains(":631"));
        app.key(key(KeyCode::Esc));
        assert!(app.detail.is_none());
        app.key(key(KeyCode::Tab));
        assert_eq!(app.page, Page::Overview);
        app.key(key(KeyCode::BackTab));
        assert_eq!(app.page, Page::Ports);
        app.key(key(KeyCode::Char('?')));
        assert!(app.help);
        app.key(key(KeyCode::Esc));
        assert!(!app.help);
        app.key(key(KeyCode::Char('q')));
        assert!(app.quit);
    }

    #[tokio::test]
    async fn refresh_rereads_links_and_requests_ports_again() {
        let fixture = network_fixture();
        let (mut app, runner) = loaded_app(&fixture, true).await;
        let before = runner.calls().len();
        app.key(key(KeyCode::Char('r')));
        assert!(runner.calls().len() > before, "refresh must re-read iw");
        assert!(app.ports.is_none(), "the listener scan restarts");
        assert_eq!(app.latency, Latency::Idle);
    }

    #[tokio::test]
    async fn overview_draws_the_frameless_sections_and_never_fills_a_cell() {
        let fixture = network_fixture();
        let (mut app, _runner) = loaded_app(&fixture, true).await;
        let (text, buffer) = render(&mut app, 100, 30);
        let text = compact(&text);
        assert!(text.contains("链路与地址"), "got: {text}");
        assert!(text.contains("默认路由与DNS"), "got: {text}");
        assert!(text.contains("wlan0"));
        assert!(text.contains("192.168.1.42/24"));
        assert!(text.contains("fe80::42/64"));
        assert!(text.contains("192.168.1.1"));
        assert!(text.contains("127.0.0.1/8"));
        assert!(text.contains("FixtureNet"));
        assert!(text.contains("按p探测延迟"));
        assert!(text.contains("enp0s31f6"));
        assert_frameless(&buffer);
    }

    #[test]
    fn wifi_without_iw_is_explained_on_screen() {
        let fixture = network_fixture();
        // No iw response configured: the SSID is unavailable and the TUI names
        // the optional command instead of silently dropping the field.
        let runner: Arc<dyn Runner> = Arc::new(FakeRunner::default());
        let mut app = App::with_runner(fixture.options(), runner);
        let (text, _buffer) = render(&mut app, 100, 30);
        let text = compact(&text);
        assert!(text.contains("需要iw"), "got: {text}");
        assert!(text.contains("-51dBm"), "got: {text}");
    }

    #[tokio::test]
    async fn minimum_terminal_size_still_draws_the_overview() {
        let fixture = network_fixture();
        let (mut app, _runner) = loaded_app(&fixture, true).await;
        let (text, buffer) = render(&mut app, 72, 18);
        assert!(!text.contains("太小"));
        assert!(compact(&text).contains("链路与地址"));
        assert_frameless(&buffer);
    }

    #[tokio::test]
    async fn ports_page_lists_listeners_and_degrades_to_a_chinese_error() {
        let fixture = network_fixture();
        let (mut app, _runner) = loaded_app(&fixture, true).await;
        app.key(key(KeyCode::Char('2')));
        let (text, buffer) = render(&mut app, 100, 24);
        let text = compact(&text);
        assert!(text.contains("监听端口"), "got: {text}");
        assert!(text.contains("sshd"), "got: {text}");
        assert!(text.contains("2项"), "got: {text}");
        assert!(text.contains("TCP"), "got: {text}");
        assert_frameless(&buffer);

        // Same page without a ports source: the missing command is a notice,
        // not a crash.
        let (mut degraded, _runner) = loaded_app(&fixture, false).await;
        degraded.key(key(KeyCode::Char('2')));
        let (text, buffer) = render(&mut degraded, 100, 24);
        let text = compact(&text);
        assert!(text.contains("监听端口不可用"), "got: {text}");
        assert!(text.contains("未找到命令mayon-tools"), "got: {text}");
        assert_frameless(&buffer);
    }

    #[test]
    fn too_small_terminal_shows_the_shared_hint() {
        let fixture = network_fixture();
        let (mut app, _runner) = app_from(&fixture, false);
        let (text, _buffer) = render(&mut app, 71, 17);
        assert!(compact(&text).contains("终端窗口太小"), "got: {text}");
    }
}
