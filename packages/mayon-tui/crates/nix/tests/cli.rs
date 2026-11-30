//! End-to-end checks of the `mayon-nix` binary against temporary fixtures.
//!
//! The binary is spawned with every real host path overridden, so these tests
//! never read `/nix`, `/run`, `/sys` or the repository they run from.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

use serde_json::Value;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("mayon-nix-cli-{}-{counter}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    fn child(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn dir(&self, name: &str) -> PathBuf {
        let path = self.child(name);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn symlink(&self, name: &str, target: &Path) -> PathBuf {
        let path = self.child(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(target, &path).unwrap();
        path
    }

    fn file(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.child(name);
        fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn efi_payload(strings: &[&str]) -> Vec<u8> {
    let mut payload = vec![0_u8; 4];
    for string in strings {
        for unit in string.encode_utf16() {
            payload.extend_from_slice(&unit.to_le_bytes());
        }
        payload.extend_from_slice(&[0, 0]);
    }
    payload
}

fn flake_lock() -> String {
    serde_json::json!({
        "nodes": {
            "root": { "inputs": { "nixpkgs": "nixpkgs_3" } },
            "nixpkgs_3": {
                "locked": {
                    "lastModified": 1795370043,
                    "narHash": "sha256-fixture",
                    "owner": "NixOS",
                    "repo": "nixpkgs",
                    "rev": "0dc498b9f5f4c0760000000000000000000000",
                    "type": "github"
                }
            }
        },
        "root": "root",
        "version": 7
    })
    .to_string()
}

/// A self-consistent fixture root plus the argument list that injects it.
fn fixture_arguments() -> (Fixture, Vec<String>) {
    let fixture = Fixture::new();
    let new_system = fixture.dir("systems/new");
    let old_system = fixture.dir("systems/old");
    let profiles = fixture.dir("profiles");
    fixture.symlink("profiles/system-7-link", &new_system);
    fixture.symlink("profiles/system-3-link", &old_system);
    fixture.symlink("current-system", &new_system);
    fixture.symlink("booted-system", &old_system);

    let home_profiles = fixture.dir("home-profiles");
    let home_target = fixture.dir("home-target");
    fixture.symlink("home-profiles/home-manager-1-link", &home_target);
    fixture.symlink("home-profiles/home-manager", &home_target);
    fixture.symlink("current-home", &home_target);

    let efivars = fixture.dir("efivars");
    fs::write(
        efivars.join("LoaderEntries-fixture"),
        efi_payload(&["nixos-generation-7.conf", "nixos-generation-3.conf"]),
    )
    .unwrap();

    let gcroots = fixture.dir("gcroots");
    fixture.symlink("gcroots/auto/aaaa", &new_system);
    fixture.symlink("gcroots/current-system", &new_system);

    let lock = fixture.file("flake.lock", &flake_lock());

    let arguments = vec![
        "--json".to_owned(),
        "--system-profiles".to_owned(),
        profiles.display().to_string(),
        "--home-profiles".to_owned(),
        home_profiles.display().to_string(),
        "--home-current".to_owned(),
        fixture.child("current-home").display().to_string(),
        "--gcroots".to_owned(),
        gcroots.display().to_string(),
        "--efivars".to_owned(),
        efivars.display().to_string(),
        "--current-system".to_owned(),
        fixture.child("current-system").display().to_string(),
        "--booted-system".to_owned(),
        fixture.child("booted-system").display().to_string(),
        "--flake-lock".to_owned(),
        lock.display().to_string(),
    ];
    (fixture, arguments)
}

fn binary_output(arguments: &[String]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_mayon-nix"))
        .args(arguments)
        .output()
        .expect("run mayon-nix")
}

#[test]
fn help_and_version_explain_the_surface() {
    let help = binary_output(&["--help".to_owned()]);
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("Usage: mayon-nix [OPTIONS]"), "{text}");
    assert!(text.contains("--system-profiles"), "{text}");
    assert!(text.contains("--json"), "{text}");

    let version = binary_output(&["--version".to_owned()]);
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        format!("mayon-nix {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn json_report_has_the_stable_structure_without_touching_the_host() {
    let (fixture, arguments) = fixture_arguments();
    let output = binary_output(&arguments);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).expect("valid JSON report");
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
    assert!(report["generated_at"].is_number());
    assert_eq!(report["system"]["current"], 7);
    assert_eq!(report["system"]["boot_default"], 7);
    assert_eq!(report["system"]["booted"], 3);
    assert_eq!(report["system"]["generations"].as_array().unwrap().len(), 2);
    assert_eq!(report["system"]["generations"][0]["number"], 7);
    assert_eq!(report["system"]["generations"][0]["current"], true);
    assert_eq!(report["system"]["generations"][1]["number"], 3);
    assert_eq!(report["home_manager"]["current"], 1);
    assert_eq!(
        report["home_manager"]["generations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(report["store"]["gc_roots"].as_array().unwrap().len(), 2);
    // Fixture paths are outside the Nix store, so no nix probe runs.
    assert_eq!(report["store"]["reachable_bytes"], Value::Null);
    assert_eq!(report["flake"]["found"], true);
    assert_eq!(report["flake"]["inputs"][0]["name"], "nixpkgs");
    assert_eq!(report["flake"]["inputs"][0]["rev7"], "0dc498b");
    assert!(report["warnings"].is_array());
    // The fixture lock path is the only flake source, never the repository one.
    assert_eq!(
        report["flake"]["lock_path"].as_str().unwrap(),
        fixture.child("flake.lock").display().to_string()
    );
}

#[test]
fn missing_sources_degrade_to_warnings_instead_of_failing() {
    let fixture = Fixture::new();
    let arguments = vec![
        "--json".to_owned(),
        "--system-profiles".to_owned(),
        fixture.child("absent-profiles").display().to_string(),
        "--home-profiles".to_owned(),
        fixture.child("absent-home").display().to_string(),
        "--home-current".to_owned(),
        fixture.child("absent-home-current").display().to_string(),
        "--gcroots".to_owned(),
        fixture.child("absent-gcroots").display().to_string(),
        "--efivars".to_owned(),
        fixture.child("absent-efivars").display().to_string(),
        "--current-system".to_owned(),
        fixture.child("absent-current").display().to_string(),
        "--booted-system".to_owned(),
        fixture.child("absent-booted").display().to_string(),
        "--flake-lock".to_owned(),
        fixture.child("absent-flake.lock").display().to_string(),
    ];
    let output = binary_output(&arguments);
    assert!(output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["system"]["generations"].as_array().unwrap().len(), 0);
    assert_eq!(report["system"]["current"], Value::Null);
    assert_eq!(
        report["home_manager"]["generations"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(report["flake"]["found"], false);
    assert_eq!(report["store"]["gc_roots"].as_array().unwrap().len(), 0);
    let warnings = report["warnings"].as_array().unwrap();
    assert!(!warnings.is_empty());
}

#[test]
fn invalid_arguments_exit_with_64() {
    let output = binary_output(&["--gcroots".to_owned()]);
    assert_eq!(output.status.code(), Some(64));
    assert!(!output.stderr.is_empty());
    let output = binary_output(&["stray".to_owned()]);
    assert_eq!(output.status.code(), Some(64));
}
