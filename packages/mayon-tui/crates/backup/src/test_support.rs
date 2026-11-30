//! Fixtures for the unit tests: a self-cleaning temporary directory and an
//! injected command runner. No test starts a real restic process or touches the
//! real host configuration; JSON fixtures stand in for restic output.

use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use crate::{
    config::{Config, ConfigState, LoadedConfig},
    runner::{CommandOutput, CommandSpec, RunError, Runner},
};

pub const DF_OUTPUT: &str = "\
Filesystem     1-blocks      Used Available Capacity Mounted on
/dev/nvme0n1p2 982757376 369098752 563658752      40% /
";

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Minimal self-cleaning temporary directory; the workspace has no test helper
/// crate and this tool must not add dev-dependencies.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(label: &str) -> Self {
        let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "mayon-backup-test-{}-{counter}-{label}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create fixture directory");
        Self { path }
    }

    pub fn child(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    pub fn write(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.child(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create fixture parent");
        }
        fs::write(&path, contents).expect("write fixture file");
        path
    }

    pub fn mkdir(&self, name: &str) -> PathBuf {
        let path = self.child(name);
        fs::create_dir_all(&path).expect("create fixture directory");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn output_ok(stdout: &str) -> CommandOutput {
    CommandOutput {
        status: Some(0),
        stdout: stdout.to_owned(),
        stderr: String::new(),
    }
}

pub fn output_failed(status: i32, stderr: &str) -> CommandOutput {
    CommandOutput {
        status: Some(status),
        stdout: String::new(),
        stderr: stderr.to_owned(),
    }
}

/// Build a `restic snapshots --json` fixture from `(epoch, hostname, tags)` rows.
/// The timestamps are real RFC3339 values derived from the epochs, exactly like
/// restic's own output.
pub fn snapshots_json(entries: &[(i64, &str, &[&str])]) -> String {
    let snapshots = entries
        .iter()
        .enumerate()
        .map(|(index, (epoch, hostname, tags))| {
            let time = chrono::DateTime::from_timestamp(*epoch, 0)
                .expect("fixture epoch")
                .to_rfc3339();
            serde_json::json!({
                "time": time,
                "parent": "0000000000000000000000000000000000000000000000000000000000000000",
                "tree": "1111111111111111111111111111111111111111111111111111111111111111",
                "paths": ["/home/mayon"],
                "hostname": hostname,
                "username": "mayon",
                "uid": 1000,
                "gid": 100,
                "tags": tags,
                "program_version": "restic 0.17.3",
                "id": format!("{:064x}", index + 1),
                "short_id": format!("{:08x}", index + 1),
            })
        })
        .collect::<Vec<_>>();
    serde_json::to_string(&snapshots).expect("serialize fixture snapshots")
}

/// Injected runner: records every command and returns the configured fixture.
/// The `df` probe is routed by program name; anything else is "not found".
pub struct FixtureRunner {
    pub restic_program: String,
    pub snapshots: Result<CommandOutput, RunError>,
    pub stats: Result<CommandOutput, RunError>,
    pub df: Result<CommandOutput, RunError>,
    calls: RefCell<Vec<CommandSpec>>,
}

impl FixtureRunner {
    /// A healthy runner with the given `snapshots` stdout, valid stats and a
    /// local free-space fixture.
    pub fn ok(snapshots: String, stats: String, df: String) -> Self {
        Self {
            restic_program: "restic".to_owned(),
            snapshots: Ok(output_ok(&snapshots)),
            stats: Ok(output_ok(&stats)),
            df: Ok(output_ok(&df)),
            calls: RefCell::new(Vec::new()),
        }
    }

    pub fn with_snapshots(snapshots: Result<CommandOutput, RunError>) -> Self {
        Self {
            restic_program: "restic".to_owned(),
            snapshots,
            stats: Ok(output_ok("{}")),
            df: Ok(output_ok(DF_OUTPUT)),
            calls: RefCell::new(Vec::new()),
        }
    }

    pub fn calls(&self) -> Vec<CommandSpec> {
        self.calls.borrow().clone()
    }

    /// Display strings of every executed command, for readability in assertions.
    pub fn commands(&self) -> Vec<String> {
        self.calls()
            .iter()
            .map(CommandSpec::display)
            .collect::<Vec<_>>()
    }
}

impl Runner for FixtureRunner {
    fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, RunError> {
        self.calls.borrow_mut().push(spec.clone());
        if spec.program != self.restic_program {
            if spec.program == "df" {
                return self.df.clone();
            }
            return Err(RunError::NotFound);
        }
        if spec.args.iter().any(|argument| argument == "snapshots") {
            self.snapshots.clone()
        } else if spec.args.iter().any(|argument| argument == "stats") {
            self.stats.clone()
        } else {
            Err(RunError::Other(
                "fixture runner got an unexpected restic subcommand".to_owned(),
            ))
        }
    }
}

/// A configured in-memory config for tests; it never touches the real home.
pub fn loaded_config(repo: &str) -> LoadedConfig {
    LoadedConfig {
        config: Config {
            repo: repo.to_owned(),
            ..Config::default()
        },
        state: ConfigState::Loaded(PathBuf::from("/tmp/mayon-backup-test/config.toml")),
    }
}
