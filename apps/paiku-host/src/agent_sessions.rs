//! Claude session registry + picker entries (File → Restore Previous Session…).
//!
//! - Registry: `~/.paiku/claude-sessions.json` (`{ "version": 1, "sessions": [SessionRecord] }`),
//!   written by the Claude `SessionStart` hook script (`agent_hooks`, only inside Paiku tabs)
//!   and by [`upsert_session_at`]. Upsert by `sessionId`, newest 200 kept, atomic tmp+rename.
//! - Fallback: when the registry is empty, recent transcripts under
//!   `~/.claude/projects/<slug(workspace)>/*.jsonl` ("From Claude history").
//! - Titles/descriptions come from bounded transcript reads (head/tail 256 KiB).
//!
//! Paiku never writes under `~/.claude/projects`.

use crate::session::resume_command;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const REGISTRY_FILE: &str = "claude-sessions.json";
pub const REGISTRY_CAP: usize = 200;
pub const HISTORY_FALLBACK_LIMIT: usize = 20;
/// Bytes read from the head (first prompt) and tail (`ai-title` / `summary`) of a transcript.
pub const TRANSCRIPT_WINDOW: u64 = 256 * 1024;
pub const TITLE_MAX_CHARS: usize = 60;
pub const DESCRIPTION_MAX_CHARS: usize = 140;
pub const HISTORY_SOURCE_LABEL: &str = "From Claude history";

/// One registry row (camelCase on disk; matches the hook script's writer).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    #[serde(default = "default_agent")]
    pub agent: String,
    pub session_id: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    /// Claude `SessionStart` source (`startup` / `resume` / `clear` / `compact`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

fn default_agent() -> String {
    "claude".into()
}

impl SessionRecord {
    /// New Claude record stamped "now" (ms precision, same as the hook script).
    pub fn new_claude(session_id: &str, cwd: &str) -> Self {
        let now = now_millis();
        Self {
            agent: "claude".into(),
            session_id: session_id.into(),
            cwd: cwd.into(),
            transcript_path: None,
            tab_id: None,
            created_at: now,
            last_seen_at: now,
            source: None,
        }
    }
}

fn now_millis() -> DateTime<Utc> {
    let now = Utc::now();
    DateTime::parse_from_rfc3339(&now.to_rfc3339_opts(SecondsFormat::Millis, true))
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or(now)
}

pub fn registry_path(home: &Path) -> PathBuf {
    home.join(".paiku").join(REGISTRY_FILE)
}

/// Registry rows, newest `lastSeenAt` first. Missing/corrupt file → empty; a malformed row is
/// skipped without dropping the rest.
pub fn load_registry(home: &Path) -> Vec<SessionRecord> {
    let Ok(raw) = fs::read_to_string(registry_path(home)) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    let mut out: Vec<SessionRecord> = value
        .get("sessions")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|r| serde_json::from_value::<SessionRecord>(r.clone()).ok())
                .filter(|r| !r.session_id.trim().is_empty())
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| b.last_seen_at.cmp(&a.last_seen_at));
    out
}

/// Upsert by `session_id` (keeps the first `createdAt`, bumps `lastSeenAt`, keeps a known
/// transcript path / tab id when the new record lacks one), cap at [`REGISTRY_CAP`], atomic write.
pub fn upsert_session_at(home: &Path, record: SessionRecord) -> Result<(), String> {
    let mut rows = load_registry(home);
    let mut record = record;
    if let Some(prev) = rows.iter().find(|r| r.session_id == record.session_id) {
        record.created_at = prev.created_at.min(record.created_at);
        record.last_seen_at = record.last_seen_at.max(prev.last_seen_at);
        if record.transcript_path.is_none() {
            record.transcript_path = prev.transcript_path.clone();
        }
        if record.tab_id.is_none() {
            record.tab_id = prev.tab_id.clone();
        }
    }
    rows.retain(|r| r.session_id != record.session_id);
    rows.push(record);
    rows.sort_by(|a, b| b.last_seen_at.cmp(&a.last_seen_at));
    rows.truncate(REGISTRY_CAP);
    save_registry(home, &rows)
}

fn save_registry(home: &Path, rows: &[SessionRecord]) -> Result<(), String> {
    let path = registry_path(home);
    let body = serde_json::json!({ "version": 1, "sessions": rows });
    let json = serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?;
    atomic_write(&path, format!("{json}\n").as_bytes())
}

/// Write `bytes` to a unique sibling tmp file, then rename over `path`.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("no parent for {}", path.display()))?;
    fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = parent.join(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    fs::write(&tmp, bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("rename {} → {}: {e}", tmp.display(), path.display())
    })
}

// ---------------------------------------------------------------------------
// Claude project dirs
// ---------------------------------------------------------------------------

/// Claude's project-dir slug: every non-ASCII-alphanumeric char of the **launch** cwd becomes
/// `-` (so `/` and `.` → `-`; `/a/.b` → `-a--b`). Verified 2026-12-11 against every dir in a
/// real `~/.claude/projects` (Claude 2.1.345): the dir is keyed by the cwd `claude` started in.
pub fn claude_project_slug(cwd: &str) -> String {
    cwd.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

pub fn claude_projects_dir(home: &Path) -> PathBuf {
    home.join(".claude").join("projects")
}

pub fn claude_project_dir(home: &Path, cwd: &str) -> PathBuf {
    claude_projects_dir(home).join(claude_project_slug(cwd.trim_end_matches('/')))
}

/// Default transcript location for a session started in `cwd`.
pub fn claude_transcript_path(home: &Path, cwd: &str, session_id: &str) -> PathBuf {
    claude_project_dir(home, cwd).join(format!("{session_id}.jsonl"))
}

// ---------------------------------------------------------------------------
// Transcript parsing (bounded)
// ---------------------------------------------------------------------------

/// What we learned from a transcript's head and tail windows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranscriptInfo {
    /// Last `ai-title` entry's `aiTitle` (tail preferred, head fallback).
    pub ai_title: Option<String>,
    /// Last `summary` entry's `summary`.
    pub summary: Option<String>,
    /// First real user prompt (not meta / command / tool result / sidechain).
    pub first_prompt: Option<String>,
    /// First slash-command invocation (`/name args`, whitespace-collapsed) — used for the
    /// description / title only when there is no plain prompt (CEO decision 2026-12-11).
    /// Built-in housekeeping commands (`/login`, `/model`, …) are ignored.
    pub first_command: Option<String>,
}

/// Read at most [`TRANSCRIPT_WINDOW`] bytes from the head and from the tail.
pub fn read_transcript_info(path: &Path) -> std::io::Result<TranscriptInfo> {
    let mut file = fs::File::open(path)?;
    let len = file.metadata()?.len();

    let mut head = Vec::new();
    (&mut file).take(TRANSCRIPT_WINDOW).read_to_end(&mut head)?;
    let head_complete = len <= TRANSCRIPT_WINDOW;
    let head_lines = complete_lines(&head, false, !head_complete);

    let mut info = TranscriptInfo::default();
    scan_lines(&head_lines, &mut info, true);

    if !head_complete {
        // Start one byte early and drop everything up to the first newline: if the window
        // begins exactly on a line boundary that byte is the previous `\n`, so no line is lost.
        let start = len - TRANSCRIPT_WINDOW - 1;
        file.seek(SeekFrom::Start(start))?;
        let mut tail = Vec::new();
        file.take(TRANSCRIPT_WINDOW + 1).read_to_end(&mut tail)?;
        // Titles found in the tail override head ones (they are newer).
        let tail_lines = complete_lines(&tail, true, false);
        let mut tail_info = TranscriptInfo::default();
        scan_lines(&tail_lines, &mut tail_info, false);
        if tail_info.ai_title.is_some() {
            info.ai_title = tail_info.ai_title;
        }
        if tail_info.summary.is_some() {
            info.summary = tail_info.summary;
        }
    }
    Ok(info)
}

/// Split into lines; drop a leading partial line (`skip_first`) / trailing partial line.
fn complete_lines(buf: &[u8], skip_first: bool, drop_last_partial: bool) -> Vec<&[u8]> {
    let mut lines: Vec<&[u8]> = buf.split(|b| *b == b'\n').collect();
    if skip_first && !lines.is_empty() {
        lines.remove(0);
    }
    if drop_last_partial && !buf.ends_with(b"\n") {
        lines.pop();
    }
    lines
}

fn scan_lines(lines: &[&[u8]], info: &mut TranscriptInfo, want_prompt: bool) {
    for line in lines {
        let line = trim_ascii(line);
        if line.is_empty() || line[0] != b'{' {
            continue;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        match v.get("type").and_then(Value::as_str) {
            Some("ai-title") => {
                if let Some(t) = non_empty_str(v.get("aiTitle")) {
                    info.ai_title = Some(t);
                }
            }
            Some("summary") => {
                if let Some(t) = non_empty_str(v.get("summary")) {
                    info.summary = Some(t);
                }
            }
            Some("user") if want_prompt && info.first_prompt.is_none() => {
                info.first_prompt = real_user_prompt(&v);
                if info.first_prompt.is_none() && info.first_command.is_none() {
                    info.first_command = slash_command_invocation(&v);
                }
            }
            _ => {}
        }
    }
}

fn trim_ascii(b: &[u8]) -> &[u8] {
    let start = b.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(b.len());
    let end = b
        .iter()
        .rposition(|c| !c.is_ascii_whitespace())
        .map(|i| i + 1)
        .unwrap_or(start);
    &b[start..end.max(start)]
}

fn non_empty_str(v: Option<&Value>) -> Option<String> {
    let s = collapse_ws(v?.as_str()?);
    (!s.is_empty()).then_some(s)
}

/// Prefixes of user-role text that Claude Code injects (slash commands, local command output,
/// background task notices, interrupts, reminders) — not something the user typed as a prompt.
const SYNTHETIC_PREFIXES: &[&str] = &[
    "<command-",
    "<local-command",
    "<task-notification",
    "<system-reminder",
    "<artifact-content",
    "<user-prompt-submit-hook",
    "[Request interrupted",
    "Caveat:",
];

fn real_user_prompt(v: &Value) -> Option<String> {
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    if flag("isMeta") || flag("isSidechain") || flag("isCompactSummary") || flag("isVisibleInTranscriptOnly") {
        return None;
    }
    let content = v.get("message")?.get("content")?;
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => {
            // A tool result turn is not a prompt.
            if parts
                .iter()
                .any(|p| p.get("type").and_then(Value::as_str) == Some("tool_result"))
            {
                return None;
            }
            parts
                .iter()
                .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join(" ")
        }
        _ => return None,
    };
    let trimmed = text.trim_start();
    if SYNTHETIC_PREFIXES.iter().any(|p| trimmed.starts_with(p)) {
        return None;
    }
    let cleaned = collapse_ws(&strip_pasted_tags(trimmed));
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Built-in Claude Code commands that say nothing about what the session is for.
const HOUSEKEEPING_COMMANDS: &[&str] = &[
    "add-dir", "agents", "bug", "clear", "config", "context", "cost", "doctor", "exit", "export",
    "help", "hooks", "ide", "login", "logout", "mcp", "memory", "model", "output-style",
    "permissions", "privacy-settings", "release-notes", "resume", "status", "statusline",
    "terminal-setup", "theme", "upgrade", "usage", "vim",
];

/// Text between `<tag>` and `</tag>` (first occurrence).
fn tag_text<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = s.find(&open)? + open.len();
    let end = s[start..].find(&close)? + start;
    Some(&s[start..end])
}

/// `<command-name>/p-ceo</command-name><command-args>continue …</command-args>` →
/// `/p-ceo continue …` (whitespace-collapsed). `None` for non-command lines, meta/sidechain
/// rows and built-in housekeeping commands.
fn slash_command_invocation(v: &Value) -> Option<String> {
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    if flag("isMeta") || flag("isSidechain") || flag("isCompactSummary") {
        return None;
    }
    let content = v.get("message")?.get("content")?;
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(" "),
        _ => return None,
    };
    let name = collapse_ws(tag_text(&text, "command-name")?);
    if name.is_empty() {
        return None;
    }
    let name = if name.starts_with('/') { name } else { format!("/{name}") };
    if HOUSEKEEPING_COMMANDS.contains(&name.trim_start_matches('/')) {
        return None;
    }
    let args = tag_text(&text, "command-args")
        .map(|a| collapse_ws(&strip_pasted_tags(a)))
        .unwrap_or_default();
    Some(if args.is_empty() { name } else { format!("{name} {args}") })
}

/// Drop `<pasted_content …>` / `</pasted_content>` wrapper tags, keep the pasted text.
fn strip_pasted_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("<pasted_content") {
        out.push_str(&rest[..i]);
        match rest[i..].find('>') {
            Some(j) => rest = &rest[i + j + 1..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out.replace("</pasted_content>", " ")
}

pub fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Truncate to `max` chars (char-boundary safe), ending with `…` when cut.
pub fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out = out.trim_end().to_string();
    out.push('…');
    out
}

/// FR4: last `ai-title` → last `summary` → first prompt (~60 chars) → `Claude session <id8>`.
pub fn title_for(info: &TranscriptInfo, session_id: &str) -> String {
    if let Some(t) = info.ai_title.as_ref().or(info.summary.as_ref()) {
        return truncate_chars(t, TITLE_MAX_CHARS);
    }
    if let Some(p) = info.first_prompt.as_ref().or(info.first_command.as_ref()) {
        return truncate_chars(p, TITLE_MAX_CHARS);
    }
    fallback_title(session_id)
}

pub fn fallback_title(session_id: &str) -> String {
    let short: String = session_id.chars().take(8).collect();
    format!("Claude session {short}")
}

/// FR5: first real prompt, whitespace-collapsed, ~140 chars; else the first slash-command
/// invocation (`/p-ceo continue …`); empty when neither exists.
pub fn description_for(info: &TranscriptInfo) -> String {
    info.first_prompt
        .as_deref()
        .or(info.first_command.as_deref())
        .map(|p| truncate_chars(p, DESCRIPTION_MAX_CHARS))
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Picker entries (public API for the native picker)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerSource {
    /// `~/.paiku/claude-sessions.json` (captured inside a Paiku tab).
    Registry,
    /// `~/.claude/projects/<slug>/*.jsonl` fallback for the Open Terminal Folder.
    ClaudeHistory,
}

impl PickerSource {
    /// Row badge text; `None` for registry rows.
    pub fn label(self) -> Option<&'static str> {
        match self {
            PickerSource::Registry => None,
            PickerSource::ClaudeHistory => Some(HISTORY_SOURCE_LABEL),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerEntry {
    /// Always `"claude"` today (Codex/Cursor later).
    pub agent: String,
    pub session_id: String,
    pub title: String,
    /// First real prompt (may be empty).
    pub description: String,
    /// Launch cwd (resume must run here; Claude keys transcripts by it).
    pub cwd: String,
    pub transcript_path: Option<PathBuf>,
    /// Paiku tab that recorded the session (registry rows only).
    pub tab_id: Option<String>,
    /// max(`lastSeenAt`, transcript mtime); newest-first sort key.
    pub last_seen: Option<DateTime<Utc>>,
    pub transcript_missing: bool,
    pub source: PickerSource,
}

impl PickerEntry {
    /// `claude --resume <id>`.
    pub fn resume_command(&self) -> Option<String> {
        resume_command(&self.agent, &self.session_id)
    }

    /// Folder label for the secondary line (cwd basename; full path goes in the tooltip).
    pub fn folder_label(&self) -> String {
        folder_label(&self.cwd)
    }
}

pub fn folder_label(cwd: &str) -> String {
    let trimmed = cwd.trim_end_matches('/');
    if trimmed.is_empty() {
        return if cwd.is_empty() { String::new() } else { "/".into() };
    }
    Path::new(trimmed)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| trimmed.to_string())
}

/// `just now` / `5 min ago` / `3 h ago` / `yesterday` / `4 days ago` / `2026-11-02`.
pub fn format_relative_time(then: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let secs = (now - then).num_seconds();
    if secs < 60 {
        return "just now".into();
    }
    let mins = secs / 60;
    if mins < 60 {
        return format!("{mins} min ago");
    }
    let hours = mins / 60;
    if hours < 24 {
        return format!("{hours} h ago");
    }
    let days = hours / 24;
    match days {
        1 => "yesterday".into(),
        2..=6 => format!("{days} days ago"),
        _ => then.format("%Y-%m-%d").to_string(),
    }
}

fn mtime_utc(path: &Path) -> Option<DateTime<Utc>> {
    let t: SystemTime = fs::metadata(path).ok()?.modified().ok()?;
    Some(DateTime::<Utc>::from(t))
}

fn entry_from_transcript(
    session_id: &str,
    cwd: &str,
    transcript: Option<PathBuf>,
    last_seen: Option<DateTime<Utc>>,
    tab_id: Option<String>,
    source: PickerSource,
) -> PickerEntry {
    let info = transcript.as_deref().and_then(|p| read_transcript_info(p).ok());
    let transcript_missing = info.is_none();
    let info = info.unwrap_or_default();
    let mtime = transcript.as_deref().and_then(mtime_utc);
    let last_seen = match (last_seen, mtime) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    PickerEntry {
        agent: "claude".into(),
        session_id: session_id.into(),
        title: title_for(&info, session_id),
        description: description_for(&info),
        cwd: cwd.into(),
        transcript_path: transcript,
        tab_id,
        last_seen,
        transcript_missing,
        source,
    }
}

/// Resolve a registry row's transcript: recorded `transcriptPath` if present on disk, else
/// `~/.claude/projects/<slug(cwd)>/<id>.jsonl` if present.
fn resolve_transcript(home: &Path, rec: &SessionRecord) -> Option<PathBuf> {
    if let Some(p) = rec.transcript_path.as_deref().map(PathBuf::from) {
        if p.is_file() {
            return Some(p);
        }
    }
    if rec.cwd.is_empty() {
        return None;
    }
    let p = claude_transcript_path(home, &rec.cwd, &rec.session_id);
    p.is_file().then_some(p)
}

/// Picker rows, newest first. **Blocking file I/O — call off the main thread.**
///
/// Registry rows (all of them, ≤200). When the registry is empty and `workspace_cwd` is set,
/// falls back to the newest [`HISTORY_FALLBACK_LIMIT`] transcripts in that folder's Claude
/// project dir ([`PickerSource::ClaudeHistory`]).
pub fn list_picker_entries(home: &Path, workspace_cwd: Option<&Path>) -> Vec<PickerEntry> {
    let registry = load_registry(home);
    let mut out: Vec<PickerEntry> = if registry.is_empty() {
        workspace_cwd
            .map(|ws| history_entries(home, ws))
            .unwrap_or_default()
    } else {
        registry
            .iter()
            .filter(|r| r.agent == "claude")
            .map(|r| {
                let transcript = resolve_transcript(home, r);
                let missing = transcript.is_none();
                let mut e = entry_from_transcript(
                    &r.session_id,
                    &r.cwd,
                    transcript,
                    Some(r.last_seen_at),
                    r.tab_id.clone(),
                    PickerSource::Registry,
                );
                if missing {
                    e.transcript_path = r.transcript_path.as_deref().map(PathBuf::from);
                }
                e
            })
            .collect()
    };
    out.sort_by(|a, b| b.last_seen.cmp(&a.last_seen));
    out
}

/// Convenience: [`list_picker_entries`] under the real `$HOME`.
pub fn list_picker_entries_for_user(workspace_cwd: Option<&Path>) -> Vec<PickerEntry> {
    match std::env::var_os("HOME") {
        Some(h) => list_picker_entries(Path::new(&h), workspace_cwd),
        None => Vec::new(),
    }
}

fn history_entries(home: &Path, workspace: &Path) -> Vec<PickerEntry> {
    let cwd = workspace.to_string_lossy().trim_end_matches('/').to_string();
    if cwd.is_empty() {
        return Vec::new();
    }
    let dir = claude_project_dir(home, &cwd);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<(PathBuf, SystemTime)> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("jsonl") && p.is_file())
        .filter(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                // Legacy top-level subagent transcripts are not resumable sessions.
                .is_some_and(|s| !s.is_empty() && !s.starts_with("agent-"))
        })
        .filter_map(|p| {
            let m = fs::metadata(&p).ok()?.modified().ok()?;
            Some((p, m))
        })
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1));
    files.truncate(HISTORY_FALLBACK_LIMIT);
    files
        .into_iter()
        .map(|(p, _)| {
            let id = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string();
            entry_from_transcript(&id, &cwd, Some(p), None, None, PickerSource::ClaudeHistory)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use std::io::Write;
    use tempfile::tempdir;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/claude")
            .join(name)
    }

    fn rec(id: &str, cwd: &str, seen: DateTime<Utc>) -> SessionRecord {
        SessionRecord {
            agent: "claude".into(),
            session_id: id.into(),
            cwd: cwd.into(),
            transcript_path: None,
            tab_id: None,
            created_at: seen,
            last_seen_at: seen,
            source: Some("startup".into()),
        }
    }

    // ---- FR1 registry ----

    #[test]
    fn registry_upsert_keeps_created_bumps_last_seen_and_merges_fields() {
        let home = tempdir().unwrap();
        let t0 = Utc::now() - Duration::hours(2);
        let mut first = rec("s1", "/w", t0);
        first.tab_id = Some("tab-1".into());
        first.transcript_path = Some("/w/t.jsonl".into());
        upsert_session_at(home.path(), first).unwrap();

        let t1 = t0 + Duration::minutes(30);
        let mut again = rec("s1", "/w2", t1);
        again.source = Some("resume".into());
        upsert_session_at(home.path(), again).unwrap();

        let rows = load_registry(home.path());
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(r.created_at, t0);
        assert_eq!(r.last_seen_at, t1);
        assert_eq!(r.cwd, "/w2");
        assert_eq!(r.source.as_deref(), Some("resume"));
        assert_eq!(r.tab_id.as_deref(), Some("tab-1"), "tab id kept when new row lacks one");
        assert_eq!(r.transcript_path.as_deref(), Some("/w/t.jsonl"));
    }

    #[test]
    fn registry_caps_at_200_newest_and_sorts_newest_first() {
        let home = tempdir().unwrap();
        let base = Utc::now() - Duration::days(1);
        for i in 0..205 {
            upsert_session_at(home.path(), rec(&format!("s{i}"), "/w", base + Duration::seconds(i)))
                .unwrap();
        }
        let rows = load_registry(home.path());
        assert_eq!(rows.len(), REGISTRY_CAP);
        assert_eq!(rows[0].session_id, "s204");
        assert_eq!(rows.last().unwrap().session_id, "s5");
        assert!(rows.iter().all(|r| r.session_id != "s0"));
    }

    #[test]
    fn registry_write_is_atomic_and_leaves_no_tmp_files() {
        let home = tempdir().unwrap();
        upsert_session_at(home.path(), rec("a", "/w", Utc::now())).unwrap();
        upsert_session_at(home.path(), rec("b", "/w", Utc::now())).unwrap();
        let dir = home.path().join(".paiku");
        let names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec![REGISTRY_FILE.to_string()], "{names:?}");
        let v: Value = serde_json::from_str(&fs::read_to_string(registry_path(home.path())).unwrap())
            .unwrap();
        assert_eq!(v["version"], 1);
        assert_eq!(v["sessions"].as_array().unwrap().len(), 2);
        assert!(v["sessions"][0]["sessionId"].is_string(), "camelCase on disk");
        assert!(v["sessions"][0]["lastSeenAt"].is_string());
    }

    #[test]
    fn registry_tolerates_missing_corrupt_and_bad_rows() {
        let home = tempdir().unwrap();
        assert!(load_registry(home.path()).is_empty());
        fs::create_dir_all(home.path().join(".paiku")).unwrap();
        fs::write(registry_path(home.path()), "{ not json").unwrap();
        assert!(load_registry(home.path()).is_empty());
        fs::write(
            registry_path(home.path()),
            r#"{"version":1,"sessions":[{"sessionId":"ok","cwd":"/w","createdAt":"2026-12-11T06:30:22.078Z","lastSeenAt":"2026-12-11T06:30:22.078Z"},{"sessionId":"bad","createdAt":"nope"},{"sessionId":"","createdAt":"2026-12-11T06:30:22.078Z","lastSeenAt":"2026-12-11T06:30:22.078Z"}]}"#,
        )
        .unwrap();
        let rows = load_registry(home.path());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].agent, "claude", "agent defaults to claude");
        // Corrupt registry is replaced (not appended to garbage) on next upsert.
        upsert_session_at(home.path(), rec("new", "/w", Utc::now())).unwrap();
        assert_eq!(load_registry(home.path()).len(), 2);
    }

    // ---- slug ----

    #[test]
    fn slug_matches_real_claude_project_dirs() {
        // Real (dir, launch cwd) pairs observed in ~/.claude/projects on 2026-12-11.
        for (cwd, slug) in [
            ("/Users/abhisheksingh/Documents/db/paiku", "-Users-abhisheksingh-Documents-db-paiku"),
            (
                "/Users/abhisheksingh/Documents/work/spec-and-skills/docker",
                "-Users-abhisheksingh-Documents-work-spec-and-skills-docker",
            ),
            (
                "/private/tmp/claude-501/s/208714051607/scratchpad/claude-scroll-cwd",
                "-private-tmp-claude-501-s-208714051607-scratchpad-claude-scroll-cwd",
            ),
            ("/Users/me/.claude", "-Users-me--claude"),
            ("/Users/me/my_app v2", "-Users-me-my-app-v2"),
        ] {
            assert_eq!(claude_project_slug(cwd), slug, "{cwd}");
        }
        let home = Path::new("/h");
        assert_eq!(
            claude_transcript_path(home, "/w/x/", "abc"),
            PathBuf::from("/h/.claude/projects/-w-x/abc.jsonl"),
            "trailing slash ignored"
        );
    }

    // ---- FR4 / FR5 title + description ----

    #[test]
    fn last_ai_title_wins_over_summary_and_prompt() {
        let info = read_transcript_info(&fixture("ai-title.jsonl")).unwrap();
        assert_eq!(info.ai_title.as_deref(), Some("Fix flaky login test"));
        assert_eq!(
            info.first_prompt.as_deref(),
            Some("Fix the flaky login test in the auth module please"),
            "meta / command / local-command lines skipped; whitespace collapsed"
        );
        assert_eq!(title_for(&info, "11111111-x"), "Fix flaky login test");
        assert_eq!(description_for(&info), "Fix the flaky login test in the auth module please");
    }

    #[test]
    fn summary_is_title_fallback() {
        let info = read_transcript_info(&fixture("summary-only.jsonl")).unwrap();
        assert_eq!(info.ai_title, None);
        assert_eq!(title_for(&info, "22222222"), "Billing exporter refactor", "last summary");
        assert_eq!(description_for(&info), "Refactor the billing exporter");
    }

    #[test]
    fn first_prompt_fallback_skips_synthetic_lines_and_truncates() {
        let info = read_transcript_info(&fixture("first-prompt-only.jsonl")).unwrap();
        let prompt = info.first_prompt.clone().unwrap();
        assert!(prompt.starts_with("Please investigate why the nightly export job"), "{prompt}");
        let title = title_for(&info, "33333333");
        assert_eq!(title.chars().count(), TITLE_MAX_CHARS);
        assert!(title.ends_with('…'));
        let desc = description_for(&info);
        assert!(desc.chars().count() <= DESCRIPTION_MAX_CHARS);
        assert!(desc.ends_with('…'));
        assert!(!desc.contains("Sidechain"));
    }

    #[test]
    fn no_prompt_falls_back_to_session_id_title() {
        let info = read_transcript_info(&fixture("no-prompt.jsonl")).unwrap();
        assert_eq!(info, TranscriptInfo::default());
        assert_eq!(
            title_for(&info, "44444444-aaaa-4bbb-8ccc-000000000004"),
            "Claude session 44444444"
        );
        assert_eq!(description_for(&info), "");
    }

    #[test]
    fn slash_command_is_description_and_title_fallback_when_no_plain_prompt() {
        let info = read_transcript_info(&fixture("slash-command-only.jsonl")).unwrap();
        assert_eq!(info.first_prompt, None);
        assert_eq!(
            info.first_command.as_deref(),
            Some("/p-ceo continue on fixes and improvement"),
            "built-in /model skipped; name + args, whitespace collapsed"
        );
        assert_eq!(description_for(&info), "/p-ceo continue on fixes and improvement");
        assert_eq!(title_for(&info, "55555555-x"), "/p-ceo continue on fixes and improvement");
    }

    #[test]
    fn slash_command_keeps_ai_title_and_loses_to_a_later_plain_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.jsonl");
        fs::write(
            &p,
            concat!(
                r#"{"type":"user","message":{"content":"<command-message>p-dev</command-message>\n<command-name>/p-dev</command-name>\n<command-args>fix   it</command-args>"}}"#, "\n",
                r#"{"type":"user","message":{"content":"Actually just run the tests"}}"#, "\n",
                r#"{"type":"ai-title","aiTitle":"Run the tests"}"#, "\n",
            ),
        )
        .unwrap();
        let info = read_transcript_info(&p).unwrap();
        assert_eq!(info.first_command.as_deref(), Some("/p-dev fix it"));
        assert_eq!(description_for(&info), "Actually just run the tests", "plain prompt wins");
        assert_eq!(title_for(&info, "x"), "Run the tests", "ai-title wins");
    }

    #[test]
    fn missing_transcript_is_an_error() {
        assert!(read_transcript_info(Path::new("/definitely/not/here.jsonl")).is_err());
    }

    #[test]
    fn pasted_content_tags_are_stripped() {
        let v: Value = serde_json::from_str(
            r#"{"type":"user","message":{"content":"<pasted_content id=\"x\">hello\nworld</pasted_content> fix it"}}"#,
        )
        .unwrap();
        assert_eq!(real_user_prompt(&v).as_deref(), Some("hello world fix it"));
    }

    // ---- FR6 bounded reads ----

    fn big_transcript(dir: &Path, mid_title: bool, tail_title: bool) -> PathBuf {
        let p = dir.join("big.jsonl");
        let mut f = fs::File::create(&p).unwrap();
        writeln!(f, r#"{{"type":"user","message":{{"content":"Head prompt here"}}}}"#).unwrap();
        let filler = format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"text","text":"{}"}}]}}}}"#,
            "x".repeat(1000)
        );
        for i in 0..1200 {
            if mid_title && i == 600 {
                writeln!(f, r#"{{"type":"ai-title","aiTitle":"Middle title"}}"#).unwrap();
            }
            writeln!(f, "{filler}").unwrap();
        }
        if tail_title {
            writeln!(f, r#"{{"type":"ai-title","aiTitle":"Tail title"}}"#).unwrap();
        }
        p
    }

    #[test]
    fn large_transcript_reads_head_prompt_and_tail_title() {
        let dir = tempdir().unwrap();
        let p = big_transcript(dir.path(), true, true);
        assert!(fs::metadata(&p).unwrap().len() > 3 * TRANSCRIPT_WINDOW);
        let info = read_transcript_info(&p).unwrap();
        assert_eq!(info.first_prompt.as_deref(), Some("Head prompt here"));
        assert_eq!(info.ai_title.as_deref(), Some("Tail title"));
    }

    #[test]
    fn large_transcript_does_not_scan_the_middle() {
        let dir = tempdir().unwrap();
        let p = big_transcript(dir.path(), true, false);
        let info = read_transcript_info(&p).unwrap();
        assert_eq!(info.ai_title, None, "middle (outside head/tail windows) is not read");
        assert_eq!(title_for(&info, "x"), "Head prompt here");
    }

    // ---- picker entries ----

    fn install_transcript(home: &Path, cwd: &str, id: &str, fixture_name: &str) -> PathBuf {
        let p = claude_transcript_path(home, cwd, id);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::copy(fixture(fixture_name), &p).unwrap();
        p
    }

    #[test]
    fn picker_lists_registry_newest_first_with_titles_and_missing_flag() {
        let home = tempdir().unwrap();
        let h = home.path();
        let old = Utc::now() - Duration::days(30);
        install_transcript(h, "/ws/a", "s-old", "summary-only.jsonl");
        let t = install_transcript(h, "/ws/b", "s-new", "ai-title.jsonl");
        // Make the transcript mtimes old so lastSeenAt decides ordering.
        for p in [&t, &claude_transcript_path(h, "/ws/a", "s-old")] {
            let f = fs::File::options().write(true).open(p).unwrap();
            f.set_modified((old - Duration::days(1)).into()).unwrap();
        }
        upsert_session_at(h, rec("s-old", "/ws/a", old)).unwrap();
        let mut newer = rec("s-new", "/ws/b", old + Duration::days(1));
        newer.tab_id = Some("tab-9".into());
        newer.transcript_path = Some(t.to_string_lossy().into_owned());
        upsert_session_at(h, newer).unwrap();
        upsert_session_at(h, rec("s-gone", "/ws/c", old - Duration::days(2))).unwrap();

        let rows = list_picker_entries(h, Some(Path::new("/ws/a")));
        let ids: Vec<&str> = rows.iter().map(|r| r.session_id.as_str()).collect();
        assert_eq!(ids, vec!["s-new", "s-old", "s-gone"]);

        assert_eq!(rows[0].title, "Fix flaky login test");
        assert_eq!(rows[0].tab_id.as_deref(), Some("tab-9"));
        assert_eq!(rows[0].source, PickerSource::Registry);
        assert_eq!(rows[0].resume_command().as_deref(), Some("claude --resume s-new"));
        assert_eq!(rows[0].folder_label(), "b");
        assert!(!rows[0].transcript_missing);

        assert_eq!(rows[1].title, "Billing exporter refactor");
        assert_eq!(rows[1].transcript_path, Some(claude_transcript_path(h, "/ws/a", "s-old")));

        assert!(rows[2].transcript_missing);
        assert_eq!(rows[2].title, "Claude session s-gone");
        assert!(rows[2].resume_command().is_some(), "missing transcript stays launchable");
    }

    #[test]
    fn picker_falls_back_to_claude_history_only_when_registry_empty() {
        let home = tempdir().unwrap();
        let h = home.path();
        let ws = "/Users/me/proj.v2";
        let dir = claude_project_dir(h, ws);
        fs::create_dir_all(&dir).unwrap();
        let base = SystemTime::now() - std::time::Duration::from_secs(10_000);
        for i in 0..25u64 {
            let p = dir.join(format!("hist-{i:02}.jsonl"));
            fs::copy(fixture("ai-title.jsonl"), &p).unwrap();
            fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(base + std::time::Duration::from_secs(i * 10))
                .unwrap();
        }
        fs::write(dir.join("agent-abc.jsonl"), "{}\n").unwrap();
        fs::write(dir.join("notes.txt"), "x").unwrap();

        assert!(list_picker_entries(h, None).is_empty(), "no workspace → nothing");
        let rows = list_picker_entries(h, Some(Path::new(ws)));
        assert_eq!(rows.len(), HISTORY_FALLBACK_LIMIT);
        assert_eq!(rows[0].session_id, "hist-24");
        assert!(rows.iter().all(|r| r.source == PickerSource::ClaudeHistory));
        assert!(rows.iter().all(|r| r.cwd == ws));
        assert_eq!(rows[0].source.label(), Some(HISTORY_SOURCE_LABEL));
        assert!(rows.iter().all(|r| !r.session_id.starts_with("agent-")));

        // Once the registry has anything, history is not mixed in.
        upsert_session_at(h, rec("reg-1", ws, Utc::now())).unwrap();
        let rows = list_picker_entries(h, Some(Path::new(ws)));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source, PickerSource::Registry);
    }

    #[test]
    fn picker_handles_200_large_entries_quickly() {
        let home = tempdir().unwrap();
        let h = home.path();
        let big = big_transcript(home.path(), false, true);
        let now = Utc::now();
        for i in 0..REGISTRY_CAP {
            let id = format!("s{i:03}");
            let p = claude_transcript_path(h, "/ws", &id);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::hard_link(&big, &p).unwrap();
            upsert_session_at(h, rec(&id, "/ws", now - Duration::seconds(i as i64))).unwrap();
        }
        let started = std::time::Instant::now();
        let rows = list_picker_entries(h, None);
        let took = started.elapsed();
        assert_eq!(rows.len(), REGISTRY_CAP);
        assert!(rows.iter().all(|r| r.title == "Tail title"));
        assert!(took < std::time::Duration::from_secs(5), "took {took:?}");
    }

    #[test]
    fn relative_time_and_folder_labels() {
        let now = Utc::now();
        assert_eq!(format_relative_time(now, now), "just now");
        assert_eq!(format_relative_time(now - Duration::minutes(5), now), "5 min ago");
        assert_eq!(format_relative_time(now - Duration::hours(3), now), "3 h ago");
        assert_eq!(format_relative_time(now - Duration::hours(30), now), "yesterday");
        assert_eq!(format_relative_time(now - Duration::days(4), now), "4 days ago");
        let old = now - Duration::days(40);
        assert_eq!(format_relative_time(old, now), old.format("%Y-%m-%d").to_string());
        assert_eq!(folder_label("/Users/me/proj/"), "proj");
        assert_eq!(folder_label("/"), "/");
        assert_eq!(folder_label(""), "");
    }

    #[test]
    fn truncate_is_char_boundary_safe() {
        assert_eq!(truncate_chars("héllo wörld", 5), "héll…");
        assert_eq!(truncate_chars("short", 60), "short");
    }
}
