//! Read-only health check for this NixOS/Umbriel workstation.
//!
//! Every probe reads files, `/proc` or runs a read-only system command; the
//! report never writes configuration or state. The CLI prints a human report,
//! `--json` emits the same data for scripts, and the exit status is 0/1/2 for
//! ok/warn/fail so it can gate an update or a login hook.

use std::{
    collections::BTreeSet,
    fmt::Write as _,
    fs,
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use probe::{parse_df, parse_generation_name, parse_meminfo};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Warn,
    Fail,
    Info,
}

impl Status {
    pub fn token(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Fail => "fail",
            Self::Info => "info",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Ok => " OK ",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
            Self::Info => "INFO",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Check {
    pub name: &'static str,
    pub status: Status,
    pub detail: String,
}

impl Check {
    fn new(name: &'static str, status: Status, detail: impl Into<String>) -> Self {
        Self {
            name,
            status,
            detail: detail.into(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub checks: Vec<Check>,
}

impl Report {
    /// 0 = all clear, 1 = at least one warning, 2 = at least one failure.
    pub fn exit_code(&self) -> i32 {
        if self.checks.iter().any(|check| check.status == Status::Fail) {
            2
        } else if self.checks.iter().any(|check| check.status == Status::Warn) {
            1
        } else {
            0
        }
    }

    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let count = |status: Status| self.checks.iter().filter(|c| c.status == status).count();
        (
            count(Status::Ok),
            count(Status::Warn),
            count(Status::Fail),
            count(Status::Info),
        )
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        let (ok, warn, fail, info) = self.counts();
        let _ = writeln!(out, "mayon-doctor {} ({})", VERSION, now_label());
        for check in &self.checks {
            let _ = writeln!(
                out,
                "[{}] {:<9} {}",
                check.status.label(),
                check.name,
                check.detail
            );
        }
        let _ = write!(
            out,
            "\n{} ok, {} warn, {} fail, {} info",
            ok, warn, fail, info
        );
        if self.exit_code() != 0 {
            out.push_str(" — see docs/tools.md for the checks");
        }
        out.push('\n');
        out
    }

    /// Minimal JSON so scripts do not need a parser dependency here.
    pub fn render_json(&self) -> String {
        let (ok, warn, fail, info) = self.counts();
        let mut out = String::from("{\"version\":\"");
        out.push_str(&json_escape(VERSION));
        let _ = write!(out, "\",\"generated_at\":{},\"checks\":[", unix_timestamp());
        for (index, check) in self.checks.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "{{\"name\":\"{}\",\"status\":\"{}\",\"detail\":\"{}\"}}",
                json_escape(check.name),
                check.status.token(),
                json_escape(&check.detail)
            );
        }
        let _ = write!(
            out,
            "],\"summary\":{{\"ok\":{},\"warn\":{},\"fail\":{},\"info\":{}}},\"exit_code\":{}}}",
            ok,
            warn,
            fail,
            info,
            self.exit_code()
        );
        out
    }
}

pub fn collect() -> Report {
    // Every check is an independent read-only probe. Most of the wall time is
    // child-process startup (`systemctl`, `df`, `journalctl`), so run them
    // together and keep a report run close to the slowest probe instead of the
    // sum of eight spawns.
    let checks = std::thread::scope(|scope| {
        let handles = [
            scope.spawn(check_nixos),
            scope.spawn(check_systemd),
            scope.spawn(check_session),
            scope.spawn(check_disk),
            scope.spawn(check_memory),
            scope.spawn(probe_battery),
            scope.spawn(check_thermal),
            scope.spawn(check_load),
            scope.spawn(check_journal),
        ];
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Check::new("probe", Status::Info, "probe thread panicked"))
            })
            .collect::<Vec<_>>()
    });
    // Keep the stable order above; sorting by name would hide the boot/host
    // sequence the report is meant to read like.
    let checks = checks
        .into_iter()
        .filter(|check| !check.detail.is_empty())
        .collect();
    Report { checks }
}

fn check_nixos() -> Check {
    let current = fs::read_link("/run/current-system").ok();
    let booted = fs::read_link("/run/booted-system").ok();
    let kernel = read_trim(Path::new("/proc/sys/kernel/osrelease")).unwrap_or_else(|| "?".into());
    let version =
        read_trim(Path::new("/run/current-system/nixos-version")).unwrap_or_else(|| "?".into());
    let generation = latest_generation();
    let (mut status, reboot) = match (&current, &booted) {
        (Some(current), Some(booted)) if current == booted => (Status::Ok, ""),
        (Some(_), Some(_)) => (Status::Warn, ", reboot pending"),
        _ => (Status::Warn, ", cannot compare current/booted"),
    };
    let age = generation
        .as_ref()
        .and_then(|(_, path)| fs::symlink_metadata(path).ok())
        .and_then(|meta| meta.modified().ok())
        .and_then(|modified| SystemTime::now().duration_since(modified).ok());
    let built = age
        .map(|age| format!(", built {}", human_duration(age.as_secs())))
        .unwrap_or_default();
    let mut hint = "";
    if age.is_some_and(|age| age.as_secs() > 45 * 24 * 3600) {
        status = Status::Warn;
        hint = ", older than 45 days";
    }
    let number = generation
        .map(|(number, _)| number.to_string())
        .unwrap_or_else(|| "?".into());
    Check::new(
        "nixos",
        status,
        format!("generation {number}, NixOS {version}{built}{reboot}{hint}, kernel {kernel}"),
    )
}

fn read_trim(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

fn check_systemd() -> Check {
    let Some(system) = command_lines("systemctl", &["--failed", "--no-legend", "--no-pager"])
    else {
        return Check::new("systemd", Status::Info, "systemctl unavailable");
    };
    let user = command_lines(
        "systemctl",
        &["--user", "--failed", "--no-legend", "--no-pager"],
    )
    .unwrap_or_default();
    let system_count = system.len();
    let user_count = user.len();
    let names = system
        .iter()
        .chain(user.iter())
        .take(3)
        .map(|line| line.split_whitespace().next().unwrap_or(line).to_owned())
        .collect::<Vec<_>>()
        .join(", ");
    let status = if system_count + user_count == 0 {
        Status::Ok
    } else {
        Status::Fail
    };
    let detail = if names.is_empty() {
        format!("{system_count} failed system units, {user_count} failed user units")
    } else {
        format!("{system_count} failed system units, {user_count} failed user units: {names}")
    };
    Check::new("systemd", status, detail)
}

fn check_session() -> Check {
    let Some(graphical) = command_stdout(
        "systemctl",
        &["--user", "is-active", "graphical-session.target"],
    ) else {
        return Check::new("session", Status::Info, "no user manager");
    };
    if graphical.trim() != "active" {
        return Check::new(
            "session",
            Status::Info,
            "no graphical session (graphical-session.target inactive)",
        );
    }
    let noctalia = command_stdout("systemctl", &["--user", "is-active", "noctalia.service"])
        .unwrap_or_default();
    let home_manager = command_stdout("systemctl", &["is-active", "home-manager-mayon.service"])
        .unwrap_or_default();
    let noctalia = noctalia.trim();
    let home_manager = home_manager.trim();
    let status = if noctalia == "active" && home_manager == "active" {
        Status::Ok
    } else if noctalia == "active" {
        Status::Warn
    } else {
        Status::Fail
    };
    Check::new(
        "session",
        status,
        format!("noctalia.service {noctalia}, home-manager-mayon.service {home_manager}"),
    )
}

fn check_disk() -> Check {
    let Some(output) = command_stdout("df", &["-P", "-B1", "/", "/nix", "/home"]) else {
        return Check::new("disk", Status::Info, "df unavailable");
    };
    let mut seen = BTreeSet::new();
    let mut parts = Vec::new();
    let mut worst = Status::Ok;
    for usage in parse_df(&output) {
        if !seen.insert(usage.filesystem.clone()) {
            continue;
        }
        let status = if usage.percent >= 97 {
            Status::Fail
        } else if usage.percent >= 90 {
            Status::Warn
        } else {
            Status::Ok
        };
        if status == Status::Fail || (status == Status::Warn && worst == Status::Ok) {
            worst = status;
        }
        parts.push(format!(
            "{} {}% ({} free)",
            usage.mount,
            usage.percent,
            human_bytes(usage.available)
        ));
    }
    if parts.is_empty() {
        return Check::new("disk", Status::Info, "df returned no rows");
    }
    Check::new("disk", worst, parts.join(", "))
}

fn check_memory() -> Check {
    let Some(info) = read_trim(Path::new("/proc/meminfo")).and_then(|text| parse_meminfo(&text))
    else {
        return Check::new("memory", Status::Info, "meminfo unavailable");
    };
    let status = if info.used_percent() >= 90 {
        Status::Warn
    } else {
        Status::Ok
    };
    let swap = if info.swap_total == 0 {
        "swap off".to_owned()
    } else {
        format!(
            "swap {} / {}",
            human_bytes(info.swap_total.saturating_sub(info.swap_free)),
            human_bytes(info.swap_total)
        )
    };
    Check::new(
        "memory",
        status,
        format!(
            "used {} / {} ({}%), {swap}",
            human_bytes(info.used()),
            human_bytes(info.total),
            info.used_percent()
        ),
    )
}

fn probe_battery() -> Check {
    let mut batteries = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return Check::new("battery", Status::Info, "AC powered, no battery");
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let kind = read_trim(dir.join("type")).unwrap_or_default();
        if kind != "Battery" {
            continue;
        }
        let Some(capacity) =
            read_trim(dir.join("capacity")).and_then(|value| value.parse::<u8>().ok())
        else {
            continue;
        };
        let status = read_trim(dir.join("status")).unwrap_or_else(|| "Unknown".into());
        batteries.push((capacity, status));
    }
    if batteries.is_empty() {
        return Check::new("battery", Status::Info, "AC powered, no battery");
    }
    batteries.sort_by_key(|(capacity, _)| *capacity);
    let (capacity, state) = &batteries[0];
    let low = *capacity <= 15 && state == "Discharging";
    Check::new(
        "battery",
        if low { Status::Warn } else { Status::Ok },
        format!(
            "{capacity}% ({state}){}",
            if low { ", plug in soon" } else { "" }
        ),
    )
}

fn check_thermal() -> Check {
    let mut hottest = None;
    if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("thermal_zone") {
                continue;
            }
            let Some(temp) =
                read_trim(entry.path().join("temp")).and_then(|value| value.parse::<i64>().ok())
            else {
                continue;
            };
            if hottest.is_none_or(|current| temp > current) {
                hottest = Some(temp);
            }
        }
    }
    let Some(millidegree) = hottest else {
        return Check::new("thermal", Status::Info, "no thermal zones");
    };
    let celsius = millidegree / 1000;
    let status = if celsius >= 95 {
        Status::Fail
    } else if celsius >= 85 {
        Status::Warn
    } else {
        Status::Ok
    };
    Check::new("thermal", status, format!("hottest zone {celsius}°C"))
}

fn check_load() -> Check {
    let Some(load) = read_trim(Path::new("/proc/loadavg"))
        .and_then(|text| text.split_whitespace().next()?.parse::<f64>().ok())
    else {
        return Check::new("load", Status::Info, "loadavg unavailable");
    };
    let cpus = std::thread::available_parallelism().map_or(1, |value| value.get());
    let status = if load > (cpus as f64) * 2.0 {
        Status::Warn
    } else {
        Status::Ok
    };
    Check::new("load", status, format!("1 min {load:.2} on {cpus} CPUs"))
}

fn check_journal() -> Check {
    let Some(lines) = command_lines(
        "journalctl",
        &["-b", "-p", "err", "--no-pager", "-o", "cat"],
    ) else {
        return Check::new("journal", Status::Info, "journalctl unavailable");
    };
    let count = lines
        .iter()
        .filter(|line| !line.trim().is_empty() && !line.starts_with("-- "))
        .count();
    let status = if count > 300 {
        Status::Warn
    } else {
        Status::Ok
    };
    Check::new(
        "journal",
        status,
        format!("{count} error lines this boot (journalctl -b -p 3 to inspect)"),
    )
}

fn latest_generation() -> Option<(u64, std::path::PathBuf)> {
    let dir = Path::new("/nix/var/nix/profiles");
    let mut latest = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(number) = parse_generation_name(&name) else {
            continue;
        };
        if latest
            .as_ref()
            .is_none_or(|(best, _): &(u64, _)| number > *best)
        {
            latest = Some((number, entry.path()));
        }
    }
    latest
}

fn command_stdout(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn command_lines(program: &str, args: &[&str]) -> Option<Vec<String>> {
    let output = Command::new(program).args(args).output().ok()?;
    Some(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::to_owned)
            .collect(),
    )
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |value| value.as_secs())
}

fn now_label() -> String {
    let uptime = read_trim(Path::new("/proc/uptime"))
        .and_then(|text| text.split_whitespace().next()?.parse::<f64>().ok())
        .map_or_else(|| "?".into(), |uptime| human_duration(uptime as u64));
    format!("uptime {uptime}")
}

pub fn human_duration(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    match (days, hours) {
        (0, 0) => format!("{minutes}m"),
        (0, hours) => format!("{hours}h {minutes}m"),
        (days, hours) => format!("{days}d {hours}h"),
    }
}

pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if control < ' ' => {
                let _ = write!(out, "\\u{:04x}", control as u32);
            }
            other => out.push(other),
        }
    }
    out
}

/// Pure parsers and formatters, kept separate from the probes for tests.
pub mod probe {
    pub fn parse_generation_name(name: &str) -> Option<u64> {
        let rest = name.strip_prefix("system-")?.strip_suffix("-link")?;
        rest.parse().ok()
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct MemInfo {
        pub total: u64,
        pub available: u64,
        pub swap_total: u64,
        pub swap_free: u64,
    }
    impl MemInfo {
        pub fn used(&self) -> u64 {
            self.total.saturating_sub(self.available)
        }
        pub fn used_percent(&self) -> u64 {
            self.used()
                .checked_mul(100)
                .and_then(|used| used.checked_div(self.total))
                .unwrap_or(0)
        }
    }

    pub fn parse_meminfo(text: &str) -> Option<MemInfo> {
        let field = |name: &str| {
            text.lines().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                if key.trim() != name {
                    return None;
                }
                value.split_whitespace().next()?.parse::<u64>().ok()
            })
        };
        let kib = 1024;
        Some(MemInfo {
            total: field("MemTotal")? * kib,
            available: field("MemAvailable")? * kib,
            swap_total: field("SwapTotal").unwrap_or(0) * kib,
            swap_free: field("SwapFree").unwrap_or(0) * kib,
        })
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct DiskUsage {
        pub filesystem: String,
        pub available: u64,
        pub percent: u8,
        pub mount: String,
    }

    pub fn parse_df(output: &str) -> Vec<DiskUsage> {
        output
            .lines()
            .skip(1)
            .filter_map(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                if fields.len() < 6 {
                    return None;
                }
                let percent = fields[4].trim_end_matches('%').parse().ok()?;
                let available = fields[3].parse().ok()?;
                Some(DiskUsage {
                    filesystem: fields[0].to_owned(),
                    available,
                    percent,
                    mount: fields[5].to_owned(),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_and_bytes_are_compact() {
        assert_eq!(human_duration(42), "0m");
        assert_eq!(human_duration(3_600), "1h 0m");
        assert_eq!(human_duration(90_000), "1d 1h");
        assert_eq!(human_bytes(999), "999 B");
        assert_eq!(human_bytes(1536), "1.5 K");
        assert_eq!(human_bytes(6 * 1024 * 1024 * 1024), "6.0 G");
    }

    #[test]
    fn generation_names_round_trip() {
        let parse = probe::parse_generation_name;
        assert_eq!(parse("system-83-link"), Some(83));
        assert_eq!(parse("system-79-link"), Some(79));
        assert_eq!(parse("system-current"), None);
        assert_eq!(parse("system-x-link"), None);
        assert_eq!(parse("home-manager-1-link"), None);
    }

    #[test]
    fn meminfo_reports_used_percent() {
        let text = "MemTotal:       32768000 kB\nMemFree: 1000000 kB\nMemAvailable:  16384000 kB\nSwapTotal: 8388608 kB\nSwapFree: 4194304 kB\n";
        let info = probe::parse_meminfo(text).expect("meminfo");
        assert_eq!(info.total, 32_768_000 * 1024);
        assert_eq!(info.used(), 16_384_000 * 1024);
        assert_eq!(info.used_percent(), 50);
        assert_eq!(info.swap_total, 8_388_608 * 1024);
        assert_eq!(info.swap_free, 4_194_304 * 1024);
        assert!(probe::parse_meminfo("nothing").is_none());
    }

    #[test]
    fn df_rows_skip_headers_and_track_mounts() {
        let output = "Filesystem 1-blocks Used Available Capacity Mounted on\n/dev/nvme0n1p2 500000000000 390000000000 110000000000 78% /\n/dev/nvme0n1p1 1000000000 500000000 500000000 50% /boot\n";
        let rows = probe::parse_df(output);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].percent, 78);
        assert_eq!(rows[0].mount, "/");
        assert_eq!(rows[1].available, 500_000_000);
    }

    #[test]
    fn json_escaping_covers_quotes_and_controls() {
        assert_eq!(json_escape("a\"b\\c"), "a\\\"b\\\\c");
        assert_eq!(json_escape("new\nline\t"), "new\\nline\\t");
        assert_eq!(json_escape("plain"), "plain");
    }

    #[test]
    fn report_summarizes_statuses_and_exit_code() {
        let mut report = Report::default();
        report.checks.push(Check::new("a", Status::Ok, "fine"));
        report.checks.push(Check::new("b", Status::Info, "note"));
        assert_eq!(report.exit_code(), 0);
        assert_eq!(report.counts(), (1, 0, 0, 1));
        report.checks.push(Check::new("c", Status::Warn, "warm"));
        assert_eq!(report.exit_code(), 1);
        report.checks.push(Check::new("d", Status::Fail, "bad"));
        assert_eq!(report.exit_code(), 2);
        let text = report.render();
        assert!(text.contains("[WARN] c"));
        assert!(text.contains("1 ok, 1 warn, 1 fail, 1 info"));
        let json = report.render_json();
        assert!(json.starts_with("{\"version\":\""));
        assert!(json.contains("\"status\":\"fail\""));
        assert!(json.ends_with(",\"exit_code\":2}"));
    }
}
