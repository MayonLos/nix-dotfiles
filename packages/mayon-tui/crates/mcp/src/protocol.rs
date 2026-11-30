//! JSON-RPC 2.0 messages on the MCP stdio transport.
//!
//! MCP frames messages as one UTF-8 JSON object per line and forbids anything
//! but MCP messages on the server's stdout. A decoded line is a request (the
//! server must answer), a notification (the server must never answer) or a
//! response (unexpected here because this server never sends requests).

use std::fmt;

use serde_json::{json, Value};

/// The only JSON-RPC version MCP uses.
pub const JSONRPC_VERSION: &str = "2.0";

/// Standard JSON-RPC 2.0 error codes used by this server.
pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;

/// A JSON-RPC error object. `data` is reserved by the spec but unused here:
/// every failure this server reports carries an actionable message instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn invalid_request(message: impl Into<String>) -> Self {
        Self::new(INVALID_REQUEST, message)
    }

    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(INVALID_PARAMS, message)
    }

    pub fn method_not_found(method: &str) -> Self {
        Self::new(METHOD_NOT_FOUND, format!("Method not found: {method}"))
    }
}

impl fmt::Display for RpcError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} (code {})", self.message, self.code)
    }
}

impl std::error::Error for RpcError {}

/// One decoded input line.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Request {
        id: Value,
        method: String,
        params: Option<Value>,
    },
    Notification {
        method: String,
        params: Option<Value>,
    },
    /// A JSON-RPC response sent by the client. This server never issues
    /// requests, so such a message can only be ignored.
    Response,
}

/// Decode one line of the stdio transport.
///
/// The returned [`RpcError`] already carries the JSON-RPC error code the
/// caller must send back with a `null` id.
pub fn parse_message(line: &str) -> Result<Message, RpcError> {
    let value: Value = serde_json::from_str(line)
        .map_err(|error| RpcError::new(PARSE_ERROR, format!("Parse error: {error}")))?;
    let Some(object) = value.as_object() else {
        return Err(RpcError::invalid_request(
            "Invalid Request: expected a single JSON object",
        ));
    };
    match object.get("jsonrpc") {
        Some(Value::String(version)) if version == JSONRPC_VERSION => {}
        Some(_) => {
            return Err(RpcError::invalid_request(
                r#"Invalid Request: "jsonrpc" must be "2.0""#,
            ))
        }
        None => {
            return Err(RpcError::invalid_request(
                r#"Invalid Request: missing "jsonrpc": "2.0""#,
            ))
        }
    }
    let method = match object.get("method") {
        Some(Value::String(method)) => method.clone(),
        Some(_) => {
            return Err(RpcError::invalid_request(
                "Invalid Request: method must be a string",
            ))
        }
        None => {
            if object.contains_key("result") || object.contains_key("error") {
                if !object.contains_key("id") {
                    return Err(RpcError::invalid_request(
                        "Invalid Request: response without id",
                    ));
                }
                return Ok(Message::Response);
            }
            return Err(RpcError::invalid_request(
                "Invalid Request: message has no method",
            ));
        }
    };
    let params = match object.get("params") {
        None | Some(Value::Null) => None,
        Some(value @ (Value::Object(_) | Value::Array(_))) => Some(value.clone()),
        Some(_) => {
            return Err(RpcError::invalid_request(
                "Invalid Request: params must be an object or array",
            ))
        }
    };
    match object.get("id") {
        None => Ok(Message::Notification { method, params }),
        Some(id @ (Value::String(_) | Value::Number(_) | Value::Null)) => Ok(Message::Request {
            id: id.clone(),
            method,
            params,
        }),
        Some(_) => Err(RpcError::invalid_request(
            "Invalid Request: id must be a string, number or null",
        )),
    }
}

/// Success response frame. The id is echoed byte for byte.
pub fn success_response(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": JSONRPC_VERSION, "id": id, "result": result})
}

/// Error response frame.
pub fn error_response(id: &Value, error: &RpcError) -> Value {
    json!({
        "jsonrpc": JSONRPC_VERSION,
        "id": id,
        "error": {"code": error.code, "message": error.message},
    })
}

/// Encode one response as a single line without embedded newlines.
pub fn encode(message: &Value) -> Result<String, serde_json::Error> {
    serde_json::to_string(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Message, RpcError> {
        parse_message(line)
    }

    #[test]
    fn parses_request_with_numeric_id() {
        assert_eq!(
            parse(r#"{"jsonrpc":"2.0","id":7,"method":"tools/list"}"#),
            Ok(Message::Request {
                id: json!(7),
                method: "tools/list".to_owned(),
                params: None,
            })
        );
    }

    #[test]
    fn parses_request_with_string_id_and_object_params() {
        assert_eq!(
            parse(
                r#"{"jsonrpc":"2.0","id":"abc","method":"tools/call","params":{"name":"mayon_ports"}}"#
            ),
            Ok(Message::Request {
                id: json!("abc"),
                method: "tools/call".to_owned(),
                params: Some(json!({"name": "mayon_ports"})),
            })
        );
    }

    #[test]
    fn notification_has_no_id() {
        assert_eq!(
            parse(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            Ok(Message::Notification {
                method: "notifications/initialized".to_owned(),
                params: None,
            })
        );
    }

    #[test]
    fn client_response_is_detected() {
        assert_eq!(
            parse(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#),
            Ok(Message::Response)
        );
        assert_eq!(
            parse(r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32600,"message":"x"}}"#),
            Ok(Message::Response)
        );
    }

    #[test]
    fn malformed_json_is_a_parse_error() {
        let error = parse("{not json").expect_err("invalid JSON must fail");
        assert_eq!(error.code, PARSE_ERROR);
    }

    #[test]
    fn rejects_non_object_messages() {
        for line in ["[]", "\"request\"", "42"] {
            let error = parse(line).expect_err("non-object must fail");
            assert_eq!(error.code, INVALID_REQUEST);
        }
    }

    #[test]
    fn rejects_wrong_or_missing_jsonrpc_version() {
        for line in [
            r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#,
            r#"{"id":1,"method":"ping"}"#,
        ] {
            let error = parse(line).expect_err("bad version must fail");
            assert_eq!(error.code, INVALID_REQUEST);
        }
    }

    #[test]
    fn rejects_unusable_method_id_and_params() {
        let cases = [
            r#"{"jsonrpc":"2.0","id":1,"method":42}"#,
            r#"{"jsonrpc":"2.0","id":{},"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":"ping","params":"nope"}"#,
            r#"{"jsonrpc":"2.0","id":1}"#,
        ];
        for line in cases {
            let error = parse(line).expect_err("invalid request must fail");
            assert_eq!(error.code, INVALID_REQUEST, "line: {line}");
        }
    }

    #[test]
    fn null_params_are_treated_as_absent() {
        assert_eq!(
            parse(r#"{"jsonrpc":"2.0","id":1,"method":"ping","params":null}"#),
            Ok(Message::Request {
                id: json!(1),
                method: "ping".to_owned(),
                params: None,
            })
        );
    }

    #[test]
    fn response_frames_carry_the_exact_id() {
        let frame = success_response(&json!("abc"), json!({}));
        assert_eq!(frame["jsonrpc"], "2.0");
        assert_eq!(frame["id"], "abc");
        assert_eq!(frame["result"], json!({}));

        let frame = error_response(&Value::Null, &RpcError::invalid_request("bad"));
        assert!(frame["id"].is_null());
        assert_eq!(frame["error"]["code"], INVALID_REQUEST);
        assert_eq!(frame["error"]["message"], "bad");
    }

    #[test]
    fn encoding_never_embeds_a_newline() {
        let frame = success_response(&json!(1), json!({"text": "line one\nline two"}));
        let encoded = encode(&frame).expect("frame is serializable");
        assert!(!encoded.contains('\n'));
        assert_eq!(parse_message(&encoded), Ok(Message::Response));
    }
}
