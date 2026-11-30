//! Bounded child-process execution for tool calls.
//!
//! Every tool runs a Mayon binary directly with an `argv` array: no shell is
//! involved, stdin is `/dev/null`, and stdout/stderr are pipes, so even a
//! binary that unexpectedly tries to become interactive cannot attach to the
//! MCP transport or a terminal. Each call is bounded by [`call_timeout`]-style
//! caller deadlines; the child is killed and reaped on expiry.

use std::io::Read;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::tools::CommandSpec;

/// Hard per-call limit for a Mayon tool invocation.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(60);

/// How often the wait loop checks whether the child exited.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Captured result of a finished child process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecOutput {
    /// Process exit code; `None` when the child died from a signal.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Why a child process could not produce output.
#[derive(Debug)]
pub enum ExecError {
    Spawn {
        program: String,
        error: std::io::Error,
    },
    Timeout {
        program: String,
        limit: Duration,
    },
    Io(std::io::Error),
}

impl ExecError {
    pub fn program(&self) -> &str {
        match self {
            Self::Spawn { program, .. } | Self::Timeout { program, .. } => program,
            Self::Io(_) => "",
        }
    }
}

impl std::fmt::Display for ExecError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Spawn { program, error } => {
                write!(formatter, "could not start {program}: {error}")
            }
            Self::Timeout { program, limit } => {
                write!(
                    formatter,
                    "{program} did not finish within {} s",
                    limit.as_secs()
                )
            }
            Self::Io(error) => write!(formatter, "I/O error while running a tool: {error}"),
        }
    }
}

impl std::error::Error for ExecError {}

/// Runs tool commands. Tests substitute a mock so no real Mayon binary (and in
/// particular no TUI) is ever started by the test suite.
pub trait Executor {
    fn run(&self, command: &CommandSpec, timeout: Duration) -> Result<ExecOutput, ExecError>;
}

/// The production executor: one direct `std::process::Command` per call.
#[derive(Debug, Default, Clone, Copy)]
pub struct ProcessExecutor;

impl Executor for ProcessExecutor {
    fn run(&self, command: &CommandSpec, timeout: Duration) -> Result<ExecOutput, ExecError> {
        let mut child = Command::new(command.program)
            .args(&command.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| ExecError::Spawn {
                program: command.program.to_owned(),
                error,
            })?;
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ExecError::Io(std::io::Error::other("stdout pipe missing")));
        };
        let Some(stderr) = child.stderr.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ExecError::Io(std::io::Error::other("stderr pipe missing")));
        };
        // Drain both pipes on their own threads: a child that fills a pipe
        // buffer would otherwise block forever and only be killed at timeout.
        let stdout_reader = thread::spawn(move || read_all(stdout));
        let stderr_reader = thread::spawn(move || read_all(stderr));

        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(ExecError::Io(error));
                }
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(ExecError::Timeout {
                    program: command.program.to_owned(),
                    limit: timeout,
                });
            }
            thread::sleep(POLL_INTERVAL);
        };

        let stdout = join_reader(stdout_reader)?;
        let stderr = join_reader(stderr_reader)?;
        Ok(ExecOutput {
            code: status.code(),
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        })
    }
}

fn read_all(mut pipe: impl Read) -> std::io::Result<Vec<u8>> {
    let mut buffer = Vec::new();
    pipe.read_to_end(&mut buffer)?;
    Ok(buffer)
}

fn join_reader(handle: thread::JoinHandle<std::io::Result<Vec<u8>>>) -> Result<Vec<u8>, ExecError> {
    match handle.join() {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(error)) => Err(ExecError::Io(error)),
        Err(_) => Err(ExecError::Io(std::io::Error::other(
            "tool output reader thread panicked",
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(program: &'static str, args: &[&str]) -> CommandSpec {
        CommandSpec {
            program,
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        }
    }

    #[test]
    fn missing_program_is_a_spawn_error() {
        let error = ProcessExecutor
            .run(&spec("mayon-mcp-test-missing-binary", &[]), CALL_TIMEOUT)
            .expect_err("missing program must fail");
        match error {
            ExecError::Spawn { program, ref error } => {
                assert_eq!(program, "mayon-mcp-test-missing-binary");
                assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn stdout_is_captured_and_exit_code_preserved() {
        // `echo` is a coreutils binary (not the shell builtin): an argv-based
        // spawn, exactly like the real tools.
        let output = ProcessExecutor
            .run(&spec("echo", &["hello"]), CALL_TIMEOUT)
            .expect("echo must run");
        assert_eq!(output.code, Some(0));
        assert_eq!(output.stdout, "hello\n");
        assert!(output.stderr.is_empty());
    }

    #[test]
    fn slow_children_are_killed_at_the_deadline() {
        let started = Instant::now();
        let error = ProcessExecutor
            .run(&spec("sleep", &["5"]), Duration::from_millis(100))
            .expect_err("sleep must time out");
        match error {
            ExecError::Timeout { program, limit } => {
                assert_eq!(program, "sleep");
                assert_eq!(limit, Duration::from_millis(100));
            }
            other => panic!("unexpected error: {other:?}"),
        }
        assert!(started.elapsed() < Duration::from_secs(4));
    }
}
