//! Application state and key handling, independent of rendering.
//!
//! One [`App`] owns the vault index, the incremental search, the preview and the
//! transient overlays (help, backlinks, capture input). The UI module only reads
//! this state and reports back geometry/viewport sizes; tests drive the same
//! `key`/`paste` entry points the terminal loop uses, so behavior is exercised
//! without a terminal.

use crate::{
    capture::{self, CaptureError},
    config::Config,
    markdown::{self, PreviewLine},
    vault::{self, Note, Vault},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use mayon_ui::{
    input::TextInput,
    search::Matcher,
    style::{Notice, Tone},
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Preview pane state. The note metadata is copied so drawing never has to hold
/// a borrow into the vault while the preview may be refreshed.
#[derive(Clone, Debug)]
pub struct PreviewState {
    pub(crate) index: usize,
    pub(crate) title: String,
    pub(crate) rel: String,
    pub(crate) modified: String,
    pub(crate) lines: Vec<PreviewLine>,
    pub(crate) scroll: u16,
    pub(crate) viewport: u16,
}

/// Backlink overlay state; `body` is the preformatted dialog text.
#[derive(Clone, Debug)]
pub struct BacklinksState {
    pub(crate) body: String,
    pub(crate) scroll: u16,
    pub(crate) max_scroll: u16,
}

pub struct App {
    pub(crate) config: Config,
    pub(crate) vault: Option<Vault>,
    pub(crate) load_error: Option<String>,
    pub(crate) matcher: Matcher,
    pub(crate) query: TextInput,
    pub(crate) searching: bool,
    pub(crate) filtered: Vec<usize>,
    pub(crate) selected: usize,
    pub(crate) preview: Option<PreviewState>,
    pub(crate) backlinks: Option<BacklinksState>,
    pub(crate) capture: Option<TextInput>,
    pub(crate) help: bool,
    pub(crate) notice: Notice,
    pub(crate) quit: bool,
    /// Config warnings not yet shown; the rest follow when a notice expires.
    warnings: Vec<String>,
    editor_request: Option<PathBuf>,
}

impl App {
    pub fn new(config: Config, warnings: Vec<String>) -> Self {
        let mut app = Self {
            config,
            vault: None,
            load_error: None,
            matcher: Matcher::new(""),
            query: TextInput::default(),
            searching: false,
            filtered: Vec::new(),
            selected: 0,
            preview: None,
            backlinks: None,
            capture: None,
            help: false,
            notice: Notice::default(),
            quit: false,
            // Popped from the end so the first warning is shown first.
            warnings: warnings.into_iter().rev().collect(),
            editor_request: None,
        };
        app.rescan(None);
        if let Some(warning) = app.warnings.pop() {
            app.notice.set(warning, Tone::Warning);
        }
        app
    }

    /// Show the next queued config warning after the current notice expires.
    /// Returns true when the screen changed.
    pub fn tick(&mut self) -> bool {
        if !self.notice.expire() {
            return false;
        }
        if let Some(warning) = self.warnings.pop() {
            self.notice.set(warning, Tone::Warning);
        }
        true
    }

    /// Poll timeout so the five-second notice disappears without a frame timer.
    pub fn poll_timeout(&self) -> Duration {
        self.notice
            .deadline()
            .map_or(Duration::from_secs(60), |deadline| {
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_secs(60))
            })
    }

    pub fn key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c' | 'C'))
        {
            self.quit = true;
            return;
        }
        if self.capture.is_some() {
            self.key_capture(key);
        } else if self.help {
            self.key_help(key);
        } else if self.backlinks.is_some() {
            self.key_backlinks(key);
        } else if self.searching {
            self.key_search(key);
        } else if self.preview.is_some() {
            self.key_preview(key);
        } else {
            self.key_list(key);
        }
    }

    pub fn paste(&mut self, text: &str) {
        if let Some(input) = self.capture.as_mut() {
            input.paste(text);
        } else if self.searching && self.query.paste(text) {
            self.refilter(None);
        }
    }

    /// Whether the event loop should stop.
    pub fn should_quit(&self) -> bool {
        self.quit
    }

    pub fn take_editor_request(&mut self) -> Option<PathBuf> {
        self.editor_request.take()
    }

    /// Called after the external editor exits: the edited note's mtime changed, so
    /// re-scan and reload the preview for the same path.
    pub fn after_editor(&mut self) {
        let edited = self
            .preview
            .as_ref()
            .and_then(|preview| self.note_at(preview.index))
            .map(|note| note.path.clone());
        self.rescan(edited.as_deref());
        if edited.is_some() && self.preview.is_some() {
            self.preview = None;
            self.open_preview();
        }
        self.notice.set("已重新读取 vault", Tone::Info);
    }

    pub fn editor_failed(&mut self, detail: &str) {
        self.notice.set(detail.to_owned(), Tone::Error);
    }

    pub fn selected_note(&self) -> Option<&Note> {
        let index = *self.filtered.get(self.selected)?;
        self.note_at(index)
    }

    pub fn hits_label(&self) -> String {
        let total = self.vault.as_ref().map_or(0, |vault| vault.notes.len());
        if self.query.is_empty() {
            format!("{total} 篇")
        } else {
            format!("命中 {} / {total}", self.filtered.len())
        }
    }

    pub fn vault_label(&self) -> String {
        self.config.vault.display().to_string()
    }

    pub fn hint(&self) -> &'static str {
        if self.capture.is_some() {
            "Enter 写入  Esc 取消"
        } else if self.help {
            "Esc / ? 关闭"
        } else if self.backlinks.is_some() {
            "j/k 滚动  Esc 关闭"
        } else if self.preview.is_some() {
            "j/k 滚动  o 编辑  b 反向链接  Esc 返回  q 退出"
        } else if self.query.is_empty() {
            "j/k 移动  Enter 预览  / 搜索  n 捕捉  ? 帮助  q 退出"
        } else {
            "j/k 移动  Enter 预览  / 搜索  Esc 清除  n 捕捉  ? 帮助  q 退出"
        }
    }

    fn note_at(&self, index: usize) -> Option<&Note> {
        self.vault.as_ref()?.note(index)
    }

    fn plain(key: &KeyEvent) -> bool {
        !key.modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
    }

    fn rescan(&mut self, select: Option<&Path>) {
        // Capture the selection from the current index before the new scan
        // replaces it; `filtered` still points into the old notes here.
        let previous = select
            .map(Path::to_path_buf)
            .or_else(|| self.selected_note().map(|note| note.path.clone()));
        match vault::scan(&self.config.vault) {
            Ok(vault) => {
                self.vault = Some(vault);
                self.load_error = None;
            }
            Err(error) => {
                self.vault = None;
                self.load_error = Some(error);
            }
        }
        self.refilter(previous.as_deref());
    }

    fn refilter(&mut self, select: Option<&Path>) {
        let previous = select
            .map(Path::to_path_buf)
            .or_else(|| self.selected_note().map(|note| note.path.clone()));
        self.matcher = Matcher::new(self.query.as_str());
        let mut filtered = Vec::new();
        if let Some(vault) = &self.vault {
            for (index, note) in vault.notes.iter().enumerate() {
                if self.matches(note) {
                    filtered.push(index);
                }
            }
        }
        self.filtered = filtered;
        let preserved = previous.and_then(|path| {
            let vault = self.vault.as_ref()?;
            self.filtered
                .iter()
                .position(|&index| vault.notes[index].path == path)
        });
        self.selected = preserved
            .unwrap_or(0)
            .min(self.filtered.len().saturating_sub(1));
    }

    fn matches(&self, note: &Note) -> bool {
        // `Matcher` with an empty query matches everything, and matching the
        // vault-relative path lets `math` find `math/README.md`.
        self.matcher.matches(&note.title) || self.matcher.matches(&note.rel_stem)
    }

    fn move_selection(&mut self, delta: isize) {
        if self.filtered.is_empty() {
            self.selected = 0;
            return;
        }
        let last = self.filtered.len() - 1;
        let next = self.selected as isize + delta;
        self.selected = next.clamp(0, last as isize) as usize;
    }

    fn select_first(&mut self) {
        self.selected = 0;
    }

    fn select_last(&mut self) {
        self.selected = self.filtered.len().saturating_sub(1);
    }

    fn key_search(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => self.searching = false,
            KeyCode::Esc => {
                self.searching = false;
                if !self.query.is_empty() {
                    self.query.clear();
                    self.refilter(None);
                }
            }
            KeyCode::Up => self.move_selection(-1),
            KeyCode::Down => self.move_selection(1),
            KeyCode::PageUp => self.move_selection(-10),
            KeyCode::PageDown => self.move_selection(10),
            KeyCode::Home => self.select_first(),
            KeyCode::End => self.select_last(),
            _ => {
                if self.query.handle_key(key) {
                    self.refilter(None);
                }
            }
        }
    }

    fn key_list(&mut self, key: KeyEvent) {
        if !Self::plain(&key) {
            return;
        }
        match key.code {
            KeyCode::Char('q' | 'Q') => self.quit = true,
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('/') => self.searching = true,
            KeyCode::Char('n') => self.begin_capture(),
            KeyCode::Char('r' | 'R') => self.rescan(None),
            KeyCode::Enter => self.open_preview(),
            KeyCode::Esc => {
                if self.query.is_empty() {
                    self.quit = true;
                } else {
                    self.query.clear();
                    self.refilter(None);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::PageUp => self.move_selection(-10),
            KeyCode::PageDown => self.move_selection(10),
            KeyCode::Home | KeyCode::Char('g') => self.select_first(),
            KeyCode::End | KeyCode::Char('G') => self.select_last(),
            _ => {}
        }
    }

    fn key_preview(&mut self, key: KeyEvent) {
        if !Self::plain(&key) {
            return;
        }
        match key.code {
            KeyCode::Esc => self.preview = None,
            KeyCode::Char('q' | 'Q') => self.quit = true,
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('o') => self.request_editor(),
            KeyCode::Char('b') => self.open_backlinks(),
            KeyCode::Char('n') => self.begin_capture(),
            KeyCode::Up | KeyCode::Char('k') => self.scroll_preview(-1),
            KeyCode::Down | KeyCode::Char('j') => self.scroll_preview(1),
            KeyCode::PageUp => self.scroll_preview(-10),
            KeyCode::PageDown => self.scroll_preview(10),
            KeyCode::Home | KeyCode::Char('g') => self.set_preview_scroll(0),
            KeyCode::End | KeyCode::Char('G') => self.set_preview_scroll(u16::MAX),
            _ => {}
        }
    }

    fn key_help(&mut self, key: KeyEvent) {
        if !Self::plain(&key) {
            return;
        }
        if matches!(key.code, KeyCode::Esc | KeyCode::Char('?' | 'q' | 'Q')) {
            self.help = false;
        }
    }

    fn key_backlinks(&mut self, key: KeyEvent) {
        if !Self::plain(&key) {
            return;
        }
        if matches!(key.code, KeyCode::Esc | KeyCode::Char('b' | 'q' | 'Q')) {
            self.backlinks = None;
            return;
        }
        let Some(state) = self.backlinks.as_mut() else {
            return;
        };
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                state.scroll = state.scroll.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                state.scroll = state.scroll.saturating_add(1).min(state.max_scroll);
            }
            KeyCode::PageUp => state.scroll = state.scroll.saturating_sub(10),
            KeyCode::PageDown => {
                state.scroll = state.scroll.saturating_add(10).min(state.max_scroll);
            }
            KeyCode::Home | KeyCode::Char('g') => state.scroll = 0,
            KeyCode::End | KeyCode::Char('G') => state.scroll = state.max_scroll,
            _ => {}
        }
    }

    fn key_capture(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.capture = None,
            KeyCode::Enter => self.submit_capture(),
            _ => {
                if let Some(input) = self.capture.as_mut() {
                    input.handle_key(key);
                }
            }
        }
    }

    fn open_preview(&mut self) {
        let Some(note) = self.selected_note() else {
            return;
        };
        let index = self.filtered[self.selected];
        let path = note.path.clone();
        let title = note.title.clone();
        let rel = note.rel.clone();
        let modified = note.modified_text();
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                self.preview = Some(PreviewState {
                    index,
                    title,
                    rel,
                    modified,
                    lines: markdown::render(&text),
                    scroll: 0,
                    viewport: 0,
                });
            }
            Err(error) => self
                .notice
                .set(format!("无法读取 {}：{error}", rel), Tone::Error),
        }
    }

    fn scroll_preview(&mut self, delta: isize) {
        let Some(preview) = self.preview.as_mut() else {
            return;
        };
        let viewport = usize::from(preview.viewport.max(1));
        let max = preview.lines.len().saturating_sub(viewport);
        let next = (isize::try_from(preview.scroll).unwrap_or(isize::MAX) + delta)
            .clamp(0, isize::try_from(max).unwrap_or(isize::MAX));
        preview.scroll = u16::try_from(next).unwrap_or(u16::MAX);
    }

    fn set_preview_scroll(&mut self, scroll: u16) {
        if let Some(preview) = self.preview.as_mut() {
            preview.scroll = scroll;
        }
    }

    fn request_editor(&mut self) {
        let Some(preview) = &self.preview else {
            return;
        };
        if let Some(note) = self.note_at(preview.index) {
            self.editor_request = Some(note.path.clone());
        }
    }

    fn open_backlinks(&mut self) {
        let Some(preview) = &self.preview else {
            return;
        };
        let index = preview.index;
        let title = preview.title.clone();
        let Some(vault) = &self.vault else {
            return;
        };
        let Some(target) = vault.note(index) else {
            return;
        };
        let backlinks = vault.backlinks(index);
        let mut body = if backlinks.notes.is_empty() {
            format!("没有其它笔记通过 [[...]] 链接到「{title}」。")
        } else {
            let mut body = format!(
                "{} 篇笔记链接到「{}」：\n",
                backlinks.notes.len(),
                target.title
            );
            for &other in &backlinks.notes {
                let note = &vault.notes[other];
                body.push_str(&format!("- {} — {}\n", note.title, note.rel_stem));
            }
            body
        };
        if backlinks.unreadable > 0 {
            body.push_str(&format!("\n另有 {} 篇笔记无法读取。", backlinks.unreadable));
        }
        self.backlinks = Some(BacklinksState {
            body,
            scroll: 0,
            max_scroll: 0,
        });
    }

    fn begin_capture(&mut self) {
        let inbox = self.config.inbox_path();
        if !inbox.is_dir() {
            let error = if inbox.exists() {
                CaptureError::NotDirectory(inbox)
            } else {
                CaptureError::Missing(inbox)
            };
            self.notice.set(error.to_string(), Tone::Error);
            return;
        }
        self.capture = Some(TextInput::default());
    }

    fn submit_capture(&mut self) {
        let Some(input) = self.capture.as_ref() else {
            return;
        };
        let text = input.as_str().to_owned();
        let inbox = self.config.inbox_path();
        match capture::capture(&inbox, &text, &capture::local_now()) {
            Ok(result) => {
                self.capture = None;
                let relative = result
                    .path
                    .strip_prefix(&self.config.vault)
                    .map(|path| path.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| result.path.display().to_string());
                let verb = if result.appended {
                    "已追加到"
                } else {
                    "已写入"
                };
                self.notice.set(format!("{verb} {relative}"), Tone::Success);
                self.rescan(Some(&result.path));
            }
            Err(error) => self.notice.set(error.to_string(), Tone::Error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn config_for(fixture: &TempDir) -> Config {
        Config {
            vault: fixture.path().to_path_buf(),
            inbox: PathBuf::from("Inbox"),
        }
    }

    fn press(app: &mut App, code: KeyCode) {
        app.key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn type_text(app: &mut App, text: &str) {
        for character in text.chars() {
            press(app, KeyCode::Char(character));
        }
    }

    fn type_query(app: &mut App, query: &str) {
        press(app, KeyCode::Char('/'));
        type_text(app, query);
    }

    fn titles(app: &App) -> Vec<String> {
        let vault = app.vault.as_ref().expect("vault scanned");
        app.filtered
            .iter()
            .map(|&index| vault.notes[index].title.clone())
            .collect()
    }

    fn notice_text(app: &App) -> String {
        app.notice
            .visible()
            .map(|(text, _)| text.to_owned())
            .unwrap_or_default()
    }

    #[test]
    fn list_is_sorted_by_modified_time_newest_first() {
        let fixture = TempDir::new("app-order");
        fixture.write_with_mtime("old.md", "", 100);
        fixture.write_with_mtime("new.md", "", 300);
        fixture.write_with_mtime("middle.md", "", 200);
        let app = App::new(config_for(&fixture), Vec::new());
        assert_eq!(titles(&app), vec!["new", "middle", "old"]);
        assert_eq!(app.hits_label(), "3 篇");
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn search_matches_chinese_pinyin_and_initials_with_hit_counts() {
        let fixture = TempDir::new("app-search");
        fixture.write_with_mtime("香港笔记.md", "", 300);
        fixture.write_with_mtime("数学分析.md", "", 200);
        fixture.write_with_mtime("roadmap.md", "", 100);
        let mut app = App::new(config_for(&fixture), Vec::new());

        type_query(&mut app, "xg");
        assert_eq!(titles(&app), vec!["香港笔记"]);
        assert_eq!(app.hits_label(), "命中 1 / 3");
        assert!(app.searching);

        app.query.clear();
        type_text(&mut app, "shuxue");
        assert_eq!(titles(&app), vec!["数学分析"]);

        app.query.clear();
        type_text(&mut app, "sxfx");
        assert_eq!(titles(&app), vec!["数学分析"]);

        app.query.clear();
        type_text(&mut app, "港");
        assert_eq!(titles(&app), vec!["香港笔记"]);

        app.query.clear();
        app.searching = true;
        type_text(&mut app, "missing");
        assert!(titles(&app).is_empty());
        assert_eq!(app.hits_label(), "命中 0 / 3");
    }

    #[test]
    fn search_can_match_the_relative_path_and_folder() {
        let fixture = TempDir::new("app-search-path");
        fixture.write_with_mtime("math/README.md", "", 200);
        fixture.write_with_mtime("english/README.md", "", 100);
        let mut app = App::new(config_for(&fixture), Vec::new());
        type_query(&mut app, "math");
        assert_eq!(titles(&app), vec!["README"]);
        assert_eq!(app.filtered.len(), 1);
        app.query.clear();
        type_text(&mut app, "readme");
        assert_eq!(app.filtered.len(), 2);
    }

    #[test]
    fn search_enter_keeps_the_query_and_escape_clears_it() {
        let fixture = TempDir::new("app-search-keys");
        fixture.write_with_mtime("alpha.md", "", 200);
        fixture.write_with_mtime("beta.md", "", 100);
        let mut app = App::new(config_for(&fixture), Vec::new());
        type_query(&mut app, "al");
        assert_eq!(app.filtered.len(), 1);
        press(&mut app, KeyCode::Enter);
        assert!(!app.searching);
        assert_eq!(app.query.as_str(), "al");
        assert_eq!(app.filtered.len(), 1);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.query.as_str(), "");
        assert_eq!(app.filtered.len(), 2);
        // A second Esc in list mode leaves the app.
        press(&mut app, KeyCode::Esc);
        assert!(app.quit);
    }

    #[test]
    fn selection_moves_and_clamps_at_both_ends() {
        let fixture = TempDir::new("app-selection");
        for (index, name) in ["a.md", "b.md", "c.md"].iter().enumerate() {
            fixture.write_with_mtime(name, "", 100 + index as u64);
        }
        let mut app = App::new(config_for(&fixture), Vec::new());
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.selected, 2);
        press(&mut app, KeyCode::Down);
        assert_eq!(app.selected, 2);
        press(&mut app, KeyCode::Home);
        assert_eq!(app.selected, 0);
        press(&mut app, KeyCode::Up);
        assert_eq!(app.selected, 0);
        press(&mut app, KeyCode::End);
        assert_eq!(app.selected, 2);
    }

    #[test]
    fn preview_backlinks_and_escape_walk_back_out() {
        let fixture = TempDir::new("app-preview");
        fixture.write_with_mtime("a.md", "链接到 [[b]]\n", 200);
        fixture.write_with_mtime("b.md", "# 标题 B\n\n正文", 300);
        let mut app = App::new(config_for(&fixture), Vec::new());
        assert_eq!(titles(&app), vec!["b", "a"]);

        press(&mut app, KeyCode::Enter);
        let preview = app.preview.as_ref().expect("preview open");
        assert_eq!(preview.title, "b");
        assert_eq!(preview.lines[0].kind, markdown::Kind::Heading(1));

        press(&mut app, KeyCode::Char('b'));
        let backlinks = app.backlinks.as_ref().expect("backlinks open");
        assert!(backlinks.body.contains('a'), "{}", backlinks.body);
        assert!(backlinks.body.contains('b'), "{}", backlinks.body);

        press(&mut app, KeyCode::Esc);
        assert!(app.backlinks.is_none());
        assert!(app.preview.is_some());

        press(&mut app, KeyCode::Esc);
        assert!(app.preview.is_none());
        assert!(!app.quit);
    }

    #[test]
    fn editor_is_requested_only_from_the_preview() {
        let fixture = TempDir::new("app-editor");
        fixture.write_with_mtime("note.md", "内容", 100);
        let mut app = App::new(config_for(&fixture), Vec::new());
        press(&mut app, KeyCode::Char('o'));
        assert!(app.take_editor_request().is_none());

        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('o'));
        assert_eq!(app.take_editor_request(), Some(fixture.join("note.md")));
        assert!(app.take_editor_request().is_none());
    }

    #[test]
    fn after_editor_rescans_and_reloads_the_preview() {
        let fixture = TempDir::new("app-after-editor");
        let path = fixture.write_with_mtime("note.md", "旧内容", 100);
        let mut app = App::new(config_for(&fixture), Vec::new());
        press(&mut app, KeyCode::Enter);
        assert!(app.preview.as_ref().unwrap().lines[0]
            .text
            .contains("旧内容"));

        std::fs::write(&path, "# 新标题\n\n新内容").unwrap();
        app.after_editor();
        let preview = app.preview.as_ref().expect("preview reloaded");
        assert_eq!(preview.lines[0].kind, markdown::Kind::Heading(1));
        assert!(preview
            .lines
            .iter()
            .any(|line| line.text.contains("新内容")));
        assert!(notice_text(&app).contains("已重新读取"));
    }

    #[test]
    fn capture_writes_only_after_the_inbox_exists() {
        let fixture = TempDir::new("app-capture-guard");
        fixture.write_with_mtime("note.md", "", 100);
        let mut app = App::new(config_for(&fixture), Vec::new());
        press(&mut app, KeyCode::Char('n'));
        assert!(app.capture.is_none());
        assert!(notice_text(&app).contains("Inbox"));
        assert!(!fixture.join("Inbox").exists(), "inbox must not be created");
    }

    #[test]
    fn capture_submits_to_the_daily_note_and_rescans() {
        let fixture = TempDir::new("app-capture");
        fixture.write_with_mtime("note.md", "", 100);
        let inbox = fixture.mkdir("Inbox");
        let mut app = App::new(config_for(&fixture), Vec::new());
        press(&mut app, KeyCode::Char('n'));
        assert!(app.capture.is_some());
        type_text(&mut app, "今天学了 Rust");
        press(&mut app, KeyCode::Enter);

        assert!(app.capture.is_none());
        assert!(
            notice_text(&app).contains("已写入"),
            "{}",
            notice_text(&app)
        );
        let path = capture::daily_file(&inbox, &capture::local_now());
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("今天学了 Rust"));
        assert!(content.starts_with("# "));
        let vault = app.vault.as_ref().unwrap();
        let rel = format!("Inbox/{}.md", capture::local_now().format("%Y-%m-%d"));
        assert!(vault.notes.iter().any(|note| note.rel == rel));
    }

    #[test]
    fn capture_appends_to_an_existing_daily_note() {
        let fixture = TempDir::new("app-capture-append");
        fixture.write_with_mtime("note.md", "", 100);
        let inbox = fixture.mkdir("Inbox");
        let path = capture::daily_file(&inbox, &capture::local_now());
        std::fs::write(&path, "# 早上\n\n复习数学\n").unwrap();
        let mut app = App::new(config_for(&fixture), Vec::new());
        press(&mut app, KeyCode::Char('n'));
        type_text(&mut app, "下午做题");
        press(&mut app, KeyCode::Enter);
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("复习数学"));
        assert!(content.contains("下午做题"));
        assert!(content.contains("## "));
        assert!(notice_text(&app).contains("已追加到"));
    }

    #[test]
    fn empty_capture_keeps_the_overlay_open_without_writing() {
        let fixture = TempDir::new("app-capture-empty");
        fixture.write_with_mtime("note.md", "", 100);
        let inbox = fixture.mkdir("Inbox");
        let mut app = App::new(config_for(&fixture), Vec::new());
        press(&mut app, KeyCode::Char('n'));
        press(&mut app, KeyCode::Enter);
        assert!(app.capture.is_some());
        assert!(notice_text(&app).contains("内容为空"));
        assert!(std::fs::read_dir(&inbox).unwrap().next().is_none());
    }

    #[test]
    fn help_overlay_closes_with_escape_or_question_mark() {
        let fixture = TempDir::new("app-help");
        fixture.write_with_mtime("note.md", "", 100);
        let mut app = App::new(config_for(&fixture), Vec::new());
        press(&mut app, KeyCode::Char('?'));
        assert!(app.help);
        press(&mut app, KeyCode::Esc);
        assert!(!app.help);
        press(&mut app, KeyCode::Char('?'));
        press(&mut app, KeyCode::Char('?'));
        assert!(!app.help);
    }

    #[test]
    fn rescan_preserves_the_selected_note_by_path() {
        let fixture = TempDir::new("app-rescan");
        fixture.write_with_mtime("old.md", "", 100);
        fixture.write_with_mtime("middle.md", "", 200);
        let mut app = App::new(config_for(&fixture), Vec::new());
        press(&mut app, KeyCode::Down);
        let selected = app.selected_note().unwrap().path.clone();
        fixture.write_with_mtime("new.md", "", 300);
        press(&mut app, KeyCode::Char('r'));
        assert_eq!(app.selected_note().unwrap().path, selected);
        assert_eq!(titles(&app), vec!["new", "middle", "old"]);
    }

    #[test]
    fn capture_overlay_accepts_typing_and_escape_cancels() {
        let fixture = TempDir::new("app-capture-cancel");
        fixture.write_with_mtime("note.md", "", 100);
        fixture.mkdir("Inbox");
        let mut app = App::new(config_for(&fixture), Vec::new());
        press(&mut app, KeyCode::Char('n'));
        type_text(&mut app, "abc");
        assert_eq!(app.capture.as_ref().unwrap().as_str(), "abc");
        press(&mut app, KeyCode::Esc);
        assert!(app.capture.is_none());
        assert!(std::fs::read_dir(fixture.join("Inbox"))
            .unwrap()
            .next()
            .is_none());
    }

    #[test]
    fn missing_vault_surfaces_an_error_and_can_be_retried() {
        let fixture = TempDir::new("app-missing-vault");
        let config = Config {
            vault: fixture.join("does-not-exist"),
            inbox: PathBuf::from("Inbox"),
        };
        let mut app = App::new(config, Vec::new());
        assert!(app.load_error.is_some());
        assert_eq!(app.hits_label(), "0 篇");
        press(&mut app, KeyCode::Char('q'));
        assert!(app.quit);
    }

    #[test]
    fn config_warnings_are_surfaced_as_the_first_notice() {
        let fixture = TempDir::new("app-warning");
        fixture.write_with_mtime("note.md", "", 100);
        let app = App::new(config_for(&fixture), vec!["配置第 1 行无法解析".to_owned()]);
        assert!(notice_text(&app).contains("无法解析"));
    }
}
