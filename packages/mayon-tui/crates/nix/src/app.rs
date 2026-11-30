//! Event-driven mayon-ui TUI for the read-only overview.
//!
//! The first frame only needs the cheap snapshot; the two nix probes run in one
//! background job at a time through a channel, exactly like the other Mayon
//! tools. Drawing happens only when state changed, the job is aborted on focus
//! loss, and completion is awaited through `tokio::select!` — there is no fixed
//! frame-rate loop.

use std::{collections::VecDeque, io, path::Path, time::Instant};

use crossterm::event::{Event, EventStream, KeyCode, KeyEvent, KeyEventKind};
use futures_util::StreamExt;
use mayon_ui::{
    self as ui, modal,
    shell::{self, Shell, Tab},
    style::{Notice, Tone},
    theme::*,
    widgets::{self, empty_state, DataTable},
};
use ratatui::{
    layout::{Alignment, Constraint, Rect},
    style::Style,
    text::{Line, Span},
    Frame,
};
use tokio::{sync::mpsc, task::JoinHandle};

use crate::{
    cli::{self, Options},
    flake::FlakeInput,
    profiles::Generation,
    report::{self, Snapshot},
    store::{self, GcRoot, StoreProbe},
};

const HINT: &str = "1-3/Tab 切页  j/k 选择  Enter 详情  r 刷新  ? 帮助  q 退出";

const HELP: &str = "\
mayon-nix 是只读的 NixOS 总览：只读取 generation 链接、EFI bootloader 变量、
GC roots 和 flake.lock；除 `nix path-info`（只读取 store）外不执行任何命令，
从不运行 switch、gc、delete，也不写配置或缓存。

  1 / 2 / 3       概览、存储、Flake 页
  Tab / Shift+Tab  循环切换页签
  j/k ↑/↓          移动选中项
  PgUp/PgDn Home/End  快速移动
  Enter            打开选中项详情
  j/k              详情内滚动
  r                重新读取链接与 flake.lock（不重启后台探测）
  ?                本帮助
  q / Esc          退出（详情或帮助打开时先关闭浮层）

概览列出当前/启动默认/已启动 generation 与系统、Home Manager 的 generation 表；
closure 大小与 store 可达大小是惰性统计，只在必要时调用 `nix path-info`。
存储页列出 GC roots，并用它们的闭包估算可达 store 大小（不跑全 store 扫描）。
Flake 页读取当前目录向上最近的 flake.lock，显示顶层 input 的锁定时间和 rev 前 7 位。
";

static TABS: [Tab<'static>; 3] = [
    Tab::numbered(1, "概览"),
    Tab::numbered(2, "存储"),
    Tab::numbered(3, "Flake"),
];

const GENERATION_HEADERS: [(&str, Alignment); 5] = [
    ("类型", Alignment::Left),
    ("代", Alignment::Right),
    ("日期", Alignment::Left),
    ("closure", Alignment::Right),
    ("状态", Alignment::Left),
];
const GENERATION_WIDTHS: [Constraint; 5] = [
    Constraint::Length(5),
    Constraint::Length(6),
    Constraint::Length(17),
    Constraint::Length(11),
    Constraint::Fill(1),
];

const ROOT_HEADERS: [(&str, Alignment); 3] = [
    ("类型", Alignment::Left),
    ("名称", Alignment::Left),
    ("目标", Alignment::Left),
];
const ROOT_WIDTHS: [Constraint; 3] = [
    Constraint::Length(9),
    Constraint::Fill(1),
    Constraint::Fill(2),
];

const FLAKE_HEADERS: [(&str, Alignment); 4] = [
    ("名称", Alignment::Left),
    ("锁定时间", Alignment::Left),
    ("rev", Alignment::Left),
    ("来源", Alignment::Left),
];
const FLAKE_WIDTHS: [Constraint; 4] = [
    Constraint::Fill(2),
    Constraint::Length(17),
    Constraint::Length(9),
    Constraint::Fill(3),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Overview,
    Store,
    Flake,
}

impl Page {
    const ALL: [Self; 3] = [Self::Overview, Self::Store, Self::Flake];

    fn index(self) -> usize {
        match self {
            Self::Overview => 0,
            Self::Store => 1,
            Self::Flake => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProbeJob {
    GenerationSizes,
    Store,
}

enum ProbeData {
    GenerationSizes(std::collections::BTreeMap<String, u64>),
    Store(StoreProbe),
}

struct ProbeResult {
    epoch: u64,
    job: ProbeJob,
    data: Result<ProbeData, String>,
}

#[derive(Clone)]
struct Detail {
    title: String,
    body: String,
}

/// TUI state. Public only so `main` can own it; all behavior stays in this crate.
pub struct App {
    options: Options,
    snapshot: Snapshot,
    store: Option<StoreProbe>,
    page: Page,
    selected: [usize; 3],
    detail: Option<Detail>,
    help: bool,
    notice: Notice,
    quit: bool,
    dirty: bool,
    active: bool,
    gen_sizes_loaded: bool,
    store_loaded: bool,
    store_requested: bool,
    received: VecDeque<ProbeResult>,
    probe_tx: mpsc::UnboundedSender<ProbeResult>,
    probe_rx: mpsc::UnboundedReceiver<ProbeResult>,
    job: Option<JoinHandle<()>>,
    epoch: u64,
    detail_scroll: u16,
}

impl App {
    pub fn new(options: Options) -> Self {
        let snapshot = report::collect(&options);
        let (probe_tx, probe_rx) = mpsc::unbounded_channel();
        Self {
            options,
            snapshot,
            store: None,
            page: Page::Overview,
            selected: [0; 3],
            detail: None,
            help: false,
            notice: Notice::default(),
            quit: false,
            dirty: true,
            active: false,
            gen_sizes_loaded: false,
            store_loaded: false,
            store_requested: false,
            received: VecDeque::new(),
            probe_tx,
            probe_rx,
            job: None,
            epoch: 0,
            detail_scroll: 0,
        }
    }

    /// Start (or resume) background probing and request the next frame.
    pub fn start(&mut self) {
        self.active = true;
        self.dirty = true;
        self.pump();
    }

    /// Focus lost: stop the background probe and drop stale results. The TUI can
    /// resume later from `start` without reloading what already arrived.
    pub fn suspend(&mut self) {
        self.active = false;
        self.epoch = self.epoch.wrapping_add(1);
        if let Some(job) = self.job.take() {
            job.abort();
        }
        self.received.clear();
        while self.probe_rx.try_recv().is_ok() {}
    }

    pub fn tick(&mut self) {
        self.apply_results();
        if self.notice.expire() {
            self.dirty = true;
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.notice.deadline()
    }

    /// Await the next background completion; completed results are applied by the
    /// next `tick`. Never drawing from a worker keeps the UI single-threaded.
    pub async fn wait_for_probe(&mut self) {
        if let Some(result) = self.probe_rx.recv().await {
            self.received.push_back(result);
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
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('?') => {
                self.help = true;
                self.dirty = true;
            }
            KeyCode::Tab => self.set_page(next_page(self.page, 1)),
            KeyCode::BackTab => self.set_page(next_page(self.page, -1)),
            KeyCode::Char('1') => self.set_page(Page::Overview),
            KeyCode::Char('2') => self.set_page(Page::Store),
            KeyCode::Char('3') => self.set_page(Page::Flake),
            KeyCode::Char('j') | KeyCode::Down => self.move_selection(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_selection(-1),
            KeyCode::PageDown => self.move_selection(8),
            KeyCode::PageUp => self.move_selection(-8),
            KeyCode::Home => self.select_first(),
            KeyCode::End => self.select_last(),
            KeyCode::Char('r') => self.refresh(),
            KeyCode::Enter => self.open_detail(),
            _ => {}
        }
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        let chrome = Shell::new("Nix")
            .tabs(&TABS, self.page.index())
            .context(self.header_context())
            .hint(HINT)
            .notice(
                self.notice
                    .visible()
                    .map(|(text, tone)| (tone, text.to_owned())),
            );
        let layout = shell::shell(frame, frame.area(), &chrome);
        if layout.too_small {
            return;
        }
        match self.page {
            Page::Overview => self.draw_overview(frame, layout.body),
            Page::Store => self.draw_store(frame, layout.body),
            Page::Flake => self.draw_flake(frame, layout.body),
        }
        if let Some(detail) = self.detail.clone() {
            let maximum = modal::scroll_dialog(
                frame,
                &detail.title,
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

    // ---- state transitions -------------------------------------------------

    fn set_page(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        self.page = page;
        self.detail = None;
        if page == Page::Store && !self.store_requested {
            self.store_requested = true;
            self.pump();
        }
        self.dirty = true;
    }

    fn move_selection(&mut self, delta: i32) {
        let rows = self.rows();
        if rows == 0 {
            return;
        }
        let selected = &mut self.selected[self.page.index()];
        let next = i64::try_from(*selected).unwrap_or(0) + i64::from(delta);
        *selected = usize::try_from(next.clamp(0, rows.saturating_sub(1) as i64)).unwrap_or(0);
        self.dirty = true;
    }

    fn select_first(&mut self) {
        self.selected[self.page.index()] = 0;
        self.dirty = true;
    }

    fn select_last(&mut self) {
        self.selected[self.page.index()] = self.rows().saturating_sub(1);
        self.dirty = true;
    }

    fn refresh(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        if let Some(job) = self.job.take() {
            job.abort();
        }
        self.received.clear();
        while self.probe_rx.try_recv().is_ok() {}
        self.snapshot = report::collect(&self.options);
        self.store = None;
        self.gen_sizes_loaded = false;
        self.store_loaded = false;
        for (index, page) in Page::ALL.into_iter().enumerate() {
            let _ = page;
            let rows = self.rows_for(index);
            self.selected[index] = self.selected[index].min(rows.saturating_sub(1));
        }
        self.notice.set("已刷新", Tone::Success);
        self.dirty = true;
        self.pump();
    }

    fn scroll_detail(&mut self, delta: i32) {
        let next = i64::from(self.detail_scroll) + i64::from(delta);
        self.detail_scroll = u16::try_from(next.max(0)).unwrap_or(u16::MAX);
        self.dirty = true;
    }

    fn close_detail(&mut self) {
        self.detail = None;
        self.detail_scroll = 0;
        self.dirty = true;
    }

    fn open_detail(&mut self) {
        let detail = match self.page {
            Page::Overview => self.selected_generation().map(generation_detail),
            Page::Store => self
                .snapshot
                .gcroots
                .get(self.selected[self.page.index()])
                .map(gc_root_detail),
            Page::Flake => self
                .snapshot
                .flake
                .inputs
                .get(self.selected[self.page.index()])
                .map(flake_input_detail),
        };
        if let Some(detail) = detail {
            self.detail = Some(detail);
            self.detail_scroll = 0;
            self.dirty = true;
        }
    }

    // ---- background probes -------------------------------------------------

    fn pump(&mut self) {
        if !self.active || self.job.is_some() {
            return;
        }
        if !self.gen_sizes_loaded {
            let paths = self
                .snapshot
                .all_generations()
                .filter_map(|generation| generation.store_path.clone())
                .filter(|path| cli::is_store_path(Path::new(path)) && Path::new(path).exists())
                .collect::<Vec<_>>();
            if !paths.is_empty() {
                self.spawn(ProbeJob::GenerationSizes, move || {
                    store::probe_generation_sizes(&paths).map(ProbeData::GenerationSizes)
                });
                return;
            }
            self.gen_sizes_loaded = true;
        }
        if self.store_requested && !self.store_loaded {
            let roots = self.snapshot.gcroots.clone();
            if roots.iter().any(|root| {
                root.store_path
                    .as_deref()
                    .is_some_and(|path| cli::is_store_path(Path::new(path)))
            }) {
                self.spawn(ProbeJob::Store, move || {
                    let (probe, warnings) = store::probe_store(&roots);
                    probe.map(ProbeData::Store).ok_or_else(|| {
                        warnings
                            .into_iter()
                            .next()
                            .unwrap_or_else(|| "store 估算不可用".to_owned())
                    })
                });
            } else {
                self.store_loaded = true;
            }
        }
    }

    fn spawn(
        &mut self,
        job: ProbeJob,
        work: impl FnOnce() -> Result<ProbeData, String> + Send + 'static,
    ) {
        let epoch = self.epoch;
        let tx = self.probe_tx.clone();
        self.job = Some(tokio::spawn(async move {
            let data = match tokio::task::spawn_blocking(work).await {
                Ok(result) => result,
                Err(error) => Err(format!("后台探测失败: {error}")),
            };
            let _ = tx.send(ProbeResult { epoch, job, data });
        }));
    }

    fn apply_results(&mut self) {
        while let Some(result) = self.received.pop_front() {
            if result.epoch != self.epoch {
                continue;
            }
            self.job = None;
            match result.data {
                Ok(ProbeData::GenerationSizes(sizes)) => {
                    report::apply_generation_sizes(&mut self.snapshot, &sizes);
                    self.gen_sizes_loaded = true;
                }
                Ok(ProbeData::Store(probe)) => {
                    self.store = Some(probe);
                    self.store_loaded = true;
                }
                Err(error) => {
                    match result.job {
                        ProbeJob::GenerationSizes => self.gen_sizes_loaded = true,
                        ProbeJob::Store => self.store_loaded = true,
                    }
                    self.notice.set(error, Tone::Error);
                }
            }
            self.dirty = true;
        }
        self.pump();
    }

    // ---- row data ----------------------------------------------------------

    fn rows(&self) -> usize {
        self.rows_for(self.page.index())
    }

    fn rows_for(&self, index: usize) -> usize {
        match Page::ALL.get(index).copied().unwrap_or(Page::Overview) {
            Page::Overview => {
                self.snapshot.system_generations.len() + self.snapshot.home_generations.len()
            }
            Page::Store => self.snapshot.gcroots.len(),
            Page::Flake => self.snapshot.flake.inputs.len(),
        }
    }

    fn selection(&self) -> Option<usize> {
        let rows = self.rows();
        if rows == 0 {
            return None;
        }
        Some(self.selected[self.page.index()].min(rows - 1))
    }

    fn header_context(&self) -> Vec<Span<'static>> {
        let number =
            |value: Option<u64>| value.map_or_else(|| "—".to_owned(), |value| value.to_string());
        vec![ui::muted(format!(
            "当前 {} · 启动默认 {} · 已启动 {}",
            number(self.snapshot.current_generation),
            number(self.snapshot.boot_default_generation),
            number(self.snapshot.booted_generation)
        ))]
    }

    fn selected_generation(&self) -> Option<&Generation> {
        self.snapshot.all_generations().nth(self.selection()?)
    }

    // ---- pages -------------------------------------------------------------

    fn draw_overview(&mut self, frame: &mut Frame, area: Rect) {
        let rows = self.generation_rows();
        let table_area = draw_summary(frame, area, self.overview_summary());
        if rows.is_empty() {
            empty_state(
                frame,
                table_area,
                Tone::Info.symbol(),
                "没有可读的 generation",
                "检查 --system-profiles 或 Nix 安装",
                Tone::Info,
            );
            return;
        }
        let selected = self.selection();
        DataTable::new(
            "系统与 Home Manager generations",
            &GENERATION_HEADERS,
            &GENERATION_WIDTHS,
            rows,
        )
        .count(Some(ui::muted(format!("{} 个", self.rows()))))
        .selected(selected)
        .focused(true)
        .outline(false)
        .draw(frame, table_area);
    }

    fn draw_store(&mut self, frame: &mut Frame, area: Rect) {
        let table_area = draw_summary(frame, area, self.store_summary());
        if self.snapshot.gcroots.is_empty() {
            empty_state(
                frame,
                table_area,
                Tone::Info.symbol(),
                "没有可读的 GC roots",
                "检查 --gcroots 路径",
                Tone::Info,
            );
            return;
        }
        let rows = self
            .snapshot
            .gcroots
            .iter()
            .map(|root| {
                vec![
                    Line::raw(root.kind.clone()),
                    Line::raw(root.name.clone()),
                    Line::styled(
                        root.store_path
                            .clone()
                            .or_else(|| root.target.clone())
                            .unwrap_or_else(|| "—".to_owned()),
                        Style::default().fg(MUTED),
                    ),
                ]
            })
            .collect::<Vec<_>>();
        let selected = self.selection();
        DataTable::new("GC roots", &ROOT_HEADERS, &ROOT_WIDTHS, rows)
            .count(Some(ui::muted(format!("{} 个", self.rows()))))
            .selected(selected)
            .focused(true)
            .outline(false)
            .draw(frame, table_area);
    }

    fn draw_flake(&mut self, frame: &mut Frame, area: Rect) {
        let table_area = draw_summary(frame, area, self.flake_summary());
        if !self.snapshot.flake.found {
            empty_state(
                frame,
                table_area,
                Tone::Warning.symbol(),
                "未找到可用的 flake.lock",
                "用 --flake-lock PATH 指定，或在仓库内启动",
                Tone::Warning,
            );
            return;
        }
        let rows = self
            .snapshot
            .flake
            .inputs
            .iter()
            .map(|input| {
                vec![
                    Line::raw(input.name.clone()),
                    Line::raw(report::timestamp_label(input.locked_at)),
                    Line::raw(input.rev7.clone().unwrap_or_else(|| "—".to_owned())),
                    Line::styled(source_label(input), Style::default().fg(MUTED)),
                ]
            })
            .collect::<Vec<_>>();
        let selected = self.selection();
        DataTable::new("flake inputs", &FLAKE_HEADERS, &FLAKE_WIDTHS, rows)
            .count(Some(ui::muted(format!(
                "{} 个 · {} nodes",
                self.rows(),
                self.snapshot.flake.nodes
            ))))
            .selected(selected)
            .focused(true)
            .outline(false)
            .draw(frame, table_area);
    }

    // ---- summary lines -----------------------------------------------------

    fn overview_summary(&self) -> Vec<Line<'static>> {
        let current = self
            .snapshot
            .all_generations()
            .find(|generation| generation.current);
        let closure = closure_label(
            current.and_then(|generation| generation.closure_size),
            self.gen_sizes_loaded,
        );
        let mut second = vec![
            summary_label("系统 closure "),
            Span::raw(closure),
            summary_label(" · Home Manager "),
            Span::raw(self.home_summary()),
        ];
        if !self.snapshot.warnings.is_empty() {
            second.push(summary_label(" · 警告 "));
            second.push(Span::raw(self.snapshot.warnings.len().to_string()));
        }
        vec![
            Line::from(vec![
                summary_label("当前 "),
                Span::raw(
                    self.snapshot
                        .current_generation
                        .map_or_else(|| "—".to_owned(), |value| format!("generation {value}")),
                ),
                summary_label(" · 启动默认 "),
                Span::raw(
                    self.snapshot
                        .boot_default_generation
                        .map_or_else(|| "—".to_owned(), |value| format!("generation {value}")),
                ),
                summary_label(" · 已启动 "),
                Span::raw(
                    self.snapshot
                        .booted_generation
                        .map_or_else(|| "—".to_owned(), |value| format!("generation {value}")),
                ),
            ]),
            Line::from(second),
        ]
    }

    fn home_summary(&self) -> String {
        let generations = &self.snapshot.home_generations;
        if generations.is_empty() {
            "未检测到".to_owned()
        } else if generations
            .iter()
            .any(|generation| generation.number.is_none())
        {
            "当前环境（随系统重建）".to_owned()
        } else {
            format!("{} 个世代", generations.len())
        }
    }

    fn store_summary(&self) -> Vec<Line<'static>> {
        let estimate = match (&self.store, self.store_loaded) {
            (Some(probe), _) => format!(
                "≈ {}（{} 个路径 · GC roots 闭包估算）",
                bytes(probe.reachable_bytes),
                probe.reachable_paths
            ),
            (None, false) => "统计中…".to_owned(),
            (None, true) => "—".to_owned(),
        };
        vec![
            Line::from(vec![summary_label("可达 store 大小 "), Span::raw(estimate)]),
            Line::from(vec![
                summary_label("GC roots "),
                Span::raw(self.snapshot.gcroots.len().to_string()),
                summary_label(" 个 · 只读探测 `nix path-info`，从不 gc/delete"),
            ]),
        ]
    }

    fn flake_summary(&self) -> Vec<Line<'static>> {
        let lock = self
            .snapshot
            .flake
            .lock_path
            .as_deref()
            .unwrap_or("未找到 flake.lock");
        vec![
            Line::from(vec![
                summary_label("flake.lock  "),
                Span::raw(lock.to_owned()),
            ]),
            Line::from(vec![
                summary_label("inputs "),
                Span::raw(format!(
                    "{} 个 · nodes {} · schema {}",
                    self.snapshot.flake.inputs.len(),
                    self.snapshot.flake.nodes,
                    self.snapshot
                        .flake
                        .version
                        .map_or_else(|| "—".to_owned(), |version| version.to_string())
                )),
            ]),
        ]
    }

    fn generation_rows(&self) -> Vec<Vec<Line<'static>>> {
        self.snapshot
            .all_generations()
            .map(|generation| {
                vec![
                    Line::raw(generation.kind.label()),
                    numeric_number(generation.number),
                    Line::raw(report::timestamp_label(generation.created)),
                    numeric_size(report::size_label(
                        generation.closure_size,
                        !self.gen_sizes_loaded,
                    )),
                    generation_status(generation),
                ]
            })
            .collect()
    }
}

fn next_page(page: Page, step: i32) -> Page {
    let index = i64::try_from(page.index()).unwrap_or(0) + i64::from(step);
    let wrapped = index.rem_euclid(Page::ALL.len() as i64);
    Page::ALL[usize::try_from(wrapped).unwrap_or(0)]
}

fn summary_label(text: &str) -> Span<'static> {
    Span::styled(text.to_owned(), Style::default().fg(MUTED))
}

fn numeric_number(number: Option<u64>) -> Line<'static> {
    widgets::numeric(number.map_or_else(|| "—".to_owned(), |number| number.to_string()))
}

fn numeric_size(label: String) -> Line<'static> {
    widgets::numeric(label)
}

fn closure_label(size: Option<u64>, loaded: bool) -> String {
    match size {
        Some(size) => bytes(size),
        None if loaded => "—".to_owned(),
        None => "…".to_owned(),
    }
}

fn generation_status(generation: &Generation) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    if generation.current {
        spans.push(Span::styled("●", Style::default().fg(BLUE)));
        spans.push(ui::muted(" 当前"));
    }
    if generation.boot_default {
        if !spans.is_empty() {
            spans.push(ui::muted(" "));
        }
        spans.push(Span::styled("◆", Style::default().fg(GREEN)));
        spans.push(ui::muted(" 默认"));
    }
    if generation.booted {
        if !spans.is_empty() {
            spans.push(ui::muted(" "));
        }
        spans.push(Span::styled("·", Style::default().fg(MUTED)));
        spans.push(ui::muted(" 已启动"));
    }
    if spans.is_empty() {
        spans.push(ui::muted("—"));
    }
    Line::from(spans)
}

fn source_label(input: &FlakeInput) -> String {
    match (input.input_type.as_deref(), input.owner.as_deref()) {
        (Some(kind), Some(owner)) => {
            let repo = input.repo.as_deref().unwrap_or("—");
            format!("{kind} {owner}/{repo}")
        }
        (Some(kind), None) => kind.to_owned(),
        _ => "—".to_owned(),
    }
}

fn generation_detail(generation: &Generation) -> Detail {
    let mut status = Vec::new();
    if generation.current {
        status.push("当前");
    }
    if generation.boot_default {
        status.push("启动默认");
    }
    if generation.booted {
        status.push("已启动");
    }
    if status.is_empty() {
        status.push("历史");
    }
    Detail {
        title: format!("{} generation", generation.kind.label()),
        body: format!(
            "{}\n创建     {}\n链接     {}\nstore    {}\nclosure  {}\n状态     {}",
            generation.label(),
            report::timestamp_label(generation.created),
            generation.link,
            generation.store_path.as_deref().unwrap_or("—"),
            report::size_label(generation.closure_size, false),
            status.join(" · ")
        ),
    }
}

fn gc_root_detail(root: &GcRoot) -> Detail {
    Detail {
        title: format!("GC root · {}", root.kind),
        body: format!(
            "名称     {}\n目标     {}\nstore    {}",
            root.name,
            root.target.as_deref().unwrap_or("—"),
            root.store_path.as_deref().unwrap_or("—")
        ),
    }
}

fn flake_input_detail(input: &FlakeInput) -> Detail {
    Detail {
        title: format!("flake input · {}", input.name),
        body: crate::flake::input_detail(input),
    }
}

/// Two summary lines above a table. The table keeps at least five rows; on very
/// short terminals the summary is dropped instead of squeezing the list.
fn draw_summary(frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>) -> Rect {
    let wanted = u16::try_from(lines.len()).unwrap_or(0);
    let height = wanted.min(area.height.saturating_sub(5));
    if height == 0 {
        return area;
    }
    frame.render_widget(
        ratatui::widgets::Paragraph::new(
            lines.into_iter().take(height as usize).collect::<Vec<_>>(),
        ),
        Rect::new(area.x + 2, area.y, area.width.saturating_sub(4), height),
    );
    Rect::new(area.x, area.y + height, area.width, area.height - height)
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
        let deadline = app.deadline();
        tokio::select! {
            event = events.next() => match event.transpose()? {
                Some(Event::Key(key)) if focused && key.kind != KeyEventKind::Release => app.key(key),
                Some(Event::Resize(_, _)) => app.dirty = true,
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
            _ = app.wait_for_probe() => {}
            _ = async {
                if let Some(deadline) = deadline {
                    tokio::time::sleep_until(deadline.into()).await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use crossterm::event::KeyEvent;
    use ratatui::{backend::TestBackend, Terminal};
    use std::fs;

    fn fixture_options(fixture: &TempDir) -> Options {
        let profiles = fixture.dir("profiles");
        let system_new = fixture.dir("systems/new");
        let system_old = fixture.dir("systems/old");
        fixture.symlink("profiles/system-7-link", &system_new);
        fixture.symlink("profiles/system-3-link", &system_old);
        fixture.symlink("current-system", &system_new);
        fixture.symlink("booted-system", &system_old);

        let home_profiles = fixture.dir("home-profiles");
        let home_target = fixture.dir("home-target");
        fixture.symlink("home-profiles/home-manager-1-link", &home_target);
        fixture.symlink("home-profiles/home-manager", &home_target);
        fixture.symlink("current-home", &home_target);

        let efivars = fixture.dir("efivars");
        fs::write(
            efivars.join("LoaderEntries-fixture"),
            crate::profiles::efi_strings_payload(&[
                "nixos-generation-7.conf",
                "nixos-generation-3.conf",
            ]),
        )
        .unwrap();

        let gcroots = fixture.dir("gcroots");
        fixture.symlink("gcroots/auto/aaaa", &system_new);
        fixture.symlink("gcroots/current-system", &system_new);

        let lock = fixture.file(
            "flake.lock",
            &crate::flake::fixture_lock(&[
                ("nixpkgs", "0123456789abcdef", 1795370043),
                ("home-manager", "fedcba9876543210", 1795325060),
            ]),
        );

        Options {
            json: false,
            system_profiles: profiles,
            home_profiles,
            home_current: fixture.child("current-home"),
            gcroots,
            efivars,
            current_system: fixture.child("current-system"),
            booted_system: fixture.child("booted-system"),
            flake_lock: Some(lock),
        }
    }

    fn test_app() -> (TempDir, App) {
        let fixture = TempDir::new("app");
        let app = App::new(fixture_options(&fixture));
        (fixture, app)
    }

    fn screen(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let mut text = String::new();
        for y in 0..height {
            // Wide glyphs occupy a continuation cell that renders as a space;
            // skip it so substring assertions see the real CJK text.
            let mut x = 0;
            while x < width {
                let symbol = buffer[(x, y)].symbol().to_owned();
                let cells = ui::text::width(&symbol).max(1);
                text.push_str(&symbol);
                x = x.saturating_add(u16::try_from(cells).unwrap_or(1));
            }
            text.push('\n');
        }
        text
    }

    fn key(app: &mut App, code: KeyCode) {
        app.key(KeyEvent::new(code, crossterm::event::KeyModifiers::NONE));
    }

    #[test]
    fn overview_lists_both_generation_kinds_and_marks_them() {
        let (_fixture, mut app) = test_app();
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("系统与 Home Manager generations"), "{text}");
        assert!(text.contains("当前 generation 7"), "{text}");
        assert!(text.contains("启动默认 generation 7"), "{text}");
        assert!(text.contains("已启动 generation 3"), "{text}");
        assert!(text.contains("系统"), "{text}");
        assert!(text.contains("Home"), "{text}");
        assert_eq!(app.rows(), 3);
    }

    #[test]
    fn keys_switch_pages_move_selection_and_quit() {
        let (_fixture, mut app) = test_app();
        key(&mut app, KeyCode::Char('2'));
        assert_eq!(app.page, Page::Store);
        assert!(
            app.store_requested,
            "opening the store page requests the probe"
        );
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("GC roots"), "{text}");
        key(&mut app, KeyCode::Char('3'));
        assert_eq!(app.page, Page::Flake);
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("flake inputs"), "{text}");
        assert!(text.contains("nixpkgs"), "{text}");
        key(&mut app, KeyCode::Tab);
        assert_eq!(app.page, Page::Overview);
        key(&mut app, KeyCode::BackTab);
        assert_eq!(app.page, Page::Flake);
        key(&mut app, KeyCode::Char('1'));
        key(&mut app, KeyCode::Char('j'));
        assert_eq!(app.selected[0], 1);
        key(&mut app, KeyCode::Char('k'));
        assert_eq!(app.selected[0], 0);
        key(&mut app, KeyCode::End);
        assert_eq!(app.selected[0], 2);
        key(&mut app, KeyCode::Home);
        assert_eq!(app.selected[0], 0);
        key(&mut app, KeyCode::Char('q'));
        assert!(app.quit);
    }

    #[test]
    fn enter_opens_a_detail_and_escape_closes_it_before_quitting() {
        let (_fixture, mut app) = test_app();
        key(&mut app, KeyCode::Enter);
        assert!(app.detail.is_some());
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("generation 7"), "{text}");
        assert!(text.contains("链接"), "{text}");
        key(&mut app, KeyCode::Esc);
        assert!(app.detail.is_none());
        assert!(!app.quit);
        key(&mut app, KeyCode::Esc);
        assert!(app.quit);

        // Detail for the flake page carries the full revision.
        let (_fixture, mut app) = test_app();
        key(&mut app, KeyCode::Char('3'));
        key(&mut app, KeyCode::Enter);
        let detail = app.detail.as_ref().unwrap();
        assert!(detail.body.contains("input   home-manager"));
        assert!(detail.body.contains("fedcba9876543210"));
    }

    #[test]
    fn help_overlay_closes_without_quitting() {
        let (_fixture, mut app) = test_app();
        key(&mut app, KeyCode::Char('?'));
        assert!(app.help);
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("只读"), "{text}");
        key(&mut app, KeyCode::Esc);
        assert!(!app.help);
        assert!(!app.quit);
    }

    #[test]
    fn refresh_recollects_and_keeps_the_selection_in_range() {
        let (_fixture, mut app) = test_app();
        key(&mut app, KeyCode::End);
        assert_eq!(app.selected[0], 2);
        key(&mut app, KeyCode::Char('r'));
        assert_eq!(app.selected[0], 2);
        assert!(!app.gen_sizes_loaded);
        let text = screen(&mut app, 120, 30);
        assert!(text.contains("已刷新"), "{text}");
    }

    #[test]
    fn no_cell_paints_a_background_on_any_page() {
        let (_fixture, mut app) = test_app();
        for page in Page::ALL {
            app.set_page(page);
            let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
            terminal.draw(|frame| app.draw(frame)).unwrap();
            for cell in &terminal.backend().buffer().content {
                assert_eq!(cell.bg, ratatui::style::Color::Reset);
            }
        }
    }

    #[test]
    fn tiny_terminal_draws_the_minimum_size_hint_instead_of_panicking() {
        let (_fixture, mut app) = test_app();
        let text = screen(&mut app, 40, 8);
        assert!(text.contains("终端窗口太小"), "{text}");
    }
}
