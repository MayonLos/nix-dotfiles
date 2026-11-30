//! Optional local-LLM post-processing for recognized speech.
//!
//! The daemon keeps this strictly optional: a missing config, a disabled mode,
//! a timeout or any malformed response leaves the raw ASR text untouched. The
//! HTTP endpoint is the user's own `llama-server`; there is no TLS, no API key,
//! no proxy handling and no telemetry.

use std::{
    fmt,
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Default per-utterance deadline. Kept small so voice input never feels stuck.
pub const DEFAULT_TIMEOUT_MS: u64 = 5_000;
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmError(String);

impl LlmError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for LlmError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for LlmError {}

pub type LlmResult<T> = std::result::Result<T, LlmError>;

fn error(message: impl Into<String>) -> LlmError {
    LlmError::new(message)
}

/// Post-processing mode selected in `llm.toml`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Polish,
    Translate,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Polish => "polish",
            Self::Translate => "translate",
        }
    }
}

/// Translation direction; `auto` detects CJK characters in the recognized text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum Direction {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "zh-en")]
    ZhEn,
    #[serde(rename = "en-zh")]
    EnZh,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ZhEn => "zh-en",
            Self::EnZh => "en-zh",
        }
    }

    pub fn resolve(self, text: &str) -> ResolvedDirection {
        match self {
            Self::Auto => {
                if contains_cjk(text) {
                    ResolvedDirection::ZhEn
                } else {
                    ResolvedDirection::EnZh
                }
            }
            Self::ZhEn => ResolvedDirection::ZhEn,
            Self::EnZh => ResolvedDirection::EnZh,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedDirection {
    ZhEn,
    EnZh,
}

/// User-owned `~/.config/mayon-voice/llm.toml`; only ever read by this program.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LlmConfig {
    pub enabled: bool,
    pub endpoint: String,
    pub model: String,
    pub mode: Mode,
    pub direction: Direction,
    pub timeout_ms: u64,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: "http://127.0.0.1:8080".into(),
            model: String::new(),
            mode: Mode::default(),
            direction: Direction::default(),
            timeout_ms: DEFAULT_TIMEOUT_MS,
        }
    }
}

impl LlmConfig {
    pub fn parse(text: &str) -> LlmResult<Self> {
        let config: Self =
            toml::from_str(text).map_err(|error| LlmError::new(format!("解析失败：{error}")))?;
        config.validate()?;
        Ok(config)
    }

    /// Return `None` when `llm.toml` does not exist (feature disabled by default).
    pub fn load() -> LlmResult<Option<Self>> {
        let path = crate::config_dir().join("llm.toml");
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text)
                .map(Some)
                .map_err(|error| LlmError::new(format!("{}：{}", path.display(), error))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(LlmError::new(format!(
                "无法读取 {}：{error}",
                path.display()
            ))),
        }
    }

    fn validate(&self) -> LlmResult<()> {
        Endpoint::parse(&self.endpoint)?;
        if !(100..=120_000).contains(&self.timeout_ms) {
            return Err(error(format!(
                "timeout_ms 必须在 100..=120000 之间，得到 {}",
                self.timeout_ms
            )));
        }
        if self.enabled && self.model.trim().is_empty() {
            return Err(error("enabled = true 时 model 不能为空"));
        }
        if self.model.chars().count() > 256 {
            return Err(error("model 名称过长（最多 256 字符）"));
        }
        Ok(())
    }
}

pub fn sample_toml() -> &'static str {
    r#"# 本地 LLM 后处理（可选，默认关闭）。文件归用户所有，程序只读。
enabled = true
endpoint = "http://127.0.0.1:8080"
model = "Qwen3.5-9B-Q4_K_M.gguf"
mode = "polish"        # polish | translate
direction = "auto"     # auto | zh-en | en-zh（仅 translate 使用）
timeout_ms = 5000      # 100..=120000
"#
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    host: String,
    port: u16,
    path: String,
    host_header: String,
}

impl Endpoint {
    pub fn parse(raw: &str) -> LlmResult<Self> {
        let trimmed = raw.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return Err(error("endpoint 为空"));
        }
        let rest = trimmed
            .strip_prefix("http://")
            .ok_or_else(|| error("endpoint 只支持 http://（本机 llama.cpp 无需 TLS）"))?;
        let (authority, path) = match rest.find('/') {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, ""),
        };
        if authority.is_empty() {
            return Err(error("endpoint 缺少主机名"));
        }
        if authority.contains('@') {
            return Err(error("endpoint 不支持用户名/密码"));
        }
        let (host, port) = split_authority(authority)?;
        if host.is_empty() {
            return Err(error("endpoint 缺少主机名"));
        }
        if port == 0 {
            return Err(error("endpoint 端口不能为 0"));
        }
        let path = if path.is_empty() {
            "/v1/chat/completions".to_string()
        } else {
            path.to_string()
        };
        Ok(Self {
            host,
            port,
            path,
            host_header: authority.to_string(),
        })
    }

    /// `/v1/models` derived from the configured chat-completions path.
    pub fn models_path(&self) -> String {
        if let Some(prefix) = self.path.strip_suffix("/chat/completions") {
            format!("{prefix}/models")
        } else {
            "/v1/models".to_string()
        }
    }
}

fn split_authority(authority: &str) -> LlmResult<(String, u16)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest
            .find(']')
            .ok_or_else(|| error("endpoint 的 IPv6 地址缺少 `]`"))?;
        let host = rest[..end].to_string();
        let after = &rest[end + 1..];
        let port = if after.is_empty() {
            80
        } else if let Some(port) = after.strip_prefix(':') {
            port.parse::<u16>()
                .map_err(|_| error("endpoint 端口无效"))?
        } else {
            return Err(error("endpoint 的 IPv6 地址格式无效"));
        };
        return Ok((host, port));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() && !port.is_empty() => {
            let port = port
                .parse::<u16>()
                .map_err(|_| error("endpoint 端口无效"))?;
            Ok((host.to_string(), port))
        }
        _ => Ok((authority.to_string(), 80)),
    }
}

/// Transport abstraction so daemon tests can prove a disabled mode never dials.
pub trait Transport {
    fn request(
        &self,
        endpoint: &Endpoint,
        method: &str,
        path: &str,
        body: Option<&str>,
        timeout: Duration,
    ) -> LlmResult<String>;
}

pub struct HttpClient;

impl Transport for HttpClient {
    fn request(
        &self,
        endpoint: &Endpoint,
        method: &str,
        path: &str,
        body: Option<&str>,
        timeout: Duration,
    ) -> LlmResult<String> {
        http_request(endpoint, method, path, body, timeout)
    }
}

/// Run the optional post-processing step; disabled/blank input is a no-op.
pub fn process(config: &LlmConfig, text: &str, hotwords: &[String]) -> LlmResult<String> {
    process_with(config, text, hotwords, &HttpClient)
}

pub fn process_with<T: Transport + ?Sized>(
    config: &LlmConfig,
    text: &str,
    hotwords: &[String],
    transport: &T,
) -> LlmResult<String> {
    if !config.enabled || text.trim().is_empty() {
        return Ok(text.to_string());
    }
    let endpoint = Endpoint::parse(&config.endpoint)?;
    let messages = build_messages(config, text, hotwords);
    let body = serde_json::json!({
        "model": config.model.trim(),
        "messages": messages,
        "temperature": 0.1,
        "max_tokens": max_tokens(text),
        "stream": false,
    })
    .to_string();
    let response = transport.request(
        &endpoint,
        "POST",
        &endpoint.path,
        Some(&body),
        Duration::from_millis(config.timeout_ms),
    )?;
    let content = extract_content(&response)?;
    let cleaned = sanitize_response(&content, config.mode);
    if cleaned.is_empty() {
        return Err(error("模型返回空文本"));
    }
    Ok(cleaned)
}

/// Diagnostics for `mayon-voice llm-check`: `GET` the model list.
pub fn check(config: &LlmConfig) -> LlmResult<Vec<String>> {
    check_with(config, &HttpClient)
}

pub fn check_with<T: Transport + ?Sized>(
    config: &LlmConfig,
    transport: &T,
) -> LlmResult<Vec<String>> {
    let endpoint = Endpoint::parse(&config.endpoint)?;
    let response = transport.request(
        &endpoint,
        "GET",
        &endpoint.models_path(),
        None,
        Duration::from_millis(config.timeout_ms),
    )?;
    parse_models(&response)
}

#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub role: &'static str,
    pub content: String,
}

pub fn build_messages(config: &LlmConfig, text: &str, hotwords: &[String]) -> Vec<Message> {
    vec![
        Message {
            role: "system",
            content: system_prompt(config, text, hotwords),
        },
        Message {
            role: "user",
            content: text.to_string(),
        },
    ]
}

fn system_prompt(config: &LlmConfig, text: &str, hotwords: &[String]) -> String {
    let base = match config.mode {
        Mode::Polish => {
            "你负责轻量整理语音识别文本。只删除口头填充词、补齐明显标点、修正明显的同音错字；\
             保留原意、语气、语言与英文技术名词，不补充事实、不解释。\
             只输出整理后的文本，不要引号、Markdown 或前后缀。"
        }
        Mode::Translate => match config.direction.resolve(text) {
            ResolvedDirection::ZhEn => {
                "把下面的中文语音识别文本翻译成自然、简洁的英文。删除口头填充词；\
                 保留专有名词与代码标识符；不解释、不补充事实。\
                 只输出译文，不要引号、Markdown 或前后缀。"
            }
            ResolvedDirection::EnZh => {
                "把下面的英文语音识别文本翻译成自然、简洁的中文。删除口头填充词；\
                 保留专有名词与代码标识符；不解释、不补充事实。\
                 只输出译文，不要引号、Markdown 或前后缀。"
            }
        },
    };
    let hint = hotword_hint(hotwords);
    if hint.is_empty() {
        base.to_string()
    } else {
        format!("{base} 术语请优先采用这些写法：{hint}。")
    }
}

fn hotword_hint(hotwords: &[String]) -> String {
    hotwords
        .iter()
        .map(|word| word.trim())
        .filter(|word| !word.is_empty())
        .take(100)
        .collect::<Vec<_>>()
        .join("、")
}

fn max_tokens(text: &str) -> u32 {
    let count = text.chars().count();
    u32::try_from(count.saturating_mul(3).clamp(128, 2048)).unwrap_or(2048)
}

fn contains_cjk(text: &str) -> bool {
    text.chars().any(|character| {
        matches!(
            character as u32,
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
        )
    })
}

fn extract_content(raw: &str) -> LlmResult<String> {
    let value: Value = serde_json::from_str(raw)
        .map_err(|error| LlmError::new(format!("服务响应不是 JSON：{error}")))?;
    let content = value
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .ok_or_else(|| error("服务响应缺少 choices[0].message.content"))?;
    Ok(content.to_string())
}

fn parse_models(raw: &str) -> LlmResult<Vec<String>> {
    let value: Value = serde_json::from_str(raw)
        .map_err(|error| LlmError::new(format!("模型列表不是 JSON：{error}")))?;
    let mut models = Vec::new();
    if let Some(data) = value.get("data").and_then(Value::as_array) {
        for item in data {
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                models.push(id.to_string());
            }
        }
    }
    Ok(models)
}

/// Trim model wrappers so only the text that should be typed remains.
pub fn sanitize_response(raw: &str, mode: Mode) -> String {
    let without_thinking = strip_thinking(raw);
    let without_fences = strip_code_fences(&without_thinking);
    let unquoted = strip_wrapping_quotes(without_fences.trim());
    strip_label(&unquoted, mode).trim().to_string()
}

fn strip_thinking(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut output = String::new();
    let mut position = 0;
    loop {
        let Some(open_offset) = lower[position..].find("<think") else {
            output.push_str(&text[position..]);
            break;
        };
        let open = position + open_offset;
        output.push_str(&text[position..open]);
        let Some(tag_close) = lower[open..].find('>') else {
            break;
        };
        let content_start = open + tag_close + 1;
        let Some(close_offset) = lower[content_start..].find("</think") else {
            break;
        };
        let close = content_start + close_offset;
        let Some(close_tag_end) = lower[close..].find('>') else {
            break;
        };
        position = close + close_tag_end + 1;
        if position >= text.len() {
            break;
        }
    }
    output
}

fn strip_code_fences(text: &str) -> String {
    let trimmed = text.trim();
    let mut lines: Vec<&str> = trimmed.lines().collect();
    if lines
        .first()
        .is_some_and(|line| line.trim_start().starts_with("```"))
    {
        lines.remove(0);
    }
    if lines.last().is_some_and(|line| line.trim() == "```") {
        lines.pop();
    }
    lines.join("\n")
}

fn strip_wrapping_quotes(text: &str) -> String {
    let mut current = text.trim().to_string();
    loop {
        let mut changed = false;
        for (open, close) in [
            ("\"", "\""),
            ("'", "'"),
            ("“", "”"),
            ("‘", "’"),
            ("「", "」"),
            ("『", "』"),
            ("`", "`"),
        ] {
            if current.starts_with(open)
                && current.ends_with(close)
                && current.len() > open.len() + close.len() - 1
            {
                current = current[open.len()..current.len() - close.len()]
                    .trim()
                    .to_string();
                changed = true;
                break;
            }
        }
        if !changed {
            return current;
        }
    }
}

fn strip_label(text: &str, mode: Mode) -> String {
    let labels: &[&str] = match mode {
        Mode::Polish => &["整理后：", "整理后:", "润色后：", "润色后:"],
        Mode::Translate => &["翻译：", "翻译:", "译文：", "译文:"],
    };
    for label in labels {
        if let Some(rest) = text.strip_prefix(label) {
            return rest.trim().to_string();
        }
    }
    let lower = text.to_ascii_lowercase();
    for label in ["polished:", "translation:", "translated:", "output:"] {
        if lower.starts_with(label) {
            return text[label.len()..].trim().to_string();
        }
    }
    text.to_string()
}

fn http_request(
    endpoint: &Endpoint,
    method: &str,
    path: &str,
    body: Option<&str>,
    timeout: Duration,
) -> LlmResult<String> {
    let deadline = Instant::now() + timeout;
    let addresses: Vec<SocketAddr> = (endpoint.host.as_str(), endpoint.port)
        .to_socket_addrs()
        .map_err(|error| LlmError::new(format!("无法解析 endpoint 主机：{error}")))?
        .collect();
    if addresses.is_empty() {
        return Err(error(format!(
            "endpoint 主机 `{}` 没有可用地址",
            endpoint.host
        )));
    }
    let mut last_error = None;
    let mut stream = None;
    for address in addresses {
        let left = remaining(deadline, timeout)?;
        match TcpStream::connect_timeout(&address, left.max(Duration::from_millis(1))) {
            Ok(connected) => {
                stream = Some(connected);
                break;
            }
            Err(error) => last_error = Some(error.to_string()),
        }
    }
    let mut stream = stream.ok_or_else(|| {
        error(format!(
            "无法连接 {}:{}（{}）",
            endpoint.host,
            endpoint.port,
            last_error.unwrap_or_default()
        ))
    })?;
    let _ = stream.set_nodelay(true);

    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAccept: application/json\r\n",
        endpoint.host_header
    );
    if let Some(body) = body {
        request.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        ));
        request.push_str(body);
    } else {
        request.push_str("\r\n");
    }
    let write_timeout = remaining(deadline, timeout)?;
    stream
        .set_write_timeout(Some(write_timeout.max(Duration::from_millis(1))))
        .map_err(|error| LlmError::new(format!("设置写入超时失败：{error}")))?;
    stream
        .write_all(request.as_bytes())
        .map_err(|error| LlmError::new(format!("发送请求失败：{error}")))?;
    stream.flush().ok();

    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let left = remaining(deadline, timeout)?;
        stream
            .set_read_timeout(Some(left.max(Duration::from_millis(1))))
            .map_err(|error| LlmError::new(format!("设置读取超时失败：{error}")))?;
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => {
                buffer.extend_from_slice(&chunk[..count]);
                if buffer.len() > MAX_RESPONSE_BYTES {
                    return Err(error("服务响应超过 4 MiB 上限"));
                }
                if response_complete(&buffer)? {
                    break;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                return Err(timeout_error(timeout));
            }
            Err(error) => return Err(LlmError::new(format!("读取响应失败：{error}"))),
        }
    }
    parse_response(&buffer)
}

fn remaining(deadline: Instant, timeout: Duration) -> LlmResult<Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        Err(timeout_error(timeout))
    } else {
        Ok(left)
    }
}

fn timeout_error(timeout: Duration) -> LlmError {
    LlmError::new(format!("请求超时（{} 毫秒）", timeout.as_millis()))
}

fn response_complete(buffer: &[u8]) -> LlmResult<bool> {
    let Some(header_end) = find_subslice(buffer, b"\r\n\r\n") else {
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(error("响应头部超过 64 KiB"));
        }
        return Ok(false);
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]);
    if let Some(length) = header_u64(&head, "content-length") {
        let body_length = buffer.len().saturating_sub(header_end + 4);
        return Ok(body_length as u64 >= length);
    }
    if header_contains_token(&head, "transfer-encoding", "chunked") {
        return Ok(buffer[header_end + 4..].ends_with(b"0\r\n\r\n"));
    }
    Ok(false)
}

fn parse_response(buffer: &[u8]) -> LlmResult<String> {
    let header_end =
        find_subslice(buffer, b"\r\n\r\n").ok_or_else(|| error("响应缺少 HTTP 头部结束标记"))?;
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let status_line = head.lines().next().ok_or_else(|| error("响应为空"))?;
    let code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| error("响应状态行无法解析"))?;
    let body_bytes = &buffer[header_end + 4..];
    let body = if header_contains_token(&head, "transfer-encoding", "chunked") {
        decode_chunked(body_bytes)?
    } else if let Some(length) = header_u64(&head, "content-length") {
        let length = usize::try_from(length).map_err(|_| error("Content-Length 超出范围"))?;
        if body_bytes.len() < length {
            return Err(error("响应体不完整"));
        }
        body_bytes[..length].to_vec()
    } else {
        body_bytes.to_vec()
    };
    let text = String::from_utf8(body)
        .map_err(|error| LlmError::new(format!("响应不是 UTF-8：{error}")))?;
    if code != 200 {
        let snippet: String = text
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(200)
            .collect();
        return Err(error(format!("服务返回 HTTP {code}：{snippet}")));
    }
    Ok(text)
}

fn decode_chunked(body: &[u8]) -> LlmResult<Vec<u8>> {
    let mut output = Vec::new();
    let mut position = 0;
    loop {
        let line_end = find_subslice(&body[position..], b"\r\n")
            .map(|offset| offset + position)
            .ok_or_else(|| error("chunked 响应被截断"))?;
        let line = std::str::from_utf8(&body[position..line_end])
            .map_err(|_| error("chunked 头部不是 UTF-8"))?;
        let size_text = line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| error(format!("chunked 长度无法解析：{size_text}")))?;
        position = line_end + 2;
        if size == 0 {
            break;
        }
        let end = position
            .checked_add(size)
            .filter(|end| *end <= body.len())
            .ok_or_else(|| error("chunked 数据被截断"))?;
        output.extend_from_slice(&body[position..end]);
        position = end;
        if !body[position..].starts_with(b"\r\n") {
            return Err(error("chunked 分隔符错误"));
        }
        position += 2;
    }
    Ok(output)
}

fn header_value<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        if key.trim().eq_ignore_ascii_case(name) {
            Some(value.trim())
        } else {
            None
        }
    })
}

fn header_u64(head: &str, name: &str) -> Option<u64> {
    header_value(head, name)?.parse().ok()
}

fn header_contains_token(head: &str, name: &str, token: &str) -> bool {
    header_value(head, name).is_some_and(|value| {
        value
            .split(',')
            .any(|part| part.trim().eq_ignore_ascii_case(token))
    })
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests;
