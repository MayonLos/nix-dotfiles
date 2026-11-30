//! `mayon-backup`: read-only restic repository and snapshot overview.
//!
//! It answers "did the backups run, how old is the newest one, and is the
//! destination full" without ever writing anything:
//!
//! - a user-owned, program-read-only `~/.config/mayon-backup/config.toml` names
//!   the repository (`repo`), an optional `password_file`, an optional `host`
//!   filter and the freshness threshold (`newest_max_age_hours`, default 48);
//! - `restic snapshots --json` and `restic stats --json --mode raw-data` are the
//!   only restic commands, run with `--no-lock --no-cache` so restic writes
//!   neither repository lock files nor its local cache;
//! - `df -P -B1` reads the destination file system's free space for local
//!   repositories.
//!
//! The tool never runs `backup`, `restore`, `forget`, `prune` or `check`, never
//! writes configuration or history, and it is a hard error to build any other
//! restic subcommand ([`restic::READ_ONLY_SUBCOMMANDS`]).
//!
//! Layers:
//! - [`config`]: read-only config loading and the example block shown in the UI.
//! - [`runner`]: the only command-execution boundary, injectable for tests.
//! - [`restic`]: read-only command construction and restic/df JSON parsing.
//! - [`report`]: the shared [`report::Overview`] and its stable JSON document.
//! - [`app`] / [`ui`]: event-driven mayon-ui TUI (paused on focus loss).
//! - [`cli`]: the small command line.
//!
//! Tests inject a fixture command runner and never start restic or read the real
//! host configuration.

pub mod app;
pub mod cli;
pub mod config;
pub mod report;
pub mod restic;
pub mod runner;
pub mod ui;

pub use cli::{parse_args, Invocation, Options, USAGE, VERSION};
pub use config::{Config, ConfigState, LoadedConfig};
pub use report::Overview;

#[cfg(test)]
mod test_support;
