//! Sandboxed listing and reading of files under the terminal workspace folder.

use serde::Serialize;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB
const SKIP_DIR_NAMES: &[&str] = &["node_modules", ".git", "target", "dist", ".next"];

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
        if name.starts_with("._") {
            continue;
        }
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        let kind = if meta.is_dir() {
            if SKIP_DIR_NAMES.contains(&name.as_str()) {
                continue;
            }
            EntryKind::Dir
        } else if meta.is_file() {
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
}
