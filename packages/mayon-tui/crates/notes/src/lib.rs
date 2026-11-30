//! `mayon-notes` — a read-only Obsidian vault browser with one guarded write
//! path (the daily capture).
//!
//! Layers:
//! - [`config`]: read-only user config; missing files fall back to defaults.
//! - [`vault`]: recursive `*.md` scan sorted by mtime, wikilinks and backlinks.
//! - [`markdown`]: plain-text block classification for the preview.
//! - [`capture`]: the only write operation; refuses a missing inbox and appends
//!   instead of overwriting an existing daily note.
//! - [`app`]: state machine and key handling, testable without a terminal.
//! - [`ui`]: frameless mayon-ui rendering.
//! - [`cli`]: argument parsing.
//!
//! Data boundary: the vault is only read, `~/.config/mayon-notes/config.toml` is
//! only read, and nothing is created outside the already-existing inbox except
//! the dated daily note itself. There is no network access.

pub mod app;
pub mod capture;
pub mod cli;
pub mod config;
pub mod markdown;
pub mod ui;
pub mod vault;

#[cfg(test)]
pub(crate) mod test_support;

pub use app::App;
pub use config::Config;
pub use vault::{Note, Vault};
