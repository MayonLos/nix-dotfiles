//! Semantic tones, list states and timed notices.
//!
//! These types keep their historical names and behavior so applications migrate
//! their drawing code without changing status semantics. Colors always come
//! from [`crate::theme`]; a tone only selects a token and a symbol.

use crate::{theme::*, widgets::empty_state};
use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
};
use std::time::{Duration, Instant};

/// Semantic color of a status message. The symbol always accompanies the color
/// so meaning never depends on hue alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Info,
    Action,
    Success,
    Warning,
    Error,
}

impl Tone {
    pub fn color(self) -> Color {
        match self {
            Self::Info => MUTED,
            Self::Action => BLUE,
            Self::Success => GREEN,
            Self::Warning => YELLOW,
            Self::Error => RED,
        }
    }

    /// Quiet, text-safe version of [`Tone::color`] for status words and numbers.
    pub fn dim_color(self) -> Color {
        dim(self.color())
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Info => "·",
            Self::Action => "›",
            Self::Success => "✓",
            Self::Warning => "!",
            Self::Error => "×",
        }
    }
}

/// A tone symbol in the tone color followed by the message text in `FG`. Keeping
/// the word neutral stops status messages from turning into colored sentences
/// while the symbol still carries the semantic hue (WCAG 1.4.1).
pub fn message(text: impl Into<String>, tone: Tone) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!("{} ", tone.symbol()),
            Style::default().fg(tone.color()),
        ),
        Span::styled(text.into(), Style::default().fg(FG)),
    ])
}

/// Empty/loading/error states shared by every list. The variants keep their
/// historical meaning; rendering goes through [`crate::widgets::empty_state`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListState {
    Empty,
    Loading,
    Error,
}

impl ListState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Empty => "没有匹配项",
            Self::Loading => "正在加载…",
            Self::Error => "加载失败",
        }
    }

    pub fn tone(self) -> Tone {
        match self {
            Self::Empty | Self::Loading => Tone::Info,
            Self::Error => Tone::Error,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Empty => "·",
            Self::Loading => "◌",
            Self::Error => "×",
        }
    }
}

/// Draw a centered list state with a muted detail line.
pub fn list_state(
    frame: &mut ratatui::Frame,
    area: ratatui::layout::Rect,
    state: ListState,
    detail: &str,
) {
    empty_state(
        frame,
        area,
        state.symbol(),
        state.label(),
        detail,
        state.tone(),
    );
}

/// A five-second notice; callers redraw on [`Notice::deadline`], which keeps the
/// UI event driven instead of polling every frame.
#[derive(Debug, Default)]
pub struct Notice {
    text: String,
    tone: Tone,
    until: Option<Instant>,
}

impl Notice {
    pub fn set(&mut self, text: impl Into<String>, tone: Tone) {
        self.text = text.into();
        self.tone = tone;
        self.until = Some(Instant::now() + Duration::from_secs(5));
    }

    pub fn visible(&self) -> Option<(&str, Tone)> {
        self.until
            .filter(|t| *t > Instant::now())
            .map(|_| (self.text.as_str(), self.tone))
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.until
    }

    pub fn expire(&mut self) -> bool {
        if self.until.is_some_and(|t| t <= Instant::now()) {
            self.text.clear();
            self.until = None;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn notices_expire_without_a_periodic_redraw() {
        let mut notice = Notice::default();
        notice.set("完成", Tone::Success);
        assert_eq!(notice.visible(), Some(("完成", Tone::Success)));
        notice.until = Some(Instant::now() - Duration::from_secs(1));
        assert!(notice.expire());
        assert!(notice.visible().is_none());
        assert!(notice.deadline().is_none());
    }

    #[test]
    fn list_states_keep_labels_tones_and_symbols() {
        assert_eq!(ListState::Empty.label(), "没有匹配项");
        assert_eq!(ListState::Loading.label(), "正在加载…");
        assert_eq!(ListState::Error.tone(), Tone::Error);
        assert_eq!(ListState::Error.symbol(), "×");
        assert_eq!(Tone::Success.color(), GREEN);
        assert_eq!(Tone::Success.dim_color(), dim(GREEN));
        assert_eq!(Tone::Warning.symbol(), "!");
        let line = message("完成", Tone::Success);
        assert_eq!(line.spans[0].style.fg, Some(GREEN));
        assert_eq!(line.spans[1].style.fg, Some(FG));
    }

    #[test]
    fn list_state_renders_centered_detail_inside_a_small_area() {
        let mut terminal = Terminal::new(TestBackend::new(40, 10)).unwrap();
        terminal
            .draw(|frame| {
                list_state(frame, frame.area(), ListState::Error, "r 重试 · Esc 返回");
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let row = (0..10)
            .find(|y| (0..40).any(|x| buffer[(x, *y)].symbol() == "加"))
            .unwrap();
        // Two centered lines: title above detail, near the vertical middle.
        assert!((4..=5).contains(&row));
    }
}
