//! Read-only git status for one repository.
//!
//! Two commands per repository: `git status --porcelain=v2 --branch
//! --untracked-files=normal` for the branch, tracking and change counts, then
//! `git log -1 --format=%ct%x00%s` for the last commit. Both run with
//! `GIT_OPTIONAL_LOCKS=0` and with the caller's repository-redirection
//! variables removed, so a scan can never touch or mistake another repository.
//!
//! A failing command is returned as a `Status::error` warning; the caller still
//! renders a row instead of aborting the report.

use std::path::Path;
use std::process::{Command, Output};

/// What HEAD points at. Detached HEAD has no branch name worth printing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Branch {
    Named(String),
    Detached,
}

impl Branch {
    pub fn label(&self) -> &str {
        match self {
            Self::Named(name) => name,
            Self::Detached => "(detached)",
        }
    }
}

/// The state of one repository as shown in the report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// `None` only when the status command failed and the branch is unknown.
    pub branch: Option<Branch>,
    pub staged: u32,
    pub unstaged: u32,
    pub untracked: u32,
    /// `None` when the branch has no upstream (or status failed), which is not
    /// the same as being in sync with it.
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
    /// `None` for a repository without commits.
    pub last_commit_epoch: Option<i64>,
    pub subject: String,
    /// Non-fatal git failure: rendered red after the row, never fatal.
    pub error: Option<String>,
}

impl Status {
    /// Total number of changed entries, the table's DIRTY column.
    pub fn changes(&self) -> u32 {
        self.staged
            .saturating_add(self.unstaged)
            .saturating_add(self.untracked)
    }

    pub fn dirty(&self) -> bool {
        self.changes() > 0
    }

    fn failure(message: String) -> Self {
        Self {
            error: Some(message),
            ..Self::default()
        }
    }
}

/// Parsed `--porcelain=v2 --branch` output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Porcelain {
    pub branch: Option<Branch>,
    /// Branch oid is `(initial)`: the repository has no commits yet.
    pub no_commits: bool,
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
    pub staged: u32,
    pub unstaged: u32,
    pub untracked: u32,
}

/// Parse porcelain v2 records. Only the counts and branch/tracking headers are
/// needed, so paths are deliberately never split or interpreted: they can
/// contain spaces, quotes and non-ASCII bytes.
pub fn parse_porcelain(output: &str) -> Porcelain {
    let mut porcelain = Porcelain::default();
    for line in output.lines() {
        if let Some(header) = line.strip_prefix("# ") {
            parse_header(header, &mut porcelain);
        } else if line.starts_with("1 ") || line.starts_with("2 ") {
            // The second field is the two-character XY status.
            if let Some(xy) = line.split(' ').nth(1) {
                count_entry(xy, &mut porcelain);
            }
        } else if line.starts_with("u ") {
            // Unmerged paths are unresolved worktree state. Count them once so
            // a conflicted file does not inflate DIRTY beyond one entry.
            porcelain.unstaged = porcelain.unstaged.saturating_add(1);
        } else if line.starts_with("? ") {
            porcelain.untracked = porcelain.untracked.saturating_add(1);
        }
        // `!` ignored entries are not requested and need no counter.
    }
    porcelain
}

fn parse_header(header: &str, porcelain: &mut Porcelain) {
    let Some((key, value)) = header.split_once(' ') else {
        return;
    };
    match key {
        "branch.head" => {
            porcelain.branch = Some(if value == "(detached)" {
                Branch::Detached
            } else {
                Branch::Named(value.to_string())
            });
        }
        "branch.oid" => porcelain.no_commits = value == "(initial)",
        "branch.ab" => {
            let mut fields = value.split(' ');
            porcelain.ahead = fields
                .next()
                .and_then(|field| field.strip_prefix('+'))
                .and_then(|count| count.parse().ok());
            porcelain.behind = fields
                .next()
                .and_then(|field| field.strip_prefix('-'))
                .and_then(|count| count.parse().ok());
        }
        _ => {}
    }
}

fn count_entry(xy: &str, porcelain: &mut Porcelain) {
    let bytes = xy.as_bytes();
    let Some(index_status) = bytes.first() else {
        return;
    };
    let worktree_status = bytes.get(1).copied().unwrap_or(b'.');
    if *index_status != b'.' {
        porcelain.staged = porcelain.staged.saturating_add(1);
    }
    if worktree_status != b'.' {
        porcelain.unstaged = porcelain.unstaged.saturating_add(1);
    }
}

/// Read one repository. Never fails: problems become `Status::error`.
pub fn read_status(repository: &Path) -> Status {
    let output = match git(
        repository,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=normal",
        ],
    ) {
        Ok(output) if output.status.success() => output,
        Ok(output) => {
            return Status::failure(format!("git status failed: {}", first_line(&output.stderr)));
        }
        Err(error) => return Status::failure(format!("could not run git: {error}")),
    };
    let porcelain = parse_porcelain(&String::from_utf8_lossy(&output.stdout));
    let mut status = Status {
        branch: porcelain.branch,
        staged: porcelain.staged,
        unstaged: porcelain.unstaged,
        untracked: porcelain.untracked,
        ahead: porcelain.ahead,
        behind: porcelain.behind,
        ..Status::default()
    };
    if porcelain.no_commits {
        return status;
    }
    match git(repository, &["log", "-1", "--format=%ct%x00%s"]) {
        Ok(output) if output.status.success() => match parse_last_commit(&output.stdout) {
            Ok(Some((epoch, subject))) => {
                status.last_commit_epoch = Some(epoch);
                status.subject = subject;
            }
            Ok(None) => {}
            Err(message) => status.error = Some(message),
        },
        Ok(output) => {
            status.error = Some(format!("git log failed: {}", first_line(&output.stderr)));
        }
        Err(error) => status.error = Some(format!("could not run git: {error}")),
    }
    status
}

fn git(repository: &Path, arguments: &[&str]) -> std::io::Result<Output> {
    Command::new("git")
        .arg("-C")
        .arg(repository)
        .args(arguments)
        // Read-only scan: do not let status refresh the index, and ignore an
        // inherited GIT_DIR-style environment that would point somewhere else.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_COMMON_DIR")
        .output()
}

fn parse_last_commit(stdout: &[u8]) -> Result<Option<(i64, String)>, String> {
    let text = String::from_utf8_lossy(stdout);
    let text = text.trim_end_matches('\n');
    if text.is_empty() {
        return Ok(None);
    }
    let Some((epoch, subject)) = text.split_once('\0') else {
        return Err("unexpected git log output".to_string());
    };
    let epoch = epoch
        .parse::<i64>()
        .map_err(|_| "unexpected git log timestamp".to_string())?;
    Ok(Some((epoch, subject.to_string())))
}

fn first_line(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let line = text.lines().next().unwrap_or_default().trim();
    if line.is_empty() {
        "unknown git error".to_string()
    } else {
        line.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLEAN: &str = "\
# branch.oid 1234567890abcdef1234567890abcdef12345678
# branch.head main
# branch.upstream origin/main
# branch.ab +0 -0
";

    #[test]
    fn a_clean_tracked_branch_has_no_changes() {
        let porcelain = parse_porcelain(CLEAN);
        assert_eq!(porcelain.branch, Some(Branch::Named("main".to_string())));
        assert_eq!(
            (porcelain.staged, porcelain.unstaged, porcelain.untracked),
            (0, 0, 0)
        );
        assert_eq!((porcelain.ahead, porcelain.behind), (Some(0), Some(0)));
        assert!(!porcelain.no_commits);
    }

    #[test]
    fn changed_entries_split_into_index_and_worktree_counts() {
        let fixture = "\
# branch.oid 1234567890abcdef1234567890abcdef12345678
# branch.head feature/status
# branch.upstream origin/feature/status
# branch.ab +3 -2
1 M. N... 100644 100644 100644 aaaa bbbb src/index-only.rs
1 .M N... 100644 100644 100644 aaaa bbbb src/worktree-only.rs
1 MM N... 100644 100644 100644 aaaa bbbb src/both.rs
2 R. N... 100644 100644 100644 aaaa bbbb R100 src/renamed.rs\tsrc/original.rs
? notes with spaces.txt
";
        let porcelain = parse_porcelain(fixture);
        assert_eq!(
            (porcelain.staged, porcelain.unstaged, porcelain.untracked),
            (3, 2, 1)
        );
        assert_eq!((porcelain.ahead, porcelain.behind), (Some(3), Some(2)));
    }

    #[test]
    fn untracked_and_conflicted_entries_are_counted_once_each() {
        let fixture = "\
# branch.head main
u UU N... 100644 100644 100644 100644 aaaa bbbb cccc conflict.txt
? untracked-a
? untracked-b
";
        let porcelain = parse_porcelain(fixture);
        assert_eq!(porcelain.staged, 0);
        assert_eq!(porcelain.unstaged, 1);
        assert_eq!(porcelain.untracked, 2);
    }

    #[test]
    fn a_detached_head_has_no_branch_name() {
        let fixture = "\
# branch.oid 1234567890abcdef1234567890abcdef12345678
# branch.head (detached)
";
        let porcelain = parse_porcelain(fixture);
        assert_eq!(porcelain.branch, Some(Branch::Detached));
        assert_eq!(
            porcelain.branch.as_ref().map(Branch::label),
            Some("(detached)")
        );
        assert_eq!((porcelain.ahead, porcelain.behind), (None, None));
    }

    #[test]
    fn an_unborn_branch_is_recognized_and_has_no_tracking_counts() {
        let fixture = "\
# branch.oid (initial)
# branch.head main
";
        let porcelain = parse_porcelain(fixture);
        assert!(porcelain.no_commits);
        assert_eq!(porcelain.branch, Some(Branch::Named("main".to_string())));
        assert_eq!((porcelain.ahead, porcelain.behind), (None, None));
    }

    #[test]
    fn a_branch_without_upstream_has_unknown_tracking() {
        let fixture = "\
# branch.oid 1234567890abcdef1234567890abcdef12345678
# branch.head local-only
";
        assert_eq!(parse_porcelain(fixture).ahead, None);
        assert_eq!(parse_porcelain(fixture).behind, None);
    }

    #[test]
    fn a_last_commit_line_splits_on_the_nul_separator() {
        assert_eq!(
            parse_last_commit(b"1700000000\0fix: parse the status\n"),
            Ok(Some((1_700_000_000, "fix: parse the status".to_string())))
        );
        assert_eq!(parse_last_commit(b""), Ok(None));
        assert_eq!(
            parse_last_commit(b"1700000000 subject-without-separator"),
            Err("unexpected git log output".to_string())
        );
        assert_eq!(
            parse_last_commit(b"not-a-time\0subject"),
            Err("unexpected git log timestamp".to_string())
        );
    }

    #[test]
    fn status_totals_and_dirty_flag_are_derived_from_the_counts() {
        let mut status = Status::default();
        assert!(!status.dirty());
        status.staged = 1;
        status.untracked = 1;
        assert_eq!(status.changes(), 2);
        assert!(status.dirty());
    }

    #[test]
    fn the_first_stderr_line_is_used_for_the_warning() {
        assert_eq!(
            first_line(b"fatal: not a git repository\nsecond line\n"),
            "fatal: not a git repository"
        );
        assert_eq!(first_line(b""), "unknown git error");
    }
}
