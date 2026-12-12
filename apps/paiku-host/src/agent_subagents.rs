//! Running Claude subagent count per Paiku Terminal tab (subagent badge, host side).
//!
//! State is **one empty marker file per running subagent**:
//! `~/.paiku/claude-subagents/<tabId>/<agentId>` (both ids sanitized to `[A-Za-z0-9_-]`).
//! The Claude hook script (`agent_hooks`, only when `PAIKU_TAB_ID` is set) creates the file on
//! `SubagentStart`, removes it on `SubagentStop`, and removes the tab's dir on a `SessionStart`
//! whose source is not `compact`. Concurrent hooks never read-modify-write a shared file, so no
//! update can be lost. The file mtime is the start time; entries older than
//! [`STALE_AFTER`] are pruned on read.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const SUBAGENTS_DIR: &str = "claude-subagents";
/// Subagent markers older than this are treated as leaked and dropped (FR3).
pub const STALE_AFTER: Duration = Duration::from_secs(2 * 60 * 60);

/// Same rule as the hook script's `tr -cd 'A-Za-z0-9_-'` (no `.`, no `/` → no traversal).
pub fn sanitize_id(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect()
}

pub fn subagents_root(home: &Path) -> PathBuf {
    home.join(".paiku").join(SUBAGENTS_DIR)
}

fn tab_dir(home: &Path, tab_id: &str) -> Option<PathBuf> {
    let tab = sanitize_id(tab_id);
    (!tab.is_empty()).then(|| subagents_root(home).join(tab))
}

/// `SubagentStart` (Rust mirror of the hook script; idempotent).
pub fn record_subagent_start(home: &Path, tab_id: &str, agent_id: &str) -> Result<(), String> {
    let (Some(dir), agent) = (tab_dir(home, tab_id), sanitize_id(agent_id)) else {
        return Ok(());
    };
    if agent.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let path = dir.join(agent);
    fs::write(&path, b"").map_err(|e| format!("write {}: {e}", path.display()))
}

/// `SubagentStop`; unknown ids are a no-op.
pub fn record_subagent_stop(home: &Path, tab_id: &str, agent_id: &str) -> Result<(), String> {
    let (Some(dir), agent) = (tab_dir(home, tab_id), sanitize_id(agent_id)) else {
        return Ok(());
    };
    if agent.is_empty() {
        return Ok(());
    }
    match fs::remove_file(dir.join(agent)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Drop every running subagent for a tab (session changed / tab closed).
pub fn clear_tab(home: &Path, tab_id: &str) {
    if let Some(dir) = tab_dir(home, tab_id) {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Number of running subagents in `tab_id`, pruning markers older than [`STALE_AFTER`].
/// Any read error → 0 (the badge shows nothing).
pub fn running_subagent_count_at(home: &Path, tab_id: &str, now: SystemTime) -> usize {
    let Some(dir) = tab_dir(home, tab_id) else {
        return 0;
    };
    let Ok(rd) = fs::read_dir(&dir) else {
        return 0;
    };
    let mut count = 0;
    for entry in rd.filter_map(Result::ok) {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let fresh = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok().or(Some(Duration::ZERO)))
            .is_some_and(|age| age < STALE_AFTER);
        if fresh {
            count += 1;
        } else {
            let _ = fs::remove_file(path);
        }
    }
    count
}

pub fn running_subagent_count(home: &Path, tab_id: &str) -> usize {
    running_subagent_count_at(home, tab_id, SystemTime::now())
}

/// Remove state for tabs that are no longer open.
pub fn prune_closed_tabs(home: &Path, live_tab_ids: &[&str]) {
    let live: Vec<String> = live_tab_ids.iter().map(|t| sanitize_id(t)).collect();
    let Ok(rd) = fs::read_dir(subagents_root(home)) else {
        return;
    };
    for entry in rd.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !live.contains(&name) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn start_stop_are_idempotent_and_unknown_stop_is_noop() {
        let home = tempdir().unwrap();
        let h = home.path();
        record_subagent_start(h, "tab-1", "a1").unwrap();
        record_subagent_start(h, "tab-1", "a1").unwrap();
        record_subagent_start(h, "tab-1", "a2").unwrap();
        assert_eq!(running_subagent_count(h, "tab-1"), 2);
        record_subagent_stop(h, "tab-1", "nope").unwrap();
        assert_eq!(running_subagent_count(h, "tab-1"), 2);
        record_subagent_stop(h, "tab-1", "a1").unwrap();
        record_subagent_stop(h, "tab-1", "a1").unwrap();
        assert_eq!(running_subagent_count(h, "tab-1"), 1);
        assert_eq!(running_subagent_count(h, "tab-2"), 0, "other tabs unaffected");
        record_subagent_stop(h, "never-seen-tab", "x").unwrap();
    }

    #[test]
    fn stale_markers_are_pruned() {
        let home = tempdir().unwrap();
        let h = home.path();
        record_subagent_start(h, "t", "fresh").unwrap();
        record_subagent_start(h, "t", "old").unwrap();
        let old = subagents_root(h).join("t").join("old");
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(SystemTime::now() - STALE_AFTER - Duration::from_secs(60))
            .unwrap();
        assert_eq!(running_subagent_count(h, "t"), 1);
        assert!(!old.exists(), "stale marker removed on read");
    }

    #[test]
    fn closed_tabs_and_session_reset_clear_state() {
        let home = tempdir().unwrap();
        let h = home.path();
        record_subagent_start(h, "open", "a").unwrap();
        record_subagent_start(h, "closed", "b").unwrap();
        prune_closed_tabs(h, &["open"]);
        assert_eq!(running_subagent_count(h, "open"), 1);
        assert_eq!(running_subagent_count(h, "closed"), 0);
        assert!(!subagents_root(h).join("closed").exists());
        clear_tab(h, "open");
        assert_eq!(running_subagent_count(h, "open"), 0);
    }

    #[test]
    fn ids_are_sanitized_against_traversal() {
        let home = tempdir().unwrap();
        let h = home.path();
        assert_eq!(sanitize_id("../../etc/x.y"), "etcxy");
        record_subagent_start(h, "..", "a").unwrap();
        record_subagent_start(h, "t", "../..").unwrap();
        assert!(!h.join(".paiku").join("a").exists());
        assert_eq!(running_subagent_count(h, ".."), 0);
        assert_eq!(running_subagent_count(h, "t"), 0);
    }

    #[test]
    fn concurrent_starts_do_not_lose_updates() {
        let home = tempdir().unwrap();
        let h = home.path().to_path_buf();
        let threads: Vec<_> = (0..16)
            .map(|i| {
                let h = h.clone();
                std::thread::spawn(move || {
                    for j in 0..10 {
                        record_subagent_start(&h, "tab", &format!("a{i}-{j}")).unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(running_subagent_count(&h, "tab"), 160);
    }
}
