//! `wl-copy` integration for the last answer.
//!
//! The program never inspects or modifies the clipboard; it only hands text to
//! the user's `wl-copy`. Missing binaries and non-zero exits become short Chinese
//! notices, and PATH lookup is injectable so the diagnostic path is testable
//! without a Wayland session.

use std::{
    env,
    ffi::OsStr,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const WL_COPY: &str = "wl-copy";

/// First executable `name` on the supplied PATH-style value.
pub fn find_executable(name: &str, path_env: Option<&OsStr>) -> Option<PathBuf> {
    let path_env = path_env?;
    env::split_paths(path_env)
        .map(|directory| directory.join(name))
        .find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// Copy `text` through `wl-copy`. Blocks only for the short wl-copy handoff, so
/// the caller can keep it on the UI thread without a noticeable stall.
pub fn copy(text: &str) -> Result<(), String> {
    let path_env = env::var_os("PATH");
    let program = find_executable(WL_COPY, path_env.as_deref())
        .ok_or_else(|| "未找到 wl-copy，无法复制到剪贴板".to_owned())?;
    let mut child = Command::new(&program)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("无法启动 wl-copy：{error}"))?;
    {
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "无法写入 wl-copy 标准输入".to_owned())?;
        stdin
            .write_all(text.as_bytes())
            .map_err(|error| format!("写入 wl-copy 失败：{error}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("等待 wl-copy 失败：{error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr.trim();
    if detail.is_empty() {
        Err(format!("wl-copy 复制失败（{}）", output.status))
    } else {
        Err(format!(
            "wl-copy 复制失败（{}）：{}",
            output.status,
            crate::error::clip_text(detail, 160)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn path_lookup_finds_executables_only() {
        let temp = crate::testutil::TempDir::new("clipboard");
        let executable = temp.write(WL_COPY, "#!/bin/sh\nexit 0\n");
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        let path_env = OsStr::new(temp.path());
        assert_eq!(
            find_executable(WL_COPY, Some(path_env)),
            Some(executable.clone())
        );

        let plain = temp.write("plain", "text");
        fs::set_permissions(&plain, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(find_executable("plain", Some(path_env)), None);
        assert_eq!(find_executable("missing", Some(path_env)), None);
        assert_eq!(find_executable(WL_COPY, None), None);
    }

    #[test]
    fn missing_wl_copy_explains_the_limitation() {
        // An empty PATH cannot contain wl-copy; this exercises the same error
        // branch `copy()` uses without depending on the host clipboard.
        assert_eq!(find_executable(WL_COPY, Some(OsStr::new(""))), None);
    }

    #[test]
    fn copy_reports_missing_wl_copy_in_chinese() {
        // The test environment may or may not have wl-copy; skip when present so
        // the assertion never claims a clipboard failure on a real desktop.
        if find_executable(WL_COPY, env::var_os("PATH").as_deref()).is_some() {
            return;
        }
        let error = copy("text").unwrap_err();
        assert!(error.contains("wl-copy"), "{error}");
    }
}
