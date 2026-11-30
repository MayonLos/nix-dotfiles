//! OpenAI-compatible client for a local llama.cpp server.
//!
//! Requests go straight to the configured base URL with `no_proxy()`, no
//! `Authorization` header and no telemetry: the server is a local process loaded
//! with the user's own GGUF file. `llama-server` answers `/v1/models` and streams
//! `/v1/chat/completions` as SSE; both payload shapes are parsed here so the TUI
//! and the non-interactive `--check` / `--ask` commands share one client.

use crate::{
    error::{clip_text, ChatError},
    sse::SseParser,
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const MODELS_PATH: &str = "/v1/models";
pub const CHAT_PATH: &str = "/v1/chat/completions";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// Generous cap: the wall-clock cost of a long local generation, not an idle
/// timeout. The UI reports a clear timeout instead of hanging forever.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(600);

/// One chat message in the OpenAI request shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApiMessage {
    pub role: &'static str,
    pub content: String,
}

impl ApiMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system",
            content: content.into(),
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user",
            content: content.into(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant",
            content: content.into(),
        }
    }
}

/// Token accounting reported by the server. Fields are optional because
/// llama.cpp only reports `usage` when the request asks for it and older builds
/// use `timings` instead.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
}

impl Usage {
    pub fn is_empty(&self) -> bool {
        self.prompt_tokens.is_none()
            && self.completion_tokens.is_none()
            && self.total_tokens.is_none()
    }

    /// Footer text such as `128+56 tok（共 184）`; `None` when the server
    /// reported no usage at all.
    pub fn summary(&self) -> Option<String> {
        match (self.prompt_tokens, self.completion_tokens) {
            (Some(prompt), Some(completion)) => {
                let total = self.total_tokens.unwrap_or(prompt + completion);
                Some(format!("{prompt}+{completion} tok（共 {total}）"))
            }
            (None, Some(completion)) => Some(format!("{completion} tok")),
            (Some(prompt), None) => Some(format!("{prompt} tok")),
            (None, None) => self.total_tokens.map(|total| format!("{total} tok")),
        }
    }

    fn from_timings(timings: &RawTimings) -> Self {
        Self {
            prompt_tokens: timings.prompt_n.filter(|count| *count > 0),
            completion_tokens: timings.predicted_n.filter(|count| *count > 0),
            total_tokens: None,
        }
    }
}

impl From<RawUsage> for Usage {
    fn from(raw: RawUsage) -> Self {
        Self {
            prompt_tokens: raw.prompt_tokens,
            completion_tokens: raw.completion_tokens,
            total_tokens: raw.total_tokens,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RawUsage {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    total_tokens: Option<u64>,
}

/// llama.cpp's final chunk carries timings even when `usage` is absent.
#[derive(Debug, Clone, Deserialize, Default)]
struct RawTimings {
    prompt_n: Option<u64>,
    predicted_n: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct RawErrorBody {
    message: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct RawDelta {
    content: Option<String>,
    role: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct RawChoice {
    #[serde(default)]
    delta: RawDelta,
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawChunk {
    choices: Option<Vec<RawChoice>>,
    usage: Option<RawUsage>,
    timings: Option<RawTimings>,
    error: Option<RawErrorBody>,
}

/// One parsed streaming chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub content: Option<String>,
    pub role: Option<String>,
    pub finish_reason: Option<String>,
    pub usage: Option<Usage>,
}

/// Parse a single SSE `data:` payload. `[DONE]` is handled by the streaming
/// loop, not here.
pub fn parse_chunk(data: &str) -> Result<Chunk, ChatError> {
    let raw: RawChunk = serde_json::from_str(data).map_err(|error| {
        ChatError::Protocol(format!(
            "流式 JSON 解析失败：{error}；内容：{}",
            clip_text(data, 160)
        ))
    })?;
    if let Some(error) = raw.error {
        let message = error
            .message
            .filter(|message| !message.trim().is_empty())
            .unwrap_or_else(|| "未知错误".to_owned());
        return Err(ChatError::Server(clip_text(&message, 300)));
    }
    let mut usage = raw.usage.map(Usage::from).filter(|usage| !usage.is_empty());
    if usage.is_none() {
        if let Some(timings) = &raw.timings {
            let timings = Usage::from_timings(timings);
            if !timings.is_empty() {
                usage = Some(timings);
            }
        }
    }
    let (content, role, finish_reason) = match raw.choices.unwrap_or_default().into_iter().next() {
        Some(choice) => (
            choice.delta.content.filter(|content| !content.is_empty()),
            choice.delta.role,
            choice.finish_reason,
        ),
        None => (None, None, None),
    };
    Ok(Chunk {
        content,
        role,
        finish_reason,
        usage,
    })
}

#[derive(Debug, Deserialize)]
struct ModelsResponse {
    #[serde(default)]
    data: Vec<ModelEntry>,
}

#[derive(Debug, Deserialize)]
struct ModelEntry {
    id: Option<String>,
}

/// Parse the `/v1/models` body and return the model ids in server order.
pub fn parse_models(body: &str) -> Result<Vec<String>, ChatError> {
    let parsed: ModelsResponse = serde_json::from_str(body).map_err(|error| {
        ChatError::Protocol(format!("/v1/models 响应不是有效的 OpenAI JSON：{error}"))
    })?;
    let models: Vec<String> = parsed
        .data
        .into_iter()
        .filter_map(|entry| entry.id)
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .collect();
    if models.is_empty() {
        return Err(ChatError::EmptyModels);
    }
    Ok(models)
}

/// Request body for one streamed completion. Kept separate so tests can pin the
/// exact fields: no API key, no telemetry, no proxy hints.
pub fn chat_request_body(messages: &[ApiMessage], model: &str) -> serde_json::Value {
    serde_json::json!({
        "model": model,
        "messages": messages,
        "stream": true,
        "stream_options": {"include_usage": true},
    })
}

/// Final result of a streamed completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamOutcome {
    pub usage: Option<Usage>,
}

/// In-progress stream bookkeeping, kept separate from the network loop so the
/// event handling is small and testable.
#[derive(Debug, Default)]
struct StreamState {
    usage: Option<Usage>,
    saw_done: bool,
    saw_finish: bool,
    received_content: bool,
}

fn consume_event(
    data: &str,
    state: &mut StreamState,
    on_delta: &mut impl FnMut(&str),
) -> Result<(), ChatError> {
    let data = data.trim();
    if data == "[DONE]" {
        state.saw_done = true;
        return Ok(());
    }
    let chunk = parse_chunk(data)?;
    if let Some(content) = chunk.content {
        state.received_content = true;
        on_delta(&content);
    }
    if chunk.finish_reason.is_some() {
        state.saw_finish = true;
    }
    if let Some(usage) = chunk.usage {
        state.usage = Some(usage);
    }
    Ok(())
}

/// Client bound to one base URL. Cheap to clone; the underlying `reqwest::Client`
/// pools connections.
#[derive(Clone, Debug)]
pub struct Client {
    http: reqwest::Client,
    endpoint: String,
}

impl Client {
    /// Build the HTTP client. `no_proxy()` guarantees the configured local
    /// endpoint is contacted directly even when the environment exports proxy
    /// variables.
    pub fn new(endpoint: &str) -> Result<Self, ChatError> {
        let endpoint = crate::error::validate_endpoint(endpoint)?;
        let http = reqwest::Client::builder()
            .no_proxy()
            .user_agent(format!("mayon-ai/{}", env!("CARGO_PKG_VERSION")))
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|error| ChatError::Other(format!("初始化 HTTP 客户端失败：{error}")))?;
        Ok(Self { http, endpoint })
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// `GET /v1/models`: validates that the service is reachable and returns the
    /// loaded model ids.
    pub async fn models(&self) -> Result<Vec<String>, ChatError> {
        let url = format!("{}{MODELS_PATH}", self.endpoint);
        let response = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|error| ChatError::from_reqwest(&error, &self.endpoint))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| ChatError::from_reqwest(&error, &self.endpoint))?;
        if !status.is_success() {
            return Err(ChatError::from_status(status.as_u16(), &body));
        }
        parse_models(&body)
    }

    /// Stream one chat completion through `on_delta`, returning final usage.
    pub async fn stream_chat(
        &self,
        messages: &[ApiMessage],
        model: &str,
        mut on_delta: impl FnMut(&str),
    ) -> Result<StreamOutcome, ChatError> {
        let url = format!("{}{CHAT_PATH}", self.endpoint);
        let body = chat_request_body(messages, model);
        let response = self
            .http
            .post(&url)
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .json(&body)
            .send()
            .await
            .map_err(|error| ChatError::from_reqwest(&error, &self.endpoint))?;
        let status = response.status();
        if !status.is_success() {
            let text = response
                .text()
                .await
                .map_err(|error| ChatError::from_reqwest(&error, &self.endpoint))?;
            return Err(ChatError::from_status(status.as_u16(), &text));
        }

        let mut stream = response.bytes_stream();
        let mut parser = SseParser::new();
        let mut state = StreamState::default();
        let mut events = Vec::new();
        while !state.saw_done {
            let Some(chunk) = stream.next().await else {
                break;
            };
            let chunk = chunk.map_err(|error| ChatError::from_reqwest(&error, &self.endpoint))?;
            events.clear();
            parser
                .push(&chunk, &mut events)
                .map_err(|error| ChatError::Protocol(error.detail))?;
            for data in &events {
                consume_event(data, &mut state, &mut on_delta)?;
                if state.saw_done {
                    break;
                }
            }
        }
        // Some servers close without the final blank line; flush what is left.
        events.clear();
        parser
            .finish(&mut events)
            .map_err(|error| ChatError::Protocol(error.detail))?;
        for data in &events {
            consume_event(data, &mut state, &mut on_delta)?;
        }
        if !state.saw_done && !state.saw_finish && !state.received_content {
            return Err(ChatError::Protocol(
                "llama-server 在返回任何内容前关闭了流式连接".to_owned(),
            ));
        }
        Ok(StreamOutcome { usage: state.usage })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_summary_handles_partial_and_missing_counts() {
        let full = Usage {
            prompt_tokens: Some(128),
            completion_tokens: Some(56),
            total_tokens: Some(184),
        };
        assert_eq!(full.summary().unwrap(), "128+56 tok（共 184）");

        let derived_total = Usage {
            prompt_tokens: Some(10),
            completion_tokens: Some(5),
            total_tokens: None,
        };
        assert_eq!(derived_total.summary().unwrap(), "10+5 tok（共 15）");

        let completion_only = Usage {
            prompt_tokens: None,
            completion_tokens: Some(9),
            total_tokens: None,
        };
        assert_eq!(completion_only.summary().unwrap(), "9 tok");

        let total_only = Usage {
            total_tokens: Some(42),
            ..Usage::default()
        };
        assert_eq!(total_only.summary().unwrap(), "42 tok");

        assert_eq!(Usage::default().summary(), None);
        assert!(Usage::default().is_empty());
    }

    #[test]
    fn content_deltas_are_parsed_from_choices() {
        let chunk = parse_chunk(
            r#"{"id":"x","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"role":"assistant"},"finish_reason":null}]}"#,
        )
        .unwrap();
        assert_eq!(chunk.role.as_deref(), Some("assistant"));
        assert_eq!(chunk.content, None);

        let chunk = parse_chunk(
            r#"{"choices":[{"index":0,"delta":{"content":"你好"},"finish_reason":null}]}"#,
        )
        .unwrap();
        assert_eq!(chunk.content.as_deref(), Some("你好"));
        assert_eq!(chunk.finish_reason, None);
    }

    #[test]
    fn finish_reason_and_usage_chunks_are_recognized() {
        let chunk =
            parse_chunk(r#"{"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}"#).unwrap();
        assert_eq!(chunk.finish_reason.as_deref(), Some("stop"));

        let chunk = parse_chunk(
            r#"{"choices":[],"usage":{"prompt_tokens":7,"completion_tokens":3,"total_tokens":10}}"#,
        )
        .unwrap();
        assert_eq!(
            chunk.usage,
            Some(Usage {
                prompt_tokens: Some(7),
                completion_tokens: Some(3),
                total_tokens: Some(10),
            })
        );
    }

    #[test]
    fn llama_cpp_timings_are_used_when_usage_is_absent() {
        let chunk = parse_chunk(
            r#"{"choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"timings":{"prompt_n":12,"predicted_n":34}}"#,
        )
        .unwrap();
        assert_eq!(
            chunk.usage,
            Some(Usage {
                prompt_tokens: Some(12),
                completion_tokens: Some(34),
                total_tokens: None,
            })
        );
    }

    #[test]
    fn inline_error_objects_become_server_errors() {
        let error =
            parse_chunk(r#"{"error":{"message":"model is not loaded","type":"server_error"}}"#)
                .unwrap_err();
        assert!(error.to_string().contains("model is not loaded"), "{error}");
    }

    #[test]
    fn malformed_chunks_name_the_protocol_problem() {
        let error = parse_chunk("{not json").unwrap_err();
        assert!(matches!(error, ChatError::Protocol(_)));
        assert!(error.to_string().contains("流式 JSON"), "{error}");
    }

    #[test]
    fn model_list_parsing_keeps_server_order_and_rejects_empties() {
        let models = parse_models(
            r#"{"object":"list","data":[{"id":"Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf","object":"model"},{"id":"other.gguf"}]}"#,
        )
        .unwrap();
        assert_eq!(
            models,
            ["Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf", "other.gguf"]
        );

        let empty = parse_models(r#"{"object":"list","data":[]}"#).unwrap_err();
        assert!(matches!(empty, ChatError::EmptyModels));

        let invalid = parse_models("<html>").unwrap_err();
        assert!(matches!(invalid, ChatError::Protocol(_)));
    }

    #[test]
    fn request_body_carries_no_credentials_or_telemetry() {
        let body = chat_request_body(&[ApiMessage::user("你好")], "m.gguf");
        let object = body.as_object().unwrap();
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["messages", "model", "stream", "stream_options"]);
        let text = body.to_string().to_ascii_lowercase();
        for forbidden in ["authorization", "api_key", "apikey", "telemetry"] {
            assert!(
                !text.contains(forbidden),
                "request leaked {forbidden}: {text}"
            );
        }
        assert_eq!(body["stream"], true);
        assert_eq!(body["stream_options"]["include_usage"], true);
        assert_eq!(body["messages"][0]["role"], "user");
    }

    #[test]
    fn client_rejects_invalid_endpoints_before_network_io() {
        let error = Client::new("127.0.0.1:8080").unwrap_err();
        assert!(matches!(error, ChatError::InvalidEndpoint(_)));
        let client = Client::new("http://127.0.0.1:18080/").unwrap();
        assert_eq!(client.endpoint(), "http://127.0.0.1:18080");
    }

    #[test]
    fn stream_state_handles_done_and_content_flags() {
        let mut state = StreamState::default();
        let mut deltas = Vec::new();
        let mut push = |text: &str| deltas.push(text.to_owned());
        consume_event(
            r#"{"choices":[{"index":0,"delta":{"content":"a"},"finish_reason":null}]}"#,
            &mut state,
            &mut push,
        )
        .unwrap();
        assert!(state.received_content);
        assert!(!state.saw_finish);
        consume_event(
            r#"{"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}"#,
            &mut state,
            &mut push,
        )
        .unwrap();
        assert!(state.saw_finish);
        consume_event("[DONE]", &mut state, &mut push).unwrap();
        assert!(state.saw_done);
        assert_eq!(deltas, ["a"]);
    }
}
