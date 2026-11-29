use crossterm::event::{self, Event, KeyCode, MouseEventKind};
use mayon_ui::{self as ui, input::TextInput, search::SearchCache, text, theme::*, Tone};
use mayon_voice::{client_with_timeout, Config, Result};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};
use std::time::{Duration, Instant};

/// Page tabs; the digits keep the historical `1` / `2` shortcuts.
const TABS: [ui::Tab<'static>; 2] = [ui::Tab::numbered(1, "状态"), ui::Tab::numbered(2, "配置")];

/// Two-column label width inside the cards (cells, not bytes), so the values of
/// 引擎/上屏/麦克风/AI 润色 line up despite mixed CJK and ASCII labels.
const LABEL_WIDTH: usize = 10;

const HINT: &str = "空格 录音  1/2 切页  / 过滤  ? 帮助  q 退出";

const HELP: &str = "空格 开始/结束录音   1/2 切页\n\
                    / 过滤信息            ? 关闭帮助\n\
                    q 退出界面（录音与服务独立运行）\n\
                    鼠标滚轮滚动；点击顶部页签切页\n\
                    \n\
                    录音只暂存在私有 runtime；不保留转写历史。\n\
                    首次使用先运行 mayon-voice models fetch 下载模型。";

/// Phase split into a strong symbol, a quiet word and the tone token, so the
/// status line does not become a colored sentence.
fn phase(status: &serde_json::Value) -> (&'static str, &'static str, Color) {
    match status["phase"].as_str().unwrap_or("inactive") {
        "recording" => ("●", "录音中", GREEN),
        "transcribing" => ("◌", "识别中", YELLOW),
        "idle" => ("○", "就绪", GREEN),
        "error" => ("!", "操作失败", RED),
        _ => ("○", "按需待命", MUTED),
    }
}

fn filter_lines(
    lines: Vec<Line<'static>>,
    filter: &TextInput,
    cache: &SearchCache,
    help: bool,
) -> (Vec<usize>, Vec<Line<'static>>) {
    let mut ids = Vec::new();
    let mut visible = Vec::new();
    if help || filter.is_empty() {
        // Nothing to filter: keep the rows untouched instead of converting
        // every line to a String on each frame.
        ids.extend(0..lines.len());
        visible = lines;
    } else {
        let matcher = ui::search::Matcher::new(filter.as_str());
        for (id, line) in lines.into_iter().enumerate() {
            let text = line.to_string();
            if let Some(hit) = cache.find(&matcher, &text) {
                ids.push(id);
                visible.push(ui::search::highlight(&text, &hit.ranges));
            }
        }
    }
    if visible.is_empty() {
        visible.push(Line::raw("没有匹配 · Esc 清除过滤"));
    }
    (ids, visible)
}

fn preserve_line(selected: usize, previous: &[usize], next: &[usize]) -> usize {
    previous
        .get(selected)
        .and_then(|id| next.iter().position(|value| value == id))
        .unwrap_or(0)
}

/// Label/value row; the label column is padded to [`LABEL_WIDTH`] cells.
fn field(label: &str, value: impl Into<String>) -> Line<'static> {
    let pad = LABEL_WIDTH.saturating_sub(text::width(label));
    Line::from(vec![
        Span::styled(
            format!("{label}{}", " ".repeat(pad)),
            Style::default().fg(MUTED),
        ),
        Span::styled(value.into(), Style::default().fg(BRIGHTFG)),
    ])
}

fn render_lines(f: &mut Frame, inner: Rect, lines: Vec<Line<'static>>, focused: bool) {
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let lines = lines
        .into_iter()
        .map(|line| text::clip_line(line, inner.width as usize))
        .take(inner.height as usize)
        .collect::<Vec<_>>();
    f.render_widget(
        Paragraph::new(lines).style(ui::widgets::body_style_for(focused)),
        Rect::new(inner.x, inner.y, inner.width, inner.height),
    );
}

/// Muted footnote card under the main card; the shell keeps the layout honest
/// even when the window only fits a few rows.
fn note_card(f: &mut Frame, area: Rect, lines: &[&str]) {
    if area.width < 4 || area.height < 3 {
        return;
    }
    let inner = ui::card(f, area, "说明", false);
    render_lines(
        f,
        inner,
        lines
            .iter()
            .map(|line| Line::styled((*line).to_owned(), Style::default().fg(MUTED)))
            .collect(),
        false,
    );
}

fn model_path(config: &Config) -> String {
    config
        .model_dir
        .strip_prefix(mayon_voice::home())
        .map(|path| format!("~/{}", path.display()))
        .unwrap_or_else(|_| config.model_dir.display().to_string())
}

fn delivery(status: &serde_json::Value, config: &Config) -> String {
    status["delivery"]
        .as_str()
        .unwrap_or(&config.delivery)
        .to_owned()
}

fn status_error(status: &serde_json::Value) -> String {
    status["error"]
        .as_str()
        .unwrap_or("首次使用先运行 mayon-voice models fetch")
        .to_owned()
}

pub struct Screen {
    config: Config,
    page: usize,
    help: bool,
    filter: TextInput,
    previous_filter: TextInput,
    scroll: usize,
    visible_ids: Vec<usize>,
    cache: SearchCache,
    filtering: bool,
    status: serde_json::Value,
    refreshed: Instant,
    error_until: Option<Instant>,
    tx: tokio::sync::mpsc::Sender<serde_json::Value>,
    rx: tokio::sync::mpsc::Receiver<serde_json::Value>,
    job: Option<tokio::task::JoinHandle<()>>,
    /// Clickable tab rectangles recorded by the last draw.
    tabs: Vec<(Rect, usize)>,
}
impl Screen {
    pub fn new() -> Result<Self> {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        Ok(Self {
            config: Config::load()?,
            page: 0,
            help: false,
            filter: TextInput::default(),
            previous_filter: TextInput::default(),
            scroll: 0,
            visible_ids: Vec::new(),
            cache: SearchCache::default(),
            filtering: false,
            status: serde_json::json!({"phase":"inactive"}),
            refreshed: Instant::now() - Duration::from_secs(1),
            error_until: None,
            tx,
            rx,
            job: None,
            tabs: Vec::new(),
        })
    }
    fn request(&mut self, command: &'static str) {
        if let Some(job) = self.job.take() {
            job.abort();
        }
        let tx = self.tx.clone();
        self.refreshed = Instant::now();
        self.job = Some(tokio::spawn(async move {
            let status = match tokio::task::spawn_blocking(move || {
                client_with_timeout(command, Duration::from_millis(500))
            })
            .await
            {
                Ok(Ok(status)) => status,
                Ok(Err(error)) if command != "status" => {
                    serde_json::json!({"phase":"error","error":format!("语音操作失败：{error}")})
                }
                Err(error) => {
                    serde_json::json!({"phase":"error","error":format!("语音请求失败：{error}")})
                }
                _ => serde_json::json!({"phase":"inactive"}),
            };
            let _ = tx.send(status).await;
        }));
    }
    pub fn tick(&mut self) {
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            self.job = None;
        }
        if self.refreshed.elapsed() >= Duration::from_millis(500) && self.job.is_none() {
            self.request("status");
        }
    }
    pub fn deadline(&self) -> Instant {
        if self.job.is_some() {
            Instant::now() + Duration::from_secs(3600)
        } else {
            self.refreshed + Duration::from_millis(500)
        }
    }
    pub async fn changed(&mut self) -> bool {
        if let Some(mut status) = self.rx.recv().await {
            if status["phase"] == "error" {
                self.error_until = Some(Instant::now() + Duration::from_secs(5));
            } else if self.error_until.is_some_and(|until| Instant::now() < until) {
                status["error"] = self.status["error"].clone();
            }
            let changed = self.status != status;
            self.status = status;
            self.job = None;
            changed
        } else {
            false
        }
    }
    pub fn suspend(&mut self) {
        if let Some(job) = self.job.take() {
            job.abort();
        }
    }
    pub fn resume(&mut self) {
        self.refreshed = Instant::now() - Duration::from_secs(1);
    }
    pub fn editing(&self) -> bool {
        self.filtering
    }
    /// Short right-hand summary for the launcher strip in `mayon-tools`; the
    /// page's own shell shows the engine/device context instead. The phase
    /// color carries through so recording/errors stay recognizable up there.
    pub fn summary(&self) -> Option<Span<'static>> {
        let (mark, label, color) = phase(&self.status);
        Some(Span::styled(
            format!("{mark} {label}"),
            Style::default().fg(dim(color)),
        ))
    }
    /// Five-second error notice that lives in the shell footer.
    fn notice(&self) -> Option<(Tone, String)> {
        let until = self.error_until?;
        if Instant::now() >= until {
            return None;
        }
        Some((Tone::Error, status_error(&self.status)))
    }
    pub fn draw(&mut self, f: &mut Frame, area: Rect) {
        let chrome = ui::Shell::new("语音输入")
            .tabs(&TABS, self.page)
            .context(vec![ui::muted("本地中文识别")])
            .hint(if self.help {
                "? 关闭帮助  ↑/↓ 滚动"
            } else {
                HINT
            })
            .notice(self.notice());
        let layout = ui::shell::shell(f, area, &chrome);
        self.tabs.clear();
        self.tabs.extend(
            layout
                .tab_areas
                .iter()
                .enumerate()
                .map(|(index, rect)| (*rect, index)),
        );
        if layout.too_small {
            return;
        }
        if self.filter.is_empty() {
            self.draw_cards(f, layout.body);
        } else {
            self.draw_filtered(f, layout.body);
        }
        if self.filtering {
            ui::widgets::filter_bar(
                f,
                layout.footer,
                "过滤",
                &self.filter,
                "输入关键字 · Enter 保留 · Esc 取消",
            );
        }
        if self.help {
            ui::modal::help(f, HELP);
        }
    }
    fn draw_cards(&self, f: &mut Frame, body: Rect) {
        if self.page == 0 {
            self.draw_status(f, body);
        } else {
            self.draw_config(f, body);
        }
    }
    fn draw_status(&self, f: &mut Frame, body: Rect) {
        let (mark, label, color) = phase(&self.status);
        // Fixed section heights; whatever is left stays as canvas whitespace
        // instead of stretching a caption section over half the page. The
        // status section spends four rows on chrome, so nine rows keep the five
        // content lines and seven keep the three-line note.
        let note = body.height.saturating_sub(10).min(7);
        let chunks = Layout::vertical([
            Constraint::Length(9),
            Constraint::Length(1),
            Constraint::Length(note),
        ])
        .split(body);
        // Single panel page: bright keyboard ink, but no focus rectangle.
        let inner = ui::card_titled_flat(f, chunks[0], "运行状态", true, None);
        render_lines(
            f,
            inner,
            vec![
                Line::from(vec![
                    Span::styled(mark, Style::default().fg(color)),
                    Span::styled(format!(" {label}"), Style::default().fg(dim(color))),
                    Span::styled("  空格开始或结束", Style::default().fg(MUTED)),
                ]),
                field(
                    "引擎",
                    format!("{} / {}", self.config.engine, self.config.device),
                ),
                field("上屏", delivery(&self.status, &self.config)),
                field("模型", model_path(&self.config)),
                field("提示", status_error(&self.status)),
            ],
            true,
        );
        // On a minimum-size terminal the status section keeps the row budget
        // and the note section is skipped rather than drawing an empty frame.
        if chunks[2].height >= 7 {
            note_card(
                f,
                chunks[2],
                &[
                    "空格 开始或结束录音；录音只暂存在私有 runtime，不保留转写历史。",
                    "首次使用先运行 mayon-voice models fetch 下载模型。",
                    "q 退出界面；录音与守护进程独立运行。",
                ],
            );
        }
    }
    fn draw_config(&self, f: &mut Frame, body: Rect) {
        let note = body.height.saturating_sub(11).min(6);
        let chunks = Layout::vertical([
            Constraint::Length(10),
            Constraint::Length(1),
            Constraint::Length(note),
        ])
        .split(body);
        let inner = ui::card_titled_flat(f, chunks[0], "用户配置 · config.toml", true, None);
        let hotwords = if self.config.hotwords.is_empty() {
            "无".to_owned()
        } else {
            self.config.hotwords.join("、")
        };
        render_lines(
            f,
            inner,
            vec![
                field("模型", model_path(&self.config)),
                field(
                    "设备",
                    format!("{} / {} threads", self.config.device, self.config.threads),
                ),
                field("麦克风", self.config.input_device.clone()),
                field("热词", hotwords),
                field(
                    "AI 润色",
                    if self.config.polish {
                        "开启 · 最多 3s，失败回退"
                    } else {
                        "关闭"
                    },
                ),
                field("空闲退出", format!("{}s", self.config.idle_seconds)),
            ],
            true,
        );
        if chunks[2].height >= 6 {
            note_card(
                f,
                chunks[2],
                &[
                    "配置由用户维护；下次守护进程启动时读取。",
                    "模型目录可用 mayon-voice models fetch 更新。",
                ],
            );
        }
    }
    fn draw_filtered(&mut self, f: &mut Frame, body: Rect) {
        let rows = self.info_lines();
        let total = rows.len();
        let (ids, visible) = filter_lines(rows, &self.filter, &self.cache, false);
        let count = ids.len();
        self.scroll = preserve_line(self.scroll, &self.visible_ids, &ids);
        self.visible_ids = ids;
        let title = format!("语音信息 · /{}", self.filter);
        // Shrink the result card to its content so a one-line match does not
        // leave a full-page empty box behind the modal-style card.
        let height = u16::try_from(count)
            .unwrap_or(u16::MAX)
            .saturating_add(4)
            .min(body.height);
        let area = Rect::new(body.x, body.y, body.width, height);
        let inner = ui::card_titled_flat(
            f,
            area,
            &title,
            self.filtering,
            Some(ui::muted(format!("{count}/{total}"))),
        );
        if inner.width == 0 || inner.height == 0 {
            return;
        }
        if count == 0 {
            ui::empty_state(
                f,
                inner,
                "·",
                "没有匹配",
                "Esc 清除过滤 · / 修改搜索",
                Tone::Info,
            );
            return;
        }
        self.scroll = self.scroll.min(count.saturating_sub(inner.height as usize));
        let lines = visible
            .into_iter()
            .map(|line| text::clip_line(line, inner.width as usize))
            .collect::<Vec<_>>();
        f.render_widget(
            Paragraph::new(lines)
                .style(ui::widgets::body_style_for(self.filtering))
                .scroll((u16::try_from(self.scroll).unwrap_or(u16::MAX), 0)),
            inner,
        );
        // Long filtered pages scroll inside the card; the scrollbar keeps the
        // position visible without stealing a column from the text.
        ui::scrollbar(
            f,
            inner,
            self.scroll,
            count,
            inner.height as usize,
            self.filtering,
        );
    }
    /// Rows the inline filter matches against; they mirror the values shown in
    /// the cards so `/` still finds the same information as before.
    fn info_lines(&self) -> Vec<Line<'static>> {
        let (mark, label, _) = phase(&self.status);
        if self.page == 0 {
            vec![
                Line::raw(format!("{mark} {label}")),
                field(
                    "引擎",
                    format!("{} / {}", self.config.engine, self.config.device),
                ),
                field("上屏", delivery(&self.status, &self.config)),
                field("模型", model_path(&self.config)),
                field("提示", status_error(&self.status)),
            ]
        } else {
            vec![
                field("模型", model_path(&self.config)),
                field(
                    "设备",
                    format!("{} / {} threads", self.config.device, self.config.threads),
                ),
                field("麦克风", self.config.input_device.clone()),
                field("热词", self.config.hotwords.join("、")),
                field(
                    "AI 润色",
                    if self.config.polish {
                        "开启 · 最多 3s，失败回退"
                    } else {
                        "关闭"
                    },
                ),
                field("空闲退出", format!("{}s", self.config.idle_seconds)),
            ]
        }
    }
    pub fn event(&mut self, event: Event) -> bool {
        match event {
            Event::Key(k) if k.kind == event::KeyEventKind::Press => {
                if self.help {
                    if matches!(
                        k.code,
                        KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q')
                    ) {
                        self.help = false;
                    }
                    return false;
                }
                if self.filtering {
                    match k.code {
                        KeyCode::Esc => {
                            self.filtering = false;
                            self.filter = self.previous_filter.clone();
                        }
                        KeyCode::Enter => self.filtering = false,
                        KeyCode::Down => {
                            self.scroll =
                                (self.scroll + 1).min(self.visible_ids.len().saturating_sub(1))
                        }
                        KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
                        _ => {
                            self.filter.handle_key(k);
                        }
                    }
                    return false;
                }
                if k.modifiers
                    .intersects(event::KeyModifiers::CONTROL | event::KeyModifiers::ALT)
                {
                    return false;
                }
                match k.code {
                    KeyCode::Char('q') => return true,
                    KeyCode::Esc if self.help => self.help = false,
                    KeyCode::Esc if !self.filter.is_empty() => {
                        self.filter.clear();
                    }
                    KeyCode::Esc => return true,
                    KeyCode::Down => {
                        self.scroll =
                            (self.scroll + 1).min(self.visible_ids.len().saturating_sub(1))
                    }
                    KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
                    KeyCode::PageDown => {
                        self.scroll =
                            (self.scroll + 8).min(self.visible_ids.len().saturating_sub(1))
                    }
                    KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(8),
                    KeyCode::Home | KeyCode::Char('g') => self.scroll = 0,
                    KeyCode::End | KeyCode::Char('G') => {
                        self.scroll = self.visible_ids.len().saturating_sub(1)
                    }
                    KeyCode::Char('1') => {
                        self.page = 0;
                        self.scroll = 0;
                        self.visible_ids.clear();
                    }
                    KeyCode::Char('2') => {
                        self.page = 1;
                        self.scroll = 0;
                        self.visible_ids.clear();
                    }
                    KeyCode::Char('?') => self.help = !self.help,
                    KeyCode::Char('/') => {
                        self.previous_filter = self.filter.clone();
                        self.filtering = true;
                    }
                    KeyCode::Char(' ') => {
                        self.request("toggle");
                    }
                    _ => {}
                }
            }
            Event::Paste(text) if self.filtering && !self.help => {
                self.filter.paste(&text);
            }
            Event::Mouse(m) => match m.kind {
                MouseEventKind::ScrollDown => {
                    self.scroll = (self.scroll + 1).min(self.visible_ids.len().saturating_sub(1))
                }
                MouseEventKind::ScrollUp => self.scroll = self.scroll.saturating_sub(1),
                MouseEventKind::Down(_) => {
                    if let Some((_, page)) = self
                        .tabs
                        .iter()
                        .find(|(rect, _)| rect.contains((m.column, m.row).into()))
                    {
                        if *page != self.page {
                            self.page = *page;
                            self.scroll = 0;
                            self.visible_ids.clear();
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        };
        false
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        self.suspend();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn help_stays_visible_without_changing_the_retained_query() {
        let cache = SearchCache::default();
        let filter = TextInput::from("无匹配内容");
        let (ids, lines) = filter_lines(
            vec![Line::raw("快捷键"), Line::raw("Esc 关闭帮助")],
            &filter,
            &cache,
            true,
        );
        assert_eq!(ids, vec![0, 1]);
        assert_eq!(lines[0].to_string(), "快捷键");
        assert_eq!(filter.as_str(), "无匹配内容");
    }
    #[test]
    fn dashboard_filter_is_incremental_keeps_line_and_renders_empty() {
        let cache = SearchCache::default();
        let original = || vec![Line::raw("模型 本地"), Line::raw("设备 CPU")];
        let mut filter = TextInput::default();
        let (before, _) = filter_lines(original(), &filter, &cache, false);
        filter.paste("shebei");
        let (after, visible) = filter_lines(original(), &filter, &cache, false);
        assert_eq!(after, vec![1]);
        assert_eq!(preserve_line(1, &before, &after), 0);
        assert!(visible[0].to_string().contains("设备"));
        filter.set("不存在");
        let (empty, lines) = filter_lines(original(), &filter, &cache, false);
        assert!(empty.is_empty());
        assert_eq!(preserve_line(0, &after, &empty), 0);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 8)).unwrap();
        terminal
            .draw(|f| f.render_widget(Paragraph::new(lines.clone()), f.area()))
            .unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
            .replace(' ', "");
        assert!(text.contains("没有匹配"));
        assert!(text.contains("Esc"));
    }
}
