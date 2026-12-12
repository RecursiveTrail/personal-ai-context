//! App session snapshot + agent hook session IDs (cmux-inspired restore).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionTab {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub cwd: Option<String>,
    /// Agent kind when this tab was running an agent (`claude` | `codex` | `cursor`).
    #[serde(default)]
    pub agent_kind: Option<String>,
    /// Native agent session id for resume.
    #[serde(default)]
    pub agent_session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppSession {
    #[serde(default)]
    pub workspace_cwd: Option<String>,
    #[serde(default)]
    pub focused_tab_id: Option<String>,
    #[serde(default)]
    pub tabs: Vec<SessionTab>,
    #[serde(default)]
    pub route: String,
    #[serde(default = "default_auto_resume")]
    pub auto_resume_agent_sessions: bool,
    /// Open Terminal preview tab paths (workspace-relative). Persisted across quit (FR5).
    #[serde(default)]
    pub open_previews: Vec<String>,
    /// Active preview path when `open_previews` is non-empty.
    #[serde(default)]
    pub active_preview: Option<String>,
}

fn default_auto_resume() -> bool {
    true
}

fn home_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or("cannot resolve home directory")?;
    Ok(PathBuf::from(home))
}

pub fn paiku_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".paiku"))
}

pub fn session_path() -> Result<PathBuf, String> {
    Ok(paiku_dir()?.join("session.json"))
}

pub fn previous_session_path() -> Result<PathBuf, String> {
    Ok(paiku_dir()?.join("previous-session.json"))
}

pub fn hook_sessions_path(agent: &str) -> Result<PathBuf, String> {
    Ok(paiku_dir()?.join(format!("{agent}-hook-sessions.json")))
}

pub fn load_session_from(path: &Path) -> Option<AppSession> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

pub fn save_session_to(path: &Path, session: &AppSession) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    // Keep previous for manual ⌘⇧O restore.
    if path.is_file() {
        if let Ok(prev) = previous_session_path() {
            let _ = fs::copy(path, prev);
        }
    }
    let json = serde_json::to_string_pretty(session).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| format!("write {}: {e}", path.display()))
}

pub fn load_session() -> Option<AppSession> {
    session_path().ok().and_then(|p| load_session_from(&p))
}

pub fn save_session(session: &AppSession) -> Result<(), String> {
    save_session_to(&session_path()?, session)
}

pub fn load_previous_session() -> Option<AppSession> {
    previous_session_path()
        .ok()
        .and_then(|p| load_session_from(&p))
}

/// True when `~/.paiku/previous-session.json` has a useful restore snapshot
/// (tabs and/or workspace cwd). Used to enable File → Restore Previous Session.
pub fn has_restorable_previous_session() -> bool {
    load_previous_session()
        .map(|s| !s.tabs.is_empty() || s.workspace_cwd.is_some())
        .unwrap_or(false)
}

/// Whether `session` is worth offering as a restore target.
pub fn session_is_restorable(session: &AppSession) -> bool {
    !session.tabs.is_empty() || session.workspace_cwd.is_some()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HookSessionEntry {
    pub agent_session_id: String,
    #[serde(default)]
    pub tab_id: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub lifecycle: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct HookSessionFile {
    #[serde(default)]
    pub entries: Vec<HookSessionEntry>,
}

pub fn load_hook_sessions(agent: &str) -> HookSessionFile {
    hook_sessions_path(agent)
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_hook_sessions(agent: &str, file: &HookSessionFile) -> Result<(), String> {
    let path = hook_sessions_path(agent)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(file).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))
}

pub fn upsert_hook_session(agent: &str, entry: HookSessionEntry) -> Result<(), String> {
    let mut file = load_hook_sessions(agent);
    if let Some(existing) = file
        .entries
        .iter_mut()
        .find(|e| e.tab_id == entry.tab_id && entry.tab_id.is_some())
    {
        *existing = entry;
    } else {
        file.entries.push(entry);
    }
    save_hook_sessions(agent, &file)
}

/// A saved Terminal folder, after checking that it is still on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedWorkspace {
    /// Directory Paiku can reopen.
    pub open: Option<PathBuf>,
    /// Saved path that is no longer a directory. The folder picker should open
    /// at its nearest existing parent.
    pub missing: Option<PathBuf>,
}

/// `saved` is the Terminal folder from session or prefs.
/// An empty value means the user has not chosen one. A path that is not a
/// directory (deleted or renamed) is `missing`, so the app can ask again.
pub fn resolve_saved_workspace(saved: Option<&str>) -> SavedWorkspace {
    let Some(raw) = saved.map(str::trim).filter(|s| !s.is_empty()) else {
        return SavedWorkspace {
            open: None,
            missing: None,
        };
    };
    let path = PathBuf::from(raw);
    if path.is_dir() {
        SavedWorkspace {
            open: Some(path),
            missing: None,
        }
    } else {
        SavedWorkspace {
            open: None,
            missing: Some(path),
        }
    }
}

/// Directory the open panel can show. Uses `path` when it exists, otherwise
/// the nearest existing parent. Never returns a path that is not a directory.
pub fn picker_start_directory(path: &Path) -> Option<PathBuf> {
    let mut current = Some(path);
    while let Some(candidate) = current {
        if candidate.as_os_str().is_empty() {
            break;
        }
        if candidate.is_dir() {
            return Some(candidate.to_path_buf());
        }
        current = candidate.parent().filter(|parent| *parent != candidate);
    }
    None
}

/// Build the shell one-liner that resumes an agent (cmux-style).
///
/// Claude and Codex only (0.4.18). Cursor / `cursor-agent` auto-resume is disabled:
/// on many Macs `cursor-agent` is Grok Build (`agent-host`), and Cursor IDE Task /
/// chat ids from shared `~/.cursor/hooks.json` are not resumable sessions — injecting
/// `cursor-agent --resume <id>` opened a dead Grok picker and could flip-flop with Claude.
pub fn resume_command(agent_kind: &str, session_id: &str) -> Option<String> {
    let id = session_id.trim();
    if id.is_empty() {
        return None;
    }
    match agent_kind {
        "claude" => Some(format!("claude --resume {id}")),
        "codex" => Some(format!("codex resume {id}")),
        // Intentionally no "cursor" | "cursor-agent" until Grok/Cursor CLI session
        // capture is proven separate from Cursor IDE hook noise.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn session_round_trip() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.json");
        let session = AppSession {
            workspace_cwd: Some("/tmp/ws".into()),
            focused_tab_id: Some("t1".into()),
            tabs: vec![SessionTab {
                id: "t1".into(),
                title: "Terminal 1".into(),
                cwd: Some("/tmp/ws".into()),
                agent_kind: Some("claude".into()),
                agent_session_id: Some("abc-123".into()),
            }],
            route: "terminal".into(),
            auto_resume_agent_sessions: true,
            open_previews: vec!["src/main.rs".into(), "README.md".into()],
            active_preview: Some("README.md".into()),
        };
        save_session_to(&path, &session).unwrap();
        assert_eq!(load_session_from(&path).unwrap(), session);
    }

    #[test]
    fn open_previews_default_on_legacy_json() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.json");
        std::fs::write(
            &path,
            r#"{"workspaceCwd":"/tmp","focusedTabId":null,"tabs":[],"route":"terminal","autoResumeAgentSessions":true}"#,
        )
        .unwrap();
        let s = load_session_from(&path).unwrap();
        assert!(s.open_previews.is_empty());
        assert!(s.active_preview.is_none());
    }

    #[test]
    fn resume_commands() {
        assert_eq!(
            resume_command("claude", "c1841bb3").as_deref(),
            Some("claude --resume c1841bb3")
        );
        assert_eq!(
            resume_command("codex", "x").as_deref(),
            Some("codex resume x")
        );
        assert!(
            resume_command("cursor", "y").is_none(),
            "cursor/Grok auto-resume disabled (0.4.18)"
        );
        assert!(resume_command("cursor-agent", "y").is_none());
        assert!(resume_command("vim", "z").is_none());
    }

    #[test]
    fn missing_saved_folder_asks_again() {
        let dir = tempdir().unwrap();
        let live = dir.path().join("live");
        std::fs::create_dir(&live).unwrap();
        let gone = dir.path().join("renamed-away");

        let kept = resolve_saved_workspace(Some(live.to_str().unwrap()));
        assert_eq!(kept.open.as_deref(), Some(live.as_path()));
        assert!(kept.missing.is_none());

        let missing = resolve_saved_workspace(Some(gone.to_str().unwrap()));
        assert!(missing.open.is_none());
        assert_eq!(missing.missing.as_deref(), Some(gone.as_path()));

        let unset = resolve_saved_workspace(None);
        assert!(unset.open.is_none());
        assert!(unset.missing.is_none());
        assert!(resolve_saved_workspace(Some("  ")).open.is_none());
    }

    #[test]
    fn picker_starts_in_an_existing_directory() {
        let dir = tempdir().unwrap();
        let gone = dir.path().join("old-name");
        assert_eq!(
            picker_start_directory(&gone).as_deref(),
            Some(dir.path())
        );
        assert_eq!(
            picker_start_directory(dir.path()).as_deref(),
            Some(dir.path())
        );
    }

    #[test]
    fn restorable_requires_tabs_or_cwd() {
        assert!(!session_is_restorable(&AppSession::default()));
        assert!(session_is_restorable(&AppSession {
            workspace_cwd: Some("/tmp".into()),
            ..Default::default()
        }));
        assert!(session_is_restorable(&AppSession {
            tabs: vec![SessionTab {
                id: "t1".into(),
                title: "Terminal 1".into(),
                cwd: None,
                agent_kind: None,
                agent_session_id: None,
            }],
            ..Default::default()
        }));
    }
}
