//! Read-only Obsidian vault index: recursive `*.md` scan sorted by modification
//! time, wikilink extraction and backlink resolution.
//!
//! Nothing here writes to the vault. Hidden entries (`.obsidian`, `.trash`,
//! editor dotfiles) and symlinks are skipped so the list matches what Obsidian
//! shows without following links out of the tree or looping on symlink cycles.

use chrono::{DateTime, Local, TimeZone};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// One markdown note in the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// Absolute path on disk.
    pub path: PathBuf,
    /// Vault-relative display path including the `.md` suffix.
    pub rel: String,
    /// Vault-relative path without the extension, used for display and search.
    pub rel_stem: String,
    /// File name without the extension; the note's title in Obsidian terms.
    pub title: String,
    pub modified: SystemTime,
}

impl Note {
    /// `2026-08-25 20:39` in the local timezone, for the preview header.
    pub fn modified_text(&self) -> String {
        format_modified(self.modified)
    }

    /// `08-25 20:39` for the list's narrow modified column.
    pub fn short_modified(&self) -> String {
        format_modified_with(self.modified, "%m-%d %H:%M")
    }
}

/// Indexed vault. Notes are ordered newest modification first; ties break by
/// path so the list is stable across scans.
#[derive(Clone, Debug)]
pub struct Vault {
    pub root: PathBuf,
    pub notes: Vec<Note>,
}

/// Backlink scan result. Unreadable notes are counted instead of aborting so one
/// bad permission bit cannot hide every other backlink.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Backlinks {
    pub notes: Vec<usize>,
    pub unreadable: usize,
}

/// Recursively scan `root` for markdown files. A missing or non-directory root is
/// an error; unreadable subdirectories are skipped per entry by the caller's IO
/// error handling.
pub fn scan(root: &Path) -> Result<Vault, String> {
    let metadata = fs::metadata(root)
        .map_err(|error| format!("无法读取 vault {}：{error}", root.display()))?;
    if !metadata.is_dir() {
        return Err(format!("vault 不是目录：{}", root.display()));
    }
    let mut notes = Vec::new();
    collect(root, root, &mut notes)
        .map_err(|error| format!("扫描 vault {} 失败：{error}", root.display()))?;
    notes.sort_by(|left, right| {
        right
            .modified
            .cmp(&left.modified)
            .then_with(|| left.rel.cmp(&right.rel))
    });
    Ok(Vault {
        root: root.to_path_buf(),
        notes,
    })
}

fn collect(root: &Path, directory: &Path, notes: &mut Vec<Note>) -> io::Result<()> {
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    // A stable read order keeps the tie-break deterministic even before sorting.
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            collect(root, &path, notes)?;
            continue;
        }
        if !file_type.is_file() || !is_markdown(&path) {
            continue;
        }
        let metadata = entry.metadata()?;
        let modified = metadata.modified().unwrap_or(UNIX_EPOCH);
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let rel = relative.to_string_lossy().replace('\\', "/");
        let rel_stem = strip_markdown_suffix(&rel).to_owned();
        let title = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| rel_stem.clone());
        notes.push(Note {
            path,
            rel,
            rel_stem,
            title,
            modified,
        });
    }
    Ok(())
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
}

fn strip_markdown_suffix(path: &str) -> &str {
    match path.len().checked_sub(3) {
        Some(index) if path[index..].eq_ignore_ascii_case(".md") => &path[..index],
        _ => path,
    }
}

/// `[[target]]`, `[[target|alias]]` and `[[target#heading]]` links in `text`,
/// normalized to the target note name (extension stripped, alias and heading
/// removed). Embedded notes (`![[target]]`) count as links too: they reference
/// the note just like a plain wikilink.
pub fn wikilinks(text: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else {
            break;
        };
        let inner = &after[..end];
        let target = inner
            .split('|')
            .next()
            .unwrap_or(inner)
            .split('#')
            .next()
            .unwrap_or("")
            .trim();
        if !target.is_empty() {
            links.push(strip_markdown_suffix(target).to_owned());
        }
        rest = &after[end + 2..];
    }
    links
}

/// Obsidian resolves a wikilink either as a bare note name anywhere in the vault
/// or as a vault-relative path with `/`. Same-named notes are not distinguished
/// (Obsidian's link cache is the real authority); a bare name matches every note
/// with that file stem, which is the safe over-approximation for a read-only
/// backlink pane.
pub fn link_matches(link: &str, note: &Note) -> bool {
    let target = link.trim().trim_end_matches('/');
    let target = strip_markdown_suffix(target).to_lowercase();
    if target.is_empty() {
        return false;
    }
    if target.contains('/') {
        note.rel_stem.to_lowercase() == target
    } else {
        note.title.to_lowercase() == target
    }
}

impl Vault {
    pub fn note(&self, index: usize) -> Option<&Note> {
        self.notes.get(index)
    }

    /// Notes containing a wikilink that resolves to `target`. Self-references are
    /// excluded, matching Obsidian's "linked mentions" list.
    pub fn backlinks(&self, target: usize) -> Backlinks {
        let Some(target_note) = self.notes.get(target) else {
            return Backlinks::default();
        };
        let mut result = Backlinks::default();
        for (index, note) in self.notes.iter().enumerate() {
            if index == target {
                continue;
            }
            let Ok(text) = fs::read_to_string(&note.path) else {
                result.unreadable += 1;
                continue;
            };
            if wikilinks(&text)
                .iter()
                .any(|link| link_matches(link, target_note))
            {
                result.notes.push(index);
            }
        }
        result
    }
}

/// `2026-08-25 20:39` in local time; unrepresentable timestamps fall back to a
/// readable placeholder instead of panicking.
pub fn format_modified(modified: SystemTime) -> String {
    format_modified_with(modified, "%Y-%m-%d %H:%M")
}

fn format_modified_with(modified: SystemTime, format: &str) -> String {
    local_datetime(modified)
        .map(|datetime| datetime.format(format).to_string())
        .unwrap_or_else(|| "未知时间".to_owned())
}

fn local_datetime(modified: SystemTime) -> Option<DateTime<Local>> {
    let since = modified.duration_since(UNIX_EPOCH).ok()?;
    let seconds = i64::try_from(since.as_secs()).ok()?;
    Local.timestamp_opt(seconds, since.subsec_nanos()).single()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn scan_is_recursive_newest_first_and_ignores_non_notes() {
        let fixture = TempDir::new("vault-scan");
        fixture.write_with_mtime("alpha.md", "a", 100);
        fixture.write_with_mtime("nested/beta.md", "b", 300);
        fixture.write_with_mtime("nested/deep/gamma.MD", "c", 200);
        fixture.write("nested/readme.txt", "not a note");
        fixture.write(".hidden.md", "hidden");
        fixture.write(".obsidian/workspace.md", "hidden");
        let vault = scan(fixture.path()).unwrap();
        let order = vault
            .notes
            .iter()
            .map(|note| note.rel.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            order,
            vec!["nested/beta.md", "nested/deep/gamma.MD", "alpha.md"]
        );
        assert_eq!(vault.notes[0].title, "beta");
        assert_eq!(vault.notes[0].rel_stem, "nested/beta");
        assert_eq!(vault.notes[1].rel_stem, "nested/deep/gamma");
        assert_eq!(vault.notes[0].path, fixture.join("nested/beta.md"));
        assert!(vault.notes.iter().all(|note| note.title != "readme"));
    }

    #[test]
    fn scan_breaks_mtime_ties_by_relative_path() {
        let fixture = TempDir::new("vault-tie");
        fixture.write_with_mtime("b.md", "", 100);
        fixture.write_with_mtime("a.md", "", 100);
        let vault = scan(fixture.path()).unwrap();
        assert_eq!(
            vault
                .notes
                .iter()
                .map(|note| note.title.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }

    #[test]
    fn scan_reports_missing_and_non_directory_roots() {
        let fixture = TempDir::new("vault-errors");
        let missing = fixture.join("missing");
        assert!(scan(&missing).unwrap_err().contains("无法读取 vault"));
        let file = fixture.write("file.md", "");
        assert!(scan(&file).unwrap_err().contains("不是目录"));
    }

    #[cfg(unix)]
    #[test]
    fn scan_skips_symlinks_instead_of_following_them() {
        let fixture = TempDir::new("vault-symlink");
        fixture.write("real.md", "");
        std::os::unix::fs::symlink(fixture.join("real.md"), fixture.join("link.md")).unwrap();
        let vault = scan(fixture.path()).unwrap();
        assert_eq!(vault.notes.len(), 1);
        assert_eq!(vault.notes[0].title, "real");
    }

    #[test]
    fn wikilinks_strip_alias_heading_and_extension() {
        let text = "[[Alpha]] then [[beta|别名]] and [[folder/gamma#小节]] ![[Embed]] \
                    [[delta.md]] [[ spaced ]] [[unterminated";
        assert_eq!(
            wikilinks(text),
            vec!["Alpha", "beta", "folder/gamma", "Embed", "delta", "spaced"]
        );
        assert!(wikilinks("普通文本").is_empty());
    }

    #[test]
    fn link_matches_bare_names_paths_and_extensions() {
        let fixture = TempDir::new("vault-links");
        fixture.write("math/readme.md", "");
        let vault = scan(fixture.path()).unwrap();
        let readme = vault
            .notes
            .iter()
            .find(|note| note.rel == "math/readme.md")
            .unwrap();
        assert!(link_matches("readme", readme));
        assert!(link_matches("math/readme", readme));
        assert!(link_matches("math/readme.md", readme));
        assert!(!link_matches("other/readme", readme));
        assert!(!link_matches("", readme));
    }

    #[test]
    fn backlinks_are_found_from_all_notes_and_exclude_self_references() {
        let fixture = TempDir::new("vault-backlinks");
        fixture.write_with_mtime("target.md", "self [[target]]", 400);
        fixture.write_with_mtime("one.md", "see [[target]] and [[other]]", 300);
        fixture.write_with_mtime("two.md", "[[Target|别名]]", 200);
        fixture.write_with_mtime("three.md", "no links here", 100);
        fixture.write_with_mtime("nested/four.md", "[[target]]", 50);
        let vault = scan(fixture.path()).unwrap();
        let target = vault
            .notes
            .iter()
            .position(|note| note.title == "target")
            .unwrap();
        let backlinks = vault.backlinks(target);
        assert_eq!(backlinks.unreadable, 0);
        let titles = backlinks
            .notes
            .iter()
            .map(|&index| vault.notes[index].title.as_str())
            .collect::<Vec<_>>();
        assert_eq!(titles, vec!["one", "two", "four"]);
    }

    #[test]
    fn backlinks_match_vault_relative_paths() {
        let fixture = TempDir::new("vault-backlink-path");
        fixture.write("notes/daily.md", "");
        fixture.write("index.md", "[[notes/daily]]");
        let vault = scan(fixture.path()).unwrap();
        let daily = vault
            .notes
            .iter()
            .position(|note| note.rel == "notes/daily.md")
            .unwrap();
        let backlinks = vault.backlinks(daily);
        assert_eq!(backlinks.notes.len(), 1);
        assert_eq!(vault.notes[backlinks.notes[0]].title, "index");
    }

    #[test]
    fn modified_times_format_in_local_time() {
        let fixture = TempDir::new("vault-time");
        let path = fixture.write_with_mtime("note.md", "", 1_700_000_000);
        let note = &scan(fixture.path()).unwrap().notes[0];
        assert_eq!(note.path, path);
        assert!(note.modified_text().len() >= 16);
        assert_eq!(note.short_modified().len(), 11);
        assert_eq!(note.modified_text(), format_modified(note.modified));
    }
}
