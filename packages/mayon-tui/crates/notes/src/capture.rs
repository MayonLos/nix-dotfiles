//! The single write operation of this tool: append a capture to the daily note
//! in the configured inbox.
//!
//! Safety rules, covered by tests:
//! - the inbox directory must already exist and be a directory; it is never
//!   created automatically (an unknown path must not become a surprise folder);
//! - the file name is always `YYYY-MM-DD.md`, derived from the clock, never from
//!   user input, so no path traversal is possible;
//! - an existing daily note is appended with a `## HH:MM` section instead of
//!   being overwritten, so the morning's notes are never lost.

use chrono::{DateTime, Local, TimeZone};
use std::{
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    /// File that was created or appended to.
    pub path: PathBuf,
    /// True when an existing daily note was extended.
    pub appended: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureError {
    /// Inbox path does not exist; the app must refuse instead of creating it.
    Missing(PathBuf),
    /// Inbox path exists but is not a directory.
    NotDirectory(PathBuf),
    Empty,
    Io(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(path) => write!(
                formatter,
                "Inbox 目录不存在：{}（不会自动创建）",
                path.display()
            ),
            Self::NotDirectory(path) => {
                write!(formatter, "Inbox 路径不是目录：{}", path.display())
            }
            Self::Empty => formatter.write_str("捕捉内容为空，未写入"),
            Self::Io(detail) => write!(formatter, "{detail}"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// Daily file for `now`, always `YYYY-MM-DD.md`. Generic over the timezone so
/// tests can pin a UTC clock while the app passes local time.
pub fn daily_file<Tz: TimeZone>(inbox: &Path, now: &DateTime<Tz>) -> PathBuf
where
    Tz::Offset: std::fmt::Display,
{
    inbox.join(format!("{}.md", now.format("%Y-%m-%d")))
}

/// Write `text` to the inbox daily note for `now`.
pub fn capture<Tz: TimeZone>(
    inbox: &Path,
    text: &str,
    now: &DateTime<Tz>,
) -> Result<Capture, CaptureError>
where
    Tz::Offset: std::fmt::Display,
{
    let text = text.trim();
    if text.is_empty() {
        return Err(CaptureError::Empty);
    }
    ensure_inbox(inbox)?;
    let path = daily_file(inbox, now);
    match fs::metadata(&path) {
        Ok(metadata) if metadata.is_dir() => Err(CaptureError::NotDirectory(path)),
        Ok(_) => {
            append(&path, text, now)?;
            Ok(Capture {
                path,
                appended: true,
            })
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            create(&path, text, now)?;
            Ok(Capture {
                path,
                appended: false,
            })
        }
        Err(error) => Err(io_error(&path, &error)),
    }
}

fn ensure_inbox(inbox: &Path) -> Result<(), CaptureError> {
    match fs::metadata(inbox) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(CaptureError::NotDirectory(inbox.to_path_buf())),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            Err(CaptureError::Missing(inbox.to_path_buf()))
        }
        Err(error) => Err(CaptureError::Io(format!(
            "无法读取 Inbox {}：{error}",
            inbox.display()
        ))),
    }
}

fn create<Tz: TimeZone>(path: &Path, text: &str, now: &DateTime<Tz>) -> Result<(), CaptureError>
where
    Tz::Offset: std::fmt::Display,
{
    let content = format!("# {}\n\n{text}\n", now.format("%Y-%m-%d"));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => file
            .write_all(content.as_bytes())
            .map_err(|error| io_error(path, &error)),
        // A concurrent capture won the create race: append instead of failing.
        Err(error) if error.kind() == ErrorKind::AlreadyExists => append(path, text, now),
        Err(error) => Err(io_error(path, &error)),
    }
}

fn append<Tz: TimeZone>(path: &Path, text: &str, now: &DateTime<Tz>) -> Result<(), CaptureError>
where
    Tz::Offset: std::fmt::Display,
{
    let existing = fs::read_to_string(path).map_err(|error| io_error(path, &error))?;
    let mut addition = String::new();
    if !existing.is_empty() && !existing.ends_with('\n') {
        addition.push('\n');
    }
    if !existing.trim().is_empty() {
        addition.push('\n');
    }
    addition.push_str(&format!("## {}\n\n{text}\n", now.format("%H:%M")));
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(path)
        .map_err(|error| io_error(path, &error))?;
    file.write_all(addition.as_bytes())
        .map_err(|error| io_error(path, &error))
}

fn io_error(path: &Path, error: &io::Error) -> CaptureError {
    CaptureError::Io(format!("写入 {} 失败：{error}", path.display()))
}

/// Local capture time; kept as a value helper so the UI and tests agree.
pub fn local_now() -> DateTime<Local> {
    Local::now()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use chrono::Utc;

    fn at(day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, day, hour, minute, 0)
            .single()
            .expect("valid UTC fixture time")
    }

    #[test]
    fn missing_inbox_is_refused_without_creating_anything() {
        let fixture = TempDir::new("capture-missing");
        let inbox = fixture.join("Inbox");
        let error = capture(&inbox, "今天学了点东西", &at(30, 14, 32)).unwrap_err();
        assert!(matches!(&error, CaptureError::Missing(path) if *path == inbox));
        assert!(error.to_string().contains("不会自动创建"));
        assert!(!inbox.exists(), "capture must not create the inbox");
    }

    #[test]
    fn a_file_instead_of_a_directory_is_refused() {
        let fixture = TempDir::new("capture-file");
        let inbox = fixture.write("Inbox", "not a directory");
        let error = capture(&inbox, "内容", &at(30, 14, 32)).unwrap_err();
        assert!(matches!(error, CaptureError::NotDirectory(_)));
        assert_eq!(fs::read_to_string(&inbox).unwrap(), "not a directory");
    }

    #[test]
    fn empty_text_is_refused_even_when_the_inbox_exists() {
        let fixture = TempDir::new("capture-empty");
        fixture.mkdir("Inbox");
        let error = capture(&fixture.join("Inbox"), "  \n ", &at(30, 14, 32)).unwrap_err();
        assert_eq!(error, CaptureError::Empty);
        assert!(fs::read_dir(fixture.join("Inbox"))
            .unwrap()
            .next()
            .is_none());
    }

    #[test]
    fn new_daily_note_is_created_with_the_date_header() {
        let fixture = TempDir::new("capture-new");
        let inbox = fixture.mkdir("Inbox");
        let result = capture(&inbox, "第一条捕捉", &at(30, 14, 32)).unwrap();
        assert!(!result.appended);
        assert_eq!(result.path, inbox.join("2026-11-30.md"));
        let content = fs::read_to_string(&result.path).unwrap();
        assert_eq!(content, "# 2026-11-30\n\n第一条捕捉\n");
    }

    #[test]
    fn existing_daily_note_is_appended_with_a_time_section() {
        let fixture = TempDir::new("capture-append");
        let inbox = fixture.mkdir("Inbox");
        let path = inbox.join("2026-11-30.md");
        fs::write(&path, "# 2026-11-30\n\n早上：复习线代\n").unwrap();

        let result = capture(&inbox, "下午：做题", &at(30, 14, 32)).unwrap();
        assert!(result.appended);
        assert_eq!(result.path, path);
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.starts_with("# 2026-11-30\n\n早上：复习线代\n"));
        assert!(content.contains("## 14:32\n\n下午：做题\n"));

        let second = capture(&inbox, "晚上：复盘", &at(30, 21, 5)).unwrap();
        assert!(second.appended);
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("## 21:05\n\n晚上：复盘\n"));
        assert_eq!(content.matches("## ").count(), 2);
    }

    #[test]
    fn appending_handles_a_file_without_a_trailing_newline() {
        let fixture = TempDir::new("capture-no-newline");
        let inbox = fixture.mkdir("Inbox");
        let path = inbox.join("2026-11-30.md");
        fs::write(&path, "# 2026-11-30\n\n没有换行结尾").unwrap();
        capture(&inbox, "追加", &at(30, 9, 0)).unwrap();
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("没有换行结尾\n\n## 09:00\n\n追加\n"));
    }

    #[test]
    fn other_inbox_files_are_untouched() {
        let fixture = TempDir::new("capture-other");
        let inbox = fixture.mkdir("Inbox");
        let other = inbox.join("别的.md");
        fs::write(&other, "不要动我").unwrap();
        capture(&inbox, "捕捉", &at(30, 10, 0)).unwrap();
        assert_eq!(fs::read_to_string(&other).unwrap(), "不要动我");
    }

    #[test]
    fn daily_file_is_clock_derived() {
        let inbox = Path::new("/tmp/vault/Inbox");
        assert_eq!(
            daily_file(inbox, &at(30, 23, 59)),
            PathBuf::from("/tmp/vault/Inbox/2026-11-30.md")
        );
        assert_eq!(local_now().format("%Y-%m-%d").to_string().len(), 10);
    }
}
