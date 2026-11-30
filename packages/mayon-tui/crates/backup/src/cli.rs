//! Command-line parsing for `mayon-backup`.
//!
//! The surface is deliberately tiny: one JSON mode, an explicit config path and
//! an optional restic binary path so the tool also works when `restic` is not on
//! `PATH` (for example inside the wrapped `mayon-tools` output). No argument
//! enables a write operation, and there is no argument parser dependency.

use std::path::PathBuf;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const USAGE: &str = "\
mayon-backup - restic 备份的只读概览

用法：mayon-backup [选项]

选项：
  --json             输出稳定的 JSON 报告，不启动 TUI
  --config PATH      指定只读配置文件（默认 ~/.config/mayon-backup/config.toml）
  --restic PATH      指定 restic 可执行文件（默认在 PATH 中查找 restic）
  -h, --help         显示本帮助
  -V, --version      显示版本

不带 --json 时打开只读 TUI。工具只执行 restic 的只读子命令
snapshots / stats 和 df 读取剩余空间，绝不执行 backup、restore、forget、
prune、check，也不写配置、缓存或状态。

退出码：0 正常（TUI 正常退出，或 --json 状态正常且未超过阈值）；
1 --json 报告为未配置 / 查询失败 / 最新快照超过阈值；64 参数错误或非交互
终端；74 终端或输出错误。
";

/// Fully resolved run options.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub json: bool,
    pub config: Option<PathBuf>,
    pub restic: Option<PathBuf>,
}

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
    let mut arguments = arguments.into_iter().peekable();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(Invocation::Help),
            "-V" | "--version" => return Ok(Invocation::Version),
            "--json" => options.json = true,
            "--config" => {
                options.config = Some(next_value(&mut arguments, "--config")?);
            }
            "--restic" => {
                options.restic = Some(next_value(&mut arguments, "--restic")?);
            }
            other => {
                if let Some((option, value)) = other.split_once('=') {
                    match option {
                        "--config" => options.config = Some(PathBuf::from(value)),
                        "--restic" => options.restic = Some(PathBuf::from(value)),
                        _ => return Err(unknown(other)),
                    }
                } else if other.starts_with('-') && other != "-" {
                    return Err(unknown(other));
                } else {
                    return Err(format!(
                        "多余的参数 {other}；运行 mayon-backup --help 查看用法"
                    ));
                }
            }
        }
    }
    Ok(Invocation::Run(options))
}

fn next_value<I>(arguments: &mut I, option: &str) -> Result<PathBuf, String>
where
    I: Iterator<Item = String>,
{
    let value = arguments
        .next()
        .ok_or_else(|| format!("{option} 需要一个路径"))?;
    if value.is_empty() {
        return Err(format!("{option} 需要一个非空路径"));
    }
    Ok(PathBuf::from(value))
}

fn unknown(option: &str) -> String {
    format!("未知选项 {option}；运行 mayon-backup --help 查看用法")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Invocation, String> {
        parse_args(arguments.iter().map(|argument| (*argument).to_owned()))
    }

    fn options(arguments: &[&str]) -> Options {
        match parse(arguments) {
            Ok(Invocation::Run(options)) => options,
            other => panic!("expected a run invocation, got {other:?}"),
        }
    }

    #[test]
    fn defaults_open_the_tui_with_resolved_paths() {
        let options = options(&[]);
        assert!(!options.json);
        assert_eq!(options.config, None);
        assert_eq!(options.restic, None);
    }

    #[test]
    fn every_option_accepts_the_separate_and_equals_forms() {
        let options = options(&[
            "--json",
            "--config",
            "/tmp/config.toml",
            "--restic=/nix/store/x/bin/restic",
        ]);
        assert!(options.json);
        assert_eq!(options.config, Some(PathBuf::from("/tmp/config.toml")));
        assert_eq!(
            options.restic,
            Some(PathBuf::from("/nix/store/x/bin/restic"))
        );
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
        assert!(parse(&["--config"]).is_err());
        assert!(parse(&["--restic"]).is_err());
        assert!(parse(&["--json=yes"]).is_err());
        assert!(parse(&["--wat"]).is_err());
        assert!(parse(&["stray"]).is_err());
    }

    #[test]
    fn usage_documents_the_read_only_boundary() {
        assert!(USAGE.contains("--json"));
        assert!(USAGE.contains("snapshots / stats"));
        assert!(USAGE.contains("绝不执行"));
        assert!(USAGE.contains("mayon-backup/config.toml"));
    }
}
