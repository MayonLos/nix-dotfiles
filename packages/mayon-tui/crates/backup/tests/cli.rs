//! End-to-end CLI tests for the `mayon-backup` binary.
//!
//! These tests never touch the real host configuration and never run a real
//! restic: fixtures are passed with `--config` and, when a repository has to be
//! "reachable", a small `/bin/sh` script stands in for restic through
//! `--restic`. The script proves the production runner path (process spawn,
//! stdout capture, JSON parsing) without requiring restic to be installed.

use std::{
    fs,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

const BIN: &str = env!("CARGO_BIN_EXE_mayon-backup");
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Shell used for the stand-in restic scripts. The Nix build sets
/// `MAYON_TEST_SHELL` (the same convention as the other Mayon tools); a dev shell
/// falls back to `/bin/sh`.
fn test_shell() -> String {
    std::env::var("MAYON_TEST_SHELL").unwrap_or_else(|_| "/bin/sh".to_owned())
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "mayon-backup-cli-{}-{counter}-{label}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn child(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    fn write(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.child(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, contents).expect("write fixture");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run(temp: &TempDir, args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        // Keep the process away from any real user config; the default path is
        // never queried because every test passes --config explicitly.
        .env("HOME", temp.path())
        .env_remove("XDG_CONFIG_HOME")
        .output()
        .expect("run mayon-backup")
}

fn stdout_json(output: &Output) -> serde_json::Value {
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(stdout.trim()).unwrap_or_else(|error| {
        panic!(
            "stdout is not JSON ({error}): {stdout}\nstderr: {}",
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn write_config(temp: &TempDir, contents: &str) -> PathBuf {
    temp.write("config.toml", contents)
}

#[test]
fn help_and_version_are_scriptable() {
    let temp = TempDir::new("help");
    let help = run(&temp, &["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("mayon-backup"), "{text}");
    assert!(text.contains("--json"), "{text}");
    assert!(text.contains("只读"), "{text}");

    let version = run(&temp, &["--version"]);
    assert_eq!(version.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&version.stdout).contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn invalid_arguments_exit_64() {
    let temp = TempDir::new("invalid");
    let output = run(&temp, &["--wat"]);
    assert_eq!(output.status.code(), Some(64));
    assert!(stderr(&output).contains("未知选项"));
}

#[test]
fn json_without_a_config_is_unconfigured_and_creates_nothing() {
    let temp = TempDir::new("unconfigured");
    let path = temp.child("mayon-backup/config.toml");
    let output = run(&temp, &["--json", "--config", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let value = stdout_json(&output);
    assert_eq!(value["status"], "unconfigured");
    assert_eq!(value["config"]["state"], "missing");
    assert_eq!(value["config"]["repo"], serde_json::Value::Null);
    assert_eq!(value["error"], serde_json::Value::Null);
    assert_eq!(value["repository"], serde_json::Value::Null);
    assert!(value["snapshots"].as_array().unwrap().is_empty());
    assert!(!path.exists(), "the report must not create the config file");
}

#[test]
fn json_with_a_broken_config_reports_the_invalid_state() {
    let temp = TempDir::new("invalid-config");
    let path = write_config(&temp, "repo = nope\n");
    let output = run(&temp, &["--json", "--config", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let value = stdout_json(&output);
    assert_eq!(value["status"], "unconfigured");
    assert_eq!(value["config"]["state"], "invalid");
    assert!(value["config"]["error"]
        .as_str()
        .unwrap()
        .contains("第 1 行"));
}

#[test]
fn json_with_a_missing_restic_binary_reports_the_exact_command() {
    let temp = TempDir::new("missing-restic");
    let path = write_config(
        &temp,
        "repo = \"/mnt/backup/restic\"\nnewest_max_age_hours = 48\n",
    );
    let missing = temp.child("no-such-restic");
    let output = run(
        &temp,
        &[
            "--json",
            "--config",
            path.to_str().unwrap(),
            "--restic",
            missing.to_str().unwrap(),
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let value = stdout_json(&output);
    assert_eq!(value["status"], "restic_missing");
    assert_eq!(value["config"]["state"], "loaded");
    assert_eq!(value["error"]["kind"], "restic_missing");
    let command = value["error"]["command"].as_str().unwrap();
    assert!(command.contains("--repo /mnt/backup/restic"), "{command}");
    assert!(command.contains("--no-lock --no-cache"), "{command}");
    assert!(command.contains("snapshots --json"), "{command}");
    assert!(value["error"]["summary"]
        .as_str()
        .unwrap()
        .contains("找不到"));
}

#[cfg(unix)]
fn write_fake_restic(temp: &TempDir) -> PathBuf {
    // A recent RFC3339 timestamp keeps the freshness check independent of the
    // day the test suite runs.
    let now = chrono::Utc::now().to_rfc3339();
    let script = format!(
        "#!{}\n\
         case \"$*\" in\n\
           *snapshots*)\n\
             printf '%s' '[{{\"time\":\"{now}\",\"hostname\":\"nixos-btw\",\"username\":\"mayon\",\"paths\":[\"/home/mayon\"],\"tags\":[\"home\"],\"program_version\":\"restic 0.17.3\",\"id\":\"aaaa11111111111111111111111111111111111111111111111111111111111111\",\"short_id\":\"aaaa1111\"}},{{\"time\":\"{now}\",\"hostname\":\"old-laptop\",\"paths\":[\"/home\"],\"tags\":[],\"id\":\"bbbb22222222222222222222222222222222222222222222222222222222222222\",\"short_id\":\"bbbb2222\"}}]'\n\
             ;;\n\
           *stats*)\n\
             printf '%s' '{{\"total_size\":5368709120,\"total_file_count\":123456}}'\n\
             ;;\n\
           *)\n\
             printf 'unexpected restic invocation: %s\\n' \"$*\" >&2\n\
             exit 2\n\
             ;;\n\
         esac\n",
        test_shell()
    );
    let path = temp.write("fake-restic", &script);
    let mut permissions = fs::metadata(&path).expect("stat fake restic").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&path, permissions).expect("chmod fake restic");
    path
}

#[cfg(unix)]
#[test]
fn json_with_a_reachable_remote_repository_reports_ok() {
    let temp = TempDir::new("ok");
    let config = write_config(
        &temp,
        "repo = \"sftp:backup@example:/srv/restic\"\nnewest_max_age_hours = 48\n",
    );
    let restic = write_fake_restic(&temp);
    let output = run(
        &temp,
        &[
            "--json",
            "--config",
            config.to_str().unwrap(),
            "--restic",
            restic.to_str().unwrap(),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let value = stdout_json(&output);
    assert_eq!(value["status"], "ok");
    assert_eq!(value["error"], serde_json::Value::Null);
    assert_eq!(value["repository"]["snapshot_count"], 2);
    // The newest snapshot is whichever of the two tied timestamps sorted first.
    assert!(value["repository"]["newest"]["hostname"]
        .as_str()
        .is_some_and(|host| host == "nixos-btw" || host == "old-laptop"));
    assert_eq!(value["repository"]["total_bytes"], 5_368_709_120u64);
    assert_eq!(value["repository"]["total_file_count"], 123_456);
    assert!(value["repository"]["free_space"].is_null());
    assert_eq!(value["repository"]["age_exceeded"], false);
    assert!(value["repository"]["newest_age_seconds"].is_number());
    assert_eq!(value["snapshots"][0]["tags"][0], "home");
}

#[cfg(unix)]
#[test]
fn json_with_a_failing_restic_script_reports_an_unreachable_repository() {
    let temp = TempDir::new("unreachable");
    let config = write_config(&temp, "repo = \"/mnt/backup/restic\"\n");
    let script = temp.write(
        "failing-restic",
        &format!(
            "#!{}\nprintf 'Fatal: unable to open repo\\n' >&2\nexit 1\n",
            test_shell()
        ),
    );
    let mut permissions = fs::metadata(&script).expect("stat script").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&script, permissions).expect("chmod script");
    let output = run(
        &temp,
        &[
            "--json",
            "--config",
            config.to_str().unwrap(),
            "--restic",
            script.to_str().unwrap(),
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let value = stdout_json(&output);
    assert_eq!(value["status"], "repo_unreachable");
    assert_eq!(value["error"]["kind"], "repo_unreachable");
    assert!(value["error"]["summary"]
        .as_str()
        .unwrap()
        .contains("unable to open repo"));
}

#[test]
fn a_non_interactive_stdout_requires_json_instead_of_starting_the_tui() {
    let temp = TempDir::new("non-tty");
    let output = run(&temp, &[]);
    assert_eq!(output.status.code(), Some(64));
    assert!(stderr(&output).contains("--json"));
}
