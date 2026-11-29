//! Read-only overview of the git repositories under one or more directories.
//!
//! The tool walks the filesystem for `.git` markers (directories, or the `.git`
//! files that git worktrees and submodules use), reads every repository with
//! two read-only git commands and prints one aligned line per repository. It
//! never writes configuration, state or the repositories themselves;
//! `GIT_OPTIONAL_LOCKS=0` additionally keeps `git status` from refreshing the
//! index on disk.
//!
//! Layers:
//! - [`cli`] parses the small command line (no argument-parser dependency).
//! - [`scan`] discovers repositories below the roots, skips noise directories
//!   and deduplicates paths shared by overlapping roots.
//! - [`status`] runs git and parses porcelain v2 plus the last commit.
//! - [`render`] produces the colored table, the JSON document and the exit
//!   status.

pub mod cli;
pub mod render;
pub mod scan;
pub mod status;

use std::time::{SystemTime, UNIX_EPOCH};

pub use cli::{parse_args, ColorMode, Invocation, Options, USAGE, VERSION};
pub use render::{exit_code, render, render_json};
pub use scan::{discover, validate_roots, Repo};
pub use status::{read_status, Branch, Status};

/// A discovered repository together with its read status, in output order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub repo: Repo,
    pub status: Status,
}

/// Read every repository in order. A failed git call becomes a warning on that
/// row; it never aborts the report.
pub fn collect(repos: &[Repo]) -> Vec<Row> {
    repos
        .iter()
        .map(|repo| Row {
            repo: repo.clone(),
            status: read_status(&repo.path),
        })
        .collect()
}

/// Seconds since the Unix epoch; commit ages are rendered against this.
pub fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64)
}
