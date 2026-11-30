//! Event-driven TUI state, key handling and background queries.
//!
//! The first frame never waits for restic: [`App::start`] spawns one blocking
//! query on the tokio runtime and draws a loading state, then applies the result
//! through a channel. Drawing happens only when the state changed, the query is
//! aborted on `FocusLost` and restarted on `FocusGained`, and there is no fixed
//! frame-rate loop. Tests inject a finished [`Overview`] and never spawn a job.

use std::{io, path::Path, time::Instant};

use crossterm::event::{Event, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use futures_util::StreamExt;
use mayon_ui::style::{Notice, Tone};
use tokio::{
    sync::mpsc,
    task::{JoinError, JoinHandle},
};

use crate::{
    config::{self, LoadedConfig},
    report::{self, Overview, SnapshotRow, Status},
    runner::SystemRunner,
    ui,
};

/// A snapshot detail overlay body built when the user presses Enter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Detail {
    pub title: String,
    pub body: String,
}

type JobResult = (u64, Overview);

pub struct App {
    pub(crate) loaded: LoadedConfig,
    pub(crate) program: String,
    pub(crate) overview: Option<Overview>,
    pub(crate) loading: bool,
    pub(crate) selected: usize,
    pub(crate) detail: Option<Detail>,
    pub(crate) detail_scroll: u16,
    pub(crate) help: bool,
    pub(crate) notice: Notice,
    pub(crate) quit: bool,
    pub(crate) dirty: bool,
    active: bool,
    epoch: u64,
    pending_notice: bool,
    job: Option<JoinHandle<()>>,
    tx: mpsc::UnboundedSender<JobResult>,
    rx: mpsc::UnboundedReceiver<JobResult>,
}

impl App {
    pub fn new(loaded: LoadedConfig, program: impl Into<String>) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        Self {
            loaded,
            program: program.into(),
            overview: None,
            loading: false,
            selected: 0,
            detail: None,
            detail_scroll: 0,
            help: false,
            notice: Notice::default(),
            quit: false,
            dirty: true,
            active: false,
            epoch: 0,
            pending_notice: false,
            job: None,
            tx,
            rx,
        }
    }

    /// Test constructor: install a finished overview without a background job.
    #[cfg(test)]
    pub(crate) fn with_overview(
        loaded: LoadedConfig,
        program: impl Into<String>,
        overview: Overview,
    ) -> Self {
        let mut app = Self::new(loaded, program);
        app.overview = Some(overview);
        app
    }

    /// Start (or resume) work and request a frame.
    pub fn start(&mut self) {
        self.active = true;
        self.dirty = true;
        if self.overview.is_none() {
            self.request();
        }
    }

    /// `FocusLost`: abort the in-flight query. Completed data is kept, so a
    /// resumed window does not refetch history it already has.
    pub fn suspend(&mut self) {
        self.active = false;
        self.epoch = self.epoch.wrapping_add(1);
        if let Some(job) = self.job.take() {
            job.abort();
        }
        self.loading = false;
        while self.rx.try_recv().is_ok() {}
    }

    pub fn tick(&mut self) {
        if self.notice.expire() {
            self.dirty = true;
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.notice.deadline()
    }

    /// Await the next background completion. Results are applied on the UI task,
    /// never drawn from a worker.
    pub async fn wait_for_result(&mut self) {
        if let Some((epoch, overview)) = self.rx.recv().await {
            self.apply(epoch, overview);
        }
    }

    pub fn key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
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
            KeyCode::Char('r') | KeyCode::Char('R') => self.refresh(),
            KeyCode::Char('j') | KeyCode::Down => self.move_selection(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_selection(-1),
            KeyCode::PageDown => self.move_selection(8),
            KeyCode::PageUp => self.move_selection(-8),
            KeyCode::Home | KeyCode::Char('g') => {
                self.selected = 0;
                self.dirty = true;
            }
            KeyCode::End | KeyCode::Char('G') => {
                self.selected = self.rows().saturating_sub(1);
                self.dirty = true;
            }
            KeyCode::Enter => self.open_detail(),
            _ => {}
        }
    }

    fn refresh(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        if let Some(job) = self.job.take() {
            job.abort();
        }
        while self.rx.try_recv().is_ok() {}
        self.loading = false;
        // The user may have fixed the config file while the TUI was open.
        self.reload_config();
        self.pending_notice = true;
        self.dirty = true;
        self.request();
    }

    fn reload_config(&mut self) {
        let path = self
            .loaded
            .path()
            .map(Path::to_path_buf)
            .or_else(config::default_path);
        self.loaded = LoadedConfig::load_from(path);
    }

    fn request(&mut self) {
        if !self.active || self.job.is_some() {
            return;
        }
        self.loading = true;
        self.dirty = true;
        let loaded = self.loaded.clone();
        let program = self.program.clone();
        let epoch = self.epoch;
        let tx = self.tx.clone();
        self.job = Some(tokio::spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                report::collect(&loaded, &program, &SystemRunner, report::now_epoch())
            })
            .await;
            let overview = match result {
                Ok(overview) => overview,
                Err(error) => internal_failure(&error, report::now_epoch()),
            };
            let _ = tx.send((epoch, overview));
        }));
    }

    fn apply(&mut self, epoch: u64, overview: Overview) {
        if epoch != self.epoch {
            return;
        }
        self.loading = false;
        self.job = None;
        let status = overview.status;
        self.overview = Some(overview);
        self.selected = self.selected.min(self.rows().saturating_sub(1));
        if self.pending_notice {
            self.pending_notice = false;
            let (text, tone) = if status == Status::Ok {
                ("已刷新", Tone::Success)
            } else {
                ("刷新后仍无法读取仓库", Tone::Error)
            };
            self.notice.set(text, tone);
        }
        self.dirty = true;
    }

    fn rows(&self) -> usize {
        self.overview
            .as_ref()
            .filter(|overview| overview.status == Status::Ok)
            .map_or(0, |overview| overview.snapshots.len())
    }

    fn move_selection(&mut self, delta: i32) {
        let rows = self.rows();
        if rows == 0 {
            return;
        }
        let next = i64::try_from(self.selected).unwrap_or(0) + i64::from(delta);
        self.selected = usize::try_from(next.clamp(0, rows.saturating_sub(1) as i64)).unwrap_or(0);
        self.dirty = true;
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
        let Some(overview) = &self.overview else {
            return;
        };
        let Some(snapshot) = overview.snapshots.get(self.selected) else {
            return;
        };
        self.detail = Some(snapshot_detail(snapshot, report::now_epoch()));
        self.detail_scroll = 0;
        self.dirty = true;
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            job.abort();
        }
    }
}

fn internal_failure(error: &JoinError, now: i64) -> Overview {
    let loaded = LoadedConfig {
        config: config::Config::default(),
        state: config::ConfigState::Defaults,
    };
    report::internal_failure(&loaded, &error.to_string(), now)
}

/// Body of the snapshot detail overlay. The age is computed against `now` when
/// the overlay opens; a refresh cannot change an open overlay.
pub(crate) fn snapshot_detail(snapshot: &SnapshotRow, now: i64) -> Detail {
    let age = report::age_label(report::live_age(snapshot.epoch, now));
    let hostname = match (&snapshot.hostname, &snapshot.username) {
        (Some(host), Some(user)) => format!("{host}（用户 {user}）"),
        (Some(host), None) => host.clone(),
        (None, Some(user)) => format!("（用户 {user}）"),
        (None, None) => "—".to_owned(),
    };
    let mut body = vec![
        format!("时间      {}（{}）", snapshot.time_label(), age),
        format!("主机      {hostname}"),
        format!("标签      {}", snapshot.tags_label()),
        format!("路径      {}", paths_label(snapshot)),
        format!("短 ID     {}", snapshot.short_label()),
        format!("完整 ID   {}", snapshot.id.as_deref().unwrap_or("—")),
        format!(
            "restic    {}",
            snapshot.program_version.as_deref().unwrap_or("—")
        ),
    ];
    if snapshot.time.is_empty() {
        body.push("原始时间  （restic 未报告）".to_owned());
    } else if snapshot.epoch.is_none() {
        body.push(format!("原始时间  {}", snapshot.time));
    }
    Detail {
        title: format!("快照 {}", snapshot.short_label()),
        body: body.join("\n"),
    }
}

fn paths_label(snapshot: &SnapshotRow) -> String {
    if snapshot.paths.is_empty() {
        "—".to_owned()
    } else {
        snapshot.paths.join("  ")
    }
}

/// Run the interactive TUI until the user quits.
pub async fn run(loaded: LoadedConfig, program: String) -> io::Result<()> {
    let mut app = App::new(loaded, program);
    let (mut terminal, _guard) = mayon_ui::terminal()?;
    let mut events = EventStream::new();
    let mut focused = true;
    app.start();
    while !app.quit {
        app.tick();
        if app.dirty && focused {
            terminal.draw(|frame| ui::draw(frame, &mut app))?;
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
            _ = app.wait_for_result() => {}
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
    use crate::{
        report::{Status, VERSION},
        test_support::{loaded_config, output_failed, output_ok, snapshots_json, TempDir},
    };
    use crossterm::event::KeyEvent;

    fn app_with_ok_overview(now: i64) -> App {
        let loaded = loaded_config("/mnt/backup/restic");
        // The report itself is tested elsewhere; build it through the real
        // collector with a fixture runner.
        let runner = crate::test_support::FixtureRunner::ok(
            snapshots_json(&[
                (now - 600, "nixos-btw", &["home"]),
                (now - 7_200, "old-laptop", &["home"]),
            ]),
            r#"{"total_size":1024,"total_file_count":7}"#.to_owned(),
            crate::test_support::DF_OUTPUT.to_owned(),
        );
        let overview = report::collect(&loaded, "restic", &runner, now);
        App::with_overview(loaded, "restic", overview)
    }

    fn key(app: &mut App, code: KeyCode) {
        app.key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    #[test]
    fn selection_stays_in_range_and_wraps_at_the_edges() {
        let now = report::now_epoch();
        let mut app = app_with_ok_overview(now);
        assert_eq!(app.rows(), 2);
        key(&mut app, KeyCode::Char('j'));
        assert_eq!(app.selected, 1);
        key(&mut app, KeyCode::Char('j'));
        assert_eq!(app.selected, 1, "selection must not run past the last row");
        key(&mut app, KeyCode::Char('k'));
        assert_eq!(app.selected, 0);
        key(&mut app, KeyCode::End);
        assert_eq!(app.selected, 1);
        key(&mut app, KeyCode::Home);
        assert_eq!(app.selected, 0);
        key(&mut app, KeyCode::PageDown);
        assert_eq!(app.selected, 1);
        key(&mut app, KeyCode::PageUp);
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn enter_opens_a_snapshot_detail_and_escape_closes_it_before_quitting() {
        let now = report::now_epoch();
        let mut app = app_with_ok_overview(now);
        key(&mut app, KeyCode::Enter);
        let detail = app.detail.as_ref().expect("detail overlay");
        assert!(detail.title.contains("快照"), "{}", detail.title);
        assert!(detail.body.contains("nixos-btw"), "{}", detail.body);
        assert!(detail.body.contains("home"), "{}", detail.body);
        key(&mut app, KeyCode::Char('j'));
        assert_eq!(app.detail_scroll, 1);
        key(&mut app, KeyCode::Esc);
        assert!(app.detail.is_none());
        assert!(!app.quit);
        key(&mut app, KeyCode::Esc);
        assert!(app.quit);
    }

    #[test]
    fn enter_without_rows_does_nothing() {
        let loaded = loaded_config("/mnt/backup/restic");
        let runner = crate::test_support::FixtureRunner::ok(
            "[]".to_owned(),
            "{}".to_owned(),
            crate::test_support::DF_OUTPUT.to_owned(),
        );
        let now = report::now_epoch();
        let overview = report::collect(&loaded, "restic", &runner, now);
        let mut app = App::with_overview(loaded, "restic", overview);
        key(&mut app, KeyCode::Enter);
        assert!(app.detail.is_none());
        key(&mut app, KeyCode::Char('j'));
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn help_overlay_closes_without_quitting() {
        let mut app = app_with_ok_overview(report::now_epoch());
        key(&mut app, KeyCode::Char('?'));
        assert!(app.help);
        key(&mut app, KeyCode::Char('j'));
        assert!(app.help, "help swallows navigation keys");
        key(&mut app, KeyCode::Esc);
        assert!(!app.help);
        assert!(!app.quit);
    }

    #[test]
    fn control_c_always_quits() {
        let mut app = app_with_ok_overview(report::now_epoch());
        app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(app.quit);
    }

    #[test]
    fn focus_loss_aborts_the_query_and_keeps_completed_data() {
        let mut app = app_with_ok_overview(report::now_epoch());
        app.start();
        app.suspend();
        assert!(!app.active);
        assert!(!app.loading);
        assert!(app.overview.is_some(), "completed data survives focus loss");
    }

    #[tokio::test]
    async fn refresh_reloads_the_config_and_requests_a_new_query() {
        let temp = TempDir::new("app-refresh");
        let path = temp.write(
            "config.toml",
            "repo = \"/mnt/backup/restic\"\nnewest_max_age_hours = 48\n",
        );
        let loaded = LoadedConfig::load_from_parts(Some(path), None);
        let snapshot = snapshots_json(&[(report::now_epoch() - 60, "nixos-btw", &["home"])]);
        let runner = crate::test_support::FixtureRunner::ok(
            snapshot,
            "{}".to_owned(),
            crate::test_support::DF_OUTPUT.to_owned(),
        );
        let now = report::now_epoch();
        let overview = report::collect(&loaded, "restic", &runner, now);
        let mut app = App::with_overview(loaded, "restic", overview);
        app.start();
        key(&mut app, KeyCode::Char('r'));
        assert!(app.loading);
        assert!(app.pending_notice);
        app.suspend();
    }

    #[tokio::test]
    async fn refresh_on_an_unconfigured_app_stays_unconfigured() {
        let temp = TempDir::new("app-refresh-missing");
        let path = temp.child("config.toml");
        let loaded = LoadedConfig::load_from_parts(Some(path), None);
        let runner = crate::test_support::FixtureRunner::with_snapshots(Ok(output_ok("[]")));
        let overview = report::collect(&loaded, "restic", &runner, report::now_epoch());
        assert_eq!(overview.status, Status::Unconfigured);
        let mut app = App::with_overview(loaded, "restic", overview);
        app.start();
        key(&mut app, KeyCode::Char('r'));
        assert!(app.loading);
        app.suspend();
    }

    #[test]
    fn snapshot_detail_handles_missing_fields() {
        let mut snapshot = SnapshotRow {
            id: None,
            short_id: None,
            time: String::new(),
            epoch: None,
            age_seconds: None,
            hostname: None,
            username: None,
            tags: Vec::new(),
            paths: Vec::new(),
            program_version: None,
        };
        let detail = snapshot_detail(&snapshot, 1_800_000_000);
        assert_eq!(detail.title, "快照 快照");
        assert!(detail.body.contains("—"), "{}", detail.body);
        assert!(detail.body.contains("原始时间"), "{}", detail.body);
        snapshot.time = "not a timestamp".to_owned();
        let detail = snapshot_detail(&snapshot, 1_800_000_000);
        assert!(detail.body.contains("not a timestamp"), "{}", detail.body);
    }

    #[test]
    fn unconfigured_overviews_have_no_selectable_rows() {
        let loaded = loaded_config("");
        let mut app = App::with_overview(
            loaded,
            "restic",
            report::Overview {
                version: VERSION,
                generated_at: 0,
                config: report::ConfigInfo {
                    path: None,
                    state: "missing".to_owned(),
                    error: None,
                    repo: None,
                    password_file: None,
                    host: None,
                    newest_max_age_hours: 48,
                },
                status: Status::Unconfigured,
                error: None,
                repository: None,
                snapshots: Vec::new(),
                warnings: Vec::new(),
            },
        );
        assert_eq!(app.rows(), 0);
        key(&mut app, KeyCode::Char('j'));
        assert_eq!(app.selected, 0);
        key(&mut app, KeyCode::Enter);
        assert!(app.detail.is_none());
    }

    #[test]
    fn failed_reports_keep_their_rows_invisible() {
        let loaded = loaded_config("/mnt/backup/restic");
        let runner = crate::test_support::FixtureRunner::with_snapshots(Ok(output_failed(
            1,
            "Fatal: unable to open repo",
        )));
        let overview = report::collect(&loaded, "restic", &runner, report::now_epoch());
        assert_eq!(overview.status, Status::RepoUnreachable);
        let app = App::with_overview(loaded, "restic", overview);
        assert_eq!(app.rows(), 0);
    }
}
