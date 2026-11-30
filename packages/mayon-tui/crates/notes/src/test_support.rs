//! Temporary fixture helpers shared by the unit tests.
//!
//! Tests never touch the user's real vault or config: every fixture lives under
//! the process temp directory and is removed on drop, including on panic.

use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, UNIX_EPOCH},
};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// A unique temporary directory that removes itself on drop.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(label: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("mayon-notes-{label}-{}-{id}", std::process::id()));
        fs::create_dir_all(&path).expect("create fixture directory");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn join(&self, relative: &str) -> PathBuf {
        self.path.join(relative)
    }

    pub fn mkdir(&self, relative: &str) -> PathBuf {
        let path = self.join(relative);
        fs::create_dir_all(&path).expect("create fixture subdirectory");
        path
    }

    pub fn write(&self, relative: &str, content: &str) -> PathBuf {
        self.write_with_mtime(relative, content, 1_700_000_000)
    }

    /// Write a file and pin its modification time so mtime ordering is
    /// deterministic on filesystems with coarse timestamps.
    pub fn write_with_mtime(&self, relative: &str, content: &str, seconds: u64) -> PathBuf {
        let path = self.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create fixture parent");
        }
        fs::write(&path, content).expect("write fixture file");
        let file = fs::File::options()
            .write(true)
            .open(&path)
            .expect("reopen fixture file");
        file.set_times(
            fs::FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(seconds)),
        )
        .expect("set fixture mtime");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
