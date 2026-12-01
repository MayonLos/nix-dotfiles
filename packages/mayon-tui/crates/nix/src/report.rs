//! Assemble the read-only overview snapshot and its stable JSON document.
//!
//! [`collect`] only reads cheap filesystem links; the two optional probes
//! (generation closure sizes and the reachable store size) are separate so the
//! TUI can show the first frame immediately. [`build_report`] runs everything and
//! is what `--json` prints.

use serde::Serialize;
use std::collections::BTreeMap;

use crate::{
    cli::Options,
    flake::{self, FlakeReport},
    profiles::{self, Generation, Kind},
    store::{self, GcRoot, StorePathSize},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub hostname: Option<String>,
    pub system_generations: Vec<Generation>,
    pub home_generations: Vec<Generation>,
    pub current_generation: Option<u64>,
    pub boot_default_generation: Option<u64>,
    pub booted_generation: Option<u64>,
    pub gcroots: Vec<GcRoot>,
    pub flake: FlakeReport,
    pub warnings: Vec<String>,
}

impl Snapshot {
    /// Every generation the current page can list, in display order: all system
    /// generations newest first, then the Home Manager ones.
    pub fn all_generations(&self) -> impl Iterator<Item = &Generation> {
        self.system_generations
            .iter()
            .chain(self.home_generations.iter())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SystemReport {
    pub current: Option<u64>,
    pub boot_default: Option<u64>,
    pub booted: Option<u64>,
    pub generations: Vec<Generation>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HomeManagerReport {
    pub current: Option<u64>,
    pub generations: Vec<Generation>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct StoreReport {
    pub gc_roots: Vec<GcRoot>,
    pub reachable_bytes: Option<u64>,
    pub reachable_paths: Option<usize>,
    pub largest: Vec<StorePathSize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Report {
    pub version: &'static str,
    pub generated_at: i64,
    pub hostname: Option<String>,
    pub system: SystemReport,
    pub home_manager: HomeManagerReport,
    pub store: StoreReport,
    pub flake: FlakeReport,
    pub warnings: Vec<String>,
}

/// Cheap snapshot: only generation links, GC root symlinks and the lock file.
pub fn collect(options: &Options) -> Snapshot {
    let mut warnings = Vec::new();
    let mut system_generations =
        profiles::scan(&options.system_profiles, Kind::System, true, &mut warnings);
    let current_store = profiles::resolve_link(&options.current_system);
    let booted_store = profiles::resolve_link(&options.booted_system);
    let (boot_default, boot_warning) = profiles::boot_default_generation(&options.efivars);
    if let Some(warning) = boot_warning {
        warnings.push(warning);
    }
    profiles::mark(
        &mut system_generations,
        current_store.as_deref(),
        booted_store.as_deref(),
        boot_default,
    );
    let current_generation = system_generations
        .iter()
        .find(|generation| generation.current)
        .and_then(|generation| generation.number);
    let booted_generation = system_generations
        .iter()
        .find(|generation| generation.booted)
        .and_then(|generation| generation.number);

    let home_generations =
        profiles::home_generations(&options.home_profiles, &options.home_current, &mut warnings);
    let gcroots = store::scan_gc_roots(&options.gcroots, &mut warnings);
    let (flake, flake_warnings) = flake::read(options.flake_lock_path().as_deref());
    warnings.extend(flake_warnings);

    Snapshot {
        hostname: hostname(),
        system_generations,
        home_generations,
        current_generation,
        boot_default_generation: boot_default,
        booted_generation,
        gcroots,
        flake,
        warnings,
    }
}

/// Apply closure sizes from `nix path-info -S` to the generations.
pub fn apply_generation_sizes(snapshot: &mut Snapshot, sizes: &BTreeMap<String, u64>) {
    for generation in snapshot
        .system_generations
        .iter_mut()
        .chain(snapshot.home_generations.iter_mut())
    {
        if let Some(size) = generation
            .store_path
            .as_deref()
            .and_then(|path| sizes.get(path))
        {
            generation.closure_size = Some(*size);
        }
    }
}

/// Full report, including both optional nix probes. Used by `--json`.
pub fn build_report(options: &Options) -> Report {
    let mut snapshot = collect(options);
    let mut warnings = std::mem::take(&mut snapshot.warnings);

    let paths = snapshot
        .all_generations()
        .filter_map(|generation| generation.store_path.clone())
        .collect::<Vec<_>>();
    let (sizes, probe) = probe_concurrently(&paths, &snapshot.gcroots);
    match sizes {
        Ok(sizes) => apply_generation_sizes(&mut snapshot, &sizes),
        Err(error) => warnings.push(error),
    }

    let (probe, store_warnings) = probe;
    warnings.extend(store_warnings);
    let home_current = snapshot
        .home_generations
        .iter()
        .find(|generation| generation.current)
        .and_then(|generation| generation.number);

    Report {
        version: VERSION,
        generated_at: profiles::now_epoch(),
        hostname: snapshot.hostname,
        system: SystemReport {
            current: snapshot.current_generation,
            boot_default: snapshot.boot_default_generation,
            booted: snapshot.booted_generation,
            generations: snapshot.system_generations,
        },
        home_manager: HomeManagerReport {
            current: home_current,
            generations: snapshot.home_generations,
        },
        store: StoreReport {
            gc_roots: snapshot.gcroots,
            reachable_bytes: probe.as_ref().map(|probe| probe.reachable_bytes),
            reachable_paths: probe.as_ref().map(|probe| probe.reachable_paths),
            largest: probe.map_or_else(Vec::new, |probe| probe.largest),
        },
        flake: snapshot.flake,
        warnings,
    }
}

fn hostname() -> Option<String> {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}

/// Generation closure sizes keyed by store path.
type GenerationSizes = Result<BTreeMap<String, u64>, String>;
/// Reachable-store estimate plus the warnings from the store probe.
type StoreProbeResult = (Option<store::StoreProbe>, Vec<String>);

/// Run both read-only probes at once. Each one is dominated by `nix` process
/// startup and they share no state, so the JSON report finishes in about the
/// slower probe instead of their sum. A panic in one probe degrades to its
/// warning instead of losing the other result.
fn probe_concurrently(
    generation_paths: &[String],
    roots: &[GcRoot],
) -> (GenerationSizes, StoreProbeResult) {
    std::thread::scope(|scope| {
        let sizes = scope.spawn(|| store::probe_generation_sizes(generation_paths));
        let probe = scope.spawn(|| store::probe_store(roots));
        (
            sizes
                .join()
                .unwrap_or_else(|_| Err("生成 closure 大小探测失败".to_owned())),
            probe.join().unwrap_or_else(|_| {
                (
                    None,
                    vec!["store 估算探测失败；可重试或查看 nix path-info 输出".to_owned()],
                )
            }),
        )
    })
}

/// `2026-11-29 21:14` in the local time zone, or `—` when unknown.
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

/// Human readable size, or an ellipsis while the optional probe is still loading.
pub fn size_label(size: Option<u64>, loading: bool) -> String {
    match size {
        Some(bytes) => mayon_ui::theme::bytes(bytes),
        None if loading => "…".to_owned(),
        None => "—".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use std::fs;

    fn options_with_fixture(fixture: &TempDir) -> Options {
        let profiles = fixture.dir("profiles");
        let system_a = fixture.dir("systems/a");
        let system_b = fixture.dir("systems/b");
        fixture.symlink("profiles/system-3-link", &system_a);
        fixture.symlink("profiles/system-7-link", &system_b);
        fixture.symlink("profiles/system", &system_b);
        fixture.symlink("current-system", &system_b);
        fixture.symlink("booted-system", &system_a);

        let home_profiles = fixture.dir("home-profiles");
        let home_target = fixture.dir("home-target");
        fixture.symlink("home-profiles/home-manager-1-link", &home_target);
        fixture.symlink("home-profiles/home-manager", &home_target);
        fixture.symlink("current-home", &home_target);

        let efivars = fixture.dir("efivars");
        fs::write(
            efivars.join("LoaderEntries-fixture"),
            profiles::efi_strings_payload(&["nixos-generation-7.conf", "nixos-generation-3.conf"]),
        )
        .unwrap();

        let gcroots = fixture.dir("gcroots");
        let auto = fixture.dir("gcroots/auto");
        fixture.symlink("gcroots/auto/aaaa", &system_b);
        fixture.symlink("gcroots/current-system", &system_b);
        let _ = auto;

        let lock = fixture.file(
            "flake.lock",
            &crate::flake::fixture_lock(&[
                ("nixpkgs", "0123456789abcdef", 1795370043),
                ("home-manager", "fedcba9876543210", 1795325060),
            ]),
        );

        Options {
            json: false,
            system_profiles: profiles,
            home_profiles,
            home_current: fixture.child("current-home"),
            gcroots,
            efivars,
            current_system: fixture.child("current-system"),
            booted_system: fixture.child("booted-system"),
            flake_lock: Some(lock),
        }
    }

    #[test]
    fn snapshot_marks_current_booted_and_boot_default() {
        let fixture = TempDir::new("report");
        let snapshot = collect(&options_with_fixture(&fixture));
        assert_eq!(
            snapshot
                .system_generations
                .iter()
                .map(|generation| generation.number)
                .collect::<Vec<_>>(),
            [Some(7), Some(3)]
        );
        assert_eq!(snapshot.current_generation, Some(7));
        assert_eq!(snapshot.booted_generation, Some(3));
        assert_eq!(snapshot.boot_default_generation, Some(7));
        assert_eq!(snapshot.home_generations.len(), 1);
        assert_eq!(snapshot.home_generations[0].number, Some(1));
        assert_eq!(snapshot.gcroots.len(), 2);
        assert!(snapshot.flake.found);
        assert_eq!(snapshot.flake.inputs.len(), 2);
        assert!(snapshot.warnings.is_empty(), "{:?}", snapshot.warnings);
    }

    #[test]
    fn report_json_has_the_stable_shape() {
        let fixture = TempDir::new("report-json");
        let report = build_report(&options_with_fixture(&fixture));
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(value["version"], VERSION);
        assert!(value["generated_at"].is_number());
        assert_eq!(value["system"]["current"], 7);
        assert_eq!(value["system"]["booted"], 3);
        assert_eq!(value["system"]["boot_default"], 7);
        assert_eq!(value["system"]["generations"][0]["number"], 7);
        assert_eq!(value["system"]["generations"][0]["current"], true);
        assert_eq!(value["home_manager"]["current"], 1);
        assert_eq!(value["home_manager"]["generations"][0]["number"], 1);
        assert_eq!(value["store"]["reachable_bytes"], serde_json::Value::Null);
        assert_eq!(value["store"]["reachable_paths"], serde_json::Value::Null);
        assert_eq!(value["store"]["gc_roots"].as_array().unwrap().len(), 2);
        assert_eq!(value["flake"]["found"], true);
        assert_eq!(value["flake"]["version"], 7);
        assert_eq!(value["flake"]["inputs"][0]["name"], "home-manager");
        assert_eq!(value["flake"]["inputs"][1]["rev7"], "0123456");
        assert!(value["warnings"].is_array());
        // Fixture paths are not store paths, so the generators are never sized
        // and no nix process is spawned.
        assert_eq!(
            value["system"]["generations"][0]["closure_size"],
            serde_json::Value::Null
        );
    }

    #[test]
    fn concurrent_probes_keep_both_results() {
        let fixture = TempDir::new("report-concurrent");
        let snapshot = collect(&options_with_fixture(&fixture));
        let paths = snapshot
            .all_generations()
            .filter_map(|generation| generation.store_path.clone())
            .collect::<Vec<_>>();
        let (sizes, (probe, warnings)) = probe_concurrently(&paths, &snapshot.gcroots);
        // Fixture paths are not store paths, so neither probe spawns `nix`:
        // sizes stay empty and the store probe reports its skip warning.
        assert!(sizes.unwrap().is_empty());
        assert!(probe.is_none());
        assert!(!warnings.is_empty());
    }

    #[test]
    fn apply_generation_sizes_matches_by_store_path() {
        let fixture = TempDir::new("sizes");
        let mut snapshot = collect(&options_with_fixture(&fixture));
        let mut sizes = BTreeMap::new();
        let store_path = snapshot.system_generations[0].store_path.clone().unwrap();
        sizes.insert(store_path, 4096);
        apply_generation_sizes(&mut snapshot, &sizes);
        assert_eq!(snapshot.system_generations[0].closure_size, Some(4096));
        assert_eq!(snapshot.system_generations[1].closure_size, None);
    }

    #[test]
    fn labels_format_availability() {
        assert_eq!(size_label(None, true), "…");
        assert_eq!(size_label(None, false), "—");
        assert!(size_label(Some(1024), false).contains("KiB"));
        assert_eq!(timestamp_label(None), "—");
        assert!(!timestamp_label(Some(1_795_370_043)).is_empty());
    }
}
