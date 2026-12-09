//! Install agent session-capture hooks (Claude / Codex / Cursor CLI).
//!
//! Hook file locations (Paiku-owned entry only; re-install is idempotent):
//! - Claude: `~/.claude/settings.json` → `hooks.SessionStart` command
//! - Codex: `~/.codex/hooks.json` (+ `[features] hooks = true` in `config.toml`)
//! - Cursor CLI: `~/.cursor/hooks.json` → `beforeShellExecution` (+ `sessionStart`)
//!
//! Capture scripts live under `~/.paiku/hooks/` and upsert
//! `~/.paiku/<agent>-hook-sessions.json` (`HookSessionEntry` shape).

use crate::session::{load_hook_sessions, HookSessionEntry, HookSessionFile};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Marker embedded in installed hook commands so re-install can find/replace only Paiku entries.
pub const PAIKU_HOOK_MARKER: &str = "paiku-agent-hook";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentInstallResult {
    pub agent: String,
    pub binary: String,
    pub status: InstallStatus,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallStatus {
    Installed,
    SkippedMissingBinary,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InstallReport {
    pub results: Vec<AgentInstallResult>,
}

impl InstallReport {
    pub fn summary(&self) -> String {
        let mut installed = Vec::new();
        let mut skipped = Vec::new();
        let mut errors = Vec::new();
        for r in &self.results {
            match r.status {
                InstallStatus::Installed => installed.push(r.agent.clone()),
                InstallStatus::SkippedMissingBinary => skipped.push(r.agent.clone()),
                InstallStatus::Error => errors.push(format!("{} ({})", r.agent, r.detail)),
            }
        }
        let mut parts = Vec::new();
        if !installed.is_empty() {
            parts.push(format!("Installed: {}", installed.join(", ")));
        }
        if !skipped.is_empty() {
            parts.push(format!("Skipped (not on PATH): {}", skipped.join(", ")));
        }
        if !errors.is_empty() {
            parts.push(format!("Errors: {}", errors.join("; ")));
        }
        if parts.is_empty() {
            "No agents processed.".into()
        } else {
            parts.join("\n")
        }
    }

    pub fn any_installed(&self) -> bool {
        self.results
            .iter()
            .any(|r| r.status == InstallStatus::Installed)
    }
}

/// Tab hint used when associating hook entries → terminal tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabHint {
    pub id: String,
    pub cwd: Option<String>,
    pub agent_session_id: Option<String>,
}

/// Bind a hook entry to the live tab named by its `tabId` (`PAIKU_TAB_ID`, exported into
/// every Paiku PTY). Entries without one came from agents running outside Paiku — e.g.
/// Cursor IDE chats share `~/.cursor/hooks.json` with `cursor-agent` — so a matching cwd
/// is never enough: resuming them would type someone else's session into a Paiku tab.
pub fn match_hook_to_tab(entry: &HookSessionEntry, tabs: &[TabHint]) -> Option<String> {
    let tab_id = entry.tab_id.as_ref()?;
    tabs.iter()
        .any(|t| &t.id == tab_id)
        .then(|| tab_id.clone())
}

/// Associations to apply from hook files onto tabs (agent kind + session id + tab).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookAssociation {
    pub tab_id: String,
    pub agent_kind: String,
    pub agent_session_id: String,
}

/// Load all supported hook session files and produce tab associations (by `tabId` only).
/// One session id is never broadcast to every tab.
///
/// Cursor hook files are **not** merged onto tabs (0.4.18): Cursor IDE and Grok share
/// hook paths / `cursor-agent` naming, so binding those ids drove false resumes.
pub fn associations_from_hook_files(tabs: &[TabHint]) -> Vec<HookAssociation> {
    let mut out = Vec::new();
    for agent in ["claude", "codex"] {
        let file = load_hook_sessions(agent);
        // Walk newest-last: later entries overwrite earlier for the same tab.
        for entry in file.entries {
            if entry.agent_session_id.trim().is_empty() {
                continue;
            }
            if let Some(tab_id) = match_hook_to_tab(&entry, tabs) {
                // Skip if this tab already has this exact session id.
                if tabs.iter().any(|t| {
                    t.id == tab_id
                        && t.agent_session_id.as_deref() == Some(entry.agent_session_id.as_str())
                }) {
                    continue;
                }
                // Drop prior association for same tab in this batch.
                out.retain(|a: &HookAssociation| a.tab_id != tab_id);
                out.push(HookAssociation {
                    tab_id,
                    agent_kind: agent.to_string(),
                    agent_session_id: entry.agent_session_id,
                });
            }
        }
    }
    out
}

/// Install hooks for agents found on PATH under the real user HOME.
pub fn install_agent_hooks() -> InstallReport {
    let home = match home_dir() {
        Ok(h) => h,
        Err(e) => {
            return InstallReport {
                results: vec![AgentInstallResult {
                    agent: "*".into(),
                    binary: String::new(),
                    status: InstallStatus::Error,
                    detail: e,
                }],
            };
        }
    };
    install_agent_hooks_at(&home, which_on_path)
}

/// Install with explicit HOME + binary lookup (tests / custom roots).
pub fn install_agent_hooks_at(
    home: &Path,
    lookup: impl Fn(&str) -> Option<PathBuf>,
) -> InstallReport {
    let mut report = InstallReport::default();
    let agents: &[(&str, &str)] = &[
        ("claude", "claude"),
        ("codex", "codex"),
        ("cursor", "cursor-agent"),
    ];
    for &(agent, binary) in agents {
        match lookup(binary) {
            None => {
                report.results.push(AgentInstallResult {
                    agent: agent.into(),
                    binary: binary.into(),
                    status: InstallStatus::SkippedMissingBinary,
                    detail: format!("`{binary}` not found on PATH"),
                });
            }
            Some(bin_path) => match install_one(home, agent, binary, &bin_path) {
                Ok(detail) => {
                    report.results.push(AgentInstallResult {
                        agent: agent.into(),
                        binary: binary.into(),
                        status: InstallStatus::Installed,
                        detail,
                    });
                }
                Err(e) => {
                    report.results.push(AgentInstallResult {
                        agent: agent.into(),
                        binary: binary.into(),
                        status: InstallStatus::Error,
                        detail: e,
                    });
                }
            },
        }
    }
    report
}

fn install_one(home: &Path, agent: &str, binary: &str, _bin_path: &Path) -> Result<String, String> {
    let script = write_capture_script(home)?;
    match agent {
        "claude" => install_claude_hook(home, &script)?,
        "codex" => install_codex_hook(home, &script)?,
        "cursor" => install_cursor_hook(home, &script)?,
        _ => return Err(format!("unsupported agent: {agent}")),
    }
    // Ensure the hook sessions file exists (empty) so pollers have a path.
    let _ = ensure_hook_sessions_file(home, agent);
    Ok(format!(
        "{binary} → {} ({PAIKU_HOOK_MARKER})",
        script.display()
    ))
}

fn ensure_hook_sessions_file(home: &Path, agent: &str) -> Result<(), String> {
    let path = home.join(".paiku").join(format!("{agent}-hook-sessions.json"));
    if path.is_file() {
        return Ok(());
    }
    let file = HookSessionFile::default();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))
}

fn write_capture_script(home: &Path) -> Result<PathBuf, String> {
    let dir = home.join(".paiku").join("hooks");
    fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let path = dir.join("paiku-record-session.sh");
    fs::write(&path, capture_script_source()).map_err(|e| format!("write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&path)
            .map_err(|e| format!("stat {}: {e}", path.display()))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&path, perms)
            .map_err(|e| format!("chmod {}: {e}", path.display()))?;
    }
    Ok(path)
}

/// Shared capture script: argv[1]=agent kind (`claude`|`codex`|`cursor`).
/// Reads agent hook JSON on stdin; upserts `~/.paiku/<agent>-hook-sessions.json`.
/// For Cursor `beforeShellExecution`, always prints `{"permission":"allow"}`.
fn capture_script_source() -> String {
    format!(
        r#"#!/usr/bin/env bash
# {PAIKU_HOOK_MARKER} — Paiku agent session capture. Safe to re-install.
set -euo pipefail
AGENT="${{1:-unknown}}"
EVENT="${{2:-}}"
INPUT="$(cat || true)"
export PAIKU_HOOK_AGENT="$AGENT"
export PAIKU_HOOK_INPUT="$INPUT"
python3 - <<'PY'
import json, os, pathlib, sys

agent = os.environ.get("PAIKU_HOOK_AGENT", "unknown")
raw = os.environ.get("PAIKU_HOOK_INPUT", "") or ""
home = pathlib.Path(os.path.expanduser("~"))
out_path = home / ".paiku" / f"{{agent}}-hook-sessions.json"
out_path.parent.mkdir(parents=True, exist_ok=True)

sid = ""
cwd = None
tab_id = os.environ.get("PAIKU_TAB_ID") or None
lifecycle = "running"
try:
    data = json.loads(raw) if raw.strip() else {{}}
except Exception:
    data = {{}}
if isinstance(data, dict):
    sid = (
        data.get("session_id")
        or data.get("conversation_id")
        or data.get("agent_session_id")
        or data.get("sessionId")
        or ""
    )
    if isinstance(sid, dict):
        sid = sid.get("id") or ""
    sid = str(sid).strip()
    cwd = data.get("cwd") or data.get("working_directory")
    if not cwd:
        roots = data.get("workspace_roots") or []
        if isinstance(roots, list) and roots:
            cwd = roots[0]
    if isinstance(cwd, str):
        cwd = cwd.strip() or None
    else:
        cwd = None
    if not tab_id:
        tab_id = data.get("tab_id") or data.get("tabId") or None
        if isinstance(tab_id, str):
            tab_id = tab_id.strip() or None
        else:
            tab_id = None
    life = data.get("lifecycle") or data.get("hook_event_name")
    if isinstance(life, str) and life.strip():
        lifecycle = life.strip()

if sid:
    try:
        file = json.loads(out_path.read_text()) if out_path.is_file() else {{"entries": []}}
    except Exception:
        file = {{"entries": []}}
    entries = file.get("entries") if isinstance(file, dict) else []
    if not isinstance(entries, list):
        entries = []
    entry = {{
        "agentSessionId": sid,
        "tabId": tab_id,
        "cwd": cwd,
        "lifecycle": lifecycle,
    }}
    replaced = False
    if tab_id:
        for i, e in enumerate(entries):
            if isinstance(e, dict) and e.get("tabId") == tab_id:
                entries[i] = entry
                replaced = True
                break
    if not replaced:
        # Replace same session id if present; else append.
        for i, e in enumerate(entries):
            if isinstance(e, dict) and e.get("agentSessionId") == sid:
                entries[i] = entry
                replaced = True
                break
    if not replaced:
        entries.append(entry)
    file = {{"entries": entries}}
    out_path.write_text(json.dumps(file, indent=2) + "\n")
PY
# Cursor beforeShellExecution must allow the command.
if [[ "${{2:-}}" == "cursor-shell" ]]; then
  printf '%s\n' '{{"permission":"allow"}}'
fi
"#
    )
}

fn install_claude_hook(home: &Path, script: &Path) -> Result<(), String> {
    let path = home.join(".claude").join("settings.json");
    let cmd = format!(
        "{} claude  # {PAIKU_HOOK_MARKER}",
        shell_quote(&script.display().to_string())
    );
    let mut root = read_json_object(&path)?;
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("claude settings hooks must be an object")?;
    let session_start = hooks
        .entry("SessionStart")
        .or_insert_with(|| json!([]));
    let arr = session_start
        .as_array_mut()
        .ok_or("claude SessionStart must be an array")?;
    // Remove prior Paiku matcher groups.
    arr.retain(|item| !json_contains_marker(item));
    arr.push(json!({
        "hooks": [{
            "type": "command",
            "command": cmd,
        }]
    }));
    write_json(&path, &root)
}

fn install_codex_hook(home: &Path, script: &Path) -> Result<(), String> {
    let path = home.join(".codex").join("hooks.json");
    let cmd = format!(
        "{} codex  # {PAIKU_HOOK_MARKER}",
        shell_quote(&script.display().to_string())
    );
    let mut root = read_json_object(&path)?;
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("codex hooks must be an object")?;
    // SessionStart captures id early; PreToolUse covers sessions without SessionStart.
    for event in ["SessionStart", "PreToolUse"] {
        let slot = hooks.entry(event).or_insert_with(|| json!([]));
        let arr = slot
            .as_array_mut()
            .ok_or_else(|| format!("codex {event} must be an array"))?;
        arr.retain(|item| !json_contains_marker(item));
        arr.push(json!({
            "hooks": [{
                "type": "command",
                "command": cmd,
            }]
        }));
    }
    write_json(&path, &root)?;
    ensure_codex_hooks_feature(home)
}

fn ensure_codex_hooks_feature(home: &Path) -> Result<(), String> {
    let path = home.join(".codex").join("config.toml");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let existing = fs::read_to_string(&path).unwrap_or_default();
    if existing.contains("hooks")
        && (existing.contains("hooks = true")
            || existing.contains("hooks=true")
            || existing.contains("hooks = true"))
    {
        // Best-effort: if features.hooks already true, leave alone.
        if existing
            .lines()
            .any(|l| l.trim() == "hooks = true" || l.trim() == "hooks=true")
        {
            return Ok(());
        }
    }
    // Append a features table enabling hooks without rewriting unrelated config.
    if existing.contains("[features]") {
        if !existing
            .lines()
            .any(|l| l.trim().starts_with("hooks"))
        {
            let mut next = existing;
            if !next.ends_with('\n') {
                next.push('\n');
            }
            // Insert after [features] header.
            if let Some(idx) = next.find("[features]") {
                let insert_at = next[idx..]
                    .find('\n')
                    .map(|i| idx + i + 1)
                    .unwrap_or(next.len());
                next.insert_str(insert_at, "hooks = true\n");
                fs::write(&path, next).map_err(|e| format!("write {}: {e}", path.display()))?;
            }
        }
        return Ok(());
    }
    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str("\n[features]\nhooks = true\n");
    fs::write(&path, next).map_err(|e| format!("write {}: {e}", path.display()))
}

fn install_cursor_hook(home: &Path, script: &Path) -> Result<(), String> {
    let path = home.join(".cursor").join("hooks.json");
    let cmd_shell = format!(
        "{} cursor cursor-shell  # {PAIKU_HOOK_MARKER}",
        shell_quote(&script.display().to_string())
    );
    let cmd_start = format!(
        "{} cursor  # {PAIKU_HOOK_MARKER}",
        shell_quote(&script.display().to_string())
    );
    let mut root = read_json_object(&path)?;
    if root.get("version").is_none() {
        root.insert("version".into(), json!(1));
    }
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("cursor hooks must be an object")?;
    for (event, cmd) in [
        ("beforeShellExecution", cmd_shell.as_str()),
        ("sessionStart", cmd_start.as_str()),
    ] {
        let slot = hooks.entry(event).or_insert_with(|| json!([]));
        let arr = slot
            .as_array_mut()
            .ok_or_else(|| format!("cursor {event} must be an array"))?;
        arr.retain(|item| !json_contains_marker(item));
        arr.push(json!({
            "command": cmd,
            "timeout": 10,
        }));
    }
    write_json(&path, &root)
}

fn read_json_object(path: &Path) -> Result<serde_json::Map<String, Value>, String> {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        return Ok(serde_json::Map::new());
    }
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok(serde_json::Map::new());
    }
    let value: Value =
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(format!("{} root must be a JSON object", path.display())),
    }
}

fn write_json(path: &Path, root: &serde_json::Map<String, Value>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(root).map_err(|e| e.to_string())?;
    fs::write(path, format!("{json}\n")).map_err(|e| format!("write {}: {e}", path.display()))
}

fn json_contains_marker(value: &Value) -> bool {
    match value {
        Value::String(s) => s.contains(PAIKU_HOOK_MARKER),
        Value::Array(arr) => arr.iter().any(json_contains_marker),
        Value::Object(map) => map.values().any(json_contains_marker),
        _ => false,
    }
}

fn shell_quote(s: &str) -> String {
    if s.is_empty() {
        return "''".into();
    }
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '~'))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn home_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or("cannot resolve home directory")?;
    Ok(PathBuf::from(home))
}

fn which_on_path(binary: &str) -> Option<PathBuf> {
    // Prefer `which` for PATH resolution (respects user shell PATH via login often not here).
    if let Ok(output) = Command::new("which").arg(binary).output() {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !path.is_empty() {
                return Some(PathBuf::from(path));
            }
        }
    }
    // Finder-launched apps get `/usr/bin:/bin:/usr/sbin:/sbin`; agent CLIs live elsewhere.
    let home = home_dir().ok()?;
    find_binary_in_dirs(binary, &fallback_bin_dirs(&home))
}

/// Common agent CLI install dirs missing from the GUI-app PATH.
pub fn fallback_bin_dirs(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".local/bin"),
        home.join(".claude/local"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        home.join(".npm-global/bin"),
        home.join(".bun/bin"),
        home.join(".volta/bin"),
        home.join(".cargo/bin"),
    ]
}

pub fn find_binary_in_dirs(binary: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().map(|d| d.join(binary)).find(|p| p.is_file())
}

fn capture_script_path(home: &Path) -> PathBuf {
    home.join(".paiku").join("hooks").join("paiku-record-session.sh")
}

/// True when any agent config (Claude / Codex / Cursor CLI) carries a Paiku hook entry.
pub fn hook_configs_installed_at(home: &Path) -> bool {
    [
        home.join(".claude").join("settings.json"),
        home.join(".codex").join("hooks.json"),
        home.join(".cursor").join("hooks.json"),
    ]
    .iter()
    .any(|p| {
        fs::read_to_string(p)
            .map(|raw| raw.contains(PAIKU_HOOK_MARKER))
            .unwrap_or(false)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HookHealthReport {
    /// Agent configs reference Paiku hooks.
    pub configs_installed: bool,
    /// Capture script was missing/stale and has been rewritten.
    pub script_repaired: bool,
}

/// Launch self-heal: when agent configs reference Paiku hooks but the capture script is
/// missing or stale (e.g. `~/.paiku` was reset), rewrite it so hooks record session ids.
/// Never creates hook files for users who did not install hooks.
pub fn ensure_agent_hooks_healthy_at(home: &Path) -> HookHealthReport {
    let configs_installed = hook_configs_installed_at(home);
    if !configs_installed {
        return HookHealthReport::default();
    }
    let current = fs::read_to_string(capture_script_path(home)).ok();
    let script_repaired = if current.as_deref() == Some(capture_script_source().as_str()) {
        false
    } else {
        write_capture_script(home).is_ok()
    };
    HookHealthReport {
        configs_installed,
        script_repaired,
    }
}

pub fn ensure_agent_hooks_healthy() -> HookHealthReport {
    home_dir()
        .map(|h| ensure_agent_hooks_healthy_at(&h))
        .unwrap_or_default()
}

fn install_hint_marker(home: &Path) -> PathBuf {
    home.join(".paiku").join("agent-hooks-hint-shown")
}

/// One-time "Install Agent Hooks…" hint: only when hooks were never installed.
pub fn should_show_install_hint_at(home: &Path) -> bool {
    !hook_configs_installed_at(home) && !install_hint_marker(home).exists()
}

pub fn mark_install_hint_shown_at(home: &Path) -> Result<(), String> {
    let path = install_hint_marker(home);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    fs::write(&path, "1\n").map_err(|e| format!("write {}: {e}", path.display()))
}

/// Returns true at most once per HOME (marks the hint shown).
pub fn take_install_hint() -> bool {
    let Ok(home) = home_dir() else {
        return false;
    };
    if !should_show_install_hint_at(&home) {
        return false;
    }
    let _ = mark_install_hint_shown_at(&home);
    true
}

/// Test helper: upsert into a hook file under an explicit HOME (sets env briefly).
pub fn upsert_hook_session_at(
    home: &Path,
    agent: &str,
    entry: HookSessionEntry,
) -> Result<(), String> {
    let path = home.join(".paiku").join(format!("{agent}-hook-sessions.json"));
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let mut file: HookSessionFile = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if let Some(existing) = file
        .entries
        .iter_mut()
        .find(|e| e.tab_id == entry.tab_id && entry.tab_id.is_some())
    {
        *existing = entry;
    } else {
        file.entries.push(entry);
    }
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{
        hook_sessions_path, resume_command, upsert_hook_session,
    };
    use std::sync::{Mutex, OnceLock};
    use tempfile::tempdir;

    fn env_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    #[test]
    fn hook_upsert_load_round_trip_under_temp_home() {
        let _g = env_lock().lock().unwrap();
        let dir = tempdir().unwrap();
        let home = dir.path();
        std::env::set_var("HOME", home);
        upsert_hook_session(
            "claude",
            HookSessionEntry {
                agent_session_id: "sess-1".into(),
                tab_id: Some("tab-a".into()),
                cwd: Some("/tmp/ws".into()),
                lifecycle: Some("running".into()),
            },
        )
        .unwrap();
        let loaded = load_hook_sessions("claude");
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries[0].agent_session_id, "sess-1");
        assert_eq!(loaded.entries[0].tab_id.as_deref(), Some("tab-a"));
        // Upsert same tab replaces.
        upsert_hook_session(
            "claude",
            HookSessionEntry {
                agent_session_id: "sess-2".into(),
                tab_id: Some("tab-a".into()),
                cwd: Some("/tmp/ws".into()),
                lifecycle: Some("idle".into()),
            },
        )
        .unwrap();
        let loaded = load_hook_sessions("claude");
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries[0].agent_session_id, "sess-2");
        let path = hook_sessions_path("claude").unwrap();
        assert!(path.starts_with(home.join(".paiku")));
        std::env::remove_var("HOME");
    }

    #[test]
    fn resume_command_matrix() {
        assert_eq!(
            resume_command("claude", "abc").as_deref(),
            Some("claude --resume abc")
        );
        assert_eq!(
            resume_command("codex", "xyz").as_deref(),
            Some("codex resume xyz")
        );
        assert!(
            resume_command("cursor", "c1").is_none(),
            "cursor auto-resume off until Grok/Cursor CLI sessions are trusted"
        );
        assert!(resume_command("cursor-agent", "c2").is_none());
        assert!(resume_command("vim", "z").is_none());
        assert!(resume_command("claude", "  ").is_none());
    }

    #[test]
    fn install_skips_missing_and_is_idempotent() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let bin_dir = home.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        let fake_claude = bin_dir.join("claude");
        fs::write(&fake_claude, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut p = fs::metadata(&fake_claude).unwrap().permissions();
            p.set_mode(0o755);
            fs::set_permissions(&fake_claude, p).unwrap();
        }

        let lookup = |name: &str| -> Option<PathBuf> {
            match name {
                "claude" => Some(fake_claude.clone()),
                _ => None,
            }
        };
        let report = install_agent_hooks_at(home, lookup);
        assert!(report.any_installed());
        let claude = report.results.iter().find(|r| r.agent == "claude").unwrap();
        assert_eq!(claude.status, InstallStatus::Installed);
        let codex = report.results.iter().find(|r| r.agent == "codex").unwrap();
        assert_eq!(codex.status, InstallStatus::SkippedMissingBinary);
        let cursor = report.results.iter().find(|r| r.agent == "cursor").unwrap();
        assert_eq!(cursor.status, InstallStatus::SkippedMissingBinary);

        let settings = fs::read_to_string(home.join(".claude/settings.json")).unwrap();
        assert!(settings.contains(PAIKU_HOOK_MARKER));
        assert!(home.join(".paiku/hooks/paiku-record-session.sh").is_file());
        assert!(home.join(".paiku/claude-hook-sessions.json").is_file());

        // Seed an unrelated hook; re-install must keep it and not duplicate Paiku.
        let mut root: Value = serde_json::from_str(&settings).unwrap();
        root["hooks"]["SessionStart"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "hooks": [{"type": "command", "command": "echo unrelated"}]
            }));
        fs::write(
            home.join(".claude/settings.json"),
            serde_json::to_string_pretty(&root).unwrap(),
        )
        .unwrap();

        let report2 = install_agent_hooks_at(home, lookup);
        assert!(report2.any_installed());
        let settings2 = fs::read_to_string(home.join(".claude/settings.json")).unwrap();
        assert_eq!(settings2.matches(PAIKU_HOOK_MARKER).count(), 1);
        assert!(settings2.contains("echo unrelated"));
    }

    #[test]
    fn install_cursor_and_codex_when_present() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let lookup = |name: &str| -> Option<PathBuf> {
            match name {
                "codex" | "cursor-agent" => Some(home.join(name)),
                _ => None,
            }
        };
        let report = install_agent_hooks_at(home, lookup);
        assert_eq!(
            report
                .results
                .iter()
                .filter(|r| r.status == InstallStatus::Installed)
                .count(),
            2
        );
        let codex_hooks = fs::read_to_string(home.join(".codex/hooks.json")).unwrap();
        assert!(codex_hooks.contains(PAIKU_HOOK_MARKER));
        let codex_cfg = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
        assert!(codex_cfg.contains("hooks = true"));
        let cursor_hooks = fs::read_to_string(home.join(".cursor/hooks.json")).unwrap();
        assert!(cursor_hooks.contains(PAIKU_HOOK_MARKER));
        assert!(cursor_hooks.contains("beforeShellExecution"));

        // Idempotent re-run.
        let _ = install_agent_hooks_at(home, lookup);
        let cursor2 = fs::read_to_string(home.join(".cursor/hooks.json")).unwrap();
        assert_eq!(cursor2.matches(PAIKU_HOOK_MARKER).count(), 2); // shell + sessionStart
    }

    #[test]
    fn match_requires_paiku_tab_id() {
        let tabs = vec![
            TabHint {
                id: "t1".into(),
                cwd: Some("/a".into()),
                agent_session_id: None,
            },
            TabHint {
                id: "t2".into(),
                cwd: Some("/b".into()),
                agent_session_id: None,
            },
        ];
        let by_tab = HookSessionEntry {
            agent_session_id: "s1".into(),
            tab_id: Some("t2".into()),
            cwd: Some("/a".into()), // cwd should be ignored when tab matches
            lifecycle: None,
        };
        assert_eq!(match_hook_to_tab(&by_tab, &tabs).as_deref(), Some("t2"));

        // No PAIKU_TAB_ID ⇒ the agent ran outside Paiku (e.g. Cursor IDE sharing
        // ~/.cursor/hooks.json); a matching cwd must not bind it to a Paiku tab.
        let outside_paiku = HookSessionEntry {
            agent_session_id: "s2".into(),
            tab_id: None,
            cwd: Some("/a/".into()),
            lifecycle: None,
        };
        assert!(match_hook_to_tab(&outside_paiku, &tabs).is_none());

        let miss = HookSessionEntry {
            agent_session_id: "s3".into(),
            tab_id: Some("missing".into()),
            cwd: Some("/z".into()),
            lifecycle: None,
        };
        assert!(match_hook_to_tab(&miss, &tabs).is_none());
    }

    #[test]
    fn dump_install_evidence_for_qa() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let bin_dir = home.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        for name in ["claude", "codex", "cursor-agent"] {
            let p = bin_dir.join(name);
            fs::write(&p, "#!/bin/sh\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut perms = fs::metadata(&p).unwrap().permissions();
                perms.set_mode(0o755);
                fs::set_permissions(&p, perms).unwrap();
            }
        }
        let lookup = |name: &str| -> Option<PathBuf> {
            match name {
                "claude" | "codex" | "cursor-agent" => Some(bin_dir.join(name)),
                _ => None,
            }
        };
        let report = install_agent_hooks_at(home, lookup);
        let report2 = install_agent_hooks_at(home, lookup);
        assert!(report.any_installed());
        assert!(report2.any_installed());
        let out = PathBuf::from("/tmp/paiku-dev-evidence/agent-restore");
        let _ = fs::create_dir_all(&out);
        let _ = fs::write(
            out.join("install-report.txt"),
            format!(
                "first:\n{}\n\nsecond (idempotent):\n{}\n",
                report.summary(),
                report2.summary()
            ),
        );
        for (src, name) in [
            (home.join(".claude/settings.json"), "claude-settings.json"),
            (home.join(".codex/hooks.json"), "codex-hooks.json"),
            (home.join(".codex/config.toml"), "codex-config.toml"),
            (home.join(".cursor/hooks.json"), "cursor-hooks.json"),
            (
                home.join(".paiku/hooks/paiku-record-session.sh"),
                "paiku-record-session.sh",
            ),
        ] {
            if let Ok(bytes) = fs::read(&src) {
                let _ = fs::write(out.join(name), bytes);
            }
        }
        // Fixture hook write + association evidence.
        let _g = env_lock().lock().unwrap();
        std::env::set_var("HOME", home);
        upsert_hook_session(
            "claude",
            HookSessionEntry {
                agent_session_id: "fixture-claude-sess".into(),
                tab_id: Some("tab-fixture-1".into()),
                cwd: Some("/tmp/ws".into()),
                lifecycle: Some("running".into()),
            },
        )
        .unwrap();
        let tabs = vec![TabHint {
            id: "tab-fixture-1".into(),
            cwd: Some("/tmp/ws".into()),
            agent_session_id: None,
        }];
        let assoc = associations_from_hook_files(&tabs);
        let _ = fs::write(
            out.join("association-fixture.txt"),
            format!("{assoc:?}\n"),
        );
        let _ = fs::copy(
            hook_sessions_path("claude").unwrap(),
            out.join("claude-hook-sessions.json"),
        );
        std::env::remove_var("HOME");
        assert_eq!(assoc.len(), 1);
        assert_eq!(assoc[0].agent_session_id, "fixture-claude-sess");
    }

    #[test]
    fn health_not_installed_on_fresh_home() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        assert!(!hook_configs_installed_at(home));
        let report = ensure_agent_hooks_healthy_at(home);
        assert!(!report.configs_installed);
        assert!(!report.script_repaired);
        // Never create the capture script for users who never installed hooks.
        assert!(!home.join(".paiku/hooks/paiku-record-session.sh").exists());
    }

    #[test]
    fn health_repairs_missing_capture_script_when_configs_reference_it() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let lookup = |name: &str| -> Option<PathBuf> {
            (name == "claude").then(|| home.join("bin/claude"))
        };
        install_agent_hooks_at(home, lookup);
        let script = home.join(".paiku/hooks/paiku-record-session.sh");
        assert!(script.is_file());

        // ~/.paiku wiped (e.g. reset) while agent configs still point at the script.
        fs::remove_dir_all(home.join(".paiku")).unwrap();
        assert!(hook_configs_installed_at(home));
        let report = ensure_agent_hooks_healthy_at(home);
        assert!(report.configs_installed);
        assert!(report.script_repaired);
        assert!(script.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&script).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0o111, "capture script must be executable");
        }

        // Healthy second pass is a no-op.
        let again = ensure_agent_hooks_healthy_at(home);
        assert!(again.configs_installed);
        assert!(!again.script_repaired);
    }

    #[test]
    fn health_rewrites_stale_capture_script() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        install_agent_hooks_at(home, |name: &str| {
            (name == "cursor-agent").then(|| PathBuf::from("/x/cursor-agent"))
        });
        let script = home.join(".paiku/hooks/paiku-record-session.sh");
        fs::write(&script, "#!/bin/sh\n# old\n").unwrap();
        let report = ensure_agent_hooks_healthy_at(home);
        assert!(report.script_repaired);
        assert_eq!(fs::read_to_string(&script).unwrap(), capture_script_source());
    }

    #[test]
    fn install_hint_shows_once_only_when_hooks_never_installed() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        assert!(should_show_install_hint_at(home));
        mark_install_hint_shown_at(home).unwrap();
        assert!(!should_show_install_hint_at(home));

        let fresh = tempdir().unwrap();
        install_agent_hooks_at(fresh.path(), |name: &str| {
            (name == "codex").then(|| PathBuf::from("/x/codex"))
        });
        assert!(!should_show_install_hint_at(fresh.path()));
    }

    #[test]
    fn find_binary_in_gui_fallback_dirs() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let local_bin = home.join(".local/bin");
        fs::create_dir_all(&local_bin).unwrap();
        fs::write(local_bin.join("claude"), "#!/bin/sh\n").unwrap();
        let dirs = fallback_bin_dirs(home);
        assert!(dirs.contains(&local_bin));
        assert!(dirs.contains(&PathBuf::from("/opt/homebrew/bin")));
        assert_eq!(
            find_binary_in_dirs("claude", &dirs),
            Some(local_bin.join("claude"))
        );
        assert_eq!(find_binary_in_dirs("definitely-not-a-paiku-agent", &dirs), None);
    }

    #[test]
    fn associations_do_not_broadcast_one_session() {
        let _g = env_lock().lock().unwrap();
        let dir = tempdir().unwrap();
        std::env::set_var("HOME", dir.path());
        upsert_hook_session(
            "claude",
            HookSessionEntry {
                agent_session_id: "only-one".into(),
                tab_id: Some("t1".into()),
                cwd: Some("/a".into()),
                lifecycle: None,
            },
        )
        .unwrap();
        let tabs = vec![
            TabHint {
                id: "t1".into(),
                cwd: Some("/a".into()),
                agent_session_id: None,
            },
            TabHint {
                id: "t2".into(),
                cwd: Some("/a".into()),
                agent_session_id: None,
            },
        ];
        let assoc = associations_from_hook_files(&tabs);
        assert_eq!(assoc.len(), 1);
        assert_eq!(assoc[0].tab_id, "t1");
        std::env::remove_var("HOME");
    }

    #[test]
    fn associations_ignore_sessions_without_tab_id() {
        let _g = env_lock().lock().unwrap();
        let dir = tempdir().unwrap();
        std::env::set_var("HOME", dir.path());
        upsert_hook_session(
            "cursor",
            HookSessionEntry {
                agent_session_id: "ide-chat".into(),
                tab_id: None,
                cwd: Some("/a".into()),
                lifecycle: Some("beforeShellExecution".into()),
            },
        )
        .unwrap();
        let tabs = vec![TabHint {
            id: "t1".into(),
            cwd: Some("/a".into()),
            agent_session_id: None,
        }];
        let assoc = associations_from_hook_files(&tabs);
        std::env::remove_var("HOME");
        assert!(assoc.is_empty(), "{assoc:?}");
    }

    #[test]
    fn associations_ignore_cursor_even_with_tab_id() {
        // 0.4.18: cursor hook merge disabled (IDE/Grok ids are not Claude-style resumes).
        let _g = env_lock().lock().unwrap();
        let dir = tempdir().unwrap();
        std::env::set_var("HOME", dir.path());
        upsert_hook_session(
            "cursor",
            HookSessionEntry {
                agent_session_id: "grok-or-ide".into(),
                tab_id: Some("t1".into()),
                cwd: Some("/a".into()),
                lifecycle: Some("running".into()),
            },
        )
        .unwrap();
        upsert_hook_session(
            "claude",
            HookSessionEntry {
                agent_session_id: "real-claude".into(),
                tab_id: Some("t1".into()),
                cwd: Some("/a".into()),
                lifecycle: Some("running".into()),
            },
        )
        .unwrap();
        let tabs = vec![TabHint {
            id: "t1".into(),
            cwd: Some("/a".into()),
            agent_session_id: None,
        }];
        let assoc = associations_from_hook_files(&tabs);
        std::env::remove_var("HOME");
        assert_eq!(assoc.len(), 1, "{assoc:?}");
        assert_eq!(assoc[0].agent_kind, "claude");
        assert_eq!(assoc[0].agent_session_id, "real-claude");
    }
}
