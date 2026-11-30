//! Temporary-directory fixtures for the unit tests. Never touches the real host:
//! every generation, GC root and lock file used by tests lives below one of these
//! directories and is removed on drop.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(label: &str) -> Self {
        let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "mayon-nix-test-{}-{counter}-{label}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create fixture directory");
        Self { path }
    }

    pub fn child(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    pub fn dir(&self, name: &str) -> PathBuf {
        let path = self.child(name);
        fs::create_dir_all(&path).expect("create fixture subdirectory");
        path
    }

    pub fn symlink(&self, name: &str, target: &Path) -> PathBuf {
        let path = self.child(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create symlink parent");
        }
        std::os::unix::fs::symlink(target, &path).expect("create fixture symlink");
        path
    }

    pub fn file(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.child(name);
        fs::write(&path, contents).expect("write fixture file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
