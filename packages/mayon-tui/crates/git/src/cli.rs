//! Command line parsing for `mayon-git`.
//!
//! The surface is deliberately tiny and dependency-free: repeated `--root`,
//! `--depth`, `--json`, `--color` and `--fail-dirty`, plus help and version.
//! Both `--opt value` and `--opt=value` are accepted because shells and scripts
//! disagree about which one they naturally write.

use std::path::PathBuf;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const USAGE: &str = "\
mayon-git - read-only overview of the git repositories under one or more directories

Usage: mayon-git [OPTIONS]

Options:
  --root DIR       scan DIR for repositories (repeatable; default: .)
  --depth N        directory levels below each root to scan (default: 3)
  --json           machine-readable report (one JSON object, never colored)
  --color WHEN     auto, always or never (default: auto: tty only)
  --fail-dirty     exit 1 when at least one repository is dirty
  -h, --help       print this help
  -V, --version    print the version

Exit status: 0 report written, 1 dirty with --fail-dirty, 64 invalid arguments,
74 output error. The scan is read-only: it never writes configuration, state or
a repository (git runs with GIT_OPTIONAL_LOCKS=0).
";

/// When to emit 24-bit ANSI colors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorMode {
    #[default]
    Auto,
    Always,
    Never,
}

impl ColorMode {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "auto" => Ok(Self::Auto),
            "always" => Ok(Self::Always),
            "never" => Ok(Self::Never),
            other => Err(format!(
                "--color expects auto, always or never, got: {other}"
            )),
        }
    }

    /// `stdout_is_terminal` comes from `std::io::IsTerminal`; the caller only
    /// asks once, after deciding whether the output is the JSON document.
    pub fn enabled(self, stdout_is_terminal: bool) -> bool {
        match self {
            Self::Auto => stdout_is_terminal,
            Self::Always => true,
            Self::Never => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub roots: Vec<PathBuf>,
    pub depth: usize,
    pub json: bool,
    pub color: ColorMode,
    pub fail_dirty: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            depth: 3,
            json: false,
            color: ColorMode::Auto,
            fail_dirty: false,
        }
    }
}

/// What the arguments asked for. Help and version short-circuit before any
/// filesystem or git work happens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invocation {
    Run(Options),
    Help,
    Version,
}

pub fn parse_args<I>(arguments: I) -> Result<Invocation, String>
where
    I: IntoIterator<Item = String>,
{
    let mut options = Options::default();
    let mut roots = Vec::new();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(Invocation::Help),
            "-V" | "--version" => return Ok(Invocation::Version),
            "--json" => options.json = true,
            "--fail-dirty" => options.fail_dirty = true,
            "--root" => roots.push(PathBuf::from(next_value(&mut arguments, "--root")?)),
            "--depth" => options.depth = parse_depth(&next_value(&mut arguments, "--depth")?)?,
            "--color" => {
                options.color = ColorMode::parse(&next_value(&mut arguments, "--color")?)?;
            }
            other => {
                if let Some(value) = other.strip_prefix("--root=") {
                    roots.push(PathBuf::from(value));
                } else if let Some(value) = other.strip_prefix("--depth=") {
                    options.depth = parse_depth(value)?;
                } else if let Some(value) = other.strip_prefix("--color=") {
                    options.color = ColorMode::parse(value)?;
                } else if other.starts_with('-') && other != "-" {
                    return Err(format!("unknown option: {other}"));
                } else {
                    return Err(format!("unexpected argument: {other}"));
                }
            }
        }
    }
    if roots.is_empty() {
        roots.push(PathBuf::from("."));
    }
    options.roots = roots;
    Ok(Invocation::Run(options))
}

fn next_value<I>(arguments: &mut I, option: &str) -> Result<String, String>
where
    I: Iterator<Item = String>,
{
    arguments
        .next()
        .ok_or_else(|| format!("{option} needs a value"))
}

fn parse_depth(value: &str) -> Result<usize, String> {
    value
        .parse()
        .map_err(|_| format!("--depth expects a non-negative integer, got: {value}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Invocation, String> {
        parse_args(arguments.iter().map(|argument| (*argument).to_string()))
    }

    fn options(arguments: &[&str]) -> Options {
        match parse(arguments) {
            Ok(Invocation::Run(options)) => options,
            other => panic!("expected a run invocation, got {other:?}"),
        }
    }

    #[test]
    fn defaults_scan_the_current_directory_three_levels_deep() {
        let options = options(&[]);
        assert_eq!(options.roots, [PathBuf::from(".")]);
        assert_eq!(options.depth, 3);
        assert!(!options.json);
        assert_eq!(options.color, ColorMode::Auto);
        assert!(!options.fail_dirty);
    }

    #[test]
    fn roots_repeat_in_order_and_take_both_formats() {
        let options = options(&["--root", "/a", "--root=/b", "--root", "c"]);
        assert_eq!(
            options.roots,
            [PathBuf::from("/a"), PathBuf::from("/b"), PathBuf::from("c")]
        );
    }

    #[test]
    fn flags_and_value_options_are_combined() {
        let options = options(&["--json", "--fail-dirty", "--depth=0", "--color", "always"]);
        assert!(options.json);
        assert!(options.fail_dirty);
        assert_eq!(options.depth, 0);
        assert_eq!(options.color, ColorMode::Always);
        assert_eq!(options.roots, [PathBuf::from(".")]);
    }

    #[test]
    fn help_and_version_short_circuit() {
        assert_eq!(parse(&["--json", "-h"]), Ok(Invocation::Help));
        assert_eq!(parse(&["--help"]), Ok(Invocation::Help));
        assert_eq!(parse(&["-V"]), Ok(Invocation::Version));
        assert_eq!(parse(&["--version"]), Ok(Invocation::Version));
    }

    #[test]
    fn invalid_arguments_are_rejected() {
        assert!(parse(&["--root"]).is_err());
        assert!(parse(&["--depth", "-1"]).is_err());
        assert!(parse(&["--depth", "many"]).is_err());
        assert!(parse(&["--color", "sometimes"]).is_err());
        assert!(parse(&["--wat"]).is_err());
        assert!(parse(&["stray"]).is_err());
    }

    #[test]
    fn color_modes_follow_the_terminal_and_the_flag() {
        assert!(ColorMode::Always.enabled(false));
        assert!(!ColorMode::Never.enabled(true));
        assert!(ColorMode::Auto.enabled(true));
        assert!(!ColorMode::Auto.enabled(false));
    }
}
