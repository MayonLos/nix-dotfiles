//! Command-line parsing. The TUI is the default and only interactive mode.

use std::path::PathBuf;

pub const USAGE: &str = "\
mayon-notes — Obsidian vault 浏览器与日记捕捉

用法:
  mayon-notes [--vault PATH]

选项:
  --vault PATH   覆盖配置中的 vault（默认 ~/Documents/notes/learning）
  -h, --help     显示本帮助
  -V, --version  显示版本

配置: ${XDG_CONFIG_HOME:-~/.config}/mayon-notes/config.toml（只读，可设 vault 与 inbox）
按键: / 搜索  Enter 预览  n 捕捉  b 反向链接  ? 帮助  q 退出
";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub vault: Option<PathBuf>,
    pub help: bool,
    pub version: bool,
}

/// Parse arguments after the program name. Unknown arguments are an error so a
/// typo never silently opens the default vault.
pub fn parse<I>(arguments: I) -> Result<Options, String>
where
    I: IntoIterator<Item = String>,
{
    let mut options = Options::default();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "-h" | "--help" => options.help = true,
            "-V" | "--version" => options.version = true,
            "--vault" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| "--vault 需要一个目录参数".to_owned())?;
                options.vault = Some(PathBuf::from(value));
            }
            other if other.starts_with("--vault=") => {
                let value = &other["--vault=".len()..];
                if value.is_empty() {
                    return Err("--vault 需要一个目录参数".to_owned());
                }
                options.vault = Some(PathBuf::from(value));
            }
            other => return Err(format!("未知参数：{other}")),
        }
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(arguments: &[&str]) -> Result<Options, String> {
        parse(arguments.iter().map(|argument| (*argument).to_owned()))
    }

    #[test]
    fn no_arguments_starts_the_default_tui() {
        assert_eq!(parse_args(&[]).unwrap(), Options::default());
    }

    #[test]
    fn vault_accepts_both_forms() {
        assert_eq!(
            parse_args(&["--vault", "/tmp/notes"]).unwrap().vault,
            Some(PathBuf::from("/tmp/notes"))
        );
        assert_eq!(
            parse_args(&["--vault=/tmp/notes"]).unwrap().vault,
            Some(PathBuf::from("/tmp/notes"))
        );
    }

    #[test]
    fn help_and_version_are_flags() {
        let options = parse_args(&["--help", "--version"]).unwrap();
        assert!(options.help);
        assert!(options.version);
        assert!(parse_args(&["-h"]).unwrap().help);
        assert!(parse_args(&["-V"]).unwrap().version);
    }

    #[test]
    fn missing_value_and_unknown_arguments_are_errors() {
        assert!(parse_args(&["--vault"]).unwrap_err().contains("目录参数"));
        assert!(parse_args(&["--vault="]).unwrap_err().contains("目录参数"));
        assert!(parse_args(&["--nope"]).unwrap_err().contains("未知参数"));
        assert!(parse_args(&["extra"]).unwrap_err().contains("未知参数"));
    }
}
