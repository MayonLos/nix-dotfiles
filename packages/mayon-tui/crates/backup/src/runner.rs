//! The narrow command-execution boundary.
//!
//! Everything this tool runs goes through [`Runner`]. [`SystemRunner`] is the
//! production implementation; tests inject a fixture runner and never start a
//! real process. Each command is described by a [`CommandSpec`] so the exact
//! command can be shown to the user (`--json` error reports and the TUI) and so
//! tests can assert that only read-only arguments are ever built.

use std::{
    fmt,
    io::ErrorKind,
    process::{Command, Stdio},
};

/// One external command line. Programs and arguments are kept separately: no
/// shell is involved anywhere, so arguments are never re-parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
}

impl CommandSpec {
    pub fn new<P, A>(program: P, args: impl IntoIterator<Item = A>) -> Self
    where
        P: Into<String>,
        A: Into<String>,
    {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }

    /// Shell-quoted rendering for display in the TUI and JSON error objects. It
    /// is informational only; execution never goes through a shell.
    pub fn display(&self) -> String {
        std::iter::once(&self.program)
            .chain(self.args.iter())
            .map(|part| shell_quote(part))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl fmt::Display for CommandSpec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.display())
    }
}

/// Captured result of one command. Output is decoded lossily: restic and df emit
/// UTF-8, but a broken locale or a malformed line must not crash the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOutput {
    /// Exit code; `None` means the process was terminated by a signal.
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    pub fn success(&self) -> bool {
        self.status == Some(0)
    }

    pub fn exit_label(&self) -> String {
        match self.status {
            Some(code) => format!("退出状态 {code}"),
            None => "被信号终止".to_owned(),
        }
    }
}

/// Why a command could not be started. A missing program is a distinct case: it
/// is what drives the "restic is not installed" guidance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunError {
    NotFound,
    Other(String),
}

impl fmt::Display for RunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "找不到可执行文件"),
            Self::Other(message) => write!(formatter, "无法启动：{message}"),
        }
    }
}

pub trait Runner {
    fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, RunError>;
}

/// The production runner. Standard input is closed: no command used here needs
/// it, and a restic password prompt on a terminal would otherwise hang until the
/// user presses Ctrl+C.
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, RunError> {
        let output = Command::new(&spec.program)
            .args(&spec.args)
            .stdin(Stdio::null())
            .output();
        match output {
            Ok(output) => Ok(CommandOutput {
                status: output.status.code(),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => Err(RunError::NotFound),
            Err(error) => Err(RunError::Other(error.to_string())),
        }
    }
}

/// POSIX shell quoting for display only.
pub fn shell_quote(argument: &str) -> String {
    let plain = !argument.is_empty()
        && argument
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "/._-:=@,+%".contains(character));
    if plain {
        return argument.to_owned();
    }
    let mut quoted = String::with_capacity(argument.len() + 2);
    quoted.push('\'');
    for character in argument.chars() {
        if character == '\'' {
            quoted.push_str("'\\''");
        } else {
            quoted.push(character);
        }
    }
    quoted.push('\'');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_keep_program_and_arguments_separate_for_display() {
        let spec = CommandSpec::new(
            "restic",
            ["--repo", "/mnt/my backups", "snapshots", "--json"],
        );
        assert_eq!(spec.program, "restic");
        assert_eq!(spec.args.len(), 4);
        assert_eq!(
            spec.display(),
            "restic --repo '/mnt/my backups' snapshots --json"
        );
        assert_eq!(spec.to_string(), spec.display());
    }

    #[test]
    fn shell_quoting_handles_quotes_and_plain_values() {
        assert_eq!(shell_quote("restic"), "restic");
        assert_eq!(shell_quote("/mnt/backup/restic"), "/mnt/backup/restic");
        assert_eq!(shell_quote("sftp:user@host:/srv"), "sftp:user@host:/srv");
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        assert_eq!(shell_quote(""), "''");
    }

    #[test]
    fn output_status_helpers_are_explicit_about_failures() {
        let ok = CommandOutput {
            status: Some(0),
            stdout: "[]".to_owned(),
            stderr: String::new(),
        };
        assert!(ok.success());
        let failed = CommandOutput {
            status: Some(1),
            stdout: String::new(),
            stderr: "Fatal: boom".to_owned(),
        };
        assert!(!failed.success());
        assert_eq!(failed.exit_label(), "退出状态 1");
        let signalled = CommandOutput {
            status: None,
            stdout: String::new(),
            stderr: String::new(),
        };
        assert_eq!(signalled.exit_label(), "被信号终止");
    }

    #[test]
    fn the_system_runner_reports_a_missing_program_as_not_found() {
        let spec = CommandSpec::new(
            "mayon-backup-test-definitely-missing-program",
            ["--version"],
        );
        assert_eq!(SystemRunner.run(&spec), Err(RunError::NotFound));
    }

    #[test]
    fn the_system_runner_captures_stdout_stderr_and_status() {
        // `true`/`false` are shell builtins, so use /bin/sh explicitly: the same
        // path NixOS provides and no test-specific binary is required.
        let spec = CommandSpec::new("/bin/sh", ["-c", "printf out; printf err >&2; exit 3"]);
        let output = SystemRunner.run(&spec).expect("run /bin/sh");
        assert_eq!(output.status, Some(3));
        assert_eq!(output.stdout, "out");
        assert_eq!(output.stderr, "err");
        assert!(!output.success());
    }
}
