//! Read-only application config: `${XDG_CONFIG_HOME:-~/.config}/mayon-notes/config.toml`.
//!
//! The file belongs to the user. The application only reads it: it is never
//! created, rewritten or migrated, and a missing or malformed file falls back to
//! the documented defaults. Only two top-level keys are understood:
//!
//! ```toml
//! vault = "~/Documents/notes/learning"  # note tree to scan
//! inbox = "Inbox"                       # capture target, relative to `vault`
//! ```
//!
//! Relative `inbox` values resolve against the vault root. Unknown keys and
//! `[table]` sections are ignored so a future config keeps loading. This crate
//! deliberately does not pull a TOML parser in for two scalars; the accepted
//! subset (top-level string assignments, quoted or bare) is covered by tests.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

pub const CONFIG_DIR: &str = "mayon-notes";
pub const CONFIG_FILE: &str = "config.toml";
pub const DEFAULT_INBOX: &str = "Inbox";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Root of the vault to scan recursively.
    pub vault: PathBuf,
    /// Capture directory. A relative value resolves against [`Config::vault`].
    pub inbox: PathBuf,
}

impl Config {
    /// Defaults for `home`: `~/Documents/notes/learning` and `Inbox`.
    pub fn defaults(home: &Path) -> Self {
        Self {
            vault: home.join("Documents/notes/learning"),
            inbox: PathBuf::from(DEFAULT_INBOX),
        }
    }

    /// Absolute capture directory after resolving a relative inbox against the
    /// vault root. Resolving does not touch the filesystem.
    pub fn inbox_path(&self) -> PathBuf {
        if self.inbox.is_absolute() {
            self.inbox.clone()
        } else {
            self.vault.join(&self.inbox)
        }
    }

    /// Apply the `--vault` override when it was supplied.
    pub fn with_vault(mut self, vault: Option<PathBuf>) -> Self {
        if let Some(vault) = vault {
            self.vault = vault;
        }
        self
    }
}

/// Result of loading the config: the effective values plus non-fatal problems
/// (unreadable file, malformed lines) that the UI surfaces as a notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub config: Config,
    pub warnings: Vec<String>,
}

impl Loaded {
    pub fn defaults(home: &Path) -> Self {
        Self {
            config: Config::defaults(home),
            warnings: Vec::new(),
        }
    }
}

/// Config file location, honoring `XDG_CONFIG_HOME`. Returns `None` when neither
/// an XDG config home nor a home directory is known.
pub fn config_path(xdg_config_home: Option<&Path>, home: &Path) -> Option<PathBuf> {
    if let Some(directory) = xdg_config_home.filter(|path| !path.as_os_str().is_empty()) {
        return Some(directory.join(CONFIG_DIR).join(CONFIG_FILE));
    }
    if home.as_os_str().is_empty() {
        return None;
    }
    Some(home.join(".config").join(CONFIG_DIR).join(CONFIG_FILE))
}

/// Read `path`; a missing file yields defaults silently, any other failure or a
/// malformed assignment yields defaults plus a warning. Nothing is written.
pub fn load(path: &Path, home: &Path) -> Loaded {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Loaded::defaults(home),
        Err(error) => {
            return Loaded {
                config: Config::defaults(home),
                warnings: vec![format!("无法读取配置 {}：{error}", path.display())],
            };
        }
    };
    let parsed = parse(&text, home);
    Loaded {
        config: Config {
            vault: parsed
                .vault
                .unwrap_or_else(|| home.join("Documents/notes/learning")),
            inbox: parsed.inbox.unwrap_or_else(|| PathBuf::from(DEFAULT_INBOX)),
        },
        warnings: parsed.warnings,
    }
}

#[derive(Debug, Default)]
struct Parsed {
    vault: Option<PathBuf>,
    inbox: Option<PathBuf>,
    warnings: Vec<String>,
}

fn parse(text: &str, home: &Path) -> Parsed {
    let mut parsed = Parsed::default();
    let mut in_table = false;
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            // Only top-level keys are app config; a future `[notes]` table must
            // not shadow them.
            in_table = true;
            continue;
        }
        if in_table {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            parsed
                .warnings
                .push(format!("配置第 {} 行无法解析", index + 1));
            continue;
        };
        let key = key.trim();
        let Some(value) = parse_value(value.trim()) else {
            parsed
                .warnings
                .push(format!("配置第 {} 行缺少有效字符串值", index + 1));
            continue;
        };
        match key {
            "vault" => parsed.vault = Some(expand_home(&value, home)),
            "inbox" => parsed.inbox = Some(expand_home(&value, home)),
            // Unknown keys stay ignored; a newer config must not break this one.
            _ => {}
        }
    }
    parsed
}

/// Accept the TOML scalar subset a hand-written two-key config needs: a basic
/// (double-quoted, with `\"`, `\\`, `\n`, `\t`) or literal (single-quoted)
/// string, or a bare token for convenience.
fn parse_value(raw: &str) -> Option<String> {
    if let Some(rest) = raw.strip_prefix('"') {
        let mut value = String::new();
        let mut chars = rest.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => return Some(value),
                '\\' => match chars.next()? {
                    '"' => value.push('"'),
                    '\\' => value.push('\\'),
                    'n' => value.push('\n'),
                    't' => value.push('\t'),
                    other => {
                        value.push('\\');
                        value.push(other);
                    }
                },
                other => value.push(other),
            }
        }
        return None;
    }
    if let Some(rest) = raw.strip_prefix('\'') {
        return rest.split('\'').next().map(str::to_owned);
    }
    // Bare value: a trailing `#` starts a comment, matching the quoted form.
    let value = raw.split('#').next().unwrap_or("").trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn expand_home(value: &str, home: &Path) -> PathBuf {
    if value == "~" {
        return home.to_path_buf();
    }
    match value.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn defaults_use_the_documented_vault_and_a_relative_inbox() {
        let home = Path::new("/home/mayon");
        let config = Config::defaults(home);
        assert_eq!(
            config.vault,
            Path::new("/home/mayon/Documents/notes/learning")
        );
        assert_eq!(config.inbox, Path::new(DEFAULT_INBOX));
        assert_eq!(
            config.inbox_path(),
            Path::new("/home/mayon/Documents/notes/learning/Inbox")
        );
        let mut overridden = config.with_vault(Some(PathBuf::from("/tmp/vault")));
        assert_eq!(overridden.inbox_path(), Path::new("/tmp/vault/Inbox"));
        overridden = overridden.with_vault(None);
        assert_eq!(overridden.vault, Path::new("/tmp/vault"));
    }

    #[test]
    fn config_path_honors_xdg_and_home() {
        let xdg = Path::new("/tmp/xdg");
        assert_eq!(
            config_path(Some(xdg), Path::new("/home/mayon")),
            Some(PathBuf::from("/tmp/xdg/mayon-notes/config.toml"))
        );
        assert_eq!(
            config_path(None, Path::new("/home/mayon")),
            Some(PathBuf::from("/home/mayon/.config/mayon-notes/config.toml"))
        );
        assert_eq!(config_path(Some(Path::new("")), Path::new("")), None);
    }

    #[test]
    fn missing_file_uses_defaults_without_creating_it() {
        let fixture = TempDir::new("config-missing");
        let home = fixture.path();
        let path = home.join(".config/mayon-notes/config.toml");
        let loaded = load(&path, home);
        assert_eq!(loaded.config, Config::defaults(home));
        assert!(loaded.warnings.is_empty());
        assert!(!path.exists(), "loading must not create the config file");
    }

    #[test]
    fn parses_quoted_real_config_and_ignores_unknown_keys_and_tables() {
        let fixture = TempDir::new("config-valid");
        let home = fixture.path();
        let path = fixture.write(
            "config.toml",
            "# vault 与 capture 目标\n\
             vault = \"~/Documents/notes/learning\"\n\
             inbox = 'meta/Inbox'\n\
             unknown = \"ignored\"\n\
             \n\
             [future]\n\
             vault = \"must-not-shadow\"\n\
             inbox = \"must-not-shadow\"\n",
        );
        let loaded = load(&path, home);
        assert_eq!(loaded.config.vault, home.join("Documents/notes/learning"));
        assert_eq!(loaded.config.inbox, PathBuf::from("meta/Inbox"));
        assert_eq!(
            loaded.config.inbox_path(),
            home.join("Documents/notes/learning/meta/Inbox")
        );
        assert!(loaded.warnings.is_empty());
    }

    #[test]
    fn absolute_inbox_outside_the_vault_stays_absolute() {
        let fixture = TempDir::new("config-absolute");
        let path = fixture.write(
            "config.toml",
            "vault = \"/srv/vault\"\ninbox = \"/srv/capture\" # absolute\n",
        );
        let loaded = load(&path, fixture.path());
        assert_eq!(loaded.config.vault, PathBuf::from("/srv/vault"));
        assert_eq!(loaded.config.inbox_path(), PathBuf::from("/srv/capture"));
    }

    #[test]
    fn malformed_lines_warn_and_keep_defaults() {
        let fixture = TempDir::new("config-broken");
        let home = fixture.path();
        let path = fixture.write("config.toml", "vault\ninbox = \"unterminated\n");
        let loaded = load(&path, home);
        assert_eq!(loaded.config, Config::defaults(home));
        assert_eq!(loaded.warnings.len(), 2);
        assert!(loaded.warnings[0].contains("第 1 行"));
        assert!(loaded.warnings[1].contains("第 2 行"));
    }

    #[test]
    fn loading_never_rewrites_the_user_file() {
        let fixture = TempDir::new("config-readonly");
        let path = fixture.write("config.toml", "vault = \"/tmp/v\"\n");
        let before = fs::read_to_string(&path).unwrap();
        let _ = load(&path, fixture.path());
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
    }

    #[test]
    fn unreadable_path_reports_a_warning_instead_of_failing() {
        let fixture = TempDir::new("config-directory");
        let directory = fixture.mkdir("config.toml");
        let loaded = load(&directory, fixture.path());
        assert_eq!(loaded.config, Config::defaults(fixture.path()));
        assert_eq!(loaded.warnings.len(), 1);
        assert!(loaded.warnings[0].contains("无法读取配置"));
    }
}
