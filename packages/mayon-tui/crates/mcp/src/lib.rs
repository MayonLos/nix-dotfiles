//! `mayon-mcp` is a read-only Model Context Protocol server over stdio.
//!
//! It exposes the Mayon host tools (`mayon-doctor`, `mayon-git` and the
//! `mayon-tools` subcommands) to an MCP client such as DeepSeek Harness. Every
//! tool runs the installed binary directly with `--json` and returns that JSON
//! as MCP text content; the server never writes configuration, never uses a
//! shell and never starts a TUI.
//!
//! Module layout:
//!
//! - [`protocol`]: JSON-RPC 2.0 framing for the newline-delimited stdio
//!   transport.
//! - [`server`]: MCP lifecycle, dispatch and tool-result/error shaping.
//! - [`tools`]: the single source of truth for tool schemas, argument
//!   validation and command construction.
//! - [`exec`]: bounded, shell-free child-process execution.

pub mod exec;
pub mod protocol;
pub mod server;
pub mod tools;

/// Crate version reported by `--version` and in `serverInfo.version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const USAGE: &str = "\
mayon-mcp - read-only Mayon host tools over the Model Context Protocol (stdio)

Usage: mayon-mcp [OPTIONS]

Options:
  -h, --help       print this help
  -V, --version    print the version

The server speaks newline-delimited JSON-RPC 2.0 on stdin/stdout and supports
initialize, notifications/initialized, ping, tools/list and tools/call for the
read-only tools mayon_doctor, mayon_git, mayon_ports, mayon_keys and
mayon_docker. It never writes to stdout except JSON-RPC messages; diagnostics
and logs go to stderr.
";
