//! Bounded, read-only subprocess execution and the seam the tests replace.
//!
//! `mayon-net` runs only two external commands and only when needed:
//! `mayon-tools ports --json` for the listener summary and an explicit
//! `ping -c 1 <gateway>` for latency. Both must be bounded — a diagnostic tool
//! must never hang because a command wedged — so the system runner spawns the
//! child, drains both pipes on threads and kills it after the timeout.
//!
//! [`Runner`] is a trait so unit tests exercise the parser and the TUI state
//! machine with fixture output instead of a real network or a real
//! `mayon-tools`; the production binary always uses [`SystemRunner`].

use std::{
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Result of one finished command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOutput {
    /// `None` when the child was terminated by a signal.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    #[cfg(test)]
    pub fn success(stdout: impl Into<String>) -> Self {
        Self {
            code: Some(0),
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }
}

/// Runs one bounded, read-only child process.
pub trait Runner: Send + Sync {
    /// Run `program` with `args`, killing it after `timeout`.
    ///
    /// Errors are user-facing Chinese strings: a missing command names the
    /// program instead of leaking an OS error, so the TUI can show it verbatim.
    fn run(&self, program: &str, args: &[&str], timeout: Duration)
        -> Result<CommandOutput, String>;
}

/// The real runner: inherits nothing from the environment that could redirect a
/// command, closes stdin and bounds the wall clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutput, String> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| command_error(program, &error))?;
        let stdout = drain(child.stdout.take());
        let stderr = drain(child.stderr.take());
        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = stdout.join();
                        let _ = stderr.join();
                        return Err(format!(
                            "{program} 超时（上限 {} 毫秒）",
                            timeout.as_millis()
                        ));
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => return Err(format!("等待 {program} 结束时失败：{error}")),
            }
        };
        Ok(CommandOutput {
            code: status.code(),
            stdout: stdout.join().unwrap_or_default(),
            stderr: stderr.join().unwrap_or_default(),
        })
    }
}

/// Read a child pipe to the end on its own thread so a chatty command can never
/// block on a full pipe while we wait for its exit status.
fn drain<R>(pipe: Option<R>) -> thread::JoinHandle<String>
where
    R: Read + Send + 'static,
{
    thread::spawn(move || {
        let Some(mut pipe) = pipe else {
            return String::new();
        };
        let mut buffer = Vec::new();
        let _ = pipe.read_to_end(&mut buffer);
        String::from_utf8_lossy(&buffer).into_owned()
    })
}

fn command_error(program: &str, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        format!("未找到命令 {program}（请确认它在 PATH 中）")
    } else {
        format!("无法执行 {program}：{error}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell() -> String {
        std::env::var("MAYON_TEST_SHELL").unwrap_or_else(|_| "/bin/sh".to_owned())
    }

    fn run(args: &[&str], timeout: Duration) -> Result<CommandOutput, String> {
        SystemRunner.run(&shell(), args, timeout)
    }

    #[test]
    fn captures_stdout_stderr_and_the_exit_code() {
        let output = run(
            &["-c", "printf out; printf err >&2"],
            Duration::from_secs(5),
        )
        .expect("the test shell must run");
        assert_eq!(output.code, Some(0));
        assert_eq!(output.stdout, "out");
        assert_eq!(output.stderr, "err");
    }

    #[test]
    fn reports_a_non_zero_exit_code() {
        let output =
            run(&["-c", "exit 3"], Duration::from_secs(5)).expect("the test shell must run");
        assert_eq!(output.code, Some(3));
    }

    #[test]
    fn kills_a_command_that_exceeds_the_timeout() {
        let error = run(&["-c", "sleep 5"], Duration::from_millis(100))
            .expect_err("the command must be killed");
        assert!(error.contains("超时"), "unexpected error: {error}");
    }

    #[test]
    fn a_missing_command_is_a_chinese_error_not_an_os_error() {
        let error = SystemRunner
            .run(
                "mayon-net-definitely-missing-command",
                &[],
                Duration::from_secs(1),
            )
            .expect_err("a missing command must be an error");
        assert!(error.contains("未找到命令"), "unexpected error: {error}");
        assert!(error.contains("mayon-net-definitely-missing-command"));
    }
}
