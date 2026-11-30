//! Command line parsing for `mayon-net`.
//!
//! The surface is deliberately small and dependency-free: `--json` for scripts
//! plus the path overrides that let tests (and offline machines) point the
//! probes at fixture trees instead of the real host. There is no config file and
//! no environment variable; everything comes from these arguments.

use std::path::PathBuf;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const USAGE: &str = "\
mayon-net - 只读的本机网络诊断 TUI

用法：mayon-net [选项]

选项：
  --json                 输出机器可读报告（一个 JSON 对象，不启动 TUI）
  --proc-root DIR        /proc 根目录（默认 /proc，可指向测试夹具）
  --sys-root DIR         /sys 根目录（默认 /sys，可指向测试夹具）
  --resolv-conf PATH     DNS 配置文件（默认 /etc/resolv.conf）
  --ports-json PATH      读取既有的 `mayon-tools ports --json` 输出，不执行命令
  -h, --help             显示本帮助
  -V, --version          显示版本

只读取 /proc、/sys、/etc/resolv.conf 和监听端口；不写配置、不需要 root。
链路、路由、DNS 与 Wi‑Fi 在启动时读取；只有显式按 p 才会执行一次有界的
`ping -c 1 -W 2 <gateway>`，--json 模式不发送任何数据包。
退出状态：0 报告或 TUI 正常结束，64 参数错误或没有交互终端，74 输出错误。
";

/// The filesystem roots the probes read.
///
/// Defaults are the real host paths; every field can be redirected through the
/// CLI so unit tests run against a temporary fixture tree without touching the
/// machine and without privileges.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub proc_root: PathBuf,
    pub sys_root: PathBuf,
    pub resolv_conf: PathBuf,
}

impl Default for Paths {
    fn default() -> Self {
        Self {
            proc_root: PathBuf::from("/proc"),
            sys_root: PathBuf::from("/sys"),
            resolv_conf: PathBuf::from("/etc/resolv.conf"),
        }
    }
}

/// Fully resolved run options.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub json: bool,
    pub paths: Paths,
    pub ports_json: Option<PathBuf>,
}

/// What the arguments asked for. Help and version short-circuit before any file
/// or command work happens.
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
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(Invocation::Help),
            "-V" | "--version" => return Ok(Invocation::Version),
            "--json" => options.json = true,
            "--proc-root" => {
                options.paths.proc_root = PathBuf::from(next_value(&mut arguments, "--proc-root")?);
            }
            "--sys-root" => {
                options.paths.sys_root = PathBuf::from(next_value(&mut arguments, "--sys-root")?);
            }
            "--resolv-conf" => {
                options.paths.resolv_conf =
                    PathBuf::from(next_value(&mut arguments, "--resolv-conf")?);
            }
            "--ports-json" => {
                options.ports_json =
                    Some(PathBuf::from(next_value(&mut arguments, "--ports-json")?));
            }
            other => {
                if let Some((option, value)) = other.split_once('=') {
                    match option {
                        "--proc-root" => options.paths.proc_root = PathBuf::from(value),
                        "--sys-root" => options.paths.sys_root = PathBuf::from(value),
                        "--resolv-conf" => options.paths.resolv_conf = PathBuf::from(value),
                        "--ports-json" => options.ports_json = Some(PathBuf::from(value)),
                        _ => return Err(format!("未知选项：{other}")),
                    }
                } else if other.starts_with('-') && other != "-" {
                    return Err(format!("未知选项：{other}"));
                } else {
                    return Err(format!("不接受的参数：{other}"));
                }
            }
        }
    }
    Ok(Invocation::Run(options))
}

fn next_value<I>(arguments: &mut I, option: &str) -> Result<String, String>
where
    I: Iterator<Item = String>,
{
    arguments
        .next()
        .ok_or_else(|| format!("{option} 需要一个值"))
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
    fn defaults_read_the_real_host_paths_and_start_the_tui() {
        let options = options(&[]);
        assert!(!options.json);
        assert_eq!(options.paths, Paths::default());
        assert_eq!(options.ports_json, None);
    }

    #[test]
    fn path_overrides_accept_both_spellings() {
        let options = options(&[
            "--proc-root",
            "/fixture/proc",
            "--sys-root=/fixture/sys",
            "--resolv-conf",
            "/fixture/resolv.conf",
            "--ports-json=/fixture/ports.json",
        ]);
        assert_eq!(options.paths.proc_root, PathBuf::from("/fixture/proc"));
        assert_eq!(options.paths.sys_root, PathBuf::from("/fixture/sys"));
        assert_eq!(
            options.paths.resolv_conf,
            PathBuf::from("/fixture/resolv.conf")
        );
        assert_eq!(
            options.ports_json,
            Some(PathBuf::from("/fixture/ports.json"))
        );
        assert!(!options.json);
    }

    #[test]
    fn json_combines_with_path_overrides() {
        let options = options(&["--json", "--proc-root", "/p"]);
        assert!(options.json);
        assert_eq!(options.paths.proc_root, PathBuf::from("/p"));
    }

    #[test]
    fn help_and_version_short_circuit() {
        assert_eq!(parse(&["--json", "-h"]), Ok(Invocation::Help));
        assert_eq!(parse(&["--help"]), Ok(Invocation::Help));
        assert_eq!(parse(&["-V"]), Ok(Invocation::Version));
        assert_eq!(parse(&["--version"]), Ok(Invocation::Version));
    }

    #[test]
    fn invalid_arguments_are_rejected_with_chinese_messages() {
        let missing = parse(&["--proc-root"]).unwrap_err();
        assert!(missing.contains("需要一个值"), "got: {missing}");
        let unknown = parse(&["--wat"]).unwrap_err();
        assert!(unknown.contains("未知选项"), "got: {unknown}");
        assert!(parse(&["stray"]).is_err());
        assert!(parse(&["--json=always"]).is_err());
    }
}
