//! The restic read-only surface: command construction and JSON parsing.
//!
//! Only two restic subcommands are ever built — `snapshots` and `stats` — and both
//! are read-only. The global `--no-lock` flag keeps restic from writing lock files
//! into the repository and `--no-cache` keeps it from writing its local cache, so
//! a run leaves neither the repository nor `$XDG_CACHE_HOME` modified. The
//! repository location comes from the user's config (`--repo`), and the optional
//! password file is passed with `--password-file`; password environment variables
//! (`RESTIC_PASSWORD`, `RESTIC_PASSWORD_COMMAND`) are inherited untouched.
//!
//! Destination free space uses `df -P -B1` (POSIX output, one line per file
//! system, byte units) so this crate needs no libc or statvfs dependency. Remote
//! repositories (`sftp:`, `rest:`, `s3:`, `rclone:`, …) have no local file system,
//! so the free-space probe is skipped for them.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    config::Config,
    runner::{CommandOutput, CommandSpec},
};

pub const DEFAULT_RESTIC_PROGRAM: &str = "restic";
/// `restic stats` mode. `raw-data` reports the repository data size instead of a
/// restore-size estimate, which can be several times larger.
pub const STATS_MODE: &str = "raw-data";
/// The complete set of restic subcommands this crate may execute, kept here so a
/// test can assert the read-only boundary.
pub const READ_ONLY_SUBCOMMANDS: [&str; 2] = ["snapshots", "stats"];
/// Subcommand words that would modify a repository and must never be built.
pub const FORBIDDEN_SUBCOMMANDS: [&str; 9] = [
    "backup", "restore", "forget", "prune", "check", "unlock", "repair", "rewrite", "copy",
];

/// One configured restic invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restic {
    program: String,
    repo: String,
    password_file: Option<PathBuf>,
}

impl Restic {
    pub fn new(program: impl Into<String>, config: &Config) -> Self {
        Self {
            program: program.into(),
            repo: config.repo.clone(),
            password_file: config.password_file.clone(),
        }
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    pub fn repo(&self) -> &str {
        &self.repo
    }

    /// `restic --repo <repo> --no-lock --no-cache [--password-file <file>]
    /// snapshots --json`
    pub fn snapshots_spec(&self) -> CommandSpec {
        let mut args = self.base_args();
        args.push("snapshots".to_owned());
        args.push("--json".to_owned());
        CommandSpec::new(self.program.clone(), args)
    }

    /// `restic ... stats --json --mode raw-data`
    pub fn stats_spec(&self) -> CommandSpec {
        let mut args = self.base_args();
        args.push("stats".to_owned());
        args.push("--json".to_owned());
        args.push("--mode".to_owned());
        args.push(STATS_MODE.to_owned());
        CommandSpec::new(self.program.clone(), args)
    }

    fn base_args(&self) -> Vec<String> {
        let mut args = vec![
            "--repo".to_owned(),
            self.repo.clone(),
            // Read-only boundary: no lock file in the repository, no cache file
            // in the user's home directory.
            "--no-lock".to_owned(),
            "--no-cache".to_owned(),
        ];
        if let Some(password_file) = &self.password_file {
            args.push("--password-file".to_owned());
            args.push(password_file.display().to_string());
        }
        args
    }
}

/// One snapshot object from `restic snapshots --json`. Every field is optional
/// because restic only guarantees the documented core; an unknown or missing
/// field must degrade to a warning, not abort the report.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ResticSnapshot {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub short_id: Option<String>,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub hostname: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub paths: Option<Vec<String>>,
    #[serde(default)]
    pub program_version: Option<String>,
}

/// `restic stats --json` for `--mode raw-data`. Unknown fields (newer restic
/// versions add counts) are ignored.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct ResticStats {
    #[serde(default)]
    pub total_size: Option<u64>,
    #[serde(default)]
    pub total_file_count: Option<u64>,
}

/// Destination free space for a local repository.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiskFree {
    pub available_bytes: u64,
    pub mount: String,
    /// Repository path (or `local:`-stripped path) that was probed.
    pub path: String,
}

pub fn parse_snapshots(stdout: &str) -> Result<Vec<ResticSnapshot>, String> {
    let trimmed = stdout.trim();
    if !trimmed.starts_with('[') {
        return Err("restic snapshots 输出不是合法的 JSON 数组：预期以 [ 开头".to_owned());
    }
    serde_json::from_str(trimmed)
        .map_err(|error| format!("restic snapshots 输出不是合法的 JSON 数组：{error}"))
}

pub fn parse_stats(stdout: &str) -> Result<ResticStats, String> {
    let trimmed = stdout.trim();
    if !trimmed.starts_with('{') {
        return Err("restic stats 输出不是合法的 JSON 对象：预期以 {{ 开头".to_owned());
    }
    serde_json::from_str(trimmed)
        .map_err(|error| format!("restic stats 输出不是合法的 JSON 对象：{error}"))
}

/// `df -P -B1 <path>`: POSIX output, byte blocks, one line per file system.
pub fn disk_free_spec(path: &str) -> CommandSpec {
    CommandSpec::new("df", ["-P", "-B1", path])
}

/// Parse the POSIX `df` output. The header's "Available" word fails the integer
/// parse, so the first numeric row is the destination file system; the mount
/// point is the remainder of the line because it may contain spaces.
pub fn parse_df(stdout: &str) -> Result<DiskFree, String> {
    for line in stdout.lines().skip(1) {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.len() < 6 {
            continue;
        }
        let Ok(available_bytes) = fields[3].parse::<u64>() else {
            continue;
        };
        return Ok(DiskFree {
            available_bytes,
            mount: fields[5..].join(" "),
            path: String::new(),
        });
    }
    Err("df 输出无法解析".to_owned())
}

/// Classify the repository location: `Some(path)` for a local directory (also
/// accepting restic's `local:` prefix), `None` for a remote backend URL.
pub fn local_repo_path(repo: &str) -> Option<&str> {
    if let Some(rest) = repo.strip_prefix("local:") {
        return Some(rest);
    }
    if let Some(colon) = repo.find(':') {
        let scheme = &repo[..colon];
        let mut characters = scheme.chars();
        let first_ok = characters
            .next()
            .is_some_and(|character| character.is_ascii_alphabetic());
        let rest_ok = characters.all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')
        });
        if first_ok && rest_ok {
            return None;
        }
    }
    Some(repo)
}

/// One-line failure summary for the UI: the first non-empty stderr line, falling
/// back to stdout and finally to the exit status. Very long lines are clipped on
/// a character boundary so JSON and TUI text stay bounded.
pub fn summarize_failure(output: &CommandOutput) -> String {
    let line = output
        .stderr
        .lines()
        .chain(output.stdout.lines())
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| output.exit_label());
    clip_chars(&line, 300)
}

fn clip_chars(text: &str, maximum: usize) -> String {
    if text.chars().count() <= maximum {
        return text.to_owned();
    }
    let mut clipped = text.chars().take(maximum).collect::<String>();
    clipped.push('…');
    clipped
}

/// Whether `path` exists, used only for a friendly pre-check warning about a
/// configured password file; restic itself is still the source of truth.
pub fn password_file_exists(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::CommandSpec;

    fn snapshot_json() -> &'static str {
        r#"[
          {
            "time": "2026-11-29T21:14:05.123456789+08:00",
            "parent": "abc",
            "tree": "def",
            "paths": ["/home/mayon", "/etc"],
            "hostname": "nixos-btw",
            "username": "mayon",
            "uid": 1000,
            "gid": 100,
            "tags": ["home", "daily"],
            "program_version": "restic 0.17.3",
            "id": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "short_id": "01234567"
          }
        ]"#
    }

    fn config() -> Config {
        Config {
            repo: "/mnt/backup/restic".to_owned(),
            password_file: Some(PathBuf::from("/run/secrets/restic-password")),
            host: Some("nixos-btw".to_owned()),
            newest_max_age_hours: 48,
        }
    }

    #[test]
    fn snapshots_command_is_read_only_and_uses_the_config() {
        let spec = Restic::new("restic", &config()).snapshots_spec();
        assert_eq!(spec.program, "restic");
        assert_eq!(
            &spec.args[..],
            [
                "--repo",
                "/mnt/backup/restic",
                "--no-lock",
                "--no-cache",
                "--password-file",
                "/run/secrets/restic-password",
                "snapshots",
                "--json",
            ]
        );
        assert_eq!(
            spec.display(),
            "restic --repo /mnt/backup/restic --no-lock --no-cache --password-file /run/secrets/restic-password snapshots --json"
        );
    }

    #[test]
    fn stats_command_requests_raw_data_mode() {
        let spec = Restic::new("/nix/store/x/bin/restic", &config()).stats_spec();
        assert_eq!(
            &spec.args[..],
            [
                "--repo",
                "/mnt/backup/restic",
                "--no-lock",
                "--no-cache",
                "--password-file",
                "/run/secrets/restic-password",
                "stats",
                "--json",
                "--mode",
                "raw-data",
            ]
        );
    }

    #[test]
    fn the_password_file_flag_is_optional() {
        let mut config = config();
        config.password_file = None;
        let spec = Restic::new("restic", &config).snapshots_spec();
        assert!(!spec
            .args
            .iter()
            .any(|argument| argument == "--password-file"));
    }

    #[test]
    fn only_read_only_subcommands_can_ever_be_built() {
        let restic = Restic::new("restic", &config());
        let specs = [restic.snapshots_spec(), restic.stats_spec()];
        for spec in &specs {
            // Exactly one read-only verb per spec, after the global options.
            let verbs = spec
                .args
                .iter()
                .filter(|argument| READ_ONLY_SUBCOMMANDS.contains(&argument.as_str()))
                .collect::<Vec<_>>();
            assert_eq!(verbs.len(), 1, "{spec:?}");
            for forbidden in FORBIDDEN_SUBCOMMANDS {
                assert!(
                    !spec.args.iter().any(|argument| argument == forbidden),
                    "{spec:?} must not contain {forbidden}"
                );
            }
        }
    }

    #[test]
    fn snapshots_json_parses_documented_fields() {
        let snapshots = parse_snapshots(snapshot_json()).unwrap();
        assert_eq!(snapshots.len(), 1);
        let snapshot = &snapshots[0];
        assert_eq!(snapshot.hostname.as_deref(), Some("nixos-btw"));
        assert_eq!(
            snapshot.tags.as_deref(),
            Some(&["home".to_owned(), "daily".to_owned()][..])
        );
        assert_eq!(snapshot.short_id.as_deref(), Some("01234567"));
        assert_eq!(snapshot.paths.as_ref().unwrap().len(), 2);
        assert_eq!(snapshot.program_version.as_deref(), Some("restic 0.17.3"));
    }

    #[test]
    fn snapshots_json_tolerates_missing_and_unknown_fields() {
        let snapshots = parse_snapshots(
            r#"[{"time":"2026-11-29T21:14:05Z","hostname":"h","new_field":42},{"id":"abc"}]"#,
        )
        .unwrap();
        assert_eq!(snapshots.len(), 2);
        assert_eq!(snapshots[0].tags, None);
        assert_eq!(snapshots[1].id.as_deref(), Some("abc"));
        assert_eq!(snapshots[1].time, None);
        assert_eq!(parse_snapshots("[]").unwrap(), Vec::new());
    }

    #[test]
    fn malformed_json_is_rejected_with_a_chinese_message() {
        let error = parse_snapshots("not json").unwrap_err();
        assert!(error.contains("JSON"), "{error}");
        let error = parse_snapshots(r#"{"snapshots":[]}"#).unwrap_err();
        assert!(error.contains("JSON"), "{error}");
        let error = parse_stats("[]").unwrap_err();
        assert!(error.contains("JSON"), "{error}");
    }

    #[test]
    fn stats_json_parses_the_raw_data_fields() {
        let stats = parse_stats(r#"{"total_size":5368709120,"total_file_count":123456}"#).unwrap();
        assert_eq!(stats.total_size, Some(5_368_709_120));
        assert_eq!(stats.total_file_count, Some(123_456));
        let partial = parse_stats(r#"{"total_size":1}"#).unwrap();
        assert_eq!(partial.total_file_count, None);
    }

    #[test]
    fn local_and_remote_repositories_are_classified() {
        assert_eq!(
            local_repo_path("/mnt/backup/restic"),
            Some("/mnt/backup/restic")
        );
        assert_eq!(local_repo_path("local:/mnt/backup"), Some("/mnt/backup"));
        assert_eq!(local_repo_path("./relative"), Some("./relative"));
        assert_eq!(local_repo_path("~/backups"), Some("~/backups"));
        assert_eq!(local_repo_path("sftp:user@host:/srv/restic"), None);
        assert_eq!(local_repo_path("rest:https://host/restic"), None);
        assert_eq!(local_repo_path("s3:s3.amazonaws.com/bucket"), None);
        assert_eq!(local_repo_path("rclone:remote:path"), None);
    }

    #[test]
    fn df_posix_output_parses_bytes_and_mount_point() {
        let output = "Filesystem     1-blocks      Used Available Capacity Mounted on\n\
                      /dev/nvme0n1p2 982757376 369098752 563658752      40% /\n";
        let free = parse_df(output).unwrap();
        assert_eq!(free.available_bytes, 563_658_752);
        assert_eq!(free.mount, "/");
        assert_eq!(free.path, "");
    }

    #[test]
    fn df_output_with_a_spaced_mount_point_keeps_the_whole_mount() {
        let output = "Filesystem 1-blocks Used Available Capacity Mounted on\n\
                      /dev/sdb1 100 20 80 20% /mnt/my backup\n";
        assert_eq!(parse_df(output).unwrap().mount, "/mnt/my backup");
    }

    #[test]
    fn malformed_df_output_is_an_error() {
        assert!(parse_df("").is_err());
        assert!(parse_df("Filesystem 1-blocks Used Available Capacity Mounted on\n").is_err());
        assert!(parse_df("hello world\n").is_err());
    }

    #[test]
    fn disk_free_spec_is_posix_and_read_only() {
        let spec = disk_free_spec("/mnt/backup");
        assert_eq!(spec.program, "df");
        assert_eq!(&spec.args[..], ["-P", "-B1", "/mnt/backup"]);
        assert_eq!(spec.display(), "df -P -B1 /mnt/backup");
    }

    #[test]
    fn failure_summaries_prefer_stderr_and_stay_bounded() {
        let output = CommandOutput {
            status: Some(1),
            stdout: "stdout line".to_owned(),
            stderr: "\n  Fatal: unable to open repo  \nsecond\n".to_owned(),
        };
        assert_eq!(summarize_failure(&output), "Fatal: unable to open repo");
        let stdout_only = CommandOutput {
            status: Some(2),
            stdout: "loud\n".to_owned(),
            stderr: String::new(),
        };
        assert_eq!(summarize_failure(&stdout_only), "loud");
        let silent = CommandOutput {
            status: Some(3),
            stdout: String::new(),
            stderr: String::new(),
        };
        assert_eq!(summarize_failure(&silent), "退出状态 3");
        let long = CommandOutput {
            status: Some(1),
            stdout: String::new(),
            stderr: "x".repeat(400),
        };
        let summary = summarize_failure(&long);
        assert!(
            summary.chars().count() <= 301,
            "{}",
            summary.chars().count()
        );
    }

    #[test]
    fn password_file_probe_is_only_a_friendly_hint() {
        assert!(!password_file_exists(Path::new(
            "/nonexistent/mayon-backup/password"
        )));
    }

    #[test]
    fn command_specs_never_use_a_shell() {
        let spec: CommandSpec = Restic::new("restic", &config()).snapshots_spec();
        assert_eq!(spec.program, "restic");
        assert!(!spec.args.iter().any(|argument| argument == "-c"));
    }
}
