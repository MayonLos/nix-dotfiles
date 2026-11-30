//! MCP server state machine: lifecycle negotiation, method dispatch and tool
//! execution.
//!
//! The server implements the initialization-handshake MCP revision
//! (`2025-11-25` and earlier, which share the feature set used here). It never
//! sends requests, so the transport is strictly request → response on stdout
//! and diagnostics on stderr.

use std::time::Instant;

use serde_json::{json, Value};

use crate::exec::{ExecError, ExecOutput, Executor, ProcessExecutor, CALL_TIMEOUT};
use crate::protocol::{error_response, parse_message, success_response, Message, RpcError};
use crate::tools::{self, Arguments, CommandSpec, Tool};
use crate::VERSION;

/// Name reported in `serverInfo`.
pub const SERVER_NAME: &str = "mayon-mcp";

/// Newest protocol revision implemented by this server.
pub const LATEST_PROTOCOL_VERSION: &str = "2025-11-25";

/// Earlier initialization-based revisions accepted as-is: the subset of MCP
/// used here (initialize, initialized, ping, tools/list, tools/call) did not
/// change for these revisions.
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] =
    &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Read-only Mayon host tools. Every tool runs an installed Mayon \
binary with --json and returns that JSON as text content; the server never writes configuration, \
never runs a shell and never starts an interactive TUI. Tool-level failures (missing binary, \
timeout, invalid or unexpected JSON) come back as isError results with a readable diagnostic.";

/// Longest excerpt included in a diagnostic; full output is never echoed on
/// failure because a broken CLI may print an entire terminal screen.
const DIAGNOSTIC_LIMIT: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Lifecycle {
    #[default]
    Uninitialized,
    Ready,
}

/// MCP server over an arbitrary [`Executor`].
pub struct Server<E: Executor = ProcessExecutor> {
    executor: E,
    lifecycle: Lifecycle,
    protocol_version: Option<String>,
}

impl Server<ProcessExecutor> {
    pub fn new() -> Self {
        Self::with_executor(ProcessExecutor)
    }
}

impl Default for Server<ProcessExecutor> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E: Executor> Server<E> {
    pub fn with_executor(executor: E) -> Self {
        Self {
            executor,
            lifecycle: Lifecycle::Uninitialized,
            protocol_version: None,
        }
    }

    /// Handle one line of the stdio transport. Returns the response frame, or
    /// `None` for notifications and ignored messages.
    pub fn handle_line(&mut self, line: &str) -> Option<Value> {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.trim().is_empty() {
            return None;
        }
        match parse_message(line) {
            Ok(Message::Request { id, method, params }) => {
                Some(self.handle_request(id, &method, params))
            }
            Ok(Message::Notification { method, params }) => {
                self.handle_notification(&method, params);
                None
            }
            Ok(Message::Response) => {
                self.log("ignoring an unexpected client response");
                None
            }
            Err(error) => {
                self.log(format_args!("rejecting a malformed message: {error}"));
                Some(error_response(&Value::Null, &error))
            }
        }
    }

    fn log(&self, message: impl std::fmt::Display) {
        // stderr only: stdout is reserved for JSON-RPC frames.
        eprintln!("{SERVER_NAME}: {message}");
    }

    fn handle_request(&mut self, id: Value, method: &str, params: Option<Value>) -> Value {
        match method {
            "initialize" => self.initialize(id, params),
            "ping" => success_response(&id, json!({})),
            "tools/list" => self.list_tools(id, params),
            "tools/call" => self.call_tool(id, params),
            other => {
                self.log(format_args!("unknown method {other}"));
                error_response(&id, &RpcError::method_not_found(other))
            }
        }
    }

    fn handle_notification(&mut self, method: &str, _params: Option<Value>) {
        match method {
            "notifications/initialized" => {
                self.log(format_args!(
                    "client ready ({})",
                    self.protocol_version.as_deref().unwrap_or("uninitialized")
                ));
            }
            "notifications/cancelled" => self.log("client cancelled a request"),
            other => self.log(format_args!("ignoring unknown notification {other}")),
        }
    }

    fn initialize(&mut self, id: Value, params: Option<Value>) -> Value {
        let Some(Value::Object(params)) = params else {
            return error_response(
                &id,
                &RpcError::invalid_params("initialize 需要对象形式的 params"),
            );
        };
        let Some(Value::String(requested)) = params.get("protocolVersion") else {
            return error_response(
                &id,
                &RpcError::invalid_params("initialize 需要字符串 params.protocolVersion"),
            );
        };
        let negotiated = if SUPPORTED_PROTOCOL_VERSIONS.contains(&requested.as_str()) {
            requested.clone()
        } else {
            // The spec requires answering with a version the server does
            // support; the client disconnects when it cannot use it.
            LATEST_PROTOCOL_VERSION.to_owned()
        };
        let client = params
            .get("clientInfo")
            .and_then(|info| info.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("unknown client");
        self.log(format_args!(
            "initialize from {client}: requested {requested}, negotiated {negotiated}"
        ));
        self.protocol_version = Some(negotiated.clone());
        self.lifecycle = Lifecycle::Ready;
        success_response(
            &id,
            json!({
                "protocolVersion": negotiated,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {
                    "name": SERVER_NAME,
                    "title": "Mayon host tools",
                    "version": VERSION,
                },
                "instructions": INSTRUCTIONS,
            }),
        )
    }

    fn require_ready(&self) -> Result<(), RpcError> {
        match self.lifecycle {
            Lifecycle::Ready => Ok(()),
            Lifecycle::Uninitialized => Err(RpcError::invalid_request(
                "服务尚未初始化：请先发送 initialize",
            )),
        }
    }

    fn list_tools(&mut self, id: Value, params: Option<Value>) -> Value {
        if let Err(error) = self.require_ready() {
            return error_response(&id, &error);
        }
        if let Err(error) = object_params(params.as_ref(), "tools/list") {
            return error_response(&id, &error);
        }
        success_response(&id, tools::list_response())
    }

    fn call_tool(&mut self, id: Value, params: Option<Value>) -> Value {
        if let Err(error) = self.require_ready() {
            return error_response(&id, &error);
        }
        let Some(Value::Object(params)) = params else {
            return error_response(
                &id,
                &RpcError::invalid_params("tools/call 需要对象形式的 params"),
            );
        };
        let Some(Value::String(name)) = params.get("name") else {
            return error_response(
                &id,
                &RpcError::invalid_params("tools/call 需要字符串 params.name"),
            );
        };
        let Some(tool) = tools::find(name) else {
            return error_response(&id, &RpcError::invalid_params(format!("未知工具：{name}")));
        };
        let arguments = match params.get("arguments") {
            None | Some(Value::Null) => None,
            Some(value @ Value::Object(_)) => Some(value.clone()),
            Some(_) => {
                return error_response(
                    &id,
                    &RpcError::invalid_params("tools/call 的 params.arguments 必须是 JSON 对象"),
                )
            }
        };
        let result = match tools::validate(tool, arguments.as_ref()) {
            Ok(arguments) => self.execute(tool, &arguments),
            Err(message) => tool_error(format!("参数无效：{message}")),
        };
        let failed = result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.log(format_args!(
            "tools/call {} -> {}",
            tool.name,
            if failed { "isError" } else { "ok" }
        ));
        success_response(&id, result)
    }

    fn execute(&self, tool: &Tool, arguments: &Arguments) -> Value {
        let command = (tool.command)(arguments);
        self.log(format_args!("running {}", command.render()));
        let started = Instant::now();
        let result = match self.executor.run(&command, CALL_TIMEOUT) {
            Ok(output) => self.classify(tool, &command, &output),
            Err(error) => tool_error(self.execution_error_text(&command, &error)),
        };
        self.log(format_args!(
            "{} finished in {} ms",
            command.render(),
            started.elapsed().as_millis()
        ));
        result
    }

    /// Turn a finished child process into an MCP tool result.
    ///
    /// A non-zero exit code is only a failure when it is not a documented
    /// report status. A zero exit with unparsable output is always a failure:
    /// the tool contract is JSON, so plain text (for example an accidental TUI
    /// screen) must never reach the model as if it were data.
    fn classify(&self, tool: &Tool, command: &CommandSpec, output: &ExecOutput) -> Value {
        let reported = matches!(output.code, Some(code) if tool.ok_exit_codes.contains(&code));
        if !reported {
            return tool_error(self.failure_text(tool, command, output));
        }
        let text = output.stdout.trim();
        if text.is_empty() {
            return tool_error(format!(
                "`{}` 退出码为 {} 但没有 stdout，无法获得 --json 结果。{}",
                command.render(),
                output.code.unwrap_or_default(),
                latest_cli_hint(tool),
            ));
        }
        let payload: Value = match serde_json::from_str(text) {
            Ok(payload) => payload,
            Err(error) => {
                return tool_error(format!(
                    "`{}` 的 stdout 不是合法 JSON：{error}。{}原始输出（截断）：\n{}",
                    command.render(),
                    latest_cli_hint(tool),
                    excerpt(text),
                ))
            }
        };
        if !tools::output_matches(tool, &payload) {
            return tool_error(format!(
                "`{}` 返回的 JSON 顶层是{}，但 crate README 契约要求{}。",
                command.render(),
                json_kind(&payload),
                tool.output.label(),
            ));
        }
        tool_ok(text.to_owned())
    }

    fn failure_text(&self, tool: &Tool, command: &CommandSpec, output: &ExecOutput) -> String {
        let status = match output.code {
            Some(code) => format!("退出码 {code}"),
            None => "被信号终止".to_owned(),
        };
        let mut text = format!("`{}` 运行失败（{status}）。", command.render());
        let stderr = output.stderr.trim();
        if !stderr.is_empty() {
            text.push_str(&format!("\nstderr：\n{}", excerpt(stderr)));
        }
        let stdout = output.stdout.trim();
        if !stdout.is_empty() {
            text.push_str(&format!("\nstdout：\n{}", excerpt(stdout)));
        }
        text.push_str(&latest_cli_hint(tool));
        text
    }

    fn execution_error_text(&self, command: &CommandSpec, error: &ExecError) -> String {
        match error {
            ExecError::Spawn { error, .. } => format!(
                "无法启动 `{}`：{error}。请确认 Mayon 工具箱已安装，且 mayon-doctor / \
                 mayon-git / mayon-tools 在 PATH 中。",
                command.render(),
            ),
            ExecError::Timeout { limit, .. } => format!(
                "`{}` 在 {} 秒内未结束，已终止。",
                command.render(),
                limit.as_secs(),
            ),
            ExecError::Io(error) => {
                format!("运行 `{}` 时发生 I/O 错误：{error}", command.render())
            }
        }
    }
}

fn object_params(params: Option<&Value>, method: &str) -> Result<(), RpcError> {
    match params {
        None | Some(Value::Null) | Some(Value::Object(_)) => Ok(()),
        Some(_) => Err(RpcError::invalid_params(format!(
            "{method} 的 params 必须是 JSON 对象"
        ))),
    }
}

/// Diagnostic suffix for CLIs whose `--json` surface is supplied by a
/// companion change; statement stays accurate after that change lands.
fn latest_cli_hint(tool: &Tool) -> String {
    if matches!(tool.name, "mayon_ports" | "mayon_docker") {
        "\n提示：若输出提示未知参数或终端初始化失败，说明当前安装的 mayon-tools 尚未实现该子命令的 \
         --json（需要伴生 CLI 支持，契约见 crates/mcp/README.md）。"
            .to_owned()
    } else {
        String::new()
    }
}

fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Object(_) => "JSON 对象",
        Value::Array(_) => "JSON 数组",
        _ => "其他 JSON 值",
    }
}

fn excerpt(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= DIAGNOSTIC_LIMIT {
        return text.to_owned();
    }
    let mut shortened: String = text.chars().take(DIAGNOSTIC_LIMIT).collect();
    shortened.push_str("\n…（已截断）");
    shortened
}

fn tool_ok(text: String) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": false})
}

fn tool_error(text: String) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": true})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use crate::exec::{ExecError, ExecOutput};

    const DOCTOR_JSON: &str = r#"{"version":"0.1.0","generated_at":"2026-11-30T00:00:00Z","checks":[{"name":"disk","status":"ok","detail":"30% used"}],"summary":"1 ok","exit_code":0}"#;
    const GIT_JSON: &str = r#"{"repos":[],"summary":{"repos":0,"dirty":0}}"#;
    const PORTS_JSON: &str = r#"[{"protocol":"TCP","address":"127.0.0.1","port":8080,"pid":123,"process":"nginx","command":"nginx: master","user":"root","age":"2h","cwd":"/","docker":""}]"#;
    const KEYS_JSON: &str = r#"[{"mode":"normal","kind":"key","raw":"spawn,return","chord":"Super+Return","group":"系统","description":"打开终端","conflict":false}]"#;
    const DOCKER_JSON: &str = r#"{"docker":{"available":true,"error":null,"containers":[],"images":[],"volumes":[],"build_cache":[],"space":{"layers_size":0,"reclaimable":0}},"vm":{"connections":[],"rows":[],"space":{"actual":0,"virtual":0}}}"#;

    #[derive(Debug, Clone)]
    enum MockResponse {
        Report {
            code: Option<i32>,
            stdout: &'static str,
            stderr: &'static str,
        },
        Timeout,
        SpawnFailure,
    }

    #[derive(Debug, Clone)]
    struct MockExecutor {
        calls: Arc<Mutex<Vec<CommandSpec>>>,
        response: MockResponse,
    }

    impl MockExecutor {
        fn new(response: MockResponse) -> Self {
            Self {
                calls: Arc::new(Mutex::new(Vec::new())),
                response,
            }
        }

        fn calls(&self) -> Vec<CommandSpec> {
            self.calls.lock().expect("mock mutex").clone()
        }
    }

    impl Executor for MockExecutor {
        fn run(&self, command: &CommandSpec, timeout: Duration) -> Result<ExecOutput, ExecError> {
            self.calls.lock().expect("mock mutex").push(command.clone());
            match &self.response {
                MockResponse::Report {
                    code,
                    stdout,
                    stderr,
                } => Ok(ExecOutput {
                    code: *code,
                    stdout: (*stdout).to_owned(),
                    stderr: (*stderr).to_owned(),
                }),
                MockResponse::Timeout => Err(ExecError::Timeout {
                    program: command.program.to_owned(),
                    limit: timeout,
                }),
                MockResponse::SpawnFailure => Err(ExecError::Spawn {
                    program: command.program.to_owned(),
                    error: std::io::Error::new(std::io::ErrorKind::NotFound, "not found"),
                }),
            }
        }
    }

    fn request(id: Value, method: &str, params: Option<Value>) -> String {
        let mut frame = json!({"jsonrpc": "2.0", "id": id, "method": method});
        if let Some(params) = params {
            frame["params"] = params;
        }
        frame.to_string()
    }

    fn initialize_frame(version: &str) -> String {
        request(
            json!(1),
            "initialize",
            Some(json!({
                "protocolVersion": version,
                "capabilities": {},
                "clientInfo": {"name": "test-client", "version": "0"},
            })),
        )
    }

    fn ready(response: MockResponse) -> (Server<MockExecutor>, MockExecutor) {
        let executor = MockExecutor::new(response);
        let mut server = Server::with_executor(executor.clone());
        let reply = server
            .handle_line(&initialize_frame(LATEST_PROTOCOL_VERSION))
            .expect("initialize must answer");
        assert_eq!(reply["result"]["protocolVersion"], LATEST_PROTOCOL_VERSION);
        (server, executor)
    }

    fn handle(server: &mut Server<MockExecutor>, frame: &str) -> Value {
        server
            .handle_line(frame)
            .unwrap_or_else(|| panic!("expected a response for {frame}"))
    }

    fn call(server: &mut Server<MockExecutor>, name: &str, arguments: Value) -> Value {
        let reply = handle(
            server,
            &request(
                json!(7),
                "tools/call",
                Some(json!({"name": name, "arguments": arguments})),
            ),
        );
        assert_eq!(reply["jsonrpc"], "2.0");
        assert_eq!(reply["id"], 7);
        reply["result"].clone()
    }

    fn text(result: &Value) -> &str {
        result["content"][0]["text"]
            .as_str()
            .expect("text content item")
    }

    fn is_error(result: &Value) -> bool {
        result["isError"].as_bool().expect("isError flag")
    }

    fn command(program: &'static str, args: &[&str]) -> CommandSpec {
        CommandSpec {
            program,
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        }
    }

    #[test]
    fn initialize_negotiates_version_and_tools_capability() {
        let mut server = Server::with_executor(MockExecutor::new(MockResponse::Report {
            code: Some(0),
            stdout: "",
            stderr: "",
        }));
        let reply = handle(&mut server, &initialize_frame("2025-06-18"));
        assert_eq!(reply["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(
            reply["result"]["capabilities"]["tools"]["listChanged"],
            false
        );
        assert_eq!(reply["result"]["serverInfo"]["name"], SERVER_NAME);
        assert_eq!(reply["result"]["serverInfo"]["version"], VERSION);
        assert!(reply["result"]["instructions"].is_string());
    }

    #[test]
    fn unknown_protocol_version_falls_back_to_latest_supported() {
        let mut server = Server::with_executor(MockExecutor::new(MockResponse::Report {
            code: Some(0),
            stdout: "",
            stderr: "",
        }));
        let reply = handle(&mut server, &initialize_frame("1999-01-01"));
        assert_eq!(reply["result"]["protocolVersion"], LATEST_PROTOCOL_VERSION);
    }

    #[test]
    fn initialize_requires_a_protocol_version() {
        for params in [json!({}), json!({"protocolVersion": 1}), json!([])] {
            let mut server = Server::with_executor(MockExecutor::new(MockResponse::Report {
                code: Some(0),
                stdout: "",
                stderr: "",
            }));
            let reply = handle(
                &mut server,
                &request(json!("init"), "initialize", Some(params)),
            );
            assert_eq!(reply["id"], "init");
            assert_eq!(reply["error"]["code"], crate::protocol::INVALID_PARAMS);
        }
    }

    #[test]
    fn notifications_never_get_a_response() {
        let (mut server, _) = ready(MockResponse::Report {
            code: Some(0),
            stdout: DOCTOR_JSON,
            stderr: "",
        });
        for frame in [
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/unknown"}"#,
        ] {
            assert!(server.handle_line(frame).is_none(), "frame: {frame}");
        }
    }

    #[test]
    fn ping_answers_before_initialization() {
        let mut server = Server::with_executor(MockExecutor::new(MockResponse::Report {
            code: Some(0),
            stdout: "",
            stderr: "",
        }));
        let reply = handle(&mut server, &request(json!("abc"), "ping", None));
        assert_eq!(reply["id"], "abc");
        assert_eq!(reply["result"], json!({}));
    }

    #[test]
    fn tools_require_initialization() {
        let mut server = Server::with_executor(MockExecutor::new(MockResponse::Report {
            code: Some(0),
            stdout: "",
            stderr: "",
        }));
        for frame in [
            request(json!(2), "tools/list", None),
            request(
                json!(3),
                "tools/call",
                Some(json!({"name": "mayon_doctor"})),
            ),
        ] {
            let reply = handle(&mut server, &frame);
            assert_eq!(reply["error"]["code"], crate::protocol::INVALID_REQUEST);
        }
    }

    #[test]
    fn tools_list_exposes_the_read_only_registry() {
        let (mut server, executor) = ready(MockResponse::Report {
            code: Some(0),
            stdout: DOCTOR_JSON,
            stderr: "",
        });
        let reply = handle(&mut server, &request(json!(2), "tools/list", None));
        let tools = reply["result"]["tools"].as_array().expect("tools array");
        let names: Vec<&str> = tools
            .iter()
            .map(|tool| tool["name"].as_str().expect("tool name"))
            .collect();
        assert_eq!(
            names,
            [
                "mayon_doctor",
                "mayon_git",
                "mayon_ports",
                "mayon_keys",
                "mayon_docker"
            ]
        );
        for tool in tools {
            assert_eq!(tool["inputSchema"]["type"], "object");
            assert_eq!(tool["annotations"]["readOnlyHint"], true);
        }
        assert!(executor.calls().is_empty(), "listing must not run a tool");
    }

    #[test]
    fn unknown_method_is_method_not_found() {
        let (mut server, _) = ready(MockResponse::Report {
            code: Some(0),
            stdout: DOCTOR_JSON,
            stderr: "",
        });
        let reply = handle(&mut server, &request(json!(4), "resources/list", None));
        assert_eq!(reply["error"]["code"], crate::protocol::METHOD_NOT_FOUND);
        assert!(reply["error"]["message"]
            .as_str()
            .expect("message")
            .contains("resources/list"));
    }

    #[test]
    fn unknown_tool_is_an_invalid_params_error() {
        let (mut server, executor) = ready(MockResponse::Report {
            code: Some(0),
            stdout: DOCTOR_JSON,
            stderr: "",
        });
        let reply = handle(
            &mut server,
            &request(
                json!(5),
                "tools/call",
                Some(json!({"name": "mayon_secrets"})),
            ),
        );
        assert_eq!(reply["error"]["code"], crate::protocol::INVALID_PARAMS);
        assert!(executor.calls().is_empty());
    }

    #[test]
    fn malformed_tools_call_params_are_protocol_errors() {
        let (mut server, executor) = ready(MockResponse::Report {
            code: Some(0),
            stdout: DOCTOR_JSON,
            stderr: "",
        });
        for params in [
            json!([]),
            json!({"arguments": {}}),
            json!({"name": 1}),
            json!({"name": "mayon_doctor", "arguments": "now"}),
        ] {
            let reply = handle(
                &mut server,
                &request(json!(6), "tools/call", Some(params.clone())),
            );
            assert_eq!(
                reply["error"]["code"],
                crate::protocol::INVALID_PARAMS,
                "params: {params}"
            );
        }
        assert!(executor.calls().is_empty());
    }

    #[test]
    fn doctor_report_is_returned_as_text() {
        let (mut server, executor) = ready(MockResponse::Report {
            code: Some(0),
            stdout: DOCTOR_JSON,
            stderr: "",
        });
        let result = call(&mut server, "mayon_doctor", json!({}));
        assert!(!is_error(&result));
        assert_eq!(text(&result), DOCTOR_JSON);
        assert_eq!(executor.calls(), [command("mayon-doctor", &["--json"])]);
    }

    #[test]
    fn doctor_warn_and_fail_exit_codes_are_valid_reports() {
        for code in [1, 2] {
            let (mut server, _) = ready(MockResponse::Report {
                code: Some(code),
                stdout: DOCTOR_JSON,
                stderr: "",
            });
            let result = call(&mut server, "mayon_doctor", json!({}));
            assert!(!is_error(&result), "exit code {code} is a report status");
            assert_eq!(text(&result), DOCTOR_JSON);
        }
    }

    #[test]
    fn git_arguments_are_forwarded_as_separate_argv_entries() {
        let (mut server, executor) = ready(MockResponse::Report {
            code: Some(0),
            stdout: GIT_JSON,
            stderr: "",
        });
        let result = call(
            &mut server,
            "mayon_git",
            json!({"root": "/srv/repos", "depth": 2}),
        );
        assert!(!is_error(&result));
        assert_eq!(text(&result), GIT_JSON);
        assert_eq!(
            executor.calls(),
            [command(
                "mayon-git",
                &["--json", "--root", "/srv/repos", "--depth", "2"]
            )]
        );
    }

    #[test]
    fn every_tool_returns_its_json_contract_fixture() {
        let fixtures = [
            ("mayon_ports", PORTS_JSON, "mayon-tools"),
            ("mayon_keys", KEYS_JSON, "mayon-tools"),
            ("mayon_docker", DOCKER_JSON, "mayon-tools"),
        ];
        for (name, fixture, program) in fixtures {
            let (mut server, executor) = ready(MockResponse::Report {
                code: Some(0),
                stdout: fixture,
                stderr: "",
            });
            let result = call(&mut server, name, json!({}));
            assert!(!is_error(&result), "{name} fixture must be accepted");
            assert_eq!(text(&result), fixture);
            assert_eq!(executor.calls()[0].program, program);
            assert!(executor.calls()[0].args.contains(&"--json".to_owned()));
        }
    }

    #[test]
    fn nonzero_exit_is_a_readable_chinese_error() {
        let (mut server, _) = ready(MockResponse::Report {
            code: Some(1),
            stdout: "",
            stderr: "unknown argument: --json",
        });
        let result = call(&mut server, "mayon_ports", json!({}));
        assert!(is_error(&result));
        let message = text(&result);
        assert!(message.contains("退出码 1"), "{message}");
        assert!(message.contains("unknown argument: --json"), "{message}");
        assert!(message.contains("伴生 CLI"), "{message}");
    }

    #[test]
    fn invalid_json_output_is_an_error_not_data() {
        let (mut server, _) = ready(MockResponse::Report {
            code: Some(0),
            stdout: "Error: failed to enable raw mode",
            stderr: "",
        });
        let result = call(&mut server, "mayon_ports", json!({}));
        assert!(is_error(&result));
        let message = text(&result);
        assert!(message.contains("不是合法 JSON"), "{message}");
        assert!(message.contains("伴生 CLI"), "{message}");
    }

    #[test]
    fn wrong_top_level_json_kind_is_an_error() {
        let (mut server, _) = ready(MockResponse::Report {
            code: Some(0),
            stdout: r#"{"listeners":[]}"#,
            stderr: "",
        });
        let result = call(&mut server, "mayon_ports", json!({}));
        assert!(is_error(&result));
        let message = text(&result);
        assert!(message.contains("JSON 数组"), "{message}");
        assert!(message.contains("JSON 对象"), "{message}");
    }

    #[test]
    fn empty_stdout_is_an_error() {
        let (mut server, _) = ready(MockResponse::Report {
            code: Some(0),
            stdout: "  \n",
            stderr: "",
        });
        let result = call(&mut server, "mayon_doctor", json!({}));
        assert!(is_error(&result));
        assert!(text(&result).contains("没有 stdout"));
    }

    #[test]
    fn timeout_is_a_readable_chinese_error() {
        let (mut server, _) = ready(MockResponse::Timeout);
        let result = call(&mut server, "mayon_doctor", json!({}));
        assert!(is_error(&result));
        let message = text(&result);
        assert!(message.contains("60 秒内未结束"), "{message}");
        assert!(message.contains("已终止"), "{message}");
    }

    #[test]
    fn spawn_failure_mentions_the_missing_toolbox() {
        let (mut server, _) = ready(MockResponse::SpawnFailure);
        let result = call(&mut server, "mayon_git", json!({}));
        assert!(is_error(&result));
        let message = text(&result);
        assert!(message.contains("无法启动"), "{message}");
        assert!(message.contains("PATH"), "{message}");
    }

    #[test]
    fn invalid_arguments_are_tool_errors_before_any_command_runs() {
        let (mut server, executor) = ready(MockResponse::Report {
            code: Some(0),
            stdout: DOCTOR_JSON,
            stderr: "",
        });
        let result = call(&mut server, "mayon_doctor", json!({"watch": true}));
        assert!(is_error(&result));
        assert!(text(&result).contains("watch"), "{}", text(&result));

        let result = call(&mut server, "mayon_git", json!({"depth": 99}));
        assert!(is_error(&result));
        assert!(text(&result).contains("depth"), "{}", text(&result));

        let result = call(&mut server, "mayon_git", json!({"root": "-rf"}));
        assert!(is_error(&result));

        assert!(
            executor.calls().is_empty(),
            "validation failures must not run a command"
        );
    }

    #[test]
    fn null_arguments_are_treated_as_absent() {
        let (mut server, executor) = ready(MockResponse::Report {
            code: Some(0),
            stdout: DOCTOR_JSON,
            stderr: "",
        });
        let result = call(&mut server, "mayon_doctor", Value::Null);
        assert!(!is_error(&result));
        assert_eq!(executor.calls(), [command("mayon-doctor", &["--json"])]);
    }

    #[test]
    fn malformed_lines_are_rejected_without_a_crash() {
        let mut server = Server::with_executor(MockExecutor::new(MockResponse::Report {
            code: Some(0),
            stdout: "",
            stderr: "",
        }));
        let reply = handle(&mut server, "{not json");
        assert!(reply["id"].is_null());
        assert_eq!(reply["error"]["code"], crate::protocol::PARSE_ERROR);

        let reply = handle(&mut server, "[1,2,3]");
        assert_eq!(reply["error"]["code"], crate::protocol::INVALID_REQUEST);

        let reply = handle(&mut server, r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#);
        assert_eq!(reply["error"]["code"], crate::protocol::INVALID_REQUEST);

        assert!(server
            .handle_line(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#)
            .is_none());
        assert!(server.handle_line("   \r\n").is_none());
    }
}
