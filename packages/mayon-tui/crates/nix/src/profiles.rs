//! Generation links and the bootloader default generation.
//!
//! NixOS generations are symlinks `system-<N>-link` under
//! `/nix/var/nix/profiles`; standalone Home Manager generations follow the same
//! pattern under `~/.local/state/nix/profiles` as `home-manager-<N>-link`.
//! Home Manager integrated in NixOS has no generation links at all: its active
//! environment is pinned by `~/.local/state/home-manager/gcroots/current-home`,
//! so that link is reported as the current (numberless) environment instead.
//!
//! The boot default generation is not stored in the Nix profile; it lives in the
//! systemd-boot EFI variables (`LoaderEntryDefault`, or the first entry listed in
//! `LoaderEntries`). Those variables are world readable, unlike `/boot` itself,
//! so the default generation can be reported without root.

use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const SYSTEM_PREFIX: &str = "system-";
pub const HOME_PREFIX: &str = "home-manager-";
pub const LINK_SUFFIX: &str = "-link";
const BOOT_ENTRY_PREFIX: &str = "nixos-generation-";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    System,
    HomeManager,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "系统",
            Self::HomeManager => "Home",
        }
    }

    pub fn prefix(self) -> &'static str {
        match self {
            Self::System => SYSTEM_PREFIX,
            Self::HomeManager => HOME_PREFIX,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Generation {
    pub kind: Kind,
    /// `None` for the Home Manager environment fallback, which has no number.
    pub number: Option<u64>,
    /// Symlink creation time as Unix seconds.
    pub created: Option<i64>,
    pub link: String,
    pub store_path: Option<String>,
    /// Filled by the optional `nix path-info -S` probe; `null` until then.
    pub closure_size: Option<u64>,
    pub current: bool,
    pub booted: bool,
    pub boot_default: bool,
}

impl Generation {
    pub fn label(&self) -> String {
        match self.number {
            Some(number) => format!("generation {number}"),
            None => "当前环境".to_owned(),
        }
    }
}

/// `system-88-link` / `home-manager-13-link` → generation number.
pub fn parse_link_name(name: &str, kind: Kind) -> Option<u64> {
    let rest = name
        .strip_prefix(kind.prefix())?
        .strip_suffix(LINK_SUFFIX)?;
    rest.parse().ok()
}

pub fn modified_epoch(path: &Path) -> Option<i64> {
    let modified = fs::symlink_metadata(path).ok()?.modified().ok()?;
    Some(
        modified
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_secs() as i64),
    )
}

/// Canonical target of a system/profile link (`/nix/store/...`), used to match
/// `/run/current-system` and `/run/booted-system` to a generation.
pub fn resolve_link(path: &Path) -> Option<String> {
    fs::canonicalize(path)
        .ok()
        .and_then(|target| target.to_str().map(str::to_owned))
}

/// Scan one profiles directory. A missing required directory is a warning; a
/// missing optional one (Home Manager not used) is not.
pub fn scan(
    directory: &Path,
    kind: Kind,
    required: bool,
    warnings: &mut Vec<String>,
) -> Vec<Generation> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) => {
            if required {
                warnings.push(format!(
                    "无法读取 generation 目录 {}: {error}",
                    directory.display()
                ));
            }
            return Vec::new();
        }
    };
    let mut generations = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(number) = parse_link_name(&name, kind) else {
            continue;
        };
        let link = entry.path();
        generations.push(Generation {
            kind,
            number: Some(number),
            created: modified_epoch(&link),
            link: link.display().to_string(),
            store_path: resolve_link(&link),
            closure_size: None,
            current: false,
            booted: false,
            boot_default: false,
        });
    }
    generations.sort_by_key(|generation| std::cmp::Reverse(generation.number));
    generations
}

/// Home Manager generations, or the single active environment when the host
/// builds Home Manager inside the NixOS generation (the common Den setup here).
pub fn home_generations(
    profiles_directory: &Path,
    current_environment: &Path,
    warnings: &mut Vec<String>,
) -> Vec<Generation> {
    let mut generations = scan(profiles_directory, Kind::HomeManager, false, warnings);
    if generations.is_empty() {
        if let Some(store_path) = resolve_link(current_environment) {
            generations.push(Generation {
                kind: Kind::HomeManager,
                number: None,
                created: modified_epoch(current_environment),
                link: current_environment.display().to_string(),
                store_path: Some(store_path),
                closure_size: None,
                current: true,
                booted: false,
                boot_default: false,
            });
        }
    } else if let Some(current) = resolve_link(&profiles_directory.join("home-manager")) {
        // Standalone Home Manager points `home-manager` at the active
        // `home-manager-<N>-link`, exactly like `system` does for NixOS.
        for generation in &mut generations {
            generation.current = generation.store_path.as_deref() == Some(current.as_str());
        }
    }
    generations
}

/// Mark which scanned generation is running, booted and the bootloader default.
pub fn mark(
    generations: &mut [Generation],
    current_store: Option<&str>,
    booted_store: Option<&str>,
    boot_default: Option<u64>,
) {
    for generation in generations {
        generation.current =
            current_store.is_some_and(|store| generation.store_path.as_deref() == Some(store));
        generation.booted =
            booted_store.is_some_and(|store| generation.store_path.as_deref() == Some(store));
        generation.boot_default = boot_default.is_some() && generation.number == boot_default;
    }
}

/// The generation the bootloader will start next. `LoaderEntryDefault` wins when
/// the firmware exposes it; otherwise systemd-boot uses the first entry of
/// `LoaderEntries`. The second value is a warning when bootloader data exists but
/// could not be used.
pub fn boot_default_generation(efivars: &Path) -> (Option<u64>, Option<String>) {
    if !efivars.is_dir() {
        return (None, None);
    }
    if let Some(entry) = read_efi_variable(efivars, "LoaderEntryDefault-")
        .as_deref()
        .and_then(parse_utf16_first)
    {
        if let Some(number) = generation_from_entry(&entry) {
            return (Some(number), None);
        }
        return (
            None,
            Some(format!("无法从 bootloader 默认项解析 generation: {entry}")),
        );
    }
    let Some(entries) = read_efi_variable(efivars, "LoaderEntries-")
        .as_deref()
        .map(parse_utf16_strings)
    else {
        return (
            None,
            Some("bootloader 未提供 LoaderEntries，无法确定 boot 默认 generation".to_owned()),
        );
    };
    for entry in &entries {
        if let Some(number) = generation_from_entry(entry) {
            return (Some(number), None);
        }
    }
    (
        None,
        Some("bootloader 启动项中没有 NixOS generation".to_owned()),
    )
}

/// `nixos-generation-88.conf`, including specialisation entries, → 88.
pub fn generation_from_entry(entry: &str) -> Option<u64> {
    let rest = entry.strip_prefix(BOOT_ENTRY_PREFIX)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

fn read_efi_variable(directory: &Path, prefix: &str) -> Option<Vec<u8>> {
    let entries = fs::read_dir(directory).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(prefix) {
            return fs::read(entry.path()).ok();
        }
    }
    None
}

fn parse_utf16_first(payload: &[u8]) -> Option<String> {
    parse_utf16_strings(payload).into_iter().next()
}

/// Decode an EFI variable payload: four little-endian attribute bytes followed by
/// one or more UTF-16LE NUL-terminated strings.
pub fn parse_utf16_strings(payload: &[u8]) -> Vec<String> {
    if payload.len() < 4 {
        return Vec::new();
    }
    let mut strings = Vec::new();
    let mut current = Vec::new();
    for chunk in payload[4..].chunks_exact(2) {
        let unit = u16::from_le_bytes([chunk[0], chunk[1]]);
        if unit == 0 {
            if !current.is_empty() {
                strings.push(String::from_utf16_lossy(&current));
                current.clear();
            }
        } else {
            current.push(unit);
        }
    }
    if !current.is_empty() {
        strings.push(String::from_utf16_lossy(&current));
    }
    strings
}

/// Encode the payload layout above; used by tests and fixtures.
pub fn efi_strings_payload(strings: &[&str]) -> Vec<u8> {
    let mut payload = vec![0_u8; 4];
    for string in strings {
        for unit in string.encode_utf16() {
            payload.extend_from_slice(&unit.to_le_bytes());
        }
        payload.extend_from_slice(&[0, 0]);
    }
    payload
}

/// Current wall-clock epoch seconds; reports carry it as `generated_at`.
pub fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64)
}

/// Fixture helper path: names one generation link inside a profiles directory.
pub fn generation_link(directory: &Path, kind: Kind, number: u64) -> PathBuf {
    directory.join(format!("{}{number}{LINK_SUFFIX}", kind.prefix()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn link_names_parse_only_for_the_matching_kind() {
        assert_eq!(parse_link_name("system-88-link", Kind::System), Some(88));
        assert_eq!(parse_link_name("system-0-link", Kind::System), Some(0));
        assert_eq!(
            parse_link_name("home-manager-13-link", Kind::HomeManager),
            Some(13)
        );
        assert_eq!(parse_link_name("home-manager-13-link", Kind::System), None);
        assert_eq!(parse_link_name("system-link", Kind::System), None);
        assert_eq!(parse_link_name("system-88-link.bak", Kind::System), None);
        assert_eq!(parse_link_name("profile-13-link", Kind::HomeManager), None);
        assert_eq!(parse_link_name("system-x-link", Kind::System), None);
    }

    #[test]
    fn boot_entry_names_yield_the_generation() {
        assert_eq!(generation_from_entry("nixos-generation-88.conf"), Some(88));
        assert_eq!(
            generation_from_entry("nixos-generation-88-specialisation-slow.conf"),
            Some(88)
        );
        assert_eq!(generation_from_entry("nixos-generation-.conf"), None);
        assert_eq!(generation_from_entry("grub-entry.conf"), None);
    }

    #[test]
    fn efi_payloads_decode_utf16_strings() {
        let payload =
            efi_strings_payload(&["nixos-generation-88.conf", "nixos-generation-87.conf"]);
        assert_eq!(
            parse_utf16_strings(&payload),
            [
                "nixos-generation-88.conf".to_owned(),
                "nixos-generation-87.conf".to_owned()
            ]
        );
        assert_eq!(
            parse_utf16_first(&payload).as_deref(),
            Some("nixos-generation-88.conf")
        );
        assert!(parse_utf16_strings(&[]).is_empty());
        assert!(parse_utf16_strings(&[0, 0, 0]).is_empty());
    }

    #[test]
    fn fixture_profiles_scan_newest_first_with_dates_and_targets() {
        let fixture = TempDir::new("profiles");
        let profiles = fixture.dir("profiles");
        let target_a = fixture.dir("target-a");
        let target_b = fixture.dir("target-b");
        let link_a = fixture.symlink("profiles/system-3-link", &target_a);
        fixture.symlink("profiles/system-7-link", &target_b);
        fixture.symlink("profiles/system-link", &target_a); // not a generation
        fixture.file("profiles/system-9-link.bak", "noise");

        let mut warnings = Vec::new();
        let generations = scan(&profiles, Kind::System, true, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            generations
                .iter()
                .map(|generation| generation.number)
                .collect::<Vec<_>>(),
            [Some(7), Some(3)]
        );
        let oldest = generations.last().unwrap();
        assert_eq!(oldest.link, link_a.display().to_string());
        assert_eq!(
            oldest.store_path.as_deref(),
            Some(target_a.canonicalize().unwrap().to_str().unwrap())
        );
        assert!(oldest.created.is_some());
        assert!(!oldest.current && !oldest.booted && !oldest.boot_default);
    }

    #[test]
    fn missing_required_directory_warns_and_optional_one_does_not() {
        let fixture = TempDir::new("missing");
        let absent = fixture.child("absent");
        let mut warnings = Vec::new();
        assert!(scan(&absent, Kind::System, true, &mut warnings).is_empty());
        assert_eq!(warnings.len(), 1);
        warnings.clear();
        assert!(scan(&absent, Kind::HomeManager, false, &mut warnings).is_empty());
        assert!(warnings.is_empty());
    }

    #[test]
    fn home_manager_falls_back_to_the_current_environment_link() {
        let fixture = TempDir::new("home");
        let profiles = fixture.dir("profiles");
        let environment = fixture.dir("environment");
        let current = fixture.symlink("current-home", &environment);
        let mut warnings = Vec::new();
        let generations = home_generations(&profiles, &current, &mut warnings);
        assert_eq!(generations.len(), 1);
        let generation = &generations[0];
        assert_eq!(generation.kind, Kind::HomeManager);
        assert_eq!(generation.number, None);
        assert!(generation.current);
        assert_eq!(
            generation.store_path.as_deref(),
            environment.canonicalize().unwrap().to_str()
        );
        assert!(warnings.is_empty());

        // With real generation links the fallback is not added, and the
        // `home-manager` profile link marks the active generation.
        fixture.symlink("profiles/home-manager-2-link", &environment);
        fixture.symlink("profiles/home-manager", &environment);
        let generations = home_generations(&profiles, &current, &mut warnings);
        assert_eq!(
            generations
                .iter()
                .map(|generation| generation.number)
                .collect::<Vec<_>>(),
            [Some(2)]
        );
        assert!(generations[0].current);
    }

    #[test]
    fn marking_matches_store_targets_and_generation_numbers() {
        let mut generations = vec![
            Generation {
                kind: Kind::System,
                number: Some(7),
                created: None,
                link: "system-7-link".into(),
                store_path: Some("/nix/store/a".into()),
                closure_size: None,
                current: false,
                booted: false,
                boot_default: false,
            },
            Generation {
                kind: Kind::System,
                number: Some(6),
                created: None,
                link: "system-6-link".into(),
                store_path: Some("/nix/store/b".into()),
                closure_size: None,
                current: false,
                booted: false,
                boot_default: false,
            },
        ];
        mark(
            &mut generations,
            Some("/nix/store/b"),
            Some("/nix/store/a"),
            Some(7),
        );
        assert!(!generations[0].current);
        assert!(generations[0].booted);
        assert!(generations[0].boot_default);
        assert!(generations[1].current);
        assert!(!generations[1].booted);
    }

    #[test]
    fn boot_default_reads_default_then_entries_variable() {
        let fixture = TempDir::new("efivars");
        let efivars = fixture.dir("efivars");
        let entries =
            efi_strings_payload(&["nixos-generation-88.conf", "nixos-generation-87.conf"]);
        fs::write(efivars.join("LoaderEntries-edd"), entries).unwrap();
        let (generation, warning) = boot_default_generation(&efivars);
        assert_eq!(generation, Some(88));
        assert!(warning.is_none());

        // LoaderEntryDefault wins over the list order.
        let default = efi_strings_payload(&["nixos-generation-87.conf"]);
        fs::write(efivars.join("LoaderEntryDefault-edd"), default).unwrap();
        assert_eq!(boot_default_generation(&efivars).0, Some(87));

        // A non-EFI host is not a warning.
        assert_eq!(
            boot_default_generation(&fixture.child("no-efi")),
            (None, None)
        );
    }

    #[test]
    fn boot_default_warns_when_loader_data_cannot_be_used() {
        let fixture = TempDir::new("efivars-unusable");
        let efivars = fixture.dir("efivars");
        fs::write(efivars.join("LoaderEntryDefault-edd"), vec![0, 0, 0, 0]).unwrap();
        fs::write(efivars.join("LoaderEntries-edd"), vec![0, 0]).unwrap();
        let (generation, warning) = boot_default_generation(&efivars);
        assert_eq!(generation, None);
        assert!(warning.is_some());
    }
}
