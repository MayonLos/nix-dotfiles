use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread::{self, JoinHandle};

fn config(endpoint: String) -> LlmConfig {
    LlmConfig {
        enabled: true,
        endpoint,
        model: "test-model".into(),
        mode: Mode::Polish,
        direction: Direction::Auto,
        timeout_ms: 3_000,
    }
}

fn http_response(status: &str, body: &[u8]) -> Vec<u8> {
    let mut response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    response.extend_from_slice(body);
    response
}

fn chat_response(content: &str) -> Vec<u8> {
    let body = serde_json::json!({
        "choices": [{"message": {"content": content}}],
    });
    http_response("200 OK", body.to_string().as_bytes())
}

fn models_response(ids: &[&str]) -> Vec<u8> {
    let data: Vec<Value> = ids.iter().map(|id| serde_json::json!({"id": id})).collect();
    let body = serde_json::json!({"data": data});
    http_response("200 OK", body.to_string().as_bytes())
}

fn chunked_response(body: &[u8]) -> Vec<u8> {
    let mut response = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n".to_vec();
    let middle = body.len() / 2;
    for part in [&body[..middle], &body[middle..]] {
        if part.is_empty() {
            continue;
        }
        response.extend_from_slice(format!("{:x}\r\n", part.len()).as_bytes());
        response.extend_from_slice(part);
        response.extend_from_slice(b"\r\n");
    }
    response.extend_from_slice(b"0\r\n\r\n");
    response
}

fn serve(response: Vec<u8>) -> (String, JoinHandle<()>) {
    serve_delayed(response, Duration::ZERO)
}

fn serve_delayed(response: Vec<u8>, delay: Duration) -> (String, JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind mock server");
    let address = listener.local_addr().expect("mock address");
    let handle = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut request = [0_u8; 4096];
            let _ = stream.read(&mut request);
            if !delay.is_zero() {
                thread::sleep(delay);
            }
            let _ = stream.write_all(&response);
        }
    });
    (format!("http://{address}"), handle)
}

#[test]
fn endpoint_defaults_to_the_chat_completions_path() {
    let endpoint = Endpoint::parse("http://127.0.0.1:8080").expect("endpoint");
    assert_eq!(endpoint.host, "127.0.0.1");
    assert_eq!(endpoint.port, 8080);
    assert_eq!(endpoint.path, "/v1/chat/completions");
    assert_eq!(endpoint.models_path(), "/v1/models");

    let custom = Endpoint::parse("http://example.test:9000/custom/chat/completions")
        .expect("custom endpoint");
    assert_eq!(custom.models_path(), "/custom/models");

    let ipv6 = Endpoint::parse("http://[::1]:8080").expect("ipv6 endpoint");
    assert_eq!(ipv6.host, "::1");
    assert_eq!(ipv6.port, 8080);
}

#[test]
fn endpoint_rejects_unsupported_schemes_and_bad_ports() {
    assert!(Endpoint::parse("https://127.0.0.1:8080").is_err());
    assert!(Endpoint::parse("http://").is_err());
    assert!(Endpoint::parse("http://host:0").is_err());
    assert!(Endpoint::parse("http://user:pass@host:8080").is_err());
}

#[test]
fn config_defaults_to_disabled() {
    let config = LlmConfig::default();
    assert!(!config.enabled);
    assert_eq!(config.endpoint, "http://127.0.0.1:8080");
    assert_eq!(config.mode, Mode::Polish);
    assert_eq!(config.direction, Direction::Auto);
    assert_eq!(config.timeout_ms, DEFAULT_TIMEOUT_MS);
}

#[test]
fn config_parses_all_fields() {
    let text = r#"
enabled = true
endpoint = "http://127.0.0.1:18080/v1/chat/completions"
model = "Qwen3.5-9B-Q4_K_M.gguf"
mode = "translate"
direction = "en-zh"
timeout_ms = 2500
"#;
    let config = LlmConfig::parse(text).expect("valid config");
    assert!(config.enabled);
    assert_eq!(config.mode, Mode::Translate);
    assert_eq!(config.direction, Direction::EnZh);
    assert_eq!(config.timeout_ms, 2500);
}

#[test]
fn config_rejects_unknown_keys_and_invalid_values() {
    assert!(LlmConfig::parse("api_key = \"secret\"").is_err());
    assert!(LlmConfig::parse("enabled = true\nmodel = \"\"").is_err());
    assert!(LlmConfig::parse("timeout_ms = 20").is_err());
    assert!(LlmConfig::parse("mode = \"shout\"").is_err());
    assert!(LlmConfig::parse("endpoint = \"https://127.0.0.1\"").is_err());
}

#[test]
fn sample_config_parses() {
    let config = LlmConfig::parse(sample_toml()).expect("sample toml");
    assert!(config.enabled);
    assert_eq!(config.mode, Mode::Polish);
}

#[test]
fn polish_prompt_includes_hotwords() {
    let config = LlmConfig {
        mode: Mode::Polish,
        ..config("http://127.0.0.1:1".into())
    };
    let messages = build_messages(&config, "呃这个", &["NixOS".into(), "Rust".into()]);
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].role, "system");
    assert!(messages[0].content.contains("NixOS、Rust"));
    assert!(messages[0].content.contains("只输出整理后的文本"));
    assert_eq!(messages[1].content, "呃这个");
}

#[test]
fn translate_prompt_resolves_direction_from_text() {
    let config = LlmConfig {
        mode: Mode::Translate,
        direction: Direction::Auto,
        ..config("http://127.0.0.1:1".into())
    };
    let chinese = build_messages(&config, "你好，世界", &[]);
    assert!(chinese[0].content.contains("翻译成自然、简洁的英文"));
    let english = build_messages(&config, "hello world", &[]);
    assert!(english[0].content.contains("翻译成自然、简洁的中文"));
}

#[test]
fn sanitize_strips_thinking_quotes_fences_and_labels() {
    assert_eq!(
        sanitize_response("<thinking>思考</thinking>你好。", Mode::Polish),
        "你好。"
    );
    assert_eq!(
        sanitize_response("前言 <thinking>思考</thinking> 后文", Mode::Polish),
        "前言  后文"
    );
    assert_eq!(sanitize_response("<thinking>未闭合", Mode::Polish), "");
    assert_eq!(
        sanitize_response("```json\n你好。\n```", Mode::Polish),
        "你好。"
    );
    assert_eq!(sanitize_response("“你好。”", Mode::Polish), "你好。");
    assert_eq!(sanitize_response("整理后：你好。", Mode::Polish), "你好。");
    assert_eq!(
        sanitize_response("translation: hello", Mode::Translate),
        "hello"
    );
    assert_eq!(sanitize_response("keep me", Mode::Polish), "keep me");
}

#[test]
fn process_returns_cleaned_content() {
    let (endpoint, handle) = serve(chat_response("“整理后的文本。”"));
    let result = process(&config(endpoint), "呃整理后的文本", &[]).expect("processed");
    assert_eq!(result, "整理后的文本。");
    handle.join().expect("mock server");
}

#[test]
fn process_decodes_chunked_responses() {
    let body = serde_json::json!({
        "choices": [{"message": {"content": "分块文本"}}],
    })
    .to_string()
    .into_bytes();
    let (endpoint, handle) = serve(chunked_response(&body));
    let result = process(&config(endpoint), "分块文本", &[]).expect("processed");
    assert_eq!(result, "分块文本");
    handle.join().expect("mock server");
}

#[test]
fn process_reports_http_errors() {
    let (endpoint, handle) = serve(http_response("500 Internal Server Error", b"boom"));
    let failure = process(&config(endpoint), "文本", &[]).expect_err("http error");
    assert!(failure.to_string().contains("HTTP 500"));
    handle.join().expect("mock server");
}

#[test]
fn process_reports_malformed_json() {
    let (endpoint, handle) = serve(http_response("200 OK", b"not json"));
    let failure = process(&config(endpoint), "文本", &[]).expect_err("json error");
    assert!(failure.to_string().contains("JSON"));
    handle.join().expect("mock server");
}

#[test]
fn process_reports_empty_content() {
    let (endpoint, handle) = serve(chat_response(""));
    let failure = process(&config(endpoint), "文本", &[]).expect_err("empty content");
    assert!(failure.to_string().contains("空"));
    handle.join().expect("mock server");
}

#[test]
fn process_times_out_without_blocking_forever() {
    let (endpoint, handle) = serve_delayed(chat_response("迟到"), Duration::from_millis(400));
    let mut config = config(endpoint);
    config.timeout_ms = 80;
    let failure = process(&config, "文本", &[]).expect_err("timeout");
    assert!(failure.to_string().contains("超时"));
    handle.join().expect("mock server");
}

struct PanicTransport;

impl Transport for PanicTransport {
    fn request(
        &self,
        _endpoint: &Endpoint,
        _method: &str,
        _path: &str,
        _body: Option<&str>,
        _timeout: Duration,
    ) -> LlmResult<String> {
        panic!("transport must not be called when the mode is disabled or text is blank")
    }
}

#[test]
fn disabled_mode_never_calls_the_transport() {
    let disabled = LlmConfig {
        enabled: false,
        ..config("http://127.0.0.1:1".into())
    };
    assert_eq!(
        process_with(&disabled, "原文", &[], &PanicTransport).expect("disabled"),
        "原文"
    );
    let enabled = config("http://127.0.0.1:1".into());
    assert_eq!(
        process_with(&enabled, "  \n", &[], &PanicTransport).expect("blank"),
        "  \n"
    );
}

#[test]
fn check_returns_model_ids() {
    let (endpoint, handle) = serve(models_response(&["alpha", "beta"]));
    let models = check(&config(endpoint)).expect("models");
    assert_eq!(models, vec!["alpha".to_string(), "beta".to_string()]);
    handle.join().expect("mock server");
}

#[test]
fn check_reports_malformed_payloads() {
    let (endpoint, handle) = serve(http_response("200 OK", b"not json"));
    assert!(check(&config(endpoint)).is_err());
    handle.join().expect("mock server");
}
