//! Terminal-independent application state, key handling and background events.
//!
//! The event loop owns no drawing: [`crate::tui`] renders this state, a
//! `tokio::select!` loop feeds terminal events and [`AppEvent`]s in, and every
//! network job (model listing, streamed completion, clipboard handoff) reports
//! back over one channel. Streaming is cancelled by aborting the request task;
//! late events are discarded by `(connection generation, request id)` so a
//! cancelled answer can never be resurrected.

use crate::{
    api::{ApiMessage, Client, Usage},
    chat::{Chat, MessageStatus, Role},
    clipboard,
    config::{self, Config, ContextFile, LoadedConfig},
    error::ChatError,
};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind};
use mayon_ui::{
    input::TextInput,
    style::{Notice, Tone},
};
use std::time::{Duration, Instant};
use tokio::{sync::mpsc::UnboundedSender, task::JoinHandle};

/// Streaming footer refresh interval.
const STREAM_TICK: Duration = Duration::from_millis(100);

/// Everything background jobs report to the event loop.
#[derive(Debug)]
pub enum AppEvent {
    /// `GET /v1/models` finished for one connection attempt.
    Models {
        generation: u64,
        result: Result<Vec<String>, ChatError>,
    },
    /// One streamed answer chunk.
    Stream {
        generation: u64,
        request: u64,
        delta: String,
    },
    /// The streamed answer finished, optionally with token usage.
    StreamDone {
        generation: u64,
        request: u64,
        usage: Option<Usage>,
    },
    /// The streamed answer failed.
    StreamError {
        generation: u64,
        request: u64,
        error: ChatError,
    },
    /// Result of a `wl-copy` handoff.
    Copied(Result<(), String>),
}

/// llama-server connection state shown by the header and empty states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    Connecting,
    Ready { models: Vec<String> },
    Failed(ChatError),
}

/// Centered overlays; only one can be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    None,
    Help,
    Quit,
}

struct ActiveStream {
    request: u64,
    index: usize,
    started: Instant,
    handle: JoinHandle<()>,
}

/// Full TUI state.
pub struct App {
    loaded: LoadedConfig,
    context_files: Vec<ContextFile>,
    startup_notice: Option<(Tone, String)>,
    pub connection: Connection,
    client: Option<Client>,
    pub(crate) model: Option<String>,
    pub(crate) chat: Chat,
    pub(crate) input: TextInput,
    stream: Option<ActiveStream>,
    overlay: Overlay,
    notice: Notice,
    quit: bool,
    pub(crate) follow: bool,
    pub(crate) scroll: usize,
    /// Maximum scroll offset and viewport height from the last draw; scrolling
    /// keys clamp against them until the next frame refreshes the numbers.
    pub max_scroll: usize,
    pub page_height: usize,
    connect_generation: u64,
    request_sequence: u64,
}

impl App {
    pub fn new(
        loaded: LoadedConfig,
        context_files: Vec<ContextFile>,
        context_warnings: Vec<String>,
    ) -> Self {
        let startup_notice = config_notice(&loaded, &context_warnings);
        let mut notice = Notice::default();
        if let Some((tone, text)) = &startup_notice {
            notice.set(text.clone(), *tone);
        }
        Self {
            model: loaded.config.model().map(str::to_owned),
            loaded,
            context_files,
            startup_notice,
            connection: Connection::Connecting,
            client: None,
            chat: Chat::default(),
            input: TextInput::default(),
            stream: None,
            overlay: Overlay::None,
            notice,
            quit: false,
            follow: true,
            scroll: 0,
            max_scroll: 0,
            page_height: 1,
            connect_generation: 0,
            request_sequence: 0,
        }
    }

    pub fn config(&self) -> &Config {
        &self.loaded.config
    }

    pub fn loaded(&self) -> &LoadedConfig {
        &self.loaded
    }

    pub fn context_files(&self) -> &[ContextFile] {
        &self.context_files
    }

    pub fn chat(&self) -> &Chat {
        &self.chat
    }

    pub fn input(&self) -> &TextInput {
        &self.input
    }

    pub fn overlay(&self) -> Overlay {
        self.overlay
    }

    pub fn quit(&self) -> bool {
        self.quit
    }

    pub fn notice(&self) -> &Notice {
        &self.notice
    }

    pub fn follow(&self) -> bool {
        self.follow
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    pub fn ready(&self) -> bool {
        matches!(self.connection, Connection::Ready { .. })
    }

    pub fn streaming(&self) -> bool {
        self.stream.is_some()
    }

    /// Model id used for the next request.
    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    pub fn models(&self) -> &[String] {
        match &self.connection {
            Connection::Ready { models } => models,
            _ => &[],
        }
    }

    /// Connect (or reconnect) and fetch `/v1/models`. The current conversation is
    /// kept so a restarted server can continue it.
    pub fn connect(&mut self, tx: &UnboundedSender<AppEvent>) {
        self.connect_generation += 1;
        let generation = self.connect_generation;
        self.connection = Connection::Connecting;
        self.client = None;
        let endpoint = self.config().endpoint().to_owned();
        let tx = tx.clone();
        tokio::spawn(async move {
            let result = async {
                let client = Client::new(&endpoint)?;
                client.models().await
            }
            .await;
            let _ = tx.send(AppEvent::Models { generation, result });
        });
    }

    /// Send the current input as the next user turn.
    pub fn send(&mut self, tx: &UnboundedSender<AppEvent>) -> bool {
        if self.stream.is_some() {
            self.notice
                .set("当前回答还在生成，按 Esc 取消后再发送", Tone::Info);
            return true;
        }
        let prompt = self.input.as_str().trim().to_owned();
        if prompt.is_empty() {
            return false;
        }
        if !self.ready() {
            self.notice
                .set("未连接 llama-server，按 R 重试", Tone::Warning);
            return true;
        }
        let (Some(client), Some(model)) = (self.client.clone(), self.model.clone()) else {
            self.notice
                .set("没有可用模型，按 R 重新连接", Tone::Warning);
            return true;
        };

        self.chat.push_user(prompt);
        let index = self.chat.push_assistant();
        self.input.clear();
        self.follow = true;

        self.request_sequence += 1;
        let request = self.request_sequence;
        let generation = self.connect_generation;
        let mut messages = Vec::new();
        let system = config::system_message(self.config(), &self.context_files);
        if !system.trim().is_empty() {
            messages.push(ApiMessage::system(system));
        }
        messages.extend(self.chat.request_history());

        let tx = tx.clone();
        let handle = tokio::spawn(async move {
            let result = client
                .stream_chat(&messages, &model, |delta| {
                    let _ = tx.send(AppEvent::Stream {
                        generation,
                        request,
                        delta: delta.to_owned(),
                    });
                })
                .await;
            let event = match result {
                Ok(outcome) => AppEvent::StreamDone {
                    generation,
                    request,
                    usage: outcome.usage,
                },
                Err(error) => AppEvent::StreamError {
                    generation,
                    request,
                    error,
                },
            };
            let _ = tx.send(event);
        });
        self.stream = Some(ActiveStream {
            request,
            index,
            started: Instant::now(),
            handle,
        });
        true
    }

    /// Abort the in-flight request and keep the partial answer marked cancelled.
    pub fn cancel(&mut self) -> bool {
        let Some(active) = self.stream.take() else {
            return false;
        };
        active.handle.abort();
        let elapsed = active.started.elapsed();
        self.chat.cancel(active.index, elapsed);
        self.notice.set("已取消当前生成", Tone::Info);
        true
    }

    /// Route one background event. Returns whether the screen changed.
    pub fn on_app_event(&mut self, event: AppEvent) -> bool {
        match event {
            AppEvent::Models { generation, result } => self.on_models(generation, result),
            AppEvent::Stream {
                generation,
                request,
                delta,
            } => {
                let Some(index) = self.current_stream(generation, request) else {
                    return false;
                };
                self.chat.stream_delta(index, &delta);
                true
            }
            AppEvent::StreamDone {
                generation,
                request,
                usage,
            } => {
                let Some(active) = self.take_stream(generation, request) else {
                    return false;
                };
                let elapsed = active.started.elapsed();
                self.chat.finish(active.index, usage, elapsed);
                true
            }
            AppEvent::StreamError {
                generation,
                request,
                error,
            } => {
                let Some(active) = self.take_stream(generation, request) else {
                    return false;
                };
                let elapsed = active.started.elapsed();
                let summary = error.summary().to_owned();
                self.chat.fail(active.index, error.to_string(), elapsed);
                self.notice.set(format!("请求失败：{summary}"), Tone::Error);
                true
            }
            AppEvent::Copied(result) => {
                match result {
                    Ok(()) => self.notice.set("已复制最后一条回答", Tone::Success),
                    Err(error) => self.notice.set(error, Tone::Warning),
                }
                true
            }
        }
    }

    fn on_models(&mut self, generation: u64, result: Result<Vec<String>, ChatError>) -> bool {
        if generation != self.connect_generation {
            return false;
        }
        let models = match result {
            Ok(models) => models,
            Err(error) => {
                self.connection = Connection::Failed(error.clone());
                self.notice.set(error.summary(), Tone::Error);
                return true;
            }
        };
        self.connection = Connection::Ready {
            models: models.clone(),
        };
        match Client::new(self.config().endpoint()) {
            Ok(client) => self.client = Some(client),
            Err(error) => {
                self.connection = Connection::Failed(error.clone());
                self.notice.set(error.summary(), Tone::Error);
                return true;
            }
        }

        let configured = self.config().model().map(str::to_owned);
        match configured {
            Some(configured) => {
                let known = models
                    .iter()
                    .any(|server_model| model_matches(server_model, &configured));
                self.model = Some(configured.clone());
                if known {
                    self.show_connected_notice();
                } else {
                    self.notice.set(
                        format!("配置的模型 {configured} 不在服务列表中，仍将尝试请求"),
                        Tone::Warning,
                    );
                }
            }
            None => {
                self.model = models.first().cloned();
                self.show_connected_notice();
            }
        }
        true
    }

    fn show_connected_notice(&mut self) {
        if let Some((tone, text)) = self.startup_notice.take() {
            self.notice.set(text, tone);
            return;
        }
        match self.models() {
            [model] => self
                .notice
                .set(format!("已连接 llama-server · 模型 {model}"), Tone::Success),
            models => self.notice.set(
                format!("已连接 llama-server · {} 个模型", models.len()),
                Tone::Success,
            ),
        }
    }

    fn current_stream(&self, generation: u64, request: u64) -> Option<usize> {
        if generation != self.connect_generation {
            return None;
        }
        self.stream
            .as_ref()
            .filter(|stream| stream.request == request)
            .map(|stream| stream.index)
    }

    fn take_stream(&mut self, generation: u64, request: u64) -> Option<ActiveStream> {
        self.current_stream(generation, request)?;
        self.stream.take()
    }

    /// Handle a terminal event. Returns whether a redraw is needed.
    pub fn handle_event(
        &mut self,
        event: crossterm::event::Event,
        tx: &UnboundedSender<AppEvent>,
    ) -> bool {
        match event {
            crossterm::event::Event::Key(key) => self.handle_key(key, tx),
            crossterm::event::Event::Paste(text) => self.on_paste(&text),
            crossterm::event::Event::Mouse(mouse) => self.on_mouse(mouse),
            crossterm::event::Event::Resize(..) => true,
            crossterm::event::Event::FocusGained | crossterm::event::Event::FocusLost => false,
        }
    }

    /// Key handling: overlays first, then chat-scoped guidance, then the input.
    pub fn handle_key(&mut self, key: KeyEvent, tx: &UnboundedSender<AppEvent>) -> bool {
        if key.kind == KeyEventKind::Release {
            return false;
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && matches!(key.code, KeyCode::Char('c' | 'C')) {
            match self.overlay {
                Overlay::Quit => self.quit = true,
                _ => self.overlay = Overlay::Quit,
            }
            return true;
        }
        match self.overlay {
            Overlay::Help => {
                if matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?')) {
                    self.overlay = Overlay::None;
                }
                true
            }
            Overlay::Quit => {
                match key.code {
                    KeyCode::Esc | KeyCode::Char('n' | 'N') => self.overlay = Overlay::None,
                    KeyCode::Enter | KeyCode::Char('y' | 'Y') => self.quit = true,
                    _ => {}
                }
                true
            }
            Overlay::None => self.handle_chat_key(key, tx),
        }
    }

    fn handle_chat_key(&mut self, key: KeyEvent, tx: &UnboundedSender<AppEvent>) -> bool {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if !self.ready() {
            // The input row is hidden while connecting/failed, so typing must not
            // fill an invisible field; only retry and help are useful here.
            return match key.code {
                KeyCode::Char('R') => {
                    self.connect(tx);
                    true
                }
                KeyCode::Char('?') => {
                    self.overlay = Overlay::Help;
                    true
                }
                _ => false,
            };
        }
        match key.code {
            KeyCode::Esc => self.cancel(),
            KeyCode::Up => self.scroll_by(-1),
            KeyCode::Down => self.scroll_by(1),
            KeyCode::PageUp => self.scroll_by(-(self.page_height.max(1) as i64)),
            KeyCode::PageDown => self.scroll_by(self.page_height.max(1) as i64),
            KeyCode::Home if control => {
                self.follow = false;
                self.scroll = 0;
                true
            }
            KeyCode::End if control => {
                self.follow = true;
                true
            }
            KeyCode::Enter => self.send(tx),
            KeyCode::Char('?') if self.input.is_empty() => {
                self.overlay = Overlay::Help;
                true
            }
            KeyCode::Char('c') if self.input.is_empty() => self.copy_last_answer(tx),
            KeyCode::Char('y') if control => self.copy_last_answer(tx),
            KeyCode::Char('R')
                if self.input.is_empty() && matches!(self.connection, Connection::Failed(_)) =>
            {
                self.connect(tx);
                true
            }
            _ => self.input.handle_key(key),
        }
    }

    fn copy_last_answer(&mut self, tx: &UnboundedSender<AppEvent>) -> bool {
        let Some(text) = self.chat.last_answer().map(str::to_owned) else {
            self.notice.set("还没有可复制的回答", Tone::Info);
            return true;
        };
        let tx = tx.clone();
        std::thread::spawn(move || {
            let result = clipboard::copy(&text);
            let _ = tx.send(AppEvent::Copied(result));
        });
        true
    }

    pub fn on_paste(&mut self, text: &str) -> bool {
        if self.overlay != Overlay::None {
            return false;
        }
        self.input.paste(text)
    }

    pub fn on_mouse(&mut self, mouse: MouseEvent) -> bool {
        if self.overlay != Overlay::None {
            return false;
        }
        match mouse.kind {
            MouseEventKind::ScrollUp => self.scroll_by(-3),
            MouseEventKind::ScrollDown => self.scroll_by(3),
            _ => false,
        }
    }

    /// Notice expiry and the streaming elapsed-time redraw.
    pub fn on_tick(&mut self) -> bool {
        let expired = self.notice.expire();
        expired || self.stream.is_some()
    }

    pub fn deadline(&self) -> Instant {
        let now = Instant::now();
        let mut deadline = now + Duration::from_secs(3600);
        if self.stream.is_some() {
            deadline = deadline.min(now + STREAM_TICK);
        }
        if let Some(notice) = self.notice.deadline() {
            deadline = deadline.min(notice);
        }
        deadline
    }

    fn scroll_by(&mut self, delta: i64) -> bool {
        if delta < 0 {
            if self.follow {
                self.follow = false;
                self.scroll = self.max_scroll;
            }
            self.scroll = self
                .scroll
                .saturating_sub(usize::try_from(delta.unsigned_abs()).unwrap_or(usize::MAX));
        } else {
            self.scroll = self
                .scroll
                .saturating_add(usize::try_from(delta).unwrap_or(usize::MAX))
                .min(self.max_scroll);
            if self.scroll >= self.max_scroll {
                self.follow = true;
            }
        }
        true
    }

    /// Footer state: tone symbol + Chinese status word + elapsed time.
    pub fn footer_status(&self, now: Instant) -> (Tone, String) {
        if let Some(stream) = &self.stream {
            return (
                Tone::Action,
                format!(
                    "生成中 · {}",
                    format_elapsed(now.saturating_duration_since(stream.started))
                ),
            );
        }
        match &self.connection {
            Connection::Connecting => (Tone::Info, "正在连接 llama-server…".to_owned()),
            Connection::Failed(_) => (Tone::Error, "未连接 llama-server".to_owned()),
            Connection::Ready { .. } => {
                let Some(stats) = self.chat.last_stats() else {
                    return (Tone::Info, "就绪".to_owned());
                };
                let elapsed = format_elapsed(stats.elapsed);
                let status = self
                    .chat
                    .messages()
                    .iter()
                    .rev()
                    .find(|message| message.role == Role::Assistant)
                    .map(|message| &message.status);
                match status {
                    Some(MessageStatus::Cancelled) => {
                        (Tone::Warning, format!("已取消 · {elapsed}"))
                    }
                    Some(MessageStatus::Failed(_)) => {
                        (Tone::Error, format!("请求失败 · {elapsed}"))
                    }
                    _ => (Tone::Success, format!("完成 · {elapsed}")),
                }
            }
        }
    }

    /// Token usage of the last finished request, when the server reported it.
    pub fn footer_usage(&self) -> Option<String> {
        if self.stream.is_some() {
            return None;
        }
        self.chat
            .last_stats()
            .and_then(|stats| stats.usage)
            .and_then(|usage| usage.summary())
    }

    pub fn help_text(&self) -> String {
        let config_path = self
            .loaded
            .path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "未找到，使用默认配置".to_owned());
        let models = if self.models().is_empty() {
            "尚未连接".to_owned()
        } else {
            self.models().join("\n")
        };
        let context = if self.context_files.is_empty() {
            "无".to_owned()
        } else {
            format!("{} 个", self.context_files.len())
        };
        format!(
            "按键
  Enter           发送（生成中不会重复发送）
  Esc             取消当前生成
  ↑↓ PgUp PgDn    滚动对话；Ctrl+Home 顶部，Ctrl+End 底部
  c / Ctrl+Y      复制最后一条回答（wl-copy）
  ?               帮助
  Ctrl+C          退出确认

服务
  endpoint        {endpoint}
  配置文件        {config_path}（只读）
  模型            {models}
  上下文文件      {context}

隐私
  只连接本机 llama.cpp；不发送 API key，无遥测，不访问公网服务。",
            endpoint = self.config().endpoint(),
        )
    }
}

fn config_notice(loaded: &LoadedConfig, context_warnings: &[String]) -> Option<(Tone, String)> {
    if loaded.is_warning() {
        if let Some(text) = loaded.notice() {
            return Some((Tone::Warning, text));
        }
    }
    if let Some(warning) = context_warnings.first() {
        return Some((Tone::Warning, warning.clone()));
    }
    loaded.notice().map(|text| (Tone::Info, text))
}

/// Loose server-model matching: llama-server may report a full GGUF path while
/// the configuration names only the file, or vice versa.
pub fn model_matches(server_id: &str, configured: &str) -> bool {
    fn basename(value: &str) -> &str {
        value
            .rsplit(['/', '\\'])
            .next()
            .filter(|name| !name.is_empty())
            .unwrap_or(value)
    }
    server_id == configured || basename(server_id) == basename(configured)
}

/// Human-readable duration: `850ms`, `2.4s`, `42s`, `1m 05s`.
pub fn format_elapsed(elapsed: Duration) -> String {
    let millis = elapsed.as_millis();
    if millis < 1000 {
        return format!("{millis}ms");
    }
    let seconds = elapsed.as_secs_f64();
    if seconds < 10.0 {
        return format!("{seconds:.1}s");
    }
    if seconds < 60.0 {
        return format!("{seconds:.0}s");
    }
    let total = elapsed.as_secs();
    format!("{}m {:02}s", total / 60, total % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ConfigSource;
    use crossterm::event::KeyEvent;
    use std::path::PathBuf;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn control(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::CONTROL)
    }

    fn loaded(config: Config) -> LoadedConfig {
        LoadedConfig {
            config,
            source: ConfigSource::Defaults,
        }
    }

    fn channel() -> (
        UnboundedSender<AppEvent>,
        tokio::sync::mpsc::UnboundedReceiver<AppEvent>,
    ) {
        tokio::sync::mpsc::unbounded_channel()
    }

    fn ready_app(models: &[&str], model: Option<&str>) -> App {
        let mut app = App::new(loaded(Config::default()), Vec::new(), Vec::new());
        app.connect_generation = 1;
        app.connection = Connection::Ready {
            models: models.iter().map(|model| (*model).to_owned()).collect(),
        };
        app.client = Some(Client::new("http://127.0.0.1:9").unwrap());
        app.model = model.map(str::to_owned);
        app
    }

    #[test]
    fn elapsed_formatting_scales_from_milliseconds_to_minutes() {
        assert_eq!(format_elapsed(Duration::from_millis(0)), "0ms");
        assert_eq!(format_elapsed(Duration::from_millis(850)), "850ms");
        assert_eq!(format_elapsed(Duration::from_millis(2400)), "2.4s");
        assert_eq!(format_elapsed(Duration::from_secs(42)), "42s");
        assert_eq!(format_elapsed(Duration::from_secs(65)), "1m 05s");
    }

    #[test]
    fn server_model_matching_accepts_paths_and_basenames() {
        assert!(model_matches("m.gguf", "m.gguf"));
        assert!(model_matches(
            "/home/mayon/.local/share/llama-cpp/m.gguf",
            "m.gguf"
        ));
        assert!(model_matches("m.gguf", "/tmp/models/m.gguf"));
        assert!(!model_matches("other.gguf", "m.gguf"));
    }

    #[test]
    fn ctrl_c_asks_for_confirmation_and_escape_cancels_it() {
        let (tx, _rx) = channel();
        let mut app = App::new(loaded(Config::default()), Vec::new(), Vec::new());
        assert!(app.handle_key(control(KeyCode::Char('c')), &tx));
        assert_eq!(app.overlay(), Overlay::Quit);
        assert!(!app.quit());
        assert!(app.handle_key(key(KeyCode::Esc), &tx));
        assert_eq!(app.overlay(), Overlay::None);
        assert!(!app.quit());

        app.handle_key(control(KeyCode::Char('c')), &tx);
        assert!(app.handle_key(key(KeyCode::Char('y')), &tx));
        assert!(app.quit());
    }

    #[test]
    fn help_overlay_opens_with_question_mark_and_closes() {
        let (tx, _rx) = channel();
        let mut app = App::new(loaded(Config::default()), Vec::new(), Vec::new());
        assert!(app.handle_key(key(KeyCode::Char('?')), &tx));
        assert_eq!(app.overlay(), Overlay::Help);
        assert!(app.handle_key(key(KeyCode::Esc), &tx));
        assert_eq!(app.overlay(), Overlay::None);
    }

    #[tokio::test]
    async fn typing_letters_reaches_the_input_while_empty_special_keys_do_not() {
        let (tx, _rx) = channel();
        let mut app = ready_app(&["m.gguf"], Some("m.gguf"));
        assert!(app.handle_key(key(KeyCode::Char('h')), &tx));
        assert!(app.handle_key(key(KeyCode::Char('i')), &tx));
        assert_eq!(app.input().as_str(), "hi");
        // Once typing, `?` is inserted instead of opening help.
        app.handle_key(key(KeyCode::Char('?')), &tx);
        assert_eq!(app.input().as_str(), "hi?");
        assert_eq!(app.overlay(), Overlay::None);
        // Enter sends and clears the input.
        assert!(app.send(&tx));
        assert_eq!(app.input().as_str(), "");
        assert_eq!(app.chat().messages().len(), 2);
        assert!(app.streaming());
        app.cancel();
    }

    #[test]
    fn enter_with_empty_input_does_nothing() {
        let (tx, _rx) = channel();
        let mut app = ready_app(&["m.gguf"], Some("m.gguf"));
        assert!(!app.handle_key(key(KeyCode::Enter), &tx));
        assert!(app.chat().messages().is_empty());
    }

    #[test]
    fn sending_requires_a_ready_connection_and_model() {
        let (tx, _rx) = channel();
        let mut app = App::new(loaded(Config::default()), Vec::new(), Vec::new());
        app.input.set("你好");
        assert!(app.send(&tx));
        assert!(app.chat().messages().is_empty());
        assert_eq!(app.input().as_str(), "你好");
        assert!(app.notice().visible().is_some());
    }

    #[test]
    fn stale_stream_events_are_discarded() {
        let (tx, _rx) = channel();
        let mut app = ready_app(&["m.gguf"], Some("m.gguf"));
        // No active stream: late events from an aborted request must be ignored.
        assert!(!app.on_app_event(AppEvent::Stream {
            generation: app.connect_generation,
            request: 1,
            delta: "late".to_owned(),
        }));
        assert!(!app.on_app_event(AppEvent::StreamDone {
            generation: app.connect_generation,
            request: 1,
            usage: None,
        }));
        assert!(app.chat().messages().is_empty());
        let _ = tx;
    }

    #[tokio::test]
    async fn models_event_selects_the_configured_or_first_model() {
        let (tx, _rx) = channel();
        let mut app = App::new(loaded(Config::default()), Vec::new(), Vec::new());
        app.connect_generation = 1;
        assert!(app.on_app_event(AppEvent::Models {
            generation: 1,
            result: Ok(vec!["first.gguf".to_owned(), "second.gguf".to_owned()]),
        }));
        assert!(app.ready());
        assert_eq!(app.model(), Some("first.gguf"));
        assert_eq!(app.models().len(), 2);
        let _ = tx;
    }

    #[tokio::test]
    async fn mismatched_configured_model_produces_a_warning_notice() {
        let config = Config::parse("model = \"configured.gguf\"").unwrap();
        let mut app = App::new(loaded(config), Vec::new(), Vec::new());
        app.connect_generation = 1;
        app.on_app_event(AppEvent::Models {
            generation: 1,
            result: Ok(vec!["other.gguf".to_owned()]),
        });
        assert_eq!(app.model(), Some("configured.gguf"));
        let (_, tone) = app.notice().visible().unwrap();
        assert_eq!(tone, Tone::Warning);
        assert!(app.notice().visible().unwrap().0.contains("不在服务列表"));
    }

    #[tokio::test]
    async fn failed_models_event_keeps_the_connection_in_an_error_state() {
        let mut app = App::new(loaded(Config::default()), Vec::new(), Vec::new());
        app.connect_generation = 1;
        app.on_app_event(AppEvent::Models {
            generation: 1,
            result: Err(ChatError::Connect {
                endpoint: "http://127.0.0.1:8080".to_owned(),
                detail: "refused".to_owned(),
            }),
        });
        assert!(matches!(app.connection, Connection::Failed(_)));
        assert_eq!(app.notice().visible().unwrap().1, Tone::Error);
    }

    #[test]
    fn footer_reports_completion_elapsed_and_usage() {
        let mut app = ready_app(&["m.gguf"], Some("m.gguf"));
        app.chat.push_user("问");
        let index = app.chat.push_assistant();
        app.chat.stream_delta(index, "答");
        app.chat.finish(
            index,
            Some(Usage {
                prompt_tokens: Some(10),
                completion_tokens: Some(4),
                total_tokens: Some(14),
            }),
            Duration::from_millis(1500),
        );
        let (tone, status) = app.footer_status(Instant::now());
        assert_eq!(tone, Tone::Success);
        assert_eq!(status, "完成 · 1.5s");
        assert_eq!(app.footer_usage().as_deref(), Some("10+4 tok（共 14）"));
    }

    #[test]
    fn footer_hides_usage_when_the_server_reports_none() {
        let mut app = ready_app(&["m.gguf"], Some("m.gguf"));
        app.chat.push_user("问");
        let index = app.chat.push_assistant();
        app.chat.finish(index, None, Duration::from_secs(2));
        assert_eq!(app.footer_usage(), None);
        assert_eq!(app.footer_status(Instant::now()).1, "完成 · 2.0s");
    }

    #[test]
    fn scrolling_clamps_and_restores_follow_mode_at_the_bottom() {
        let mut app = ready_app(&["m.gguf"], Some("m.gguf"));
        app.max_scroll = 5;
        app.page_height = 10;
        assert!(app.scroll() == 0 && app.follow());

        // Scrolling up leaves follow mode and starts from the bottom.
        assert!(app.handle_key(key(KeyCode::Up), &channel().0));
        assert!(!app.follow());
        assert_eq!(app.scroll(), 4);

        assert!(app.handle_key(key(KeyCode::PageDown), &channel().0));
        assert!(app.follow());
        assert_eq!(app.scroll(), 5);

        assert!(app.handle_key(control(KeyCode::Home), &channel().0));
        assert_eq!(app.scroll(), 0);
        assert!(!app.follow());
    }

    #[test]
    fn quit_confirmation_mentions_streaming_state_only_in_the_tui() {
        let app = App::new(loaded(Config::default()), Vec::new(), Vec::new());
        assert!(!app.streaming());
        assert!(!app.quit());
        assert!(app.config().endpoint().starts_with("http://127.0.0.1"));
    }

    #[tokio::test]
    async fn typing_is_ignored_while_disconnected_and_r_reconnects() {
        let (tx, _rx) = channel();
        let mut app = App::new(loaded(Config::default()), Vec::new(), Vec::new());
        let generation = app.connect_generation;
        assert!(!app.handle_key(key(KeyCode::Char('x')), &tx));
        assert_eq!(app.input().as_str(), "");
        assert!(app.handle_key(key(KeyCode::Char('R')), &tx));
        assert_eq!(app.connect_generation, generation + 1);
        assert_eq!(app.input().as_str(), "");
    }

    #[test]
    fn help_text_includes_configuration_and_privacy_facts() {
        let mut app = ready_app(&["m.gguf"], Some("m.gguf"));
        app.loaded.source =
            ConfigSource::File(PathBuf::from("/home/mayon/.config/mayon-ai/config.toml"));
        let help = app.help_text();
        assert!(help.contains("/home/mayon/.config/mayon-ai/config.toml"));
        assert!(help.contains("http://127.0.0.1:8080"));
        assert!(help.contains("m.gguf"));
        assert!(help.contains("API key"));
        assert!(help.contains("无遥测"));
    }
}
