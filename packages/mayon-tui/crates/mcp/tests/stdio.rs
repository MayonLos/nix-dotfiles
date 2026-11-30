//! End-to-end stdio test: drives the real `mayon-mcp` binary over pipes and
//! checks the newline-delimited framing, lifecycle and error responses.
//!
//! No tool is allowed to execute a real Mayon binary here: the only
//! `tools/call` frames use an unknown tool name, which is rejected before any
//! child process is spawned.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const READ_TIMEOUT: Duration = Duration::from_secs(10);

struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    responses: Receiver<Value>,
}

impl Session {
    fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_mayon-mcp"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("mayon-mcp starts");
        let stdin = child.stdin.take().expect("stdin pipe");
        let stdout = child.stdout.take().expect("stdout pipe");
        let mut stderr = child.stderr.take().expect("stderr pipe");
        // Drain stderr so the server can never block on a full log pipe; the
        // content itself is intentionally not asserted on.
        thread::spawn(move || {
            let mut sink = Vec::new();
            let _ = stderr.read_to_end(&mut sink);
        });
        let (sender, responses) = mpsc::channel();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str::<Value>(&line) {
                    Ok(value) => {
                        if sender.send(value).is_err() {
                            break;
                        }
                    }
                    Err(error) => panic!("stdout line is not JSON ({error}): {line}"),
                }
            }
        });
        Self {
            child,
            stdin: Some(stdin),
            responses,
        }
    }

    fn send(&mut self, frame: Value) {
        self.send_raw(&serde_json::to_string(&frame).expect("frame serializes"));
    }

    fn send_raw(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().expect("stdin still open");
        writeln!(stdin, "{line}").expect("write frame");
        stdin.flush().expect("flush frame");
    }

    /// Read exactly one response frame, failing the test instead of hanging if
    /// the server stops answering.
    fn read(&self) -> Value {
        self.responses
            .recv_timeout(READ_TIMEOUT)
            .expect("one response within the timeout")
    }

    /// Close stdin (the MCP shutdown signal) and wait for a clean exit.
    fn finish(mut self) -> ExitStatus {
        drop(self.stdin.take());
        let deadline = Instant::now() + READ_TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().expect("try_wait") {
                return status;
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                panic!("server did not exit after stdin EOF");
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn initialize_frame() -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "mayon-mcp-integration-test", "version": "0"},
        },
    })
}

#[test]
fn lifecycle_listing_and_errors_are_framed_correctly() {
    let mut session = Session::start();

    session.send(initialize_frame());
    let reply = session.read();
    assert_eq!(reply["jsonrpc"], "2.0");
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(reply["result"]["serverInfo"]["name"], "mayon-mcp");
    assert!(reply["result"]["capabilities"]["tools"].is_object());
    assert!(reply["result"]["instructions"].is_string());

    // A notification must not produce a response: the next frame read is the
    // tools/list answer with id 2.
    session.send_raw(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    session.send(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    let reply = session.read();
    assert_eq!(reply["id"], 2, "notification must not get a response frame");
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

    session.send(json!({"jsonrpc": "2.0", "id": "ping-id", "method": "ping"}));
    session.send(json!({"jsonrpc": "2.0", "id": 3, "method": "resources/list"}));
    session.send(json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {"name": "unknown_tool"},
    }));
    session.send_raw("{not json");

    let ping = session.read();
    assert_eq!(ping["id"], "ping-id", "string ids are echoed unchanged");
    assert_eq!(ping["result"], json!({}));

    let unknown_method = session.read();
    assert_eq!(unknown_method["id"], 3);
    assert_eq!(unknown_method["error"]["code"], -32601);

    let unknown_tool = session.read();
    assert_eq!(unknown_tool["id"], 4);
    assert_eq!(unknown_tool["error"]["code"], -32602);

    let malformed = session.read();
    assert!(malformed["id"].is_null());
    assert_eq!(malformed["error"]["code"], -32700);

    let status = session.finish();
    assert!(
        status.success(),
        "server exits cleanly on stdin EOF: {status}"
    );
}

#[test]
fn cli_flags_work_without_starting_the_server() {
    let version = Command::new(env!("CARGO_BIN_EXE_mayon-mcp"))
        .arg("--version")
        .output()
        .expect("--version runs");
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        format!("mayon-mcp {}", env!("CARGO_PKG_VERSION"))
    );

    let help = Command::new(env!("CARGO_BIN_EXE_mayon-mcp"))
        .arg("--help")
        .output()
        .expect("--help runs");
    assert!(help.status.success());
    let help_text = String::from_utf8_lossy(&help.stdout);
    assert!(help_text.contains("Usage: mayon-mcp"));
    assert!(help_text.contains("tools/call"));

    let invalid = Command::new(env!("CARGO_BIN_EXE_mayon-mcp"))
        .arg("--server")
        .output()
        .expect("invalid flags run");
    assert_eq!(invalid.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("unknown argument"));
    assert!(invalid.stdout.is_empty());
}
