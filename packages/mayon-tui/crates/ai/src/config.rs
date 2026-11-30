//! Read-only `~/.config/mayon-ai/config.toml` loading.
//!
//! The file is user-owned and only ever read. It is a small TOML subset
//! (`key = value`): basic/literal strings, triple-quoted multi-line strings and
//! string arrays. Unknown keys are ignored for forward compatibility, and any
//! missing or malformed file falls back to worked defaults instead of aborting —
//! the TUI must still start and show a clear warning.
//!
//! Defaults: endpoint `http://127.0.0.1:8080`, a short Chinese system prompt, no
//! pinned model (the first `/v1/models` entry is used) and no context files.

use crate::error::validate_endpoint;
use std::{
    env, fmt, fs,
    iter::Enumerate,
    path::{Path, PathBuf},
    str::Lines,
};

pub const DEFAULT_ENDPOINT: &str = "http://127.0.0.1:8080";
pub const DEFAULT_SYSTEM_PROMPT: &str =
    "你是运行在本机 llama.cpp 上的助手。回答准确、简洁，使用中文；不确定时直接说明。";
pub const CONFIG_DIR: &str = "mayon-ai";
pub const CONFIG_FILE: &str = "config.toml";
/// Context files larger than this are truncated so a stray huge file cannot
/// stall startup or blow past the model context.
pub const MAX_CONTEXT_FILE_BYTES: usize = 256 * 1024;

/// Effective configuration. Values are owned so the TUI can format them freely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    endpoint: String,
    model: Option<String>,
    system_prompt: String,
    context_files: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_ENDPOINT.to_owned(),
            model: None,
            system_prompt: DEFAULT_SYSTEM_PROMPT.to_owned(),
            context_files: Vec::new(),
        }
    }
}

impl Config {
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// `None` means "use the first model reported by llama-server".
    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    pub fn system_prompt(&self) -> &str {
        &self.system_prompt
    }

    pub fn context_files(&self) -> &[String] {
        &self.context_files
    }

    /// Parse the supported TOML subset. Defaults are the starting point, so a
    /// file that only sets `model` keeps the default endpoint and prompt.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let mut config = Self::default();
        let mut lines = text.lines().enumerate();
        while let Some((index, raw)) = lines.next() {
            let line_number = index + 1;
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((key, value)) = trimmed.split_once('=') else {
                return Err(ConfigError::new(line_number, "缺少 = 号"));
            };
            let key = key.trim();
            if !is_bare_key(key) {
                return Err(ConfigError::new(
                    line_number,
                    format!(
                        "无效的键名 {key:?}（只支持 endpoint/model/system_prompt/context_files）"
                    ),
                ));
            }
            let value = collect_value(&mut lines, line_number, value.trim())?;
            let cleaned = if triple_delimiter(&value).is_some() {
                // Comment stripping must not touch triple-quoted string content.
                value
            } else {
                strip_comments(&value)
            };
            let cleaned = cleaned.trim();
            match key {
                "endpoint" => {
                    let endpoint = parse_string(cleaned, line_number)?;
                    config.endpoint = validate_endpoint(&endpoint)
                        .map_err(|error| ConfigError::new(line_number, error.message()))?;
                }
                "model" => {
                    let model = parse_string(cleaned, line_number)?;
                    config.model = Some(model).filter(|model| !model.trim().is_empty());
                }
                "system_prompt" => {
                    config.system_prompt = parse_string(cleaned, line_number)?;
                }
                "context_files" => {
                    config.context_files = parse_array(cleaned, line_number)?;
                }
                _ => {}
            }
        }
        Ok(config)
    }
}

/// Where the effective configuration came from; drives the startup notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigSource {
    /// No config path could be resolved (no HOME / XDG_CONFIG_HOME).
    Defaults,
    /// A path was resolved but the file does not exist.
    Missing(PathBuf),
    /// The file was read and parsed.
    File(PathBuf),
    /// The file exists but could not be read/parsed; defaults are in effect.
    Invalid { path: PathBuf, error: String },
}

/// A loaded [`Config`] plus provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedConfig {
    pub config: Config,
    pub source: ConfigSource,
}

impl LoadedConfig {
    pub fn path(&self) -> Option<&Path> {
        match &self.source {
            ConfigSource::Defaults => None,
            ConfigSource::Missing(path)
            | ConfigSource::File(path)
            | ConfigSource::Invalid { path, .. } => Some(path),
        }
    }

    /// Directory relative `context_files` resolve against.
    pub fn base_dir(&self) -> Option<&Path> {
        self.path().and_then(Path::parent)
    }

    pub fn is_warning(&self) -> bool {
        matches!(self.source, ConfigSource::Invalid { .. })
    }

    /// Transient startup notice; `None` when the file loaded normally.
    pub fn notice(&self) -> Option<String> {
        match &self.source {
            ConfigSource::Defaults => Some("未找到 HOME/XDG_CONFIG_HOME，使用默认配置".to_owned()),
            ConfigSource::Missing(path) => Some(format!("未找到 {}，使用默认配置", path.display())),
            ConfigSource::File(_) => None,
            ConfigSource::Invalid { path, error } => Some(format!(
                "配置文件 {} 读取失败，已使用默认配置：{error}",
                path.display()
            )),
        }
    }
}

/// `$XDG_CONFIG_HOME/mayon-ai/config.toml`, falling back to
/// `$HOME/.config/mayon-ai/config.toml`.
pub fn config_path() -> Option<PathBuf> {
    let xdg_config_home = env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty());
    let home = env::var_os("HOME").filter(|value| !value.is_empty());
    config_path_from_parts(xdg_config_home.as_deref(), home.as_deref())
}

/// Testable path resolution without touching the process environment.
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

/// Load the default location.
pub fn load() -> LoadedConfig {
    load_from(config_path())
}

/// Load an explicit path (or report defaults when `None`). Never fails: read and
/// parse errors are captured in [`ConfigSource::Invalid`] and the caller keeps
/// the default configuration.
pub fn load_from(path: Option<PathBuf>) -> LoadedConfig {
    let Some(path) = path else {
        return LoadedConfig {
            config: Config::default(),
            source: ConfigSource::Defaults,
        };
    };
    match fs::read_to_string(&path) {
        Ok(text) => match Config::parse(&text) {
            Ok(config) => LoadedConfig {
                config,
                source: ConfigSource::File(path),
            },
            Err(error) => LoadedConfig {
                config: Config::default(),
                source: ConfigSource::Invalid {
                    path,
                    error: error.to_string(),
                },
            },
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => LoadedConfig {
            config: Config::default(),
            source: ConfigSource::Missing(path),
        },
        Err(error) => LoadedConfig {
            config: Config::default(),
            source: ConfigSource::Invalid {
                path,
                error: format!("读取失败：{error}"),
            },
        },
    }
}

/// One `context_files` entry that was read successfully.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextFile {
    /// Path exactly as written in the configuration, for display.
    pub label: String,
    pub content: String,
}

/// Read every configured context file. Failures are warnings, never fatal: the
/// chat still starts without that file and the user sees why.
pub fn load_context_files(
    config: &Config,
    base_dir: Option<&Path>,
) -> (Vec<ContextFile>, Vec<String>) {
    let mut files = Vec::new();
    let mut warnings = Vec::new();
    for label in config.context_files() {
        let path = resolve_context_path(label, base_dir);
        match fs::read_to_string(&path) {
            Ok(mut content) => {
                if content.len() > MAX_CONTEXT_FILE_BYTES {
                    truncate_utf8(&mut content, MAX_CONTEXT_FILE_BYTES);
                    warnings.push(format!(
                        "上下文文件 {label} 超过 {} KiB，仅读取前半部分",
                        MAX_CONTEXT_FILE_BYTES / 1024
                    ));
                }
                files.push(ContextFile {
                    label: label.clone(),
                    content,
                });
            }
            Err(error) => warnings.push(format!(
                "无法读取上下文文件 {label}（{}）：{error}",
                path.display()
            )),
        }
    }
    (files, warnings)
}

/// Compose the system message: configured prompt plus labelled context files.
pub fn system_message(config: &Config, files: &[ContextFile]) -> String {
    let mut message = config.system_prompt().trim().to_owned();
    if files.is_empty() {
        return message;
    }
    message.push_str("\n\n以下是用户提供的本地参考资料，请结合它们回答：");
    for file in files {
        message.push_str("\n\n--- ");
        message.push_str(&file.label);
        message.push_str(" ---\n");
        message.push_str(file.content.trim_end());
    }
    message
}

fn resolve_context_path(raw: &str, base_dir: Option<&Path>) -> PathBuf {
    let expanded = if raw == "~" {
        home_dir().unwrap_or_else(|| PathBuf::from(raw))
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home_dir()
            .map(|home| home.join(rest))
            .unwrap_or_else(|| PathBuf::from(raw))
    } else {
        PathBuf::from(raw)
    };
    if expanded.is_absolute() {
        expanded
    } else {
        base_dir
            .map(|directory| directory.join(&expanded))
            .unwrap_or(expanded)
    }
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn truncate_utf8(text: &mut String, max_bytes: usize) {
    let mut boundary = max_bytes.min(text.len());
    while boundary > 0 && !text.is_char_boundary(boundary) {
        boundary -= 1;
    }
    text.truncate(boundary);
}

/// Configuration parse/validation failure with a 1-based line number.
#[derive(Debug, Clone, PartialEq, Eq)]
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
        write!(formatter, "第 {} 行：{}", self.line, self.message)
    }
}

impl std::error::Error for ConfigError {}

fn is_bare_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
}

/// Collect a value that may span lines (triple-quoted string or array).
fn collect_value<'a>(
    lines: &mut Enumerate<Lines<'a>>,
    start_line: usize,
    first: &str,
) -> Result<String, ConfigError> {
    let first = first.trim();
    if let Some(delimiter) = triple_delimiter(first) {
        let mut value = first.to_owned();
        while !multiline_closed(&value, delimiter) {
            let Some((_, raw)) = lines.next() else {
                return Err(ConfigError::new(start_line, "多行字符串缺少结尾的三引号"));
            };
            value.push('\n');
            value.push_str(raw);
        }
        return Ok(value);
    }
    if first.starts_with('[') {
        let mut value = first.to_owned();
        while array_depth(&value) > 0 {
            let Some((_, raw)) = lines.next() else {
                return Err(ConfigError::new(start_line, "数组缺少结尾的 ]"));
            };
            value.push('\n');
            value.push_str(raw);
        }
        return Ok(value);
    }
    Ok(first.to_owned())
}

fn triple_delimiter(value: &str) -> Option<&'static str> {
    if value.starts_with("\"\"\"") {
        Some("\"\"\"")
    } else if value.starts_with("'''") {
        Some("'''")
    } else {
        None
    }
}

fn multiline_closed(value: &str, delimiter: &str) -> bool {
    let basic = delimiter == "\"\"\"";
    let content = &value[3..];
    let mut chars = content.char_indices();
    while let Some((index, character)) = chars.next() {
        if basic && character == '\\' {
            // Skip the escaped character; a trailing backslash cannot close.
            chars.next();
            continue;
        }
        if content[index..].starts_with(delimiter) {
            return true;
        }
    }
    false
}

/// Bracket depth outside quoted strings; used only to decide whether an array
/// value continues on the next line.
fn array_depth(value: &str) -> i64 {
    let mut depth = 0i64;
    let mut in_basic = false;
    let mut in_literal = false;
    let mut escaped = false;
    let mut skipping_comment = false;
    for character in value.chars() {
        if skipping_comment {
            if character == '\n' {
                skipping_comment = false;
            }
            continue;
        }
        if in_literal {
            if character == '\'' {
                in_literal = false;
            }
            continue;
        }
        if in_basic {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_basic = false;
            }
            continue;
        }
        match character {
            '"' => in_basic = true,
            '\'' => in_literal = true,
            '[' => depth += 1,
            ']' => depth -= 1,
            '#' => skipping_comment = true,
            _ => {}
        }
    }
    depth
}

/// Remove `#` comments outside strings while keeping newlines so multi-line
/// arrays keep their line structure.
fn strip_comments(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut in_basic = false;
    let mut in_literal = false;
    let mut escaped = false;
    let mut skipping = false;
    for character in text.chars() {
        if skipping {
            if character == '\n' {
                output.push('\n');
                skipping = false;
            }
            continue;
        }
        if in_literal {
            output.push(character);
            if character == '\'' {
                in_literal = false;
            }
            continue;
        }
        if in_basic {
            output.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_basic = false;
            }
            continue;
        }
        match character {
            '"' => {
                in_basic = true;
                output.push(character);
            }
            '\'' => {
                in_literal = true;
                output.push(character);
            }
            '#' => skipping = true,
            _ => output.push(character),
        }
    }
    output
}

fn parse_string(text: &str, line: usize) -> Result<String, ConfigError> {
    let text = text.trim();
    if let Some(delimiter) = triple_delimiter(text) {
        let basic = delimiter == "\"\"\"";
        let rest = &text[3..];
        let Some(close) = find_multiline_close(rest, delimiter, basic) else {
            return Err(ConfigError::new(line, "多行字符串缺少结尾的三引号"));
        };
        let trailing = rest[close + 3..].trim();
        if !trailing.is_empty() && !trailing.starts_with('#') {
            return Err(ConfigError::new(line, "多行字符串后有多余内容"));
        }
        let mut inner = &rest[..close];
        if let Some(stripped) = inner.strip_prefix("\r\n") {
            inner = stripped;
        } else if let Some(stripped) = inner.strip_prefix('\n') {
            inner = stripped;
        }
        return if basic {
            unescape(inner, line)
        } else {
            Ok(inner.to_owned())
        };
    }
    let (value, consumed) = parse_quoted_prefix(text, line)?;
    if consumed != text.len() {
        return Err(ConfigError::new(line, "字符串后有多余内容"));
    }
    Ok(value)
}

fn find_multiline_close(rest: &str, delimiter: &str, basic: bool) -> Option<usize> {
    let mut chars = rest.char_indices();
    while let Some((index, character)) = chars.next() {
        if basic && character == '\\' {
            chars.next();
            continue;
        }
        if rest[index..].starts_with(delimiter) {
            return Some(index);
        }
    }
    None
}

fn parse_quoted_prefix(text: &str, line: usize) -> Result<(String, usize), ConfigError> {
    let Some(first) = text.chars().next() else {
        return Err(ConfigError::new(line, "缺少值"));
    };
    match first {
        '"' => {
            let mut escaped = false;
            let mut end = None;
            for (index, character) in text.char_indices().skip(1) {
                if escaped {
                    escaped = false;
                    continue;
                }
                if character == '\\' {
                    escaped = true;
                } else if character == '"' {
                    end = Some(index);
                    break;
                }
            }
            let Some(end) = end else {
                return Err(ConfigError::new(line, "字符串缺少结尾的 \""));
            };
            let value = unescape(&text[1..end], line)?;
            Ok((value, end + 1))
        }
        '\'' => {
            let mut end = None;
            for (index, character) in text.char_indices().skip(1) {
                if character == '\'' {
                    end = Some(index);
                    break;
                }
            }
            let Some(end) = end else {
                return Err(ConfigError::new(line, "字符串缺少结尾的 '"));
            };
            // Literal strings have no escapes, so the next quote closes it.
            Ok((text[1..end].to_owned(), end + 1))
        }
        _ => Err(ConfigError::new(
            line,
            "字符串值必须用 \"…\"、'…' 或三引号包裹",
        )),
    }
}

fn unescape(text: &str, line: usize) -> Result<String, ConfigError> {
    let mut output = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '\\' {
            output.push(character);
            continue;
        }
        let Some(escaped) = chars.next() else {
            return Err(ConfigError::new(line, "字符串以未完成的反斜杠结尾"));
        };
        match escaped {
            'n' => output.push('\n'),
            't' => output.push('\t'),
            'r' => output.push('\r'),
            'b' => output.push('\u{8}'),
            'f' => output.push('\u{c}'),
            '"' => output.push('"'),
            '\\' => output.push('\\'),
            'u' => output.push(unescape_hex(&mut chars, 4, line)?),
            'U' => output.push(unescape_hex(&mut chars, 8, line)?),
            '\n' => {
                // Line-ending backslash: trim following whitespace.
                while chars.peek().is_some_and(|next| next.is_whitespace()) {
                    chars.next();
                }
            }
            other => {
                return Err(ConfigError::new(line, format!("无效的转义序列 \\{other}")));
            }
        }
    }
    Ok(output)
}

fn unescape_hex(
    chars: &mut impl Iterator<Item = char>,
    digits: usize,
    line: usize,
) -> Result<char, ConfigError> {
    let mut value = 0u32;
    for _ in 0..digits {
        let Some(character) = chars.next() else {
            return Err(ConfigError::new(line, "\\u 转义缺少十六进制数字"));
        };
        let Some(digit) = character.to_digit(16) else {
            return Err(ConfigError::new(
                line,
                format!("\\u 转义包含非十六进制字符 {character:?}"),
            ));
        };
        value = value * 16 + digit;
    }
    char::from_u32(value).ok_or_else(|| ConfigError::new(line, "\\u 转义不是合法的 Unicode 标量值"))
}

fn parse_array(text: &str, line: usize) -> Result<Vec<String>, ConfigError> {
    let Some(inner) = text
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    else {
        return Err(ConfigError::new(
            line,
            "context_files 必须是 [\"文件\", …] 形式的数组",
        ));
    };
    let mut values = Vec::new();
    let mut rest = inner.trim();
    while !rest.is_empty() {
        let (value, consumed) = parse_quoted_prefix(rest, line)?;
        values.push(value);
        rest = rest[consumed..].trim_start();
        if rest.is_empty() {
            break;
        }
        let Some(after_comma) = rest.strip_prefix(',') else {
            return Err(ConfigError::new(line, "数组元素之间缺少逗号"));
        };
        rest = after_comma.trim_start();
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_keeps_working_defaults() {
        let config = Config::parse("").unwrap();
        assert_eq!(config.endpoint(), DEFAULT_ENDPOINT);
        assert_eq!(config.model(), None);
        assert_eq!(config.system_prompt(), DEFAULT_SYSTEM_PROMPT);
        assert!(config.context_files().is_empty());
    }

    #[test]
    fn full_config_parses_and_normalizes_endpoint() {
        let config = Config::parse(
            r#"
# user-owned configuration
endpoint = "http://127.0.0.1:18080/"   # trailing slash is normalized
model = "Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf"
system_prompt = "只用一句话回答。"
context_files = ["notes/a.md", 'notes/b.md']
unknown_key = "ignored for forward compatibility"
"#,
        )
        .unwrap();
        assert_eq!(config.endpoint(), "http://127.0.0.1:18080");
        assert_eq!(
            config.model(),
            Some("Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf")
        );
        assert_eq!(config.system_prompt(), "只用一句话回答。");
        assert_eq!(config.context_files(), ["notes/a.md", "notes/b.md"]);
    }

    #[test]
    fn empty_model_means_server_default() {
        let config = Config::parse("model = \"\"").unwrap();
        assert_eq!(config.model(), None);
    }

    #[test]
    fn hash_inside_strings_is_not_a_comment() {
        let config = Config::parse(
            "system_prompt = \"颜色 #181b20\" # trailing comment\n\
             context_files = [\"a#b.md\"]\n",
        )
        .unwrap();
        assert_eq!(config.system_prompt(), "颜色 #181b20");
        assert_eq!(config.context_files(), ["a#b.md"]);
    }

    #[test]
    fn multiline_system_prompt_keeps_lines_and_escapes() {
        let config = Config::parse(
            "system_prompt = \"\"\"\n第一行\n第二行 “引号”\n\"\"\"\n\
             model = \"m.gguf\"\n",
        )
        .unwrap();
        // A closing delimiter on its own line keeps the preceding newline, as
        // TOML specifies. `system_message` trims it before sending.
        assert_eq!(config.system_prompt(), "第一行\n第二行 “引号”\n");
        assert_eq!(config.model(), Some("m.gguf"));
    }

    #[test]
    fn literal_strings_preserve_backslashes() {
        let config = Config::parse(r#"context_files = ['C:\models\a.gguf']"#).unwrap();
        assert_eq!(config.context_files(), [r"C:\models\a.gguf"]);
    }

    #[test]
    fn unicode_escapes_are_decoded() {
        let config = Config::parse(r#"system_prompt = "\u4f60\u597d""#).unwrap();
        assert_eq!(config.system_prompt(), "你好");
    }

    #[test]
    fn multiline_arrays_and_trailing_commas_are_supported() {
        let config =
            Config::parse("context_files = [\n  \"a.md\",\n  \"b.md\", # comment\n]\n").unwrap();
        assert_eq!(config.context_files(), ["a.md", "b.md"]);
        let empty = Config::parse("context_files = []").unwrap();
        assert!(empty.context_files().is_empty());
    }

    #[test]
    fn parse_errors_carry_line_numbers() {
        let missing_equal = Config::parse("\nendpoint \"x\"").unwrap_err();
        assert_eq!(missing_equal.line, 2);
        assert!(missing_equal.to_string().contains("第 2 行"));

        let unquoted = Config::parse("model = llama.gguf").unwrap_err();
        assert_eq!(unquoted.line, 1);
        assert!(unquoted.message.contains("引号"));

        let bad_endpoint = Config::parse("\nendpoint = \"127.0.0.1:8080\"").unwrap_err();
        assert_eq!(bad_endpoint.line, 2);
        assert!(bad_endpoint.message.contains("http://"));

        let unterminated = Config::parse("context_files = [\"a.md\"").unwrap_err();
        assert!(unterminated.message.contains("]"), "{unterminated}");

        let bad_escape = Config::parse(r#"system_prompt = "a\q""#).unwrap_err();
        assert!(bad_escape.message.contains("转义"), "{bad_escape}");
    }

    #[test]
    fn config_path_prefers_absolute_xdg_config_home() {
        use std::ffi::OsStr;
        let xdg = config_path_from_parts(
            Some(OsStr::new("/tmp/xdg")),
            Some(OsStr::new("/home/mayon")),
        )
        .unwrap();
        assert_eq!(xdg, PathBuf::from("/tmp/xdg/mayon-ai/config.toml"));

        let home = config_path_from_parts(None, Some(OsStr::new("/home/mayon"))).unwrap();
        assert_eq!(
            home,
            PathBuf::from("/home/mayon/.config/mayon-ai/config.toml")
        );

        assert_eq!(config_path_from_parts(None, None), None);
        // A relative XDG_CONFIG_HOME is ignored per the XDG spec.
        let relative = config_path_from_parts(
            Some(OsStr::new("relative")),
            Some(OsStr::new("/home/mayon")),
        )
        .unwrap();
        assert_eq!(
            relative,
            PathBuf::from("/home/mayon/.config/mayon-ai/config.toml")
        );
    }

    #[test]
    fn load_falls_back_to_defaults_for_missing_files() {
        let loaded = load_from(Some(PathBuf::from("/nonexistent/mayon-ai/config.toml")));
        assert_eq!(loaded.config, Config::default());
        assert!(matches!(loaded.source, ConfigSource::Missing(_)));
        assert!(loaded.notice().unwrap().contains("使用默认配置"));

        let none = load_from(None);
        assert_eq!(none.config, Config::default());
        assert!(matches!(none.source, ConfigSource::Defaults));
    }

    #[test]
    fn load_reads_a_real_file_and_reports_invalid_files() {
        let temp = crate::testutil::TempDir::new("config-load");
        let good = temp.write("config.toml", "endpoint = \"http://127.0.0.1:19000\"\n");
        let loaded = load_from(Some(good.clone()));
        assert_eq!(loaded.config.endpoint(), "http://127.0.0.1:19000");
        assert_eq!(loaded.path(), Some(good.as_path()));
        assert!(matches!(loaded.source, ConfigSource::File(_)));
        assert!(loaded.notice().is_none());

        let bad = temp.write("bad.toml", "endpoint = nope\n");
        let loaded = load_from(Some(bad));
        assert_eq!(loaded.config, Config::default());
        assert!(loaded.is_warning());
        assert!(loaded.notice().unwrap().contains("读取失败"));
    }

    #[test]
    fn context_files_resolve_relative_to_the_config_directory() {
        let temp = crate::testutil::TempDir::new("context");
        temp.write("notes.md", "本地笔记内容\n");
        let config = Config::parse("context_files = [\"notes.md\"]").unwrap();
        let (files, warnings) = load_context_files(&config, Some(temp.path()));
        assert!(warnings.is_empty());
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].label, "notes.md");
        assert_eq!(files[0].content, "本地笔记内容\n");

        let config = Config::parse("context_files = [\"missing.md\"]").unwrap();
        let (files, warnings) = load_context_files(&config, Some(temp.path()));
        assert!(files.is_empty());
        assert!(warnings[0].contains("missing.md"));
    }

    #[test]
    fn oversized_context_files_are_truncated_on_a_char_boundary() {
        let temp = crate::testutil::TempDir::new("context-large");
        let content = "你".repeat(MAX_CONTEXT_FILE_BYTES / 3 + 10);
        let path = temp.write("large.md", &content);
        let config = Config::parse(&format!("context_files = [\"{}\"]", path.display())).unwrap();
        let (files, warnings) = load_context_files(&config, None);
        assert_eq!(files.len(), 1);
        assert!(files[0].content.len() <= MAX_CONTEXT_FILE_BYTES + 3);
        assert!(files[0].content.is_char_boundary(files[0].content.len()));
        assert!(warnings[0].contains("超过"));
    }

    #[test]
    fn system_message_appends_labelled_context() {
        let config = Config::parse("system_prompt = \"基础提示\"").unwrap();
        let files = vec![
            ContextFile {
                label: "a.md".to_owned(),
                content: "内容 A\n".to_owned(),
            },
            ContextFile {
                label: "b.md".to_owned(),
                content: "内容 B".to_owned(),
            },
        ];
        let message = system_message(&config, &files);
        assert!(message.starts_with("基础提示"));
        assert!(message.contains("--- a.md ---\n内容 A"));
        assert!(message.contains("--- b.md ---\n内容 B"));

        assert_eq!(system_message(&config, &[]), "基础提示");
    }
}
