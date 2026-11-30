//! Read-only `~/.config/mayon-backup/config.toml`.
//!
//! The file belongs to the user. This crate only ever reads it: it is never
//! created, rewritten or migrated, and a missing or malformed file falls back to
//! an empty configuration plus a Chinese warning that the TUI shows together
//! with [`CONFIG_EXAMPLE`]. Only four top-level keys are understood:
//!
//! ```toml
//! repo = "/mnt/backup/restic"
//! password_file = "/home/mayon/.config/mayon-backup/password"  # optional
//! host = "nixos-btw"                                          # optional
//! newest_max_age_hours = 48                                   # optional
//! ```
//!
//! `repo` is required. `password_file` is relative to the config file's
//! directory when relative; `~/` expands to `$HOME`. `host` narrows the
//! freshness check to one restic hostname. Unknown keys and `[table]` sections
//! are ignored so a newer config keeps loading. The accepted TOML subset
//! (top-level quoted string assignments, integer, `#` comments) is covered by
//! tests; this crate deliberately does not pull a TOML parser in for four
//! scalars.

use std::{
    env, fmt, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

pub const CONFIG_DIR: &str = "mayon-backup";
pub const CONFIG_FILE: &str = "config.toml";
pub const DEFAULT_NEWEST_MAX_AGE_HOURS: u64 = 48;
/// Upper bound for `newest_max_age_hours` so an absurd value cannot overflow the
/// age comparison on 32-bit platforms.
const MAX_NEWEST_MAX_AGE_HOURS: u64 = 24 * 365 * 100;

/// Example shown in the TUI when no usable config exists. It is the same block
/// documented in the crate README; the program never writes it to disk.
pub const CONFIG_EXAMPLE: &str = "\
# ~/.config/mayon-backup/config.toml（用户所有；程序只读，不会创建或改写）
repo = \"/mnt/backup/restic\"            # 必填：本地路径或 restic URL（sftp:/rest:/s3:/rclone:）
# password_file = \"/path/to/password\"  # 可选：restic --password-file
# host = \"nixos-btw\"                   # 可选：只统计该主机名的快照
newest_max_age_hours = 48             # 可选：最新快照超过该小时数告警（默认 48）
";

/// Effective configuration values. [`Default`] is the empty, unconfigured state:
/// an empty `repo` means the tool has nothing to query and shows the example.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub repo: String,
    pub password_file: Option<PathBuf>,
    pub host: Option<String>,
    pub newest_max_age_hours: u64,
}

impl Config {
    pub fn is_configured(&self) -> bool {
        !self.repo.trim().is_empty()
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            repo: String::new(),
            password_file: None,
            host: None,
            newest_max_age_hours: DEFAULT_NEWEST_MAX_AGE_HOURS,
        }
    }
}

/// Where the effective configuration came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigState {
    /// No path could be resolved (neither `XDG_CONFIG_HOME` nor `HOME` is set).
    Defaults,
    /// A path was resolved but the file does not exist.
    Missing(PathBuf),
    /// The file exists but could not be read or parsed; defaults are in effect.
    Invalid { path: PathBuf, error: String },
    /// The file was read and parsed; `repo` is present.
    Loaded(PathBuf),
}

impl ConfigState {
    /// Stable label used in the `--json` report.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Defaults => "defaults",
            Self::Missing(_) => "missing",
            Self::Invalid { .. } => "invalid",
            Self::Loaded(_) => "loaded",
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Defaults => None,
            Self::Missing(path) | Self::Invalid { path, .. } | Self::Loaded(path) => Some(path),
        }
    }

    /// A human-readable file error, when the file could not be used.
    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Invalid { error, .. } => Some(error),
            Self::Defaults | Self::Missing(_) | Self::Loaded(_) => None,
        }
    }
}

/// A loaded configuration plus its provenance, so the UI can explain why it
/// cannot query anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedConfig {
    pub config: Config,
    pub state: ConfigState,
}

impl LoadedConfig {
    pub fn path(&self) -> Option<&Path> {
        self.state.path()
    }

    /// True only for a readable file that actually names a repository.
    pub fn is_configured(&self) -> bool {
        matches!(self.state, ConfigState::Loaded(_)) && self.config.is_configured()
    }

    pub fn config_error(&self) -> Option<&str> {
        self.state.error()
    }

    /// Read the default location, honouring `$XDG_CONFIG_HOME`.
    pub fn load_default() -> Self {
        Self::load_from(default_path())
    }

    /// Read `path`; `None` means no path could be resolved. Never fails: read and
    /// parse errors are captured in [`ConfigState::Invalid`].
    pub fn load_from(path: Option<PathBuf>) -> Self {
        let home = env::var_os("HOME").filter(|value| !value.is_empty());
        Self::load_from_parts(path, home.as_deref())
    }

    /// Testable variant of [`Self::load_from`] with an explicit `$HOME`.
    pub fn load_from_parts(path: Option<PathBuf>, home: Option<&std::ffi::OsStr>) -> Self {
        let Some(path) = path else {
            return Self {
                config: Config::default(),
                state: ConfigState::Defaults,
            };
        };
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Self {
                    config: Config::default(),
                    state: ConfigState::Missing(path),
                };
            }
            Err(error) => return Self::invalid(path, format!("读取失败：{error}")),
        };
        match parse(&text) {
            Ok(config) => Self {
                config: resolve_paths(config, &path, home),
                state: ConfigState::Loaded(path),
            },
            Err(error) => Self::invalid(path, error.to_string()),
        }
    }

    fn invalid(path: PathBuf, error: String) -> Self {
        Self {
            config: Config::default(),
            state: ConfigState::Invalid { path, error },
        }
    }
}

/// `$XDG_CONFIG_HOME/mayon-backup/config.toml`, falling back to
/// `$HOME/.config/mayon-backup/config.toml`.
pub fn default_path() -> Option<PathBuf> {
    let xdg = env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty());
    let home = env::var_os("HOME").filter(|value| !value.is_empty());
    config_path_from_parts(xdg.as_deref(), home.as_deref())
}

/// Testable path resolution without touching the process environment. A relative
/// `XDG_CONFIG_HOME` is ignored per the XDG Base Directory spec.
pub fn config_path_from_parts(
    xdg_config_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    let base = match xdg_config_home {
        Some(xdg) if Path::new(xdg).is_absolute() => PathBuf::from(xdg),
        _ => Path::new(home?).join(".config"),
    };
    Some(base.join(CONFIG_DIR).join(CONFIG_FILE))
}

/// Parse the supported TOML subset. The returned paths are still literal
/// (`~` not expanded); [`LoadedConfig::load_from_parts`] resolves them against
/// the config directory and `$HOME`.
pub fn parse(text: &str) -> Result<Config, ConfigError> {
    let mut config = Config::default();
    let mut repo: Option<String> = None;
    let mut in_table = false;
    for (index, raw) in text.lines().enumerate() {
        let number = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            // Only top-level keys are app config; future tables must not shadow
            // the four documented keys.
            in_table = true;
            continue;
        }
        if in_table {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(ConfigError::new(number, "缺少 = 号"));
        };
        let key = key.trim();
        // Unknown keys are skipped before their value is interpreted: a newer
        // config with an array or table value must keep loading.
        match key {
            "repo" => {
                let value = parse_string(value.trim(), number)?;
                repo = Some(value);
            }
            "password_file" => {
                let value = parse_string(value.trim(), number)?;
                let value = value.trim();
                config.password_file = (!value.is_empty()).then(|| PathBuf::from(value));
            }
            "host" => {
                let value = parse_string(value.trim(), number)?;
                config.host = Some(value.trim().to_owned()).filter(|host| !host.is_empty());
            }
            "newest_max_age_hours" => {
                config.newest_max_age_hours = parse_hours(value.trim(), number)?;
            }
            _ => {}
        }
    }
    let Some(repo) = repo.filter(|repo| !repo.trim().is_empty()) else {
        return Err(ConfigError::new(0, "缺少必填项 repo"));
    };
    config.repo = repo.trim().to_owned();
    Ok(config)
}

/// One parse or validation failure with a 1-based line number (`0` means the
/// problem concerns the whole file, such as a missing required key).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError {
    pub line: usize,
    pub message: String,
}

impl ConfigError {
    fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(formatter, "{}", self.message)
        } else {
            write!(formatter, "第 {} 行：{}", self.line, self.message)
        }
    }
}

impl std::error::Error for ConfigError {}

/// Parse one quoted scalar. Basic strings support `\"`, `\\`, `\n`, `\r`, `\t`;
/// literal strings are taken verbatim. A trailing `#` comment is allowed.
fn parse_string(raw: &str, line: usize) -> Result<String, ConfigError> {
    let mut chars = raw.char_indices();
    let Some((_, quote)) = chars.next() else {
        return Err(ConfigError::new(line, "缺少字符串值"));
    };
    if quote != '"' && quote != '\'' {
        return Err(ConfigError::new(line, "字符串值必须用 \"…\" 或 '…' 包裹"));
    }
    let basic = quote == '"';
    let mut value = String::new();
    let mut escaped = false;
    for (index, character) in chars {
        if basic {
            if escaped {
                match character {
                    '"' => value.push('"'),
                    '\\' => value.push('\\'),
                    'n' => value.push('\n'),
                    'r' => value.push('\r'),
                    't' => value.push('\t'),
                    other => {
                        return Err(ConfigError::new(line, format!("无效的转义序列 \\{other}")));
                    }
                }
                escaped = false;
                continue;
            }
            if character == '\\' {
                escaped = true;
                continue;
            }
        }
        if character == quote {
            let rest = raw[index + character.len_utf8()..].trim();
            if !rest.is_empty() && !rest.starts_with('#') {
                return Err(ConfigError::new(line, "字符串后有多余内容"));
            }
            return Ok(value);
        }
        value.push(character);
    }
    Err(ConfigError::new(line, "字符串缺少结尾的引号"))
}

fn parse_hours(raw: &str, line: usize) -> Result<u64, ConfigError> {
    let value = raw.split('#').next().unwrap_or("").trim();
    let hours = value
        .parse::<u64>()
        .map_err(|_| ConfigError::new(line, "newest_max_age_hours 必须是正整数（小时）"))?;
    if hours == 0 {
        return Err(ConfigError::new(line, "newest_max_age_hours 必须大于 0"));
    }
    if hours > MAX_NEWEST_MAX_AGE_HOURS {
        return Err(ConfigError::new(
            line,
            format!("newest_max_age_hours 不能超过 {MAX_NEWEST_MAX_AGE_HOURS}"),
        ));
    }
    Ok(hours)
}

/// Expand `~/` in reloadable string values and resolve a relative
/// `password_file` against the config file's directory.
fn resolve_paths(mut config: Config, path: &Path, home: Option<&std::ffi::OsStr>) -> Config {
    config.repo = expand_home(&config.repo, home);
    config.password_file = config.password_file.map(|password_file| {
        let expanded = PathBuf::from(expand_home(&password_file.to_string_lossy(), home));
        if expanded.is_relative() {
            path.parent()
                .map(|directory| directory.join(&expanded))
                .unwrap_or(expanded)
        } else {
            expanded
        }
    });
    config
}

fn expand_home(text: &str, home: Option<&std::ffi::OsStr>) -> String {
    let Some(home) = home else {
        return text.to_owned();
    };
    if text == "~" {
        return PathBuf::from(home).display().to_string();
    }
    if let Some(rest) = text.strip_prefix("~/") {
        return PathBuf::from(home).join(rest).display().to_string();
    }
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use std::ffi::OsStr;

    fn loaded(text: &str) -> LoadedConfig {
        let temp = TempDir::new("config");
        let home = temp.child("home");
        fs::create_dir_all(&home).unwrap();
        let path = temp.write("config.toml", text);
        LoadedConfig::load_from_parts(Some(path), Some(home.as_os_str()))
    }

    #[test]
    fn defaults_have_the_documented_threshold_and_no_repo() {
        let config = Config::default();
        assert!(!config.is_configured());
        assert_eq!(config.newest_max_age_hours, DEFAULT_NEWEST_MAX_AGE_HOURS);
        let loaded = LoadedConfig::load_from_parts(None, Some(OsStr::new("/home/mayon")));
        assert_eq!(
            loaded.config.newest_max_age_hours,
            DEFAULT_NEWEST_MAX_AGE_HOURS
        );
        assert_eq!(loaded.state, ConfigState::Defaults);
        assert!(!loaded.is_configured());
        assert_eq!(loaded.path(), None);
    }

    #[test]
    fn missing_file_is_reported_and_never_created() {
        let temp = TempDir::new("config-missing");
        let path = temp.child("mayon-backup/config.toml");
        let loaded = LoadedConfig::load_from_parts(Some(path.clone()), None);
        assert_eq!(loaded.state, ConfigState::Missing(path.clone()));
        assert_eq!(
            loaded.config.newest_max_age_hours,
            DEFAULT_NEWEST_MAX_AGE_HOURS
        );
        assert!(!loaded.is_configured());
        assert!(!path.exists(), "loading must not create the config file");
    }

    #[test]
    fn a_complete_file_parses_every_key_and_expands_home() {
        let temp = TempDir::new("config-full");
        let home = temp.child("home");
        fs::create_dir_all(&home).unwrap();
        let config_dir = temp.child("config-dir");
        fs::create_dir_all(&config_dir).unwrap();
        let path = config_dir.join("config.toml");
        fs::write(
            &path,
            "# user-owned configuration\n\
             repo = \"/mnt/backup/restic\"   # trailing comment\n\
             password_file = '~/.config/mayon-backup/password'\n\
             host = \"nixos-btw\"\n\
             newest_max_age_hours = 12\n\
             unknown_key = [\"ignored\", 1]\n\
             \n\
             [future]\n\
             repo = \"must-not-shadow\"\n",
        )
        .unwrap();
        let loaded = LoadedConfig::load_from_parts(Some(path.clone()), Some(home.as_os_str()));
        assert_eq!(loaded.state, ConfigState::Loaded(path));
        assert!(loaded.is_configured());
        assert_eq!(loaded.config.repo, "/mnt/backup/restic");
        assert_eq!(
            loaded.config.password_file,
            Some(home.join(".config/mayon-backup/password"))
        );
        assert_eq!(loaded.config.host.as_deref(), Some("nixos-btw"));
        assert_eq!(loaded.config.newest_max_age_hours, 12);
        assert_eq!(loaded.config_error(), None);
    }

    #[test]
    fn relative_password_file_is_resolved_against_the_config_directory() {
        let temp = TempDir::new("config-relative");
        let path = temp.write(
            "config.toml",
            "repo = \"/r\"\npassword_file = \"password\"\n",
        );
        let loaded = LoadedConfig::load_from_parts(Some(path.clone()), None);
        assert_eq!(
            loaded.config.password_file,
            Some(path.parent().unwrap().join("password"))
        );
    }

    #[test]
    fn empty_optional_values_become_none() {
        let parsed = parse(
            "repo = \"/r\"\npassword_file = \"\"\nhost = \"   \"\nnewest_max_age_hours = 48\n",
        )
        .unwrap();
        assert_eq!(parsed.password_file, None);
        assert_eq!(parsed.host, None);
        assert_eq!(parsed.newest_max_age_hours, 48);
    }

    #[test]
    fn hash_inside_a_quoted_string_is_not_a_comment() {
        let parsed = parse("repo = \"/mnt/a#b/restic\"\n").unwrap();
        assert_eq!(parsed.repo, "/mnt/a#b/restic");
    }

    #[test]
    fn escapes_are_decoded_in_basic_strings_and_kept_in_literal_ones() {
        let parsed = parse("repo = \"/mnt/a\\\"b\"\nhost = 'it''s'\n");
        // The literal string closes at the second quote and then has trailing
        // content, which must be rejected rather than silently accepted.
        assert!(parsed.is_err(), "literal strings cannot contain the quote");
        let parsed = parse("repo = \"/mnt/a\\\"b\"\nhost = 'nixos\\btw'\n").unwrap();
        assert_eq!(parsed.repo, "/mnt/a\"b");
        assert_eq!(parsed.host.as_deref(), Some("nixos\\btw"));
    }

    #[test]
    fn parse_errors_carry_line_numbers() {
        let missing_repo = parse("# only comments\n").unwrap_err();
        assert_eq!(missing_repo.line, 0);
        assert!(missing_repo.to_string().contains("repo"));

        let missing_equal = parse("\nrepo \"/r\"").unwrap_err();
        assert_eq!(missing_equal.line, 2);
        assert!(missing_equal.to_string().contains("第 2 行"));

        let unquoted = parse("repo = /mnt/backup\n").unwrap_err();
        assert_eq!(unquoted.line, 1);
        assert!(unquoted.to_string().contains("包裹"));

        let unterminated = parse("repo = \"/mnt/backup\n").unwrap_err();
        assert!(unterminated.to_string().contains("结尾的引号"));

        let zero_hours = parse("repo = \"/r\"\nnewest_max_age_hours = 0\n").unwrap_err();
        assert_eq!(zero_hours.line, 2);
        assert!(zero_hours.to_string().contains("大于 0"));

        let bad_hours = parse("repo = \"/r\"\nnewest_max_age_hours = soon\n").unwrap_err();
        assert!(bad_hours.to_string().contains("正整数"));
    }

    #[test]
    fn invalid_files_fall_back_to_defaults_with_the_error_kept() {
        let temp = TempDir::new("config-invalid");
        let path = temp.write("config.toml", "repo = nope\n");
        let loaded = LoadedConfig::load_from_parts(Some(path.clone()), None);
        assert_eq!(
            loaded.state,
            ConfigState::Invalid {
                path,
                error: "第 1 行：字符串值必须用 \"…\" 或 '…' 包裹".to_owned()
            }
        );
        assert!(!loaded.is_configured());
        assert_eq!(
            loaded.config.newest_max_age_hours,
            DEFAULT_NEWEST_MAX_AGE_HOURS
        );
        assert!(loaded.config_error().unwrap().contains("第 1 行"));
    }

    #[test]
    fn partial_files_keep_the_default_threshold() {
        let loaded = loaded("repo = \"/mnt/backup/restic\"\n");
        assert_eq!(
            loaded.config.newest_max_age_hours,
            DEFAULT_NEWEST_MAX_AGE_HOURS
        );
    }

    #[test]
    fn loading_never_rewrites_the_user_file() {
        let temp = TempDir::new("config-readonly");
        let original = "repo = \"/mnt/backup/restic\"\nnewest_max_age_hours = 24\n";
        let path = temp.write("config.toml", original);
        for _ in 0..3 {
            let _ = LoadedConfig::load_from_parts(Some(path.clone()), None);
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        let _ = loaded(original);
    }

    #[test]
    fn unreadable_file_reports_an_invalid_state_instead_of_panicking() {
        let temp = TempDir::new("config-directory");
        let directory = temp.mkdir("config.toml");
        let loaded = LoadedConfig::load_from_parts(Some(directory), None);
        assert!(matches!(loaded.state, ConfigState::Invalid { .. }));
        assert!(!loaded.is_configured());
    }

    #[test]
    fn config_path_prefers_an_absolute_xdg_config_home() {
        let xdg = config_path_from_parts(
            Some(OsStr::new("/tmp/xdg")),
            Some(OsStr::new("/home/mayon")),
        )
        .unwrap();
        assert_eq!(xdg, PathBuf::from("/tmp/xdg/mayon-backup/config.toml"));

        let home = config_path_from_parts(None, Some(OsStr::new("/home/mayon"))).unwrap();
        assert_eq!(
            home,
            PathBuf::from("/home/mayon/.config/mayon-backup/config.toml")
        );
        assert_eq!(config_path_from_parts(None, None), None);
        let relative = config_path_from_parts(
            Some(OsStr::new("relative")),
            Some(OsStr::new("/home/mayon")),
        )
        .unwrap();
        assert_eq!(
            relative,
            PathBuf::from("/home/mayon/.config/mayon-backup/config.toml")
        );
    }

    #[test]
    fn the_example_is_valid_config_with_the_placeholder_repo() {
        let parsed = parse(CONFIG_EXAMPLE).unwrap();
        assert_eq!(parsed.repo, "/mnt/backup/restic");
        assert_eq!(parsed.password_file, None);
        assert_eq!(parsed.host, None);
        assert_eq!(parsed.newest_max_age_hours, 48);
        assert!(CONFIG_EXAMPLE.contains("程序只读"));
    }
}
