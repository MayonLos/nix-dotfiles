//! Shared One Dark design system and terminal lifecycle for Mayon's small tools.
//!
//! Layers:
//! - [`theme`]: palette tokens from `aspects/appearance/appearance/onedark.nix`
//!   and byte/latency formatting.
//! - [`text`]: terminal-cell measurement and grapheme-safe clipping.
//! - [`shell`]: the common frame (title, underlined tabs, context, rules, hint).
//! - [`widgets`]: cards, tables, markers, hints, empty states and inline filters.
//! - [`modal`]: centered help/confirm/error/detail/input overlays.
//! - [`style`]: semantic tones, list states and five-second notices.
//! - [`input`] and [`search`]: editing and search primitives, behavior unchanged.
//!
//! Applications call [`shell::shell`] first, fill `ShellLayout::body` with
//! frameless sections, draw inline filters into `ShellLayout::footer`, and
//! overlay modals last. The canvas is always `Color::Reset` so Kitty's
//! translucent `deep` background shows through; no widget paints a filled
//! surface, and only the focused section/overlay draws a 1px blue outline.

pub mod input;
pub mod modal;
pub mod search;
pub mod shell;
pub mod style;
pub mod text;
pub mod theme;
pub mod widgets;

use crossterm::{
    event::{
        DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange, EnableMouseCapture,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    style::{Color, Style},
    text::Span,
};
use std::io;

pub use shell::{is_too_small, shell, too_small, Shell, ShellLayout, Tab};
pub use style::{ListState, Notice, Tone};
pub use widgets::{
    body_style, body_style_for, card, card_flat, card_titled, card_titled_flat, empty_state,
    hint_bar, key_chip, numeric, row_marker, rule, scrollbar, selected_row_style, table_header,
    tabs_line, DataTable, TableGeometry,
};

/// Canvas text style: bright foreground on the terminal's translucent background.
/// Use it for top-level rows; content inside a section uses [`body_style_for`] so
/// the focused/unfocused ink step is applied consistently.
pub fn base() -> Style {
    Style::default().fg(theme::BRIGHTFG).bg(Color::Reset)
}

/// Secondary text span using the One Dark `muted` token.
pub fn muted(text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), Style::default().fg(theme::MUTED))
}

/// Accent text span using the One Dark `blue` token (focus and navigation only).
pub fn blue(text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), Style::default().fg(theme::BLUE))
}

pub type Terminal = ratatui::Terminal<ratatui::backend::CrosstermBackend<io::Stdout>>;

/// Restores the terminal on drop, including after a panic.
pub struct TerminalGuard;

fn restore() {
    let _ = disable_raw_mode();
    let _ = execute!(
        io::stdout(),
        DisableBracketedPaste,
        DisableFocusChange,
        DisableMouseCapture,
        LeaveAlternateScreen
    );
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore();
    }
}

/// Enter raw mode and the alternate screen with paste, focus and mouse events.
pub fn terminal() -> io::Result<(Terminal, TerminalGuard)> {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        previous(info);
    }));
    enable_raw_mode()?;
    let guard = TerminalGuard;
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        EnableBracketedPaste,
        EnableFocusChange,
        EnableMouseCapture
    )?;
    Ok((
        Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?,
        guard,
    ))
}

/// One in-flight refresh; completions cross a channel, never drawing from workers.
pub struct Refresh<T: Send + 'static> {
    tx: tokio::sync::mpsc::UnboundedSender<T>,
    rx: tokio::sync::mpsc::UnboundedReceiver<T>,
    job: Option<tokio::task::JoinHandle<()>>,
}

impl<T: Send + 'static> Default for Refresh<T> {
    fn default() -> Self {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        Self { tx, rx, job: None }
    }
}

impl<T: Send + 'static> Refresh<T> {
    pub fn start(&mut self, future: impl std::future::Future<Output = T> + Send + 'static) {
        if self.job.as_ref().is_some_and(|j| !j.is_finished()) {
            return;
        }
        let tx = self.tx.clone();
        self.job = Some(tokio::spawn(async move {
            let _ = tx.send(future.await);
        }));
    }

    pub fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            job.abort();
        }
        while self.rx.try_recv().is_ok() {}
    }

    pub fn take(&mut self) -> Option<T> {
        self.rx.try_recv().ok()
    }
}

impl<T: Send + 'static> Drop for Refresh<T> {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            job.abort();
        }
    }
}

/// Cell-aware helpers for `TestBackend` assertions. Wide glyphs leave a reset
/// continuation cell, so raw symbol concatenation inserts phantom spaces.
#[cfg(test)]
pub(crate) mod test_support {
    use ratatui::buffer::Buffer;
    use unicode_width::UnicodeWidthStr;

    /// Visible text of one buffer row, skipping wide-glyph continuation cells.
    pub fn row(buffer: &Buffer, y: u16) -> String {
        let mut out = String::new();
        let mut x = buffer.area.x;
        while x < buffer.area.right() {
            let symbol = buffer[(x, y)].symbol();
            out.push_str(symbol);
            let cells = u16::try_from(symbol.width()).unwrap_or(1).max(1);
            x = x.saturating_add(cells);
        }
        out
    }

    /// Whole buffer as visible text, one row per line.
    pub fn text(buffer: &Buffer) -> String {
        (buffer.area.y..buffer.area.bottom())
            .map(|y| row(buffer, y))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Column of the first cell on row `y` holding `symbol`.
    pub fn column_of(buffer: &Buffer, y: u16, symbol: &str) -> Option<u16> {
        (buffer.area.x..buffer.area.right()).find(|x| buffer[(*x, y)].symbol() == symbol)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_paints_bright_text_on_the_terminal_background() {
        let style = base();
        assert_eq!(style.fg, Some(theme::BRIGHTFG));
        assert_eq!(style.bg, Some(Color::Reset));
    }

    #[test]
    fn span_helpers_use_palette_tokens() {
        assert_eq!(muted("次要").style.fg, Some(theme::MUTED));
        assert_eq!(blue("焦点").style.fg, Some(theme::BLUE));
    }
}
