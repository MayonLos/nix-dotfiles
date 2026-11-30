//! Chinese error mapping for local llama.cpp failures.
//!
//! Every user-visible failure names the endpoint and, where the cause is
//! actionable, carries a concrete suggestion (usually the exact `llama-server`
//! command). The mapping is pure data so the TUI, `--check` and `--ask` print
//! identical text and unit tests can pin it.

use std::fmt;

/// Truncate free-form server text so a stack trace cannot become the whole
/// screen. Character based to stay UTF-8 safe.
pub(crate) fn clip_text(text: &str, max_chars: usize) -> String {
    let mut clipped: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        clipped.push('…');
    }
    clipped.trim().to_owned()
}

/// One failed llama.cpp interaction, classified for display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatError {
    InvalidEndpoint(String),
    Connect { endpoint: String, detail: String },
    Timeout { endpoint: String, detail: String },
    Status { code: u16, message: String },
    Read(String),
    Protocol(String),
    EmptyModels,
    Server(String),
    Other(String),
}

impl ChatError {
    /// Short headline for the empty/error state.
    pub fn summary(&self) -> &'static str {
        match self {
            Self::InvalidEndpoint(_) => "配置的 endpoint 无效",
            Self::Connect { .. } => "无法连接 llama-server",
            Self::Timeout { .. } => "llama-server 响应超时",
            Self::Status { .. } => "llama-server 返回错误",
            Self::Read(_) => "读取响应失败",
            Self::Protocol(_) => "响应格式无法解析",
            Self::EmptyModels => "服务没有返回模型",
            Self::Server(_) => "llama-server 返回错误",
            Self::Other(_) => "请求失败",
        }
    }

    /// Full Chinese explanation, without the suggestion paragraph.
    pub fn message(&self) -> String {
        match self {
            Self::InvalidEndpoint(detail) => format!("endpoint 配置无效：{detail}"),
            Self::Connect { endpoint, detail } => {
                format!("无法连接本地 llama-server（{endpoint}）：{detail}")
            }
            Self::Timeout { endpoint, detail } => {
                format!("llama-server 响应超时（{endpoint}）：{detail}")
            }
            Self::Status { message, .. } => message.clone(),
            Self::Read(detail) => format!("读取 llama-server 响应失败：{detail}"),
            Self::Protocol(detail) => format!("llama-server 响应格式无法解析：{detail}"),
            Self::EmptyModels => "llama-server 已在线，但 /v1/models 没有返回任何模型。".to_owned(),
            Self::Server(message) => format!("llama-server 返回错误：{message}"),
            Self::Other(detail) => detail.clone(),
        }
    }

    /// Actionable next step; `None` when only the message itself is useful.
    pub fn suggestion(&self) -> Option<String> {
        match self {
            Self::InvalidEndpoint(_) => Some(
                "endpoint 应形如 http://127.0.0.1:8080；本程序只访问本地 HTTP 服务，\
                 不发送 API key，也不要填公网地址。"
                    .to_owned(),
            ),
            Self::Connect { .. } => Some(
                "请先启动本地 llama-server，例如：\n\
                 llama-server -m ~/.local/share/llama-cpp/models/<模型>.gguf -c 8192 --port 8080\n\
                 然后确认 config.toml 的 endpoint 与 --port 一致。"
                    .to_owned(),
            ),
            Self::Timeout { .. } => Some(
                "首次请求需要加载 GGUF 模型，可能耗时较久；等待服务就绪后按 R 重试，\
                 或查看 llama-server 日志。"
                    .to_owned(),
            ),
            Self::Status { code, message } => match code {
                400 if message.to_ascii_lowercase().contains("model") => Some(
                    "检查 config.toml 的 model 是否与 /v1/models 返回的 id 一致；\
                     服务加载哪个模型由 llama-server -m 决定。"
                        .to_owned(),
                ),
                400 => Some("检查请求参数，并查看 llama-server 的日志输出。".to_owned()),
                401 | 403 => Some(
                    "本程序不发送 API key；请检查 llama-server 是否用 --api-key 启用了鉴权。"
                        .to_owned(),
                ),
                404 => Some(
                    "确认 llama-server 版本支持 /v1/chat/completions，\
                     并检查 endpoint 是否误带了 /v1 前缀。"
                        .to_owned(),
                ),
                413 => Some(
                    "对话历史超过上下文长度；减少消息或为 llama-server 增大 -c 上下文。".to_owned(),
                ),
                429 | 503 => Some("服务正忙或模型仍在加载，稍等片刻后重试。".to_owned()),
                500..=599 => Some(
                    "查看 llama-server 日志；模型加载失败或内存/显存不足时先减小上下文。"
                        .to_owned(),
                ),
                _ => None,
            },
            Self::Read(_) => None,
            Self::Protocol(_) => Some(
                "确认 endpoint 指向 llama.cpp 的 OpenAI 兼容服务，且流式响应没有被代理改写。"
                    .to_owned(),
            ),
            Self::EmptyModels => Some(
                "启动时用 -m 指定 GGUF 模型，例如：\n\
                 llama-server -m ~/.local/share/llama-cpp/models/<模型>.gguf -c 8192 --port 8080"
                    .to_owned(),
            ),
            Self::Server(_) | Self::Other(_) => None,
        }
    }

    /// Map a `reqwest` transport error onto a Chinese classification.
    pub fn from_reqwest(error: &reqwest::Error, endpoint: &str) -> Self {
        let detail = clip_text(&error.to_string(), 300);
        if error.is_timeout() {
            Self::Timeout {
                endpoint: endpoint.to_owned(),
                detail,
            }
        } else if error.is_connect() {
            Self::Connect {
                endpoint: endpoint.to_owned(),
                detail,
            }
        } else if error.is_decode() {
            Self::Protocol(detail)
        } else if error.is_body() {
            Self::Read(detail)
        } else {
            Self::Other(format!("网络请求失败：{detail}"))
        }
    }

    /// Map a non-success HTTP status plus its body onto a Chinese explanation.
    /// llama.cpp reports OpenAI-style `{"error":{"message":...}}` bodies; plain
    /// text bodies are kept as a clipped preview.
    pub fn from_status(code: u16, body: &str) -> Self {
        let body = body.trim();
        let extracted = json_error_message(body).unwrap_or_else(|| {
            if body.is_empty() {
                "（空响应）".to_owned()
            } else {
                clip_text(body, 300)
            }
        });
        let message = match code {
            400 => format!("llama-server 拒绝了请求（HTTP 400）：{extracted}"),
            401 | 403 => format!("llama-server 要求鉴权（HTTP {code}）：{extracted}"),
            404 => format!("llama-server 接口不存在（HTTP 404）：{extracted}"),
            413 => format!("请求内容超过上下文限制（HTTP 413）：{extracted}"),
            429 => format!("llama-server 正忙（HTTP 429）：{extracted}"),
            500..=599 => format!("llama-server 内部错误（HTTP {code}）：{extracted}"),
            _ => format!("llama-server 返回 HTTP {code}：{extracted}"),
        };
        Self::Status { code, message }
    }
}

impl fmt::Display for ChatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.message())?;
        if let Some(suggestion) = self.suggestion() {
            write!(formatter, "\n建议：{suggestion}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ChatError {}

fn json_error_message(body: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Envelope {
        error: Option<ErrorBody>,
    }
    #[derive(serde::Deserialize)]
    struct ErrorBody {
        message: Option<String>,
    }
    let envelope: Envelope = serde_json::from_str(body).ok()?;
    envelope
        .error?
        .message
        .map(|message| clip_text(&message, 300))
        .filter(|message| !message.is_empty())
}

/// Validate and normalize a user-configured endpoint: local HTTP(S) base URL
/// without a trailing slash. The program never adds credentials or proxies.
pub fn validate_endpoint(raw: &str) -> Result<String, ChatError> {
    let endpoint = raw.trim().trim_end_matches('/');
    if endpoint.is_empty() {
        return Err(ChatError::InvalidEndpoint("endpoint 为空".to_owned()));
    }
    let rest = endpoint
        .strip_prefix("http://")
        .or_else(|| endpoint.strip_prefix("https://"));
    let Some(rest) = rest else {
        return Err(ChatError::InvalidEndpoint(format!(
            "{endpoint} 缺少 http:// 或 https:// 前缀"
        )));
    };
    if rest.is_empty()
        || rest.contains(char::is_whitespace)
        || rest.contains('?')
        || rest.contains('#')
    {
        return Err(ChatError::InvalidEndpoint(format!(
            "{endpoint} 不是合法的 HTTP 地址"
        )));
    }
    Ok(endpoint.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_are_normalized_and_validated() {
        assert_eq!(
            validate_endpoint(" http://127.0.0.1:8080/ ").unwrap(),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            validate_endpoint("http://localhost:18080").unwrap(),
            "http://localhost:18080"
        );
        for bad in [
            "",
            "127.0.0.1:8080",
            "ftp://127.0.0.1",
            "http://",
            "http://127.0.0.1:8080/?x=1",
            "http://127.0.0.1:8080/#frag",
            "http://127.0.0.1: 8080",
        ] {
            let error = validate_endpoint(bad).unwrap_err();
            assert!(
                matches!(error, ChatError::InvalidEndpoint(_)),
                "{bad:?} should be invalid, got {error:?}"
            );
        }
    }

    #[test]
    fn connection_errors_explain_the_local_server_start_command() {
        let error = ChatError::Connect {
            endpoint: "http://127.0.0.1:8080".to_owned(),
            detail: "tcp connect error".to_owned(),
        };
        assert_eq!(error.summary(), "无法连接 llama-server");
        let shown = error.to_string();
        assert!(shown.contains("http://127.0.0.1:8080"), "{shown}");
        assert!(shown.contains("llama-server -m"), "{shown}");
        assert!(shown.contains("建议："), "{shown}");
    }

    #[test]
    fn timeout_keeps_endpoint_and_hints_at_model_loading() {
        let error = ChatError::Timeout {
            endpoint: "http://127.0.0.1:18080".to_owned(),
            detail: "operation timed out".to_owned(),
        };
        assert!(error.message().contains("18080"));
        assert!(error.suggestion().unwrap().contains("加载"));
    }

    #[test]
    fn openai_error_bodies_are_extracted_before_truncation() {
        let error = ChatError::from_status(
            400,
            r#"{"error":{"message":"model 'missing.gguf' not found","type":"invalid_request_error"}}"#,
        );
        let shown = error.to_string();
        assert!(shown.contains("HTTP 400"), "{shown}");
        assert!(shown.contains("missing.gguf"), "{shown}");
        assert!(shown.contains("config.toml"), "{shown}");
        assert!(!shown.contains("invalid_request_error"), "{shown}");
    }

    #[test]
    fn status_codes_map_to_distinct_guidance() {
        let not_found = ChatError::from_status(404, "404 page not found").to_string();
        assert!(not_found.contains("/v1/chat/completions"), "{not_found}");

        let auth = ChatError::from_status(401, "").to_string();
        assert!(auth.contains("API key"), "{auth}");

        let busy = ChatError::from_status(503, "loading model").to_string();
        assert!(busy.contains("忙碌") || busy.contains("忙"), "{busy}");

        let too_long = ChatError::from_status(413, "context too large").to_string();
        assert!(too_long.contains("-c"), "{too_long}");

        let internal = ChatError::from_status(500, "boom").to_string();
        assert!(internal.contains("日志"), "{internal}");
    }

    #[test]
    fn empty_model_list_points_at_the_server_command() {
        let error = ChatError::EmptyModels;
        assert_eq!(error.summary(), "服务没有返回模型");
        assert!(error.to_string().contains("llama-server -m"));
    }

    #[test]
    fn every_variant_has_a_non_empty_summary_and_message() {
        let variants = [
            ChatError::InvalidEndpoint("bad".to_owned()),
            ChatError::Connect {
                endpoint: "http://127.0.0.1:1".to_owned(),
                detail: "refused".to_owned(),
            },
            ChatError::Timeout {
                endpoint: "http://127.0.0.1:1".to_owned(),
                detail: "slow".to_owned(),
            },
            ChatError::Status {
                code: 418,
                message: "teapot".to_owned(),
            },
            ChatError::Read("body".to_owned()),
            ChatError::Protocol("json".to_owned()),
            ChatError::EmptyModels,
            ChatError::Server("error object".to_owned()),
            ChatError::Other("other".to_owned()),
        ];
        for variant in variants {
            assert!(!variant.summary().is_empty(), "{variant:?}");
            assert!(!variant.message().is_empty(), "{variant:?}");
        }
    }

    #[test]
    fn clip_text_is_character_boundary_safe() {
        assert_eq!(clip_text("你好世界", 2), "你好…");
        assert_eq!(clip_text("ok", 10), "ok");
        assert_eq!(clip_text("  spaced  ", 100), "spaced");
    }
}
