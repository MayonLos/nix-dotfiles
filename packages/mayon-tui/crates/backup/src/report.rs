//! Assemble the read-only overview and its stable JSON document.
//!
//! [`collect`] is the whole data path: it builds the restic commands from the
//! loaded config, runs them through an injected [`Runner`], and folds the
//! results into one [`Overview`] that the TUI draws and `--json` serializes.
//! Every failure becomes either a [`QueryError`] (the repository could not be
//! read at all) or a warning (an optional probe such as `restic stats` or `df`
//! failed); the report itself never panics and never writes anything.
//!
//! Ages and the freshness warning are computed against the `now` passed in so
//! tests are deterministic. The TUI recomputes ages from the stored snapshot
//! epochs on every frame, so a long-running window does not show stale ages.

use serde::Serialize;

use crate::{
    config::LoadedConfig,
    restic::{self, Restic, ResticStats},
    runner::{RunError, Runner},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Configured repository state, as reported to scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The repository was read: snapshots (and usually stats) are available.
    Ok,
    /// No usable config file, so nothing was queried.
    Unconfigured,
    /// The restic executable could not be found.
    ResticMissing,
    /// restic ran but could not open the repository (path, password, …).
    RepoUnreachable,
    /// restic ran but its output could not be used.
    QueryFailed,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "正常",
            Self::Unconfigured => "未配置",
            Self::ResticMissing => "restic 未安装",
            Self::RepoUnreachable => "仓库不可达",
            Self::QueryFailed => "查询失败",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    ResticMissing,
    RepoUnreachable,
    BadOutput,
    UnexpectedFailure,
}

/// A fatal query error with the exact command, so the user can reproduce it in a
/// terminal without guessing flags.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct QueryError {
    pub kind: ErrorKind,
    pub summary: String,
    pub command: String,
    pub suggestion: String,
}

/// Effective config values plus where they came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConfigInfo {
    pub path: Option<String>,
    pub state: String,
    pub error: Option<String>,
    pub repo: Option<String>,
    pub password_file: Option<String>,
    pub host: Option<String>,
    pub newest_max_age_hours: u64,
}

/// One snapshot in display order (newest first).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SnapshotRow {
    pub id: Option<String>,
    pub short_id: Option<String>,
    /// Raw timestamp exactly as restic reported it.
    pub time: String,
    /// Parsed Unix seconds; `null` when restic's timestamp was unreadable.
    pub epoch: Option<i64>,
    /// Age against the report's `generated_at`; `null` when `epoch` is null.
    pub age_seconds: Option<i64>,
    pub hostname: Option<String>,
    pub username: Option<String>,
    pub tags: Vec<String>,
    pub paths: Vec<String>,
    pub program_version: Option<String>,
}

impl SnapshotRow {
    pub fn short_label(&self) -> String {
        self.short_id
            .clone()
            .or_else(|| self.id.as_ref().map(|id| id.chars().take(8).collect()))
            .unwrap_or_else(|| "快照".to_owned())
    }

    pub fn tags_label(&self) -> String {
        if self.tags.is_empty() {
            "—".to_owned()
        } else {
            self.tags.join(", ")
        }
    }

    pub fn host_label(&self) -> String {
        self.hostname.clone().unwrap_or_else(|| "—".to_owned())
    }

    /// Local-time timestamp; falls back to the raw restic value when parsing
    /// failed, and to `—` when restic did not report one.
    pub fn time_label(&self) -> String {
        if let Some(epoch) = self.epoch {
            return timestamp_label(Some(epoch));
        }
        if self.time.is_empty() {
            "—".to_owned()
        } else {
            self.time.clone()
        }
    }
}

/// Destination file-system free space.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FreeSpace {
    pub path: String,
    pub mount: String,
    pub available_bytes: u64,
}

/// Aggregated repository facts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Repository {
    pub snapshot_count: usize,
    /// Snapshots matching the configured `host`; `null` when no host filter is
    /// configured.
    pub host_snapshot_count: Option<usize>,
    pub newest: Option<SnapshotRow>,
    pub oldest: Option<SnapshotRow>,
    pub newest_age_seconds: Option<i64>,
    pub oldest_age_seconds: Option<i64>,
    /// Newest snapshot age exceeds `config.newest_max_age_hours`.
    pub age_exceeded: bool,
    /// `restic stats --mode raw-data` total size; `null` when stats failed.
    pub total_bytes: Option<u64>,
    pub total_file_count: Option<u64>,
    /// `null` for a remote repository or when `df` failed.
    pub free_space: Option<FreeSpace>,
}

/// The complete report, shared by `--json` and the TUI.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Overview {
    pub version: &'static str,
    pub generated_at: i64,
    pub config: ConfigInfo,
    pub status: Status,
    pub error: Option<QueryError>,
    pub repository: Option<Repository>,
    pub snapshots: Vec<SnapshotRow>,
    pub warnings: Vec<String>,
}

/// Build the report. Never returns an error: a missing restic, an unreachable
/// repository or malformed JSON are encoded in `status` / `error`.
pub fn collect(
    loaded: &LoadedConfig,
    restic_program: &str,
    runner: &dyn Runner,
    now: i64,
) -> Overview {
    let config = &loaded.config;
    let config_info = config_info(loaded);
    let mut warnings = Vec::new();
    if !loaded.is_configured() {
        return Overview {
            version: VERSION,
            generated_at: now,
            config: config_info,
            status: Status::Unconfigured,
            error: None,
            repository: None,
            snapshots: Vec::new(),
            warnings,
        };
    }
    if let Some(password_file) = &config.password_file {
        if !restic::password_file_exists(password_file) {
            warnings.push(format!(
                "password_file 不存在：{}（restic 可能因此无法打开仓库）",
                password_file.display()
            ));
        }
    }
    let restic = Restic::new(restic_program, config);
    let snapshots_spec = restic.snapshots_spec();
    let snapshots_output = match runner.run(&snapshots_spec) {
        Ok(output) if output.success() => output,
        Ok(output) => {
            let error = QueryError {
                kind: ErrorKind::RepoUnreachable,
                summary: restic::summarize_failure(&output),
                command: snapshots_spec.display(),
                suggestion: "确认 repo 路径/URL、password_file 与密码环境变量；手动运行上面的命令可查看完整错误。".to_owned(),
            };
            return failed(loaded, now, warnings, Status::RepoUnreachable, error);
        }
        Err(RunError::NotFound) => {
            let error = QueryError {
                kind: ErrorKind::ResticMissing,
                summary: format!("在 PATH 中找不到程序 {restic_program}"),
                command: snapshots_spec.display(),
                suggestion: format!(
                    "安装 restic（例如 nix shell nixpkgs#restic）、把 restic 加入 PATH，或用 --restic PATH 指定绝对路径（当前：{restic_program}）。"
                ),
            };
            return failed(loaded, now, warnings, Status::ResticMissing, error);
        }
        Err(RunError::Other(message)) => {
            let error = QueryError {
                kind: ErrorKind::UnexpectedFailure,
                summary: format!("无法启动 {restic_program}：{message}"),
                command: snapshots_spec.display(),
                suggestion:
                    "检查 restic 可执行文件是否可运行；用 --restic PATH 指定另一个绝对路径后重试。"
                        .to_owned(),
            };
            return failed(loaded, now, warnings, Status::QueryFailed, error);
        }
    };
    let raw_snapshots = match restic::parse_snapshots(&snapshots_output.stdout) {
        Ok(snapshots) => snapshots,
        Err(message) => {
            let error = QueryError {
                kind: ErrorKind::BadOutput,
                summary: message,
                command: snapshots_spec.display(),
                suggestion: "确认安装的 restic 版本支持 --json；手动运行上面的命令检查输出。"
                    .to_owned(),
            };
            return failed(loaded, now, warnings, Status::QueryFailed, error);
        }
    };
    let mut snapshots = raw_snapshots
        .into_iter()
        .map(|snapshot| snapshot_row(snapshot, now, &mut warnings))
        .collect::<Vec<_>>();
    snapshots.sort_by(|a, b| {
        b.epoch
            .unwrap_or(i64::MIN)
            .cmp(&a.epoch.unwrap_or(i64::MIN))
            .then_with(|| a.short_label().cmp(&b.short_label()))
    });

    let stats_spec = restic.stats_spec();
    let (total_bytes, total_file_count) = match runner.run(&stats_spec) {
        Ok(output) if output.success() => match restic::parse_stats(&output.stdout) {
            Ok(stats) => stats_fields(stats),
            Err(message) => {
                warnings.push(format!("restic stats 输出不可用：{message}"));
                (None, None)
            }
        },
        Ok(output) => {
            warnings.push(format!(
                "restic stats 失败（{}）：{}",
                output.exit_label(),
                restic::summarize_failure(&output)
            ));
            (None, None)
        }
        Err(RunError::NotFound) => {
            warnings.push("restic stats 无法执行：找不到 restic".to_owned());
            (None, None)
        }
        Err(RunError::Other(message)) => {
            warnings.push(format!("restic stats 无法执行：{message}"));
            (None, None)
        }
    };

    let free_space = match restic::local_repo_path(restic.repo()) {
        Some(path) => probe_free_space(path, runner, &mut warnings),
        None => None,
    };

    let threshold_seconds =
        i64::try_from(config.newest_max_age_hours.saturating_mul(3600)).unwrap_or(i64::MAX);
    let selected = match config.host.as_deref() {
        Some(host) => snapshots
            .iter()
            .filter(|snapshot| snapshot.hostname.as_deref() == Some(host))
            .cloned()
            .collect::<Vec<_>>(),
        None => snapshots.clone(),
    };
    if let Some(host) = config.host.as_deref() {
        if selected.is_empty() {
            warnings.push(format!("配置的 host {host} 没有任何快照"));
        }
    }
    let newest = selected
        .iter()
        .filter(|snapshot| snapshot.epoch.is_some())
        .max_by_key(|snapshot| snapshot.epoch)
        .cloned();
    let oldest = selected
        .iter()
        .filter(|snapshot| snapshot.epoch.is_some())
        .min_by_key(|snapshot| snapshot.epoch)
        .cloned();
    let newest_age_seconds = newest.as_ref().and_then(|snapshot| snapshot.age_seconds);
    let oldest_age_seconds = oldest.as_ref().and_then(|snapshot| snapshot.age_seconds);
    let age_exceeded = newest_age_seconds.is_some_and(|age| age > threshold_seconds);
    let host_snapshot_count = config.host.as_ref().map(|_| selected.len());

    Overview {
        version: VERSION,
        generated_at: now,
        config: config_info,
        status: Status::Ok,
        error: None,
        repository: Some(Repository {
            snapshot_count: snapshots.len(),
            host_snapshot_count,
            newest,
            oldest,
            newest_age_seconds,
            oldest_age_seconds,
            age_exceeded,
            total_bytes,
            total_file_count,
            free_space,
        }),
        snapshots,
        warnings,
    }
}

/// Fallback report when the background job itself failed (a panicked blocking
/// task). Keeps `--json` and the TUI printable instead of crashing.
pub fn internal_failure(loaded: &LoadedConfig, message: &str, now: i64) -> Overview {
    let error = QueryError {
        kind: ErrorKind::UnexpectedFailure,
        summary: format!("后台查询失败：{message}"),
        command: "restic snapshots --json".to_owned(),
        suggestion: "重试；若持续失败请检查 restic 安装与仓库配置。".to_owned(),
    };
    Overview {
        version: VERSION,
        generated_at: now,
        config: config_info(loaded),
        status: Status::QueryFailed,
        error: Some(error),
        repository: None,
        snapshots: Vec::new(),
        warnings: Vec::new(),
    }
}

/// Exit status for one-shot runs. `0` means the repository was read, contains at
/// least one snapshot, the configured host (when any) has a snapshot, and the
/// newest one is within the threshold. Everything else is `1` so a timer can
/// treat a missing/empty/stale backup as a failure.
pub fn exit_code(overview: &Overview) -> u8 {
    match (&overview.status, &overview.repository) {
        (Status::Ok, Some(repository))
            if repository.snapshot_count > 0
                && repository.host_snapshot_count != Some(0)
                && !repository.age_exceeded =>
        {
            0
        }
        _ => 1,
    }
}

/// Seconds since the Unix epoch.
pub fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64)
}

/// Age of `epoch` relative to `now`, clamped at zero for small clock skew.
pub fn live_age(epoch: Option<i64>, now: i64) -> Option<i64> {
    epoch.map(|epoch| (now - epoch).max(0))
}

/// Human age: `刚刚`, `N 分钟前`, `N 小时前`, `N 天前`.
pub fn age_label(seconds: Option<i64>) -> String {
    match seconds {
        None => "—".to_owned(),
        Some(seconds) if seconds < 60 => "刚刚".to_owned(),
        Some(seconds) if seconds < 3600 => format!("{} 分钟前", seconds / 60),
        Some(seconds) if seconds < 86_400 => format!("{} 小时前", seconds / 3600),
        Some(seconds) => format!("{} 天前", seconds / 86_400),
    }
}

/// `2026-11-29 21:14` in the local time zone, or `—`.
pub fn timestamp_label(epoch: Option<i64>) -> String {
    let Some(epoch) = epoch else {
        return "—".to_owned();
    };
    match chrono::DateTime::from_timestamp(epoch, 0) {
        Some(utc) => utc
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M")
            .to_string(),
        None => "—".to_owned(),
    }
}

/// Human size for the repository data amount.
pub fn size_label(bytes: Option<u64>) -> String {
    bytes.map_or_else(|| "—".to_owned(), mayon_ui::theme::bytes)
}

/// One-line freshness warning for the TUI, or `None` when the newest snapshot is
/// fresh enough. Uses the live age so an open window never shows a stale warning.
pub fn freshness_warning(
    repository: &Repository,
    threshold_hours: u64,
    now: i64,
) -> Option<String> {
    let newest = repository.newest.as_ref()?;
    let age = live_age(newest.epoch, now)?;
    let threshold_seconds = i64::try_from(threshold_hours.saturating_mul(3600)).unwrap_or(i64::MAX);
    if age <= threshold_seconds {
        return None;
    }
    Some(format!(
        "最新快照 {}（{}），超过阈值 {} 小时",
        age_label(Some(age)),
        newest.time_label(),
        threshold_hours
    ))
}

fn failed(
    loaded: &LoadedConfig,
    now: i64,
    warnings: Vec<String>,
    status: Status,
    error: QueryError,
) -> Overview {
    Overview {
        version: VERSION,
        generated_at: now,
        config: config_info(loaded),
        status,
        error: Some(error),
        repository: None,
        snapshots: Vec::new(),
        warnings,
    }
}

fn config_info(loaded: &LoadedConfig) -> ConfigInfo {
    let configured = loaded.is_configured();
    ConfigInfo {
        path: loaded.path().map(|path| path.display().to_string()),
        state: loaded.state.label().to_owned(),
        error: loaded.config_error().map(str::to_owned),
        repo: if configured {
            Some(loaded.config.repo.clone())
        } else {
            None
        },
        password_file: if configured {
            loaded
                .config
                .password_file
                .as_ref()
                .map(|path| path.display().to_string())
        } else {
            None
        },
        host: if configured {
            loaded.config.host.clone()
        } else {
            None
        },
        newest_max_age_hours: loaded.config.newest_max_age_hours,
    }
}

fn snapshot_row(
    snapshot: restic::ResticSnapshot,
    now: i64,
    warnings: &mut Vec<String>,
) -> SnapshotRow {
    let epoch = snapshot.time.as_deref().and_then(parse_timestamp);
    if snapshot.time.is_some() && epoch.is_none() {
        warnings.push(format!(
            "快照 {} 的时间无法解析：{}",
            snapshot
                .short_id
                .as_deref()
                .or(snapshot.id.as_deref())
                .unwrap_or("?"),
            snapshot.time.as_deref().unwrap_or("")
        ));
    }
    SnapshotRow {
        id: snapshot.id,
        short_id: snapshot.short_id,
        time: snapshot.time.unwrap_or_default(),
        epoch,
        age_seconds: live_age(epoch, now),
        hostname: snapshot
            .hostname
            .filter(|hostname| !hostname.trim().is_empty()),
        username: snapshot.username,
        tags: snapshot.tags.unwrap_or_default(),
        paths: snapshot.paths.unwrap_or_default(),
        program_version: snapshot.program_version,
    }
}

fn parse_timestamp(time: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(time)
        .ok()
        .map(|timestamp| timestamp.timestamp())
}

fn stats_fields(stats: ResticStats) -> (Option<u64>, Option<u64>) {
    (stats.total_size, stats.total_file_count)
}

fn probe_free_space(
    path: &str,
    runner: &dyn Runner,
    warnings: &mut Vec<String>,
) -> Option<FreeSpace> {
    let spec = restic::disk_free_spec(path);
    match runner.run(&spec) {
        Ok(output) if output.success() => match restic::parse_df(&output.stdout) {
            Ok(free_space) => Some(FreeSpace {
                path: path.to_owned(),
                mount: free_space.mount,
                available_bytes: free_space.available_bytes,
            }),
            Err(message) => {
                warnings.push(format!("仓库剩余空间无法读取：{message}"));
                None
            }
        },
        Ok(output) => {
            warnings.push(format!(
                "仓库剩余空间无法读取：df {}",
                restic::summarize_failure(&output)
            ));
            None
        }
        Err(RunError::NotFound) => {
            warnings.push("仓库剩余空间无法读取：PATH 中找不到 df".to_owned());
            None
        }
        Err(RunError::Other(message)) => {
            warnings.push(format!("仓库剩余空间无法读取：{message}"));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::{Config, ConfigState, LoadedConfig},
        restic::ResticSnapshot,
        runner::CommandSpec,
        test_support::{
            output_failed, output_ok, snapshots_json, FixtureRunner, TempDir, DF_OUTPUT,
        },
    };
    use std::path::PathBuf;

    fn loaded(repo: &str, host: Option<&str>) -> LoadedConfig {
        LoadedConfig {
            config: Config {
                repo: repo.to_owned(),
                password_file: None,
                host: host.map(str::to_owned),
                newest_max_age_hours: 48,
            },
            state: ConfigState::Loaded(PathBuf::from("/tmp/config.toml")),
        }
    }

    fn stats_json() -> String {
        r#"{"total_size":5368709120,"total_file_count":123456}"#.to_owned()
    }

    fn ok_runner(snapshots: String) -> FixtureRunner {
        FixtureRunner::ok(snapshots, stats_json(), DF_OUTPUT.to_owned())
    }

    #[test]
    fn healthy_repository_reports_counts_ages_stats_and_free_space() {
        let now = 1_800_000_000;
        let snapshots = snapshots_json(&[
            (now - 7_200, "nixos-btw", &["home", "daily"]),
            (now - 172_800, "nixos-btw", &["home"]),
            (now - 2_592_000, "old-laptop", &["home"]),
        ]);
        let runner = ok_runner(snapshots);
        let overview = collect(&loaded("/mnt/backup/restic", None), "restic", &runner, now);
        assert_eq!(overview.status, Status::Ok);
        assert_eq!(overview.generated_at, now);
        assert!(overview.error.is_none());
        assert_eq!(overview.snapshots.len(), 3);
        assert_eq!(overview.snapshots[0].hostname.as_deref(), Some("nixos-btw"));
        assert_eq!(overview.snapshots[0].tags, ["home", "daily"]);
        let repository = overview.repository.as_ref().unwrap();
        assert_eq!(repository.snapshot_count, 3);
        assert_eq!(repository.host_snapshot_count, None);
        assert_eq!(repository.newest_age_seconds, Some(7_200));
        assert_eq!(repository.oldest_age_seconds, Some(2_592_000));
        assert!(!repository.age_exceeded);
        assert_eq!(repository.total_bytes, Some(5_368_709_120));
        assert_eq!(repository.total_file_count, Some(123_456));
        let free = repository.free_space.as_ref().unwrap();
        assert_eq!(free.available_bytes, 563_658_752);
        assert_eq!(free.mount, "/");
        assert_eq!(free.path, "/mnt/backup/restic");
        assert!(overview.warnings.is_empty(), "{:?}", overview.warnings);
        assert_eq!(exit_code(&overview), 0);
        // Exactly one snapshots, one stats and one df command, in that order.
        let programs = runner
            .calls()
            .iter()
            .map(|spec: &CommandSpec| spec.program.clone())
            .collect::<Vec<_>>();
        assert_eq!(programs, ["restic", "restic", "df"]);
    }

    #[test]
    fn an_empty_repository_is_not_reported_as_healthy() {
        let now = 1_800_000_000;
        let overview = collect(
            &loaded("/mnt/backup/restic", None),
            "restic",
            &ok_runner("[]".to_owned()),
            now,
        );
        assert_eq!(overview.status, Status::Ok);
        assert_eq!(overview.repository.as_ref().unwrap().snapshot_count, 0);
        assert_eq!(exit_code(&overview), 1);
    }

    #[test]
    fn a_stale_newest_snapshot_sets_the_warning_and_exit_code() {
        let now = 1_800_000_000;
        let snapshots = snapshots_json(&[(now - 72 * 3600, "nixos-btw", &["home"])]);
        let overview = collect(
            &loaded("/mnt/backup/restic", None),
            "restic",
            &ok_runner(snapshots),
            now,
        );
        let repository = overview.repository.as_ref().unwrap();
        assert!(repository.age_exceeded);
        assert_eq!(exit_code(&overview), 1);
        let warning = freshness_warning(repository, 48, now).unwrap();
        assert!(warning.contains("超过阈值 48 小时"), "{warning}");
        // The live TUI helper uses the same threshold against a later clock.
        assert!(freshness_warning(repository, 48, now + 3600).is_some());
        assert!(freshness_warning(repository, 120, now).is_none());
    }

    #[test]
    fn a_host_filter_limits_the_freshness_check_but_keeps_every_snapshot_listed() {
        let now = 1_800_000_000;
        let snapshots = snapshots_json(&[
            (now - 600, "other-host", &["home"]),
            (now - 200_000, "nixos-btw", &["home"]),
        ]);
        let overview = collect(
            &loaded("/mnt/backup/restic", Some("nixos-btw")),
            "restic",
            &ok_runner(snapshots),
            now,
        );
        let repository = overview.repository.as_ref().unwrap();
        assert_eq!(overview.snapshots.len(), 2, "all snapshots stay listed");
        assert_eq!(repository.snapshot_count, 2);
        assert_eq!(repository.host_snapshot_count, Some(1));
        assert_eq!(repository.newest_age_seconds, Some(200_000));
        assert!(repository.age_exceeded);
        assert_eq!(
            overview.snapshots[0].hostname.as_deref(),
            Some("other-host")
        );
    }

    #[test]
    fn a_host_filter_with_no_matching_snapshot_warns_without_claiming_freshness() {
        let now = 1_800_000_000;
        let snapshots = snapshots_json(&[(now - 600, "other-host", &["home"])]);
        let overview = collect(
            &loaded("/mnt/backup/restic", Some("nixos-btw")),
            "restic",
            &ok_runner(snapshots),
            now,
        );
        let repository = overview.repository.as_ref().unwrap();
        assert_eq!(repository.host_snapshot_count, Some(0));
        assert!(repository.newest.is_none());
        assert!(repository.newest_age_seconds.is_none());
        assert!(!repository.age_exceeded);
        assert_eq!(
            exit_code(&overview),
            1,
            "a configured host without snapshots is not healthy"
        );
        assert!(
            overview
                .warnings
                .iter()
                .any(|warning| warning.contains("host nixos-btw")),
            "{:?}",
            overview.warnings
        );
    }

    #[test]
    fn missing_restic_reports_the_exact_command_and_no_probe_calls() {
        let now = 1_800_000_000;
        let runner = FixtureRunner::with_snapshots(Err(RunError::NotFound));
        let overview = collect(&loaded("/mnt/backup/restic", None), "restic", &runner, now);
        assert_eq!(overview.status, Status::ResticMissing);
        let error = overview.error.as_ref().unwrap();
        assert_eq!(error.kind, ErrorKind::ResticMissing);
        assert_eq!(
            error.command,
            "restic --repo /mnt/backup/restic --no-lock --no-cache snapshots --json"
        );
        assert!(error.summary.contains("restic"));
        assert!(error.suggestion.contains("--restic"));
        assert_eq!(runner.commands().len(), 1);
        assert_eq!(exit_code(&overview), 1);
    }

    #[test]
    fn an_unreachable_repository_keeps_the_error_summary() {
        let now = 1_800_000_000;
        let runner = FixtureRunner::with_snapshots(Ok(output_failed(
            1,
            "Fatal: unable to open config file: open /mnt/backup/config: no such file or directory\n",
        )));
        let overview = collect(&loaded("/mnt/backup/restic", None), "restic", &runner, now);
        assert_eq!(overview.status, Status::RepoUnreachable);
        let error = overview.error.as_ref().unwrap();
        assert_eq!(error.kind, ErrorKind::RepoUnreachable);
        assert!(error.summary.contains("unable to open config file"));
        assert!(error.command.contains("snapshots --json"));
    }

    #[test]
    fn malformed_snapshot_json_is_a_query_failure_with_the_command() {
        let runner = FixtureRunner::with_snapshots(Ok(output_ok("this is not json")));
        let overview = collect(
            &loaded("/mnt/backup/restic", None),
            "restic",
            &runner,
            1_800_000_000,
        );
        assert_eq!(overview.status, Status::QueryFailed);
        let error = overview.error.as_ref().unwrap();
        assert_eq!(error.kind, ErrorKind::BadOutput);
        assert!(error.summary.contains("JSON"));
        assert!(error.command.contains("snapshots"));
        assert!(overview.repository.is_none());
    }

    #[test]
    fn a_failing_stats_probe_is_a_warning_not_a_failed_report() {
        let now = 1_800_000_000;
        let snapshots = snapshots_json(&[(now - 600, "nixos-btw", &["home"])]);
        let mut runner = ok_runner(snapshots);
        runner.stats = Ok(output_failed(1, "Fatal: stats exploded"));
        let overview = collect(&loaded("/mnt/backup/restic", None), "restic", &runner, now);
        assert_eq!(overview.status, Status::Ok);
        let repository = overview.repository.as_ref().unwrap();
        assert!(repository.total_bytes.is_none());
        assert_eq!(exit_code(&overview), 0);
        assert!(
            overview
                .warnings
                .iter()
                .any(|warning| warning.contains("restic stats 失败")),
            "{:?}",
            overview.warnings
        );
    }

    #[test]
    fn bad_stats_json_degrades_to_a_warning() {
        let now = 1_800_000_000;
        let mut runner = ok_runner(snapshots_json(&[(now, "nixos-btw", &[])]));
        runner.stats = Ok(output_ok("[]"));
        let overview = collect(&loaded("/mnt/backup/restic", None), "restic", &runner, now);
        assert_eq!(overview.status, Status::Ok);
        assert!(overview
            .warnings
            .iter()
            .any(|warning| warning.contains("stats 输出不可用")));
    }

    #[test]
    fn a_remote_repository_skips_the_local_free_space_probe() {
        let now = 1_800_000_000;
        let runner = ok_runner(snapshots_json(&[(now, "nixos-btw", &[])]));
        let overview = collect(
            &loaded("sftp:backup@nas:/srv/restic", None),
            "restic",
            &runner,
            now,
        );
        assert_eq!(overview.status, Status::Ok);
        assert!(overview.repository.as_ref().unwrap().free_space.is_none());
        assert_eq!(runner.commands().len(), 2, "only snapshots + stats");
    }

    #[test]
    fn a_failing_df_is_a_warning_and_free_space_stays_null() {
        let now = 1_800_000_000;
        let mut runner = ok_runner(snapshots_json(&[(now, "nixos-btw", &[])]));
        runner.df = Ok(output_failed(1, "df: /mnt/backup/restic: No such file"));
        let overview = collect(&loaded("/mnt/backup/restic", None), "restic", &runner, now);
        assert_eq!(overview.status, Status::Ok);
        assert!(overview.repository.as_ref().unwrap().free_space.is_none());
        assert!(overview
            .warnings
            .iter()
            .any(|warning| warning.contains("剩余空间")));
    }

    #[test]
    fn an_unparsable_snapshot_time_becomes_a_warning_and_null_age() {
        let raw = ResticSnapshot {
            time: Some("not-a-time".to_owned()),
            short_id: Some("abc12345".to_owned()),
            ..ResticSnapshot::default()
        };
        let mut warnings = Vec::new();
        let row = snapshot_row(raw, 1_800_000_000, &mut warnings);
        assert_eq!(row.epoch, None);
        assert_eq!(row.age_seconds, None);
        assert_eq!(row.time_label(), "not-a-time");
        assert!(warnings[0].contains("abc12345"));
    }

    #[test]
    fn snapshots_without_hosts_or_tags_have_stable_placeholders() {
        let raw = ResticSnapshot {
            time: Some("2026-11-29T21:14:05Z".to_owned()),
            ..ResticSnapshot::default()
        };
        let mut warnings = Vec::new();
        let row = snapshot_row(raw, 1_800_000_000, &mut warnings);
        assert_eq!(row.host_label(), "—");
        assert_eq!(row.tags_label(), "—");
        assert_eq!(row.short_label(), "快照");
        assert_eq!(row.time_label(), timestamp_label(row.epoch));
        assert!(warnings.is_empty());
    }

    #[test]
    fn unconfigured_and_invalid_configs_query_nothing() {
        let missing = LoadedConfig {
            config: Config::default(),
            state: ConfigState::Missing(PathBuf::from("/tmp/none/config.toml")),
        };
        let runner = FixtureRunner::with_snapshots(Ok(output_ok("[]")));
        let overview = collect(&missing, "restic", &runner, 1_800_000_000);
        assert_eq!(overview.status, Status::Unconfigured);
        assert_eq!(overview.config.state, "missing");
        assert_eq!(overview.config.repo, None);
        assert!(overview.repository.is_none());
        assert!(runner.commands().is_empty());
        assert_eq!(exit_code(&overview), 1);

        let invalid = LoadedConfig {
            config: Config::default(),
            state: ConfigState::Invalid {
                path: PathBuf::from("/tmp/config.toml"),
                error: "第 1 行：缺少 = 号".to_owned(),
            },
        };
        let overview = collect(&invalid, "restic", &runner, 1_800_000_000);
        assert_eq!(overview.status, Status::Unconfigured);
        assert_eq!(overview.config.state, "invalid");
        assert_eq!(overview.config.error.as_deref(), Some("第 1 行：缺少 = 号"));
        assert!(runner.commands().is_empty());
    }

    #[test]
    fn a_missing_password_file_is_an_up_front_warning() {
        let temp = TempDir::new("report-password");
        let now = 1_800_000_000;
        let mut loaded = loaded("/mnt/backup/restic", None);
        loaded.config.password_file = Some(temp.child("missing-password"));
        let overview = collect(
            &loaded,
            "restic",
            &ok_runner(snapshots_json(&[(now, "nixos-btw", &[])])),
            now,
        );
        assert!(overview
            .warnings
            .iter()
            .any(|warning| warning.contains("password_file 不存在")));
    }

    #[test]
    fn the_json_document_has_a_stable_shape() {
        let now = 1_800_000_000;
        let snapshots = snapshots_json(&[(now - 7_200, "nixos-btw", &["home"])]);
        let overview = collect(
            &loaded("/mnt/backup/restic", Some("nixos-btw")),
            "restic",
            &ok_runner(snapshots),
            now,
        );
        let value = serde_json::to_value(&overview).unwrap();
        assert_eq!(value["version"], VERSION);
        assert_eq!(value["generated_at"], now);
        assert_eq!(value["status"], "ok");
        assert_eq!(value["error"], serde_json::Value::Null);
        assert_eq!(value["config"]["state"], "loaded");
        assert_eq!(value["config"]["repo"], "/mnt/backup/restic");
        assert_eq!(value["config"]["password_file"], serde_json::Value::Null);
        assert_eq!(value["config"]["host"], "nixos-btw");
        assert_eq!(value["config"]["newest_max_age_hours"], 48);
        assert_eq!(value["repository"]["snapshot_count"], 1);
        assert_eq!(value["repository"]["host_snapshot_count"], 1);
        assert_eq!(value["repository"]["newest_age_seconds"], 7_200);
        assert_eq!(value["repository"]["oldest_age_seconds"], 7_200);
        assert_eq!(value["repository"]["age_exceeded"], false);
        assert_eq!(value["repository"]["total_bytes"], 5_368_709_120u64);
        assert_eq!(value["repository"]["total_file_count"], 123_456);
        assert_eq!(
            value["repository"]["free_space"]["available_bytes"],
            563_658_752
        );
        assert_eq!(value["repository"]["free_space"]["mount"], "/");
        assert_eq!(value["snapshots"][0]["hostname"], "nixos-btw");
        assert_eq!(value["snapshots"][0]["tags"][0], "home");
        assert!(value["snapshots"][0]["epoch"].is_number());
        assert!(value["warnings"].as_array().unwrap().is_empty());
    }

    #[test]
    fn json_keeps_fields_present_as_null_on_failures() {
        let runner = FixtureRunner::with_snapshots(Err(RunError::NotFound));
        let overview = collect(
            &loaded("/mnt/backup/restic", None),
            "restic",
            &runner,
            1_800_000_000,
        );
        let value = serde_json::to_value(&overview).unwrap();
        assert_eq!(value["status"], "restic_missing");
        assert_eq!(value["repository"], serde_json::Value::Null);
        assert_eq!(value["error"]["kind"], "restic_missing");
        assert!(value["error"]["command"]
            .as_str()
            .unwrap()
            .contains("snapshots"));
        assert_eq!(value["snapshots"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn internal_failures_still_produce_a_report() {
        let overview = internal_failure(&loaded("/r", None), "worker panicked", 42);
        assert_eq!(overview.status, Status::QueryFailed);
        assert_eq!(
            overview.error.as_ref().unwrap().kind,
            ErrorKind::UnexpectedFailure
        );
        assert_eq!(overview.generated_at, 42);
        assert_eq!(exit_code(&overview), 1);
    }

    #[test]
    fn age_and_timestamp_labels_are_human_readable() {
        assert_eq!(age_label(None), "—");
        assert_eq!(age_label(Some(30)), "刚刚");
        assert_eq!(age_label(Some(120)), "2 分钟前");
        assert_eq!(age_label(Some(7_200)), "2 小时前");
        assert_eq!(age_label(Some(172_800)), "2 天前");
        assert_eq!(timestamp_label(None), "—");
        assert_eq!(size_label(None), "—");
        assert!(size_label(Some(1024)).contains("KiB"));
        assert_eq!(live_age(Some(100), 90), Some(0));
        assert_eq!(live_age(Some(100), 250), Some(150));
        assert_eq!(live_age(None, 250), None);
    }

    #[test]
    fn every_df_failure_mode_is_covered() {
        let now = 1_800_000_000;
        for runner_df in [
            Ok(output_ok("garbage")),
            Err(RunError::NotFound),
            Err(RunError::Other("permission denied".to_owned())),
        ] {
            let mut runner = ok_runner(snapshots_json(&[(now, "nixos-btw", &[])]));
            runner.df = runner_df;
            let overview = collect(&loaded("/mnt/backup/restic", None), "restic", &runner, now);
            assert_eq!(overview.status, Status::Ok);
            assert!(overview
                .warnings
                .iter()
                .any(|warning| warning.contains("剩余空间")));
        }
    }
}
