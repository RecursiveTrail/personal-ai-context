//! Sandboxed listing and reading of files under the terminal workspace folder.

use serde::Serialize;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB
const SKIP_DIR_NAMES: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    "dist",
    ".next",
    ".turbo",
    ".cache",
    "build",
    "out",
    "coverage",
    "__pycache__",
    ".venv",
    "venv",
    ".idea",
    ".vscode",
    "Pods",
    "DerivedData",
];
const SKIP_FILE_NAMES: &[&str] = &[".DS_Store", "Thumbs.db"];

/// Cap for Quick Open file index (FR2).
pub const QUICK_OPEN_INDEX_CAP: usize = 2000;
/// Cap for Quick Open visible matches (FR2).
pub const QUICK_OPEN_SHOW_CAP: usize = 50;

/// Whether a directory name should be skipped while walking a workspace.
pub fn should_skip_dir_name(name: &str) -> bool {
    SKIP_DIR_NAMES.contains(&name) || name.starts_with("._")
}

/// Top-level pack dirs hidden from the Shelves explorer (`skills/` belongs to Skills;
/// `_meta/` is pack metadata, never a shelf).
pub const SHELVES_HIDDEN_DIRS: &[&str] = &["skills", "_meta"];

/// Drop directories whose name matches `hidden` (ASCII case-insensitive). Files are kept.
pub fn hide_top_level_dirs(entries: Vec<DirEntry>, hidden: &[&str]) -> Vec<DirEntry> {
    entries
        .into_iter()
        .filter(|e| {
            !(matches!(e.kind, EntryKind::Dir)
                && hidden.iter().any(|h| e.name.eq_ignore_ascii_case(h)))
        })
        .collect()
}

/// Whether a file name should be omitted from Quick Open indexing.
pub fn should_skip_file_name(name: &str) -> bool {
    SKIP_FILE_NAMES.contains(&name) || name.starts_with("._")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEntry {
    pub name: String,
    /// Path relative to the workspace root, using `/` separators.
    pub path: String,
    pub kind: EntryKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    File,
    Dir,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FileContent {
    #[serde(rename_all = "camelCase")]
    Text { path: String, content: String },
    #[serde(rename_all = "camelCase")]
    Binary { path: String, message: String },
    #[serde(rename_all = "camelCase")]
    TooLarge { path: String, message: String },
}

/// Resolve `relative` under `root`, rejecting `..` and absolute escapes.
pub fn resolve_under_root(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let root = root
        .canonicalize()
        .map_err(|e| format!("workspace root {}: {e}", root.display()))?;
    let rel = Path::new(relative.trim_start_matches('/'));
    if rel.is_absolute() {
        return Err("path must be relative to the workspace".into());
    }
    for component in rel.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            _ => return Err("path must not contain '..'".into()),
        }
    }
    let joined = if relative.is_empty() || relative == "." {
        root.clone()
    } else {
        root.join(rel)
    };
    // For existing paths, canonicalize and verify prefix. For create/list of
    // missing dirs, verify the parent stays under root.
    if joined.exists() {
        let canon = joined
            .canonicalize()
            .map_err(|e| format!("{}: {e}", joined.display()))?;
        if !canon.starts_with(&root) {
            return Err("path escapes workspace".into());
        }
        Ok(canon)
    } else {
        let parent = joined.parent().unwrap_or(&root);
        let parent_canon = parent
            .canonicalize()
            .map_err(|e| format!("{}: {e}", parent.display()))?;
        if !parent_canon.starts_with(&root) {
            return Err("path escapes workspace".into());
        }
        Ok(joined)
    }
}

pub fn list_dir(root: &Path, relative: &str) -> Result<Vec<DirEntry>, String> {
    let dir = resolve_under_root(root, relative)?;
    if !dir.is_dir() {
        return Err(format!("not a directory: {relative}"));
    }
    let mut entries = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| format!("read {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        let kind = if meta.is_dir() {
            if should_skip_dir_name(&name) {
                continue;
            }
            EntryKind::Dir
        } else if meta.is_file() {
            if should_skip_file_name(&name) {
                continue;
            }
            EntryKind::File
        } else {
            continue;
        };
        let child_rel = if relative.is_empty() || relative == "." {
            name.clone()
        } else {
            format!("{}/{}", relative.trim_end_matches('/'), name)
        };
        entries.push(DirEntry {
            name,
            path: child_rel.replace('\\', "/"),
            kind,
        });
    }
    entries.sort_by(|a, b| {
        match (&a.kind, &b.kind) {
            (EntryKind::Dir, EntryKind::File) => std::cmp::Ordering::Less,
            (EntryKind::File, EntryKind::Dir) => std::cmp::Ordering::Greater,
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        }
    });
    Ok(entries)
}

/// Build the OS-specific program + args to reveal `path` in the file manager.
pub fn reveal_command(path: &Path) -> Result<(String, Vec<String>), String> {
    #[cfg(target_os = "macos")]
    {
        return Ok((
            "open".into(),
            vec!["-R".into(), path.to_string_lossy().into_owned()],
        ));
    }
    #[cfg(target_os = "windows")]
    {
        // explorer /select,<path> — path must not be separately arg-split incorrectly
        let arg = format!("/select,{}", path.to_string_lossy());
        return Ok(("explorer".into(), vec![arg]));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent()
                .map(|p| p.to_path_buf())
                .ok_or_else(|| "no parent directory".to_string())?
        };
        return Ok(("xdg-open".into(), vec![dir.to_string_lossy().into_owned()]));
    }
    #[allow(unreachable_code)]
    Err("reveal not supported on this OS".into())
}

/// Recursively index file paths under `root` for Quick Open.
///
/// Skips ignored dirs/files, unreadable directories, and caps at `max`
/// (`QUICK_OPEN_INDEX_CAP` by default). Relative paths use `/` separators.
/// Callers typically re-index when the Quick Open panel opens (FR2).
pub fn index_workspace_files(root: &Path, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    if max == 0 {
        return out;
    }
    let Ok(root_canon) = root.canonicalize() else {
        return out;
    };
    let mut stack = vec![root_canon.clone()];
    let mut visited = std::collections::HashSet::from([root_canon.clone()]);
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue, // skip unreadable dirs — no panic/expect
        };
        let mut dirs = Vec::new();
        for entry in entries.flatten() {
            if out.len() >= max {
                return out;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                if should_skip_dir_name(&name) {
                    continue;
                }
                // Never walk symlinked dirs that leave the Terminal folder (pack links, cycles).
                match entry.path().canonicalize() {
                    Ok(canon) if canon.starts_with(&root_canon) && visited.insert(canon.clone()) => {
                        dirs.push(canon)
                    }
                    _ => continue,
                }
            } else if meta.is_file() {
                if should_skip_file_name(&name) {
                    continue;
                }
                let Ok(canon) = entry.path().canonicalize() else {
                    continue;
                };
                if !canon.starts_with(&root_canon) {
                    continue;
                }
                let rel = match canon.strip_prefix(&root_canon) {
                    Ok(r) => r,
                    Err(_) => continue,
                };
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
        // Depth-first but stable-ish: push dirs in reverse name order so pop is A→Z.
        dirs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
        stack.extend(dirs);
    }
    out.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    out
}

/// Case-insensitive substring match, falling back to simple fuzzy (chars in order).
/// Empty query returns the first `limit` paths.
pub fn filter_quick_open_paths<'a>(
    paths: &'a [String],
    query: &str,
    limit: usize,
) -> Vec<&'a str> {
    if limit == 0 {
        return Vec::new();
    }
    let q = query.trim();
    if q.is_empty() {
        return paths.iter().take(limit).map(|s| s.as_str()).collect();
    }
    let q_lower = q.to_lowercase();
    let mut scored: Vec<(i32, &str)> = Vec::new();
    for path in paths {
        let lower = path.to_lowercase();
        if let Some(score) = match_score(&lower, &q_lower) {
            scored.push((score, path.as_str()));
        }
    }
    // Lower score = better (0 = exact basename, 1 = substring, 2 = fuzzy).
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.len().cmp(&b.1.len())));
    scored.into_iter().take(limit).map(|(_, p)| p).collect()
}

fn match_score(path_lower: &str, query_lower: &str) -> Option<i32> {
    let basename = path_lower.rsplit('/').next().unwrap_or(path_lower);
    if basename == query_lower {
        return Some(0);
    }
    if basename.contains(query_lower) {
        return Some(1);
    }
    if path_lower.contains(query_lower) {
        return Some(2);
    }
    if fuzzy_subsequence(path_lower, query_lower) {
        return Some(3);
    }
    None
}

fn fuzzy_subsequence(hay: &str, needle: &str) -> bool {
    let mut it = hay.chars();
    for ch in needle.chars() {
        loop {
            match it.next() {
                Some(c) if c == ch => break,
                Some(_) => continue,
                None => return false,
            }
        }
    }
    true
}

pub fn read_file(root: &Path, relative: &str) -> Result<FileContent, String> {
    let path = resolve_under_root(root, relative)?;
    if !path.is_file() {
        return Err(format!("not a file: {relative}"));
    }
    let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
    let rel = relative.replace('\\', "/");
    if meta.len() > MAX_FILE_BYTES {
        return Ok(FileContent::TooLarge {
            path: rel,
            message: format!("File is larger than {MAX_FILE_BYTES} bytes"),
        });
    }
    let mut file = fs::File::open(&path).map_err(|e| e.to_string())?;
    let mut buf = Vec::with_capacity(meta.len() as usize);
    file.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.iter().any(|&b| b == 0) {
        return Ok(FileContent::Binary {
            path: rel,
            message: "Binary file — preview not available".into(),
        });
    }
    match String::from_utf8(buf) {
        Ok(content) => Ok(FileContent::Text { path: rel, content }),
        Err(_) => Ok(FileContent::Binary {
            path: rel,
            message: "File is not valid UTF-8 — preview not available".into(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn list_and_read_under_workspace() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("readme.md"), "# Hi\n").unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("src").join("main.rs"), "fn main() {}\n").unwrap();
        fs::create_dir(dir.path().join("node_modules")).unwrap();
        fs::write(dir.path().join("node_modules").join("x"), "x").unwrap();

        let entries = list_dir(dir.path(), "").unwrap();
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"readme.md"));
        assert!(names.contains(&"src"));
        assert!(!names.contains(&"node_modules"));

        let nested = list_dir(dir.path(), "src").unwrap();
        assert_eq!(nested.len(), 1);
        assert_eq!(nested[0].path, "src/main.rs");

        match read_file(dir.path(), "readme.md").unwrap() {
            FileContent::Text { content, .. } => assert!(content.contains("# Hi")),
            other => panic!("expected text, got {other:?}"),
        }
    }

    #[test]
    fn rejects_path_escape() {
        let dir = tempfile::tempdir().unwrap();
        assert!(resolve_under_root(dir.path(), "../outside").is_err());
        assert!(list_dir(dir.path(), "..").is_err());
    }

    #[test]
    fn binary_and_large_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("bin.dat"), b"a\0b").unwrap();
        match read_file(dir.path(), "bin.dat").unwrap() {
            FileContent::Binary { .. } => {}
            other => panic!("expected binary, got {other:?}"),
        }
    }

    #[test]
    fn reveal_command_shape() {
        let p = PathBuf::from("/tmp/example/file.ts");
        let (prog, args) = reveal_command(&p).unwrap();
        #[cfg(target_os = "macos")]
        {
            assert_eq!(prog, "open");
            assert_eq!(
                args,
                vec!["-R".to_string(), p.to_string_lossy().into_owned()]
            );
        }
        #[cfg(target_os = "windows")]
        {
            assert_eq!(prog, "explorer");
            assert!(args.iter().any(|a| a.contains("file.ts")));
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            // xdg-open parent directory
            assert_eq!(prog, "xdg-open");
            assert_eq!(args.len(), 1);
        }
    }

    #[test]
    fn index_skips_junk_dirs_and_caps() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("src").join("main.rs"), "fn main() {}\n").unwrap();
        fs::write(dir.path().join("README.md"), "# hi\n").unwrap();
        fs::write(dir.path().join(".DS_Store"), "x").unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();
        fs::write(dir.path().join(".git").join("config"), "x").unwrap();
        fs::create_dir(dir.path().join("node_modules")).unwrap();
        fs::write(dir.path().join("node_modules").join("pkg.js"), "x").unwrap();
        fs::create_dir(dir.path().join("target")).unwrap();
        fs::write(dir.path().join("target").join("debug"), "x").unwrap();

        let indexed = index_workspace_files(dir.path(), QUICK_OPEN_INDEX_CAP);
        assert!(indexed.iter().any(|p| p == "README.md"));
        assert!(indexed.iter().any(|p| p == "src/main.rs"));
        assert!(!indexed.iter().any(|p| p.contains(".git")));
        assert!(!indexed.iter().any(|p| p.contains("node_modules")));
        assert!(!indexed.iter().any(|p| p.contains("target")));
        assert!(!indexed.iter().any(|p| p.contains(".DS_Store")));

        let capped = index_workspace_files(dir.path(), 1);
        assert_eq!(capped.len(), 1);
    }

    #[test]
    fn filter_substring_and_fuzzy() {
        let paths = vec![
            "src/app.rs".into(),
            "src/ui/terminal.rs".into(),
            "docs/readme.md".into(),
            "apps/paiku-native/src/main.rs".into(),
        ];
        let empty = filter_quick_open_paths(&paths, "", 2);
        assert_eq!(empty.len(), 2);

        let sub = filter_quick_open_paths(&paths, "TERM", QUICK_OPEN_SHOW_CAP);
        assert_eq!(sub.first().copied(), Some("src/ui/terminal.rs"));

        let fuzzy = filter_quick_open_paths(&paths, "apkntv", QUICK_OPEN_SHOW_CAP);
        assert!(
            fuzzy.iter().any(|p| p.contains("paiku-native")),
            "expected fuzzy hit, got {fuzzy:?}"
        );

        let none = filter_quick_open_paths(&paths, "zzzz-nope", QUICK_OPEN_SHOW_CAP);
        assert!(none.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn index_stays_inside_terminal_root_and_skips_outside_symlinks() {
        let ws = tempfile::tempdir().unwrap();
        let pack = tempfile::tempdir().unwrap();
        fs::create_dir_all(pack.path().join("skills/p-helper")).unwrap();
        fs::write(pack.path().join("skills/p-helper/SKILL.md"), "# pack\n").unwrap();
        fs::write(pack.path().join("pack-only.md"), "x").unwrap();
        fs::create_dir_all(ws.path().join("src/nested")).unwrap();
        fs::write(ws.path().join("src/nested/deep.rs"), "x").unwrap();
        // Paiku auto-links pack skills into workspace `.cursor/skills` as symlinks.
        fs::create_dir_all(ws.path().join(".cursor/skills")).unwrap();
        std::os::unix::fs::symlink(
            pack.path().join("skills/p-helper"),
            ws.path().join(".cursor/skills/p-helper"),
        )
        .unwrap();
        std::os::unix::fs::symlink(pack.path(), ws.path().join("pack-link")).unwrap();

        let indexed = index_workspace_files(ws.path(), QUICK_OPEN_INDEX_CAP);
        assert_eq!(indexed, vec!["src/nested/deep.rs".to_string()]);
    }

    #[test]
    fn hide_top_level_dirs_only_filters_named_dirs() {
        let entries = vec![
            DirEntry {
                name: "Skills".into(),
                path: "Skills".into(),
                kind: EntryKind::Dir,
            },
            DirEntry {
                name: "preferences".into(),
                path: "preferences".into(),
                kind: EntryKind::Dir,
            },
            DirEntry {
                name: "skills".into(),
                path: "skills".into(),
                kind: EntryKind::File,
            },
            DirEntry {
                name: "manifest.json".into(),
                path: "manifest.json".into(),
                kind: EntryKind::File,
            },
            DirEntry {
                name: "_meta".into(),
                path: "_meta".into(),
                kind: EntryKind::Dir,
            },
        ];
        let kept: Vec<String> = hide_top_level_dirs(entries, SHELVES_HIDDEN_DIRS)
            .into_iter()
            .map(|e| e.path)
            .collect();
        assert_eq!(kept, vec!["preferences", "skills", "manifest.json"]);
    }
}
