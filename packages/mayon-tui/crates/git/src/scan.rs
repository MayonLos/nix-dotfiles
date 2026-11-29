//! Repository discovery below one or more roots.
//!
//! A repository is any directory that contains a `.git` entry; both a normal
//! `.git` directory and the `.git` file used by worktrees and submodules count.
//! The walk is iterative (no recursive stack), never follows symlinked
//! directories (they can loop or duplicate a repository), and stops at `depth`
//! levels below each root. Known build/cache directories are skipped because
//! they only ever contain dependencies, not the user's repositories.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

/// Directory names that never hold a repository worth reporting. `result*` is
/// matched by prefix because Nix creates `result`, `result-bin`, ... siblings.
const NOISE_DIRECTORIES: &[&str] = &[
    "target",
    "node_modules",
    ".direnv",
    ".venv",
    "venv",
    "dist",
    "build",
    ".cache",
];

/// One discovered repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    /// Stable display path. A single root shows only the path relative to that
    /// root (`.` for the root itself); multiple roots prefix the root's
    /// directory name so two roots cannot render identical rows.
    pub display: String,
    /// Canonical repository directory, also the dedupe key.
    pub path: PathBuf,
}

/// Reject roots that cannot be scanned before any work is done, so a typo does
/// not silently produce an empty report.
pub fn validate_roots(roots: &[PathBuf]) -> Result<(), String> {
    for root in roots {
        let metadata = fs::metadata(root)
            .map_err(|error| format!("cannot read root {}: {error}", root.display()))?;
        if !metadata.is_dir() {
            return Err(format!("root is not a directory: {}", root.display()));
        }
    }
    Ok(())
}

/// Discover every repository under `roots`, stopping `depth` levels below each
/// root (`depth` 0 checks only the roots themselves).
pub fn discover(roots: &[PathBuf], depth: usize) -> Vec<Repo> {
    // Repeated roots (the same path given twice, or two spellings resolving to
    // it) must not change the report format; collapse them before deciding
    // whether multiple roots are displayed with a directory prefix.
    let mut canonical_roots: Vec<PathBuf> = Vec::new();
    let mut seen_roots = HashSet::new();
    for root in roots {
        let root = canonical(root);
        if seen_roots.insert(root.clone()) {
            canonical_roots.push(root);
        }
    }
    let labels: Vec<String> = canonical_roots
        .iter()
        .map(|root| root_label(root))
        .collect();
    let multiple = canonical_roots.len() > 1;
    let mut seen = HashSet::new();
    let mut repos = Vec::new();
    for (index, root) in canonical_roots.iter().enumerate() {
        // Iterative depth-first walk; the final sort makes visit order irrelevant.
        let mut pending = vec![(root.clone(), 0usize)];
        while let Some((directory, level)) = pending.pop() {
            if repository_marker(&directory) {
                let path = canonical(&directory);
                if seen.insert(path.clone()) {
                    let display = display_path(multiple, &labels[index], &relative(root, &path));
                    repos.push(Repo { display, path });
                }
            }
            if level >= depth {
                continue;
            }
            let Ok(entries) = fs::read_dir(&directory) else {
                continue;
            };
            for entry in entries.flatten() {
                // `file_type` does not follow symlinks: symlinked directories
                // are skipped instead of risking cycles or duplicates.
                if !entry.file_type().is_ok_and(|file_type| file_type.is_dir()) {
                    continue;
                }
                if is_noise(&entry.file_name()) {
                    continue;
                }
                pending.push((entry.path(), level + 1));
            }
        }
    }
    repos.sort_by(|a, b| a.display.cmp(&b.display).then_with(|| a.path.cmp(&b.path)));
    repos
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn root_label(root: &Path) -> String {
    root.file_name().map_or_else(
        || root.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn repository_marker(directory: &Path) -> bool {
    fs::symlink_metadata(directory.join(".git")).is_ok()
}

fn is_noise(name: &OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    name == ".git" || name.starts_with("result") || NOISE_DIRECTORIES.contains(&name)
}

fn display_path(multiple: bool, label: &str, relative: &str) -> String {
    if !multiple {
        return relative.to_string();
    }
    if relative == "." {
        return label.to_string();
    }
    if label.ends_with(std::path::MAIN_SEPARATOR) {
        format!("{label}{relative}")
    } else {
        format!("{label}{}{relative}", std::path::MAIN_SEPARATOR)
    }
}

/// Path of `path` below `root`; the root itself is `.`.
fn relative(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(stripped) if stripped.as_os_str().is_empty() => ".".to_string(),
        Ok(stripped) => stripped.to_string_lossy().into_owned(),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Minimal self-cleaning temporary directory (the workspace has no test
    /// helper crate and this tool must not add dependencies).
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "mayon-git-scan-{}-{unique}-{label}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temporary root");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn label(&self) -> String {
            root_label(&canonical(&self.path))
        }

        fn directory(&self, relative: &str) -> PathBuf {
            let path = self.path.join(relative);
            fs::create_dir_all(&path).expect("create temp directory");
            path
        }

        fn repository(&self, relative: &str) -> PathBuf {
            let path = self.directory(relative);
            fs::create_dir_all(path.join(".git")).expect("create .git directory");
            path
        }

        fn worktree(&self, relative: &str) -> PathBuf {
            let path = self.directory(relative);
            fs::write(path.join(".git"), "gitdir: /tmp/elsewhere\n")
                .expect("create .git worktree file");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn displays(repos: &[Repo]) -> Vec<&str> {
        repos.iter().map(|repo| repo.display.as_str()).collect()
    }

    #[test]
    fn finds_the_root_and_nested_repositories_sorted_by_display_path() {
        let temp = TempDir::new("nested");
        temp.repository(".");
        temp.repository("zeta");
        temp.repository("alpha/deeper");
        let repos = discover(&[temp.path().to_path_buf()], 3);
        assert_eq!(displays(&repos), [".", "alpha/deeper", "zeta"]);
    }

    #[test]
    fn depth_limits_how_far_the_walk_goes() {
        let temp = TempDir::new("depth");
        temp.repository("one/two/three");
        assert!(discover(&[temp.path().to_path_buf()], 2).is_empty());
        assert_eq!(
            displays(&discover(&[temp.path().to_path_buf()], 3)),
            ["one/two/three"]
        );
    }

    #[test]
    fn depth_zero_checks_only_the_root() {
        let temp = TempDir::new("depth-zero");
        temp.repository(".");
        temp.repository("child");
        assert_eq!(displays(&discover(&[temp.path().to_path_buf()], 0)), ["."]);
    }

    #[test]
    fn noise_directories_are_never_entered() {
        let temp = TempDir::new("noise");
        for noise in NOISE_DIRECTORIES {
            temp.repository(&format!("{noise}/hidden-repo"));
        }
        temp.repository("result");
        temp.repository("result-bin/deep/repo");
        temp.repository("visible");
        let repos = discover(&[temp.path().to_path_buf()], 5);
        assert_eq!(displays(&repos), ["visible"]);
    }

    #[test]
    fn a_git_file_marks_a_worktree_repository() {
        let temp = TempDir::new("worktree");
        temp.worktree("linked");
        let repos = discover(&[temp.path().to_path_buf()], 2);
        assert_eq!(displays(&repos), ["linked"]);
    }

    #[test]
    fn repeated_and_overlapping_roots_deduplicate_on_the_canonical_path() {
        let temp = TempDir::new("dedupe");
        let inner = temp.repository("inner-repo");
        let root = temp.path().to_path_buf();
        // The same root twice collapses before the multiple-root prefix rule.
        assert_eq!(
            displays(&discover(&[root.clone(), root.clone()], 2)),
            ["inner-repo"]
        );
        // An overlapping second root is still a second root: one row, prefixed
        // by the first root that discovered it.
        let overlapping = discover(&[root, inner], 2);
        assert_eq!(overlapping.len(), 1);
        assert_eq!(
            overlapping[0].display,
            format!("{}/inner-repo", temp.label())
        );
    }

    #[test]
    fn multiple_roots_prefix_the_root_directory_name() {
        let first = TempDir::new("roots-a");
        let second = TempDir::new("roots-b");
        first.repository("alpha");
        second.repository("beta");
        let repos = discover(
            &[first.path().to_path_buf(), second.path().to_path_buf()],
            1,
        );
        let mut expected = vec![
            format!("{}/alpha", first.label()),
            format!("{}/beta", second.label()),
        ];
        expected.sort();
        assert_eq!(displays(&repos), expected);
    }

    #[test]
    fn the_root_itself_uses_its_name_in_a_multiple_root_report() {
        let first = TempDir::new("self-a");
        let second = TempDir::new("self-b");
        first.repository(".");
        second.repository(".");
        let repos = discover(
            &[first.path().to_path_buf(), second.path().to_path_buf()],
            0,
        );
        let mut expected = vec![first.label(), second.label()];
        expected.sort();
        assert_eq!(displays(&repos), expected);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_directories_are_not_followed() {
        let temp = TempDir::new("symlink");
        let real = temp.repository("real");
        std::os::unix::fs::symlink(&real, temp.path().join("link")).expect("create symlink");
        assert_eq!(
            displays(&discover(&[temp.path().to_path_buf()], 2)),
            ["real"]
        );
    }

    #[test]
    fn invalid_roots_are_rejected() {
        let temp = TempDir::new("validate");
        assert!(validate_roots(&[temp.path().to_path_buf()]).is_ok());
        assert!(validate_roots(&[temp.path().join("missing")]).is_err());
        let file = temp.path().join("plain-file");
        fs::write(&file, "not a directory").expect("create file");
        assert!(validate_roots(&[file]).is_err());
    }
}
