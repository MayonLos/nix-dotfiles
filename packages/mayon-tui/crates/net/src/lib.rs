//! Read-only local network diagnostics for this host.
//!
//! The binary has two faces over one probe layer: an event-driven `mayon-ui` TUI
//! (default) and a stable `--json` report. Nothing is written to the host:
//! links, addresses, routes and DNS come from `/proc`, `/sys` and
//! `/etc/resolv.conf`, listeners come from `mayon-tools ports --json`, and the
//! only network probe is one bounded `ping -c 1` on an explicit key press.
//!
//! Layers:
//! - [`cli`]: the tiny argument surface and the resolved fixture paths.
//! - [`model`]: the stable data model shared by the TUI and the JSON document.
//! - [`runner`]: bounded subprocess execution and the seam the tests replace.
//! - [`probe`]: the read-only parsers and probes.
//! - [`report`]: the `--json` document.
//! - [`app`] (with the private `view` module): the TUI state machine and drawing.

pub mod app;
pub mod cli;
pub mod model;
pub mod probe;
pub mod report;
pub mod runner;
mod view;

#[cfg(test)]
mod probe_tests;
#[cfg(test)]
mod test_support;

pub use cli::{parse_args, Invocation, Options, Paths, USAGE, VERSION};
pub use report::render_json;
