//! Table, JSON and exit-status rendering for `mayon-git`.
//!
//! The table uses the shared One Dark tokens (`mayon-ui::theme`) and measures
//! every cell in terminal cells (`mayon-ui::text`), so Han characters and emoji
//! align and clip without tearing. Colors are emitted as 24-bit ANSI from the
//! token's `Color::Rgb`; without a tty (or with `--color never`) the same text
//! is printed plain. `--json` always prints the full values, never clipped.

use std::fmt::Write as _;

use crate::status::Branch;
use crate::Row;
use mayon_ui::text::{clip, width};
use mayon_ui::theme;
use ratatui::style::Color;

/// Paths wider than this are clipped; `--json` keeps the full value.
const MAX_PATH_WIDTH: usize = 56;
/// Branches wider than this are clipped to keep every row on one line.
const MAX_BRANCH_WIDTH: usize = 24;
/// Git error messages are one line, clipped so they cannot dominate the table.
const MAX_WARNING_WIDTH: usize = 96;

const HEADERS: [&str; 5] = ["PATH", "BRANCH", "DIRTY", "TRACKING", "LAST"];
const RIGHT_ALIGNED: [bool; 5] = [false, false, true, true, false];

/// Semantic ink for one cell. Every variant maps to an existing theme token so
/// this tool cannot introduce a color of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ink {
    Muted,
    Body,
    Bright,
    Yellow,
    Red,
}

impl Ink {
    fn color(self) -> Color {
        match self {
            Self::Muted => theme::MUTED,
            Self::Body => theme::FG,
            Self::Bright => theme::BRIGHTFG,
            Self::Yellow => theme::YELLOW,
            Self::Red => theme::RED,
        }
    }
}

struct Cell {
    text: String,
    ink: Ink,
}

impl Cell {
    fn new(text: impl Into<String>, ink: Ink) -> Self {
        Self {
            text: text.into(),
            ink,
        }
    }
}

/// Render the aligned table plus the `N repos, M dirty` summary.
///
/// `now` is the epoch used for relative commit ages, injected so tests do not
/// depend on the wall clock.
pub fn render(rows: &[Row], now: i64, color: bool) -> String {
    let mut out = String::new();
    if rows.is_empty() {
        push_styled(
            &mut out,
            "no git repositories found under the scanned roots",
            Ink::Muted,
            color,
        );
        out.push('\n');
    } else {
        let widths = column_widths(rows, now);
        write_cells(&mut out, &header_cells(), &widths, color);
        out.push('\n');
        for row in rows {
            write_cells(&mut out, &row_cells(row, now), &widths, color);
            write_warning(&mut out, row, color);
            out.push('\n');
        }
        out.push('\n');
    }
    write_summary(&mut out, rows, color);
    out
}

/// Number of repositories with at least one staged, unstaged or untracked
/// entry. A repository whose git call failed is not counted as dirty because
/// its changes are unknown.
pub fn dirty_count(rows: &[Row]) -> usize {
    rows.iter().filter(|row| row.status.dirty()).count()
}

/// Exit status for a finished report. `--fail-dirty` is the only condition that
/// turns a successful scan into status 1.
pub fn exit_code(rows: &[Row], fail_dirty: bool) -> u8 {
    if fail_dirty && rows.iter().any(|row| row.status.dirty()) {
        1
    } else {
        0
    }
}

/// Relative age of a commit, the LAST column.
pub fn human_age(now: i64, then: i64) -> String {
    // A commit timestamp slightly in the future (clock skew) reads as "now".
    let seconds = now.saturating_sub(then).max(0);
    match seconds {
        0..=59 => "just now".to_string(),
        60..=3_599 => format!("{}m ago", seconds / 60),
        3_600..=86_399 => format!("{}h ago", seconds / 3_600),
        86_400..=604_799 => format!("{}d ago", seconds / 86_400),
        604_800..=2_591_999 => format!("{}w ago", seconds / 604_800),
        2_592_000..=31_535_999 => format!("{}mo ago", seconds / 2_592_000),
        _ => format!("{}y ago", seconds / 31_536_000),
    }
}

/// One JSON object for scripts:
/// `{"repos":[{path, branch, staged, unstaged, untracked, ahead, behind,
/// last_commit_epoch, subject, error}], "summary":{"repos","dirty"}}`.
pub fn render_json(rows: &[Row]) -> String {
    let mut out = String::from("{\"repos\":[");
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        let status = &row.status;
        out.push_str("{\"path\":");
        push_json_string(&mut out, &row.repo.display);
        out.push_str(",\"branch\":");
        match &status.branch {
            Some(branch) => push_json_string(&mut out, branch.label()),
            None => out.push_str("null"),
        }
        let _ = write!(
            out,
            ",\"staged\":{},\"unstaged\":{},\"untracked\":{}",
            status.staged, status.unstaged, status.untracked
        );
        out.push_str(",\"ahead\":");
        push_json_optional_number(&mut out, status.ahead);
        out.push_str(",\"behind\":");
        push_json_optional_number(&mut out, status.behind);
        out.push_str(",\"last_commit_epoch\":");
        push_json_optional_number(&mut out, status.last_commit_epoch);
        out.push_str(",\"subject\":");
        push_json_string(&mut out, &status.subject);
        out.push_str(",\"error\":");
        match &status.error {
            Some(error) => push_json_string(&mut out, error),
            None => out.push_str("null"),
        }
        out.push('}');
    }
    let _ = write!(
        out,
        "],\"summary\":{{\"repos\":{},\"dirty\":{}}}}}",
        rows.len(),
        dirty_count(rows)
    );
    out
}

fn header_cells() -> [Cell; 5] {
    HEADERS.map(|header| Cell::new(header, Ink::Muted))
}

fn row_cells(row: &Row, now: i64) -> [Cell; 5] {
    let status = &row.status;
    let changes = status.changes();
    let (path_ink, body_ink) = if status.error.is_some() {
        (Ink::Red, Ink::Muted)
    } else if changes > 0 {
        (Ink::Bright, Ink::Body)
    } else {
        (Ink::Muted, Ink::Muted)
    };
    let branch = status.branch.as_ref().map_or("—", Branch::label);
    let tracking = match (status.ahead, status.behind) {
        (Some(ahead), Some(behind)) => format!("↑{ahead} ↓{behind}"),
        _ => "—".to_string(),
    };
    let tracking_changed =
        status.ahead.unwrap_or_default() > 0 || status.behind.unwrap_or_default() > 0;
    let age = status
        .last_commit_epoch
        .map_or_else(|| "—".to_string(), |epoch| human_age(now, epoch));
    [
        Cell::new(row.repo.display.as_str(), path_ink),
        Cell::new(branch.to_string(), body_ink),
        Cell::new(
            changes.to_string(),
            if changes > 0 { Ink::Yellow } else { Ink::Muted },
        ),
        Cell::new(
            tracking,
            if tracking_changed {
                Ink::Yellow
            } else {
                Ink::Muted
            },
        ),
        Cell::new(age, body_ink),
    ]
}

/// Column widths in terminal cells, capped where values may be arbitrarily long.
fn column_widths(rows: &[Row], now: i64) -> [usize; 5] {
    let mut widths = [0; 5];
    for (index, header) in HEADERS.iter().enumerate() {
        widths[index] = width(header);
    }
    for row in rows {
        for (index, cell) in row_cells(row, now).iter().enumerate() {
            widths[index] = widths[index].max(width(&cell.text));
        }
    }
    widths[0] = widths[0].min(MAX_PATH_WIDTH);
    widths[1] = widths[1].min(MAX_BRANCH_WIDTH);
    widths
}

fn write_cells(out: &mut String, cells: &[Cell; 5], widths: &[usize; 5], color: bool) {
    for (index, cell) in cells.iter().enumerate() {
        if index > 0 {
            out.push_str("  ");
        }
        let text = clip(&cell.text, widths[index]);
        let padding = widths[index].saturating_sub(width(&text));
        if RIGHT_ALIGNED[index] {
            out.push_str(&" ".repeat(padding));
            push_styled(out, &text, cell.ink, color);
        } else {
            push_styled(out, &text, cell.ink, color);
            // The last column is left-aligned and never padded: trailing spaces
            // would only make piped output noisy.
            if index + 1 < cells.len() {
                out.push_str(&" ".repeat(padding));
            }
        }
    }
}

fn write_warning(out: &mut String, row: &Row, color: bool) {
    let Some(error) = &row.status.error else {
        return;
    };
    out.push_str("  ");
    let message = clip(&format!("! {error}"), MAX_WARNING_WIDTH);
    push_styled(out, &message, Ink::Red, color);
}

fn write_summary(out: &mut String, rows: &[Row], color: bool) {
    let dirty = dirty_count(rows);
    push_styled(out, &rows.len().to_string(), Ink::Bright, color);
    out.push_str(" repos, ");
    push_styled(
        out,
        &dirty.to_string(),
        if dirty > 0 { Ink::Yellow } else { Ink::Muted },
        color,
    );
    out.push_str(" dirty\n");
}

fn push_styled(out: &mut String, text: &str, ink: Ink, color: bool) {
    if !color {
        out.push_str(text);
        return;
    }
    let Color::Rgb(red, green, blue) = ink.color() else {
        // A palette token that is not RGB cannot be expressed as truecolor;
        // fall back to plain text instead of guessing a terminal color.
        out.push_str(text);
        return;
    };
    let _ = write!(out, "\x1b[38;2;{red};{green};{blue}m{text}\x1b[0m");
}

fn push_json_string(out: &mut String, value: &str) {
    out.push('"');
    out.push_str(&json_escape(value));
    out.push('"');
}

fn push_json_optional_number<T: std::fmt::Display>(out: &mut String, value: Option<T>) {
    match value {
        Some(value) => {
            let _ = write!(out, "{value}");
        }
        None => out.push_str("null"),
    }
}

fn json_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            '\u{08}' => escaped.push_str("\\b"),
            '\u{0c}' => escaped.push_str("\\f"),
            control if control < ' ' => {
                let _ = write!(escaped, "\\u{:04x}", control as u32);
            }
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Repo;
    use crate::status::{Branch, Status};
    use std::path::PathBuf;

    const NOW: i64 = 1_800_000_000;

    fn row(display: &str, status: Status) -> Row {
        Row {
            repo: Repo {
                display: display.to_string(),
                path: PathBuf::from(display),
            },
            status,
        }
    }

    fn clean() -> Status {
        Status {
            branch: Some(Branch::Named("main".to_string())),
            ahead: Some(0),
            behind: Some(0),
            last_commit_epoch: Some(NOW - 7_200),
            subject: "a clean commit".to_string(),
            ..Status::default()
        }
    }

    fn dirty() -> Status {
        Status {
            branch: Some(Branch::Named("feature/status".to_string())),
            staged: 3,
            unstaged: 2,
            untracked: 1,
            ahead: Some(2),
            behind: Some(1),
            last_commit_epoch: Some(NOW - 7_200),
            subject: "work in progress".to_string(),
            ..Status::default()
        }
    }

    fn lines(rendered: &str) -> Vec<&str> {
        rendered.lines().collect()
    }

    #[test]
    fn humans_read_ages_by_the_largest_fitting_unit() {
        assert_eq!(human_age(NOW, NOW), "just now");
        assert_eq!(human_age(NOW, NOW - 59), "just now");
        assert_eq!(human_age(NOW, NOW - 60), "1m ago");
        assert_eq!(human_age(NOW, NOW - 3_599), "59m ago");
        assert_eq!(human_age(NOW, NOW - 3_600), "1h ago");
        assert_eq!(human_age(NOW, NOW - 86_399), "23h ago");
        assert_eq!(human_age(NOW, NOW - 86_400), "1d ago");
        assert_eq!(human_age(NOW, NOW - 604_799), "6d ago");
        assert_eq!(human_age(NOW, NOW - 604_800), "1w ago");
        assert_eq!(human_age(NOW, NOW - 2_592_000), "1mo ago");
        assert_eq!(human_age(NOW, NOW - 31_536_000), "1y ago");
        // Clock skew must not print a negative age.
        assert_eq!(human_age(NOW, NOW + 500), "just now");
    }

    #[test]
    fn the_table_aligns_columns_and_marks_dirty_repositories() {
        let rows = [row("alpha", dirty()), row("beta", clean())];
        let rendered = render(&rows, NOW, false);
        let lines = lines(&rendered);
        assert_eq!(lines.len(), 5, "header, two rows, blank line, summary");
        assert!(lines[0].starts_with("PATH"));
        assert!(lines[1].starts_with("alpha"));
        // Right-aligned numeric columns start at the same offset in every row.
        let header = lines[0];
        let dirty_row = lines[1];
        let clean_row = lines[2];
        assert_eq!(
            dirty_row.find("feature/status"),
            clean_row.find("main"),
            "BRANCH column starts at the same cell offset"
        );
        assert_eq!(
            header.find("DIRTY").map(|index| index + 5),
            dirty_row.find('6').map(|index| index + 1),
            "DIRTY numbers are right-aligned with the header"
        );
        assert!(dirty_row.contains("↑2 ↓1"));
        assert!(clean_row.contains("↑0 ↓0"));
        assert!(rendered.contains("2 repos, 1 dirty"));
    }

    #[test]
    fn han_paths_are_padded_by_terminal_cells_not_bytes() {
        let rows = [row("中文仓库", clean()), row("ascii-repo", clean())];
        let rendered = render(&rows, NOW, false);
        let lines = lines(&rendered);
        for line in &lines[1..3] {
            let branch_start = line.find("main").expect("branch column present");
            // Path column width is the widest path (10 cells) plus two cells gap;
            // byte offsets differ between Han and ASCII, cell offsets must not.
            assert_eq!(width(&line[..branch_start]), 12);
        }
    }

    #[test]
    fn an_oversized_path_is_clipped_with_an_ellipsis() {
        let long = "很长的仓库路径".repeat(12);
        let rows = [row(&long, clean())];
        let rendered = render(&rows, NOW, false);
        let line = rendered.lines().nth(1).expect("repository row");
        assert!(line.starts_with(&clip(&long, MAX_PATH_WIDTH)));
        assert!(line.contains('…'));
    }

    #[test]
    fn clean_repositories_render_without_ansi_and_colored_ones_use_the_palette() {
        let clean = render(&[row("alpha", clean())], NOW, false);
        assert!(!clean.contains('\x1b'));
        let colored = render(&[row("alpha", dirty())], NOW, true);
        let Color::Rgb(red, green, blue) = theme::YELLOW else {
            panic!("the palette must provide RGB tokens");
        };
        assert!(colored.contains(&format!("\x1b[38;2;{red};{green};{blue}m")));
        assert!(colored.contains("\x1b[0m"));
    }

    #[test]
    fn git_failures_are_rendered_as_a_red_warning_row() {
        let status = Status {
            error: Some("git status failed: fatal: not a git repository".to_string()),
            ..Status::default()
        };
        let rows = [row("broken", status)];
        let rendered = render(&rows, NOW, false);
        assert!(rendered.contains("! git status failed: fatal: not a git repository"));
        assert!(rendered.contains("1 repos, 0 dirty"));
        // A warning is not a dirty repository, so --fail-dirty stays quiet.
        assert_eq!(exit_code(&rows, true), 0);
    }

    #[test]
    fn fail_dirty_only_changes_the_exit_status() {
        let rows = [row("alpha", dirty()), row("beta", clean())];
        assert_eq!(exit_code(&rows, false), 0);
        assert_eq!(exit_code(&rows, true), 1);
        let clean_rows = [row("beta", clean())];
        assert_eq!(exit_code(&clean_rows, true), 0);
        assert_eq!(exit_code(&[], true), 0);
    }

    #[test]
    fn an_empty_scan_explains_itself_and_still_reports_a_summary() {
        assert_eq!(
            render(&[], NOW, false),
            "no git repositories found under the scanned roots\n0 repos, 0 dirty\n"
        );
        assert_eq!(
            render_json(&[]),
            "{\"repos\":[],\"summary\":{\"repos\":0,\"dirty\":0}}"
        );
    }

    #[test]
    fn json_contains_the_documented_fields_and_null_for_unknown_values() {
        let unknown = Status {
            branch: None,
            error: Some("git status failed: fatal".to_string()),
            ..Status::default()
        };
        let rows = [row("alpha", dirty()), row("with space/中文", unknown)];
        let json = render_json(&rows);
        assert!(json.starts_with("{\"repos\":["));
        assert!(json.contains("\"path\":\"alpha\""));
        assert!(json.contains("\"branch\":\"feature/status\""));
        assert!(
            json.contains("\"staged\":3,\"unstaged\":2,\"untracked\":1,\"ahead\":2,\"behind\":1")
        );
        assert!(json.contains("\"last_commit_epoch\":1799992800"));
        assert!(json.contains("\"subject\":\"work in progress\""));
        assert!(json.contains("\"branch\":null"));
        assert!(json.contains("\"ahead\":null,\"behind\":null,\"last_commit_epoch\":null"));
        assert!(json.contains("\"error\":\"git status failed: fatal\""));
        assert!(json.ends_with("],\"summary\":{\"repos\":2,\"dirty\":1}}"));
    }

    #[test]
    fn json_escapes_quotes_controls_and_backslashes_but_keeps_utf8() {
        assert_eq!(json_escape("plain"), "plain");
        assert_eq!(json_escape("he said \"hi\""), "he said \\\"hi\\\"");
        assert_eq!(json_escape("a\\b"), "a\\\\b");
        assert_eq!(json_escape("line\nnext\tcol\r"), "line\\nnext\\tcol\\r");
        assert_eq!(json_escape("\u{01}\u{08}\u{0c}"), "\\u0001\\b\\f");
        assert_eq!(json_escape("香港 👩‍💻"), "香港 👩‍💻");
        let subject = Status {
            subject: "quote \" and \\ backslash\nnewline".to_string(),
            ..clean()
        };
        let json = render_json(&[row("alpha", subject)]);
        assert!(json.contains("\"subject\":\"quote \\\" and \\\\ backslash\\nnewline\""));
    }
}
