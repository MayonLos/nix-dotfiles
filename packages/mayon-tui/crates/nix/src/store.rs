//! GC roots and the reachable store size estimate.
//!
//! `nix path-info --all` is too expensive for an overview, so the estimate is
//! computed the other way around: take every store path reachable from the GC
//! roots (`nix path-info -r --size` returns the union closure), deduplicate by
//! path and sum the NAR sizes. That is the part of the store a GC would keep,
//! i.e. the "reachable store size". Only read-only `nix path-info` runs.

use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use crate::cli::is_store_path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GcRoot {
    /// `auto`, `named` (`booted-system`, `current-system`, …) or `per-user`.
    pub kind: String,
    pub name: String,
    /// Raw symlink target, which may itself be a profile link.
    pub target: Option<String>,
    /// Fully resolved target when it points into the store.
    pub store_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StorePathSize {
    pub path: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StoreProbe {
    pub reachable_bytes: u64,
    pub reachable_paths: usize,
    /// Largest individual paths, for the store page detail.
    pub largest: Vec<StorePathSize>,
}

/// List the GC roots below `directory`. Missing directories and unreadable
/// entries become warnings; the rest of the scan still reports.
pub fn scan_gc_roots(directory: &Path, warnings: &mut Vec<String>) -> Vec<GcRoot> {
    let mut roots = Vec::new();
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) => {
            warnings.push(format!(
                "无法读取 GC roots 目录 {}: {error}",
                directory.display()
            ));
            return roots;
        }
    };
    let mut paths = entries
        .flatten()
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    paths.sort();
    for path in paths {
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        // Named roots are symlinks to directories, so the link check must come
        // before `is_dir()` (which follows the link).
        let is_symlink =
            fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.file_type().is_symlink());
        if is_symlink {
            roots.push(gc_root("named", &name, &path));
        } else if path.is_dir() {
            match name.as_str() {
                "auto" => roots.extend(scan_auto_roots(&path)),
                "per-user" => roots.extend(scan_per_user_roots(&path)),
                _ => {}
            }
        }
    }
    roots
}

fn scan_auto_roots(directory: &Path) -> Vec<GcRoot> {
    let mut roots = Vec::new();
    let Ok(entries) = fs::read_dir(directory) else {
        return roots;
    };
    let mut paths = entries
        .flatten()
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    paths.sort();
    for path in paths {
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        roots.push(gc_root("auto", &name, &path));
    }
    roots
}

fn scan_per_user_roots(directory: &Path) -> Vec<GcRoot> {
    let mut roots = Vec::new();
    let Ok(entries) = fs::read_dir(directory) else {
        return roots;
    };
    let mut users = entries
        .flatten()
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    users.sort();
    for user in users {
        let user_name = user
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let Ok(entries) = fs::read_dir(&user) else {
            continue;
        };
        let mut paths = entries
            .flatten()
            .map(|entry| entry.path())
            .collect::<Vec<_>>();
        paths.sort();
        for path in paths {
            let name = path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            roots.push(gc_root("per-user", &format!("{user_name}/{name}"), &path));
        }
    }
    roots
}

fn gc_root(kind: &str, name: &str, path: &Path) -> GcRoot {
    let target = fs::read_link(path)
        .ok()
        .map(|target| target.display().to_string());
    let store_path = fs::canonicalize(path)
        .ok()
        .filter(|resolved| is_store_path(resolved))
        .and_then(|resolved| resolved.to_str().map(str::to_owned));
    GcRoot {
        kind: kind.to_owned(),
        name: name.to_owned(),
        target,
        store_path,
    }
}

/// Closure sizes for the named store paths, keyed by store path. Missing or
/// non-store paths are skipped, so fixtures never invoke nix.
pub fn probe_generation_sizes(paths: &[String]) -> Result<BTreeMap<String, u64>, String> {
    let targets = paths
        .iter()
        .filter(|path| is_store_path(Path::new(path)) && Path::new(path).exists())
        .cloned()
        .collect::<BTreeSet<_>>();
    if targets.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut arguments = vec!["path-info", "-S"];
    arguments.extend(targets.iter().map(String::as_str));
    let output = run_nix(&arguments)?;
    Ok(parse_size_lines(&output))
}

/// Reachable store size from the GC roots. `None` means no nix probe was useful;
/// the warning explains why.
pub fn probe_store(roots: &[GcRoot]) -> (Option<StoreProbe>, Vec<String>) {
    let mut warnings = Vec::new();
    let targets = roots
        .iter()
        .filter_map(|root| root.store_path.as_deref())
        .filter(|path| is_store_path(Path::new(path)))
        .collect::<BTreeSet<_>>();
    if targets.is_empty() {
        warnings.push("GC roots 里没有可读的 store 路径，跳过 store 估算".to_owned());
        return (None, warnings);
    }
    let mut arguments = vec!["path-info", "-r", "--size"];
    arguments.extend(targets.iter().copied());
    let output = match run_nix(&arguments) {
        Ok(output) => output,
        Err(error) => {
            warnings.push(error);
            return (None, warnings);
        }
    };
    let sizes = parse_size_lines(&output);
    if sizes.is_empty() {
        warnings.push("nix path-info 没有返回 store 路径，跳过 store 估算".to_owned());
        return (None, warnings);
    }
    match StoreProbe::from_sizes(sizes) {
        Some(probe) => (Some(probe), warnings),
        None => {
            warnings.push("store 估算为空，跳过".to_owned());
            (None, warnings)
        }
    }
}

impl StoreProbe {
    fn from_sizes(sizes: BTreeMap<String, u64>) -> Option<Self> {
        if sizes.is_empty() {
            return None;
        }
        let reachable_bytes = sizes.values().copied().sum();
        let mut largest = sizes
            .iter()
            .map(|(path, bytes)| StorePathSize {
                path: path.clone(),
                bytes: *bytes,
            })
            .collect::<Vec<_>>();
        largest.sort_by_key(|path| std::cmp::Reverse(path.bytes));
        largest.truncate(10);
        Some(Self {
            reachable_bytes,
            reachable_paths: sizes.len(),
            largest,
        })
    }
}

/// Parse `nix path-info` output lines: a store path, optional padding spaces and
/// the size in bytes. With `-S` the size is the closure size, with `-r --size`
/// it is the NAR size of each closure member.
pub fn parse_size_lines(text: &str) -> BTreeMap<String, u64> {
    let mut sizes = BTreeMap::new();
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        let (Some(path), Some(bytes)) = (fields.next(), fields.next()) else {
            continue;
        };
        if let Ok(bytes) = bytes.parse::<u64>() {
            sizes.insert(path.to_owned(), bytes);
        }
    }
    sizes
}

fn run_nix(arguments: &[&str]) -> Result<String, String> {
    let output = std::process::Command::new("nix")
        .args(["--extra-experimental-features", "nix-command flakes"])
        .args(arguments)
        .output()
        .map_err(|error| format!("无法执行 nix path-info: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = stderr
            .lines()
            .find(|line| !line.trim().is_empty())
            .map_or_else(String::new, |line| line.trim().to_owned());
        return Err(if line.is_empty() {
            format!("nix path-info 失败（{}）", output.status)
        } else {
            format!("nix path-info 失败: {line}")
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Fixture helper: a store-like path under the current store directory.
pub fn store_like_path(name: &str) -> PathBuf {
    let store = std::env::var("NIX_STORE_DIR").unwrap_or_else(|_| "/nix/store".to_owned());
    PathBuf::from(store).join(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn size_lines_parse_and_deduplicate() {
        let text = "\
/nix/store/a\t1234
/nix/store/b                          56
/nix/store/a\t1234
not-a-path
";
        let sizes = parse_size_lines(text);
        assert_eq!(sizes.len(), 2);
        assert_eq!(sizes.get("/nix/store/a"), Some(&1234));
        assert_eq!(sizes.get("/nix/store/b"), Some(&56));
    }

    #[test]
    fn store_probe_sums_and_keeps_the_largest_paths() {
        let mut sizes = BTreeMap::new();
        for index in 0..12_u64 {
            sizes.insert(format!("/nix/store/path-{index}"), (index + 1) * 1024);
        }
        let probe = StoreProbe::from_sizes(sizes).unwrap();
        assert_eq!(probe.reachable_paths, 12);
        assert_eq!(probe.reachable_bytes, (1..=12).sum::<u64>() * 1024);
        assert_eq!(probe.largest.len(), 10);
        assert_eq!(probe.largest[0].bytes, 12 * 1024);
        assert_eq!(probe.largest[0].path, "/nix/store/path-11");
    }

    #[test]
    fn fixture_gc_roots_are_listed_by_kind() {
        let fixture = TempDir::new("gcroots");
        let roots = fixture.dir("gcroots");
        fixture.dir("gcroots/auto");
        let target_a = fixture.dir("target-a");
        let target_b = fixture.dir("target-b");
        fixture.symlink("gcroots/auto/aaaa", &target_a);
        fixture.symlink("gcroots/auto/bbbb", &target_b);
        fixture.symlink("gcroots/current-system", &target_a);
        fixture.symlink("gcroots/booted-system", &target_b);
        let per_user = fixture.dir("gcroots/per-user/mayon");
        fixture.symlink("gcroots/per-user/mayon/profile", &target_b);
        let _ = per_user;

        let mut warnings = Vec::new();
        let listed = scan_gc_roots(&roots, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(listed.len(), 5);
        assert_eq!(
            listed.iter().find(|root| root.name == "aaaa").unwrap().kind,
            "auto"
        );
        assert_eq!(
            listed
                .iter()
                .find(|root| root.name == "current-system")
                .unwrap()
                .kind,
            "named"
        );
        assert_eq!(
            listed
                .iter()
                .find(|root| root.name == "mayon/profile")
                .unwrap()
                .kind,
            "per-user"
        );
        // Fixture targets are not store paths, so no nix probe is attempted.
        let (probe, warnings) = probe_store(&listed);
        assert!(probe.is_none());
        assert!(!warnings.is_empty());
    }

    #[test]
    fn missing_gc_roots_directory_warns() {
        let fixture = TempDir::new("gcroots-missing");
        let mut warnings = Vec::new();
        assert!(scan_gc_roots(&fixture.child("absent"), &mut warnings).is_empty());
        assert_eq!(warnings.len(), 1);
        let (probe, probe_warnings) = probe_store(&[]);
        assert!(probe.is_none());
        assert_eq!(probe_warnings.len(), 1);
    }
}
