//! Read-only NixOS overview: generations, store reachability and flake inputs.
//!
//! `mayon-nix` never writes configuration or state and never runs a mutating
//! command: the only external program it executes is `nix path-info`, which
//! reads the store. The terminal UI and the `--json` report are two renderings
//! of the same [`report::Snapshot`]; the UI additionally loads the two optional
//! fields (generation closure sizes and the reachable store size estimate) in a
//! background job so the first frame never waits for nix.
//!
//! Layers:
//! - [`cli`] parses the small command line; every system path is overridable
//!   so tests never read the real host.
//! - [`profiles`] scans generation symlinks and the systemd-boot EFI variables.
//! - [`store`] lists GC roots and estimates the reachable store size.
//! - [`flake`] parses the repository `flake.lock`.
//! - [`report`] assembles the snapshot and the stable JSON document.
//! - [`app`] is the event-driven mayon-ui TUI.

pub mod app;
pub mod cli;
pub mod flake;
pub mod profiles;
pub mod report;
pub mod store;

pub use cli::{parse_args, Invocation, Options, USAGE, VERSION};
pub use report::{build_report, collect, Report, Snapshot};

/// Version of the `flake.lock` schema this tool understands. Newer locks are
/// still displayed; only the input walk is schema dependent.
pub const FLAKE_LOCK_VERSION: u64 = 7;

#[cfg(test)]
mod test_support;
