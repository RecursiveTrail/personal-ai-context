# Paiku native — Claude session picker replaces "Restore Previous Session" (requirements)

Status: **Shipped 0.4.22** (PM PASS 2026-12-11) — native UI shipped; real-`claude`-in-a-Paiku-tab items marked human-check · Owner: p-ceo · Date: 2026-12-11 · Priority: P1 (core flow, currently broken)

## Problem

**File → Restore Previous Session** (⌘⇧O) does not work for the user. The current design (0.4.12–0.4.18) restores a `previous-session.json` layout snapshot, then auto-injects `claude --resume <id>` per tab. That only works if agent hooks were installed and matched to tabs. On the user's machine `~/.paiku/claude-hook-sessions.json` **does not exist** and `~/.claude/settings.json` has **no** `SessionStart` hook, so no session id was ever captured. Even when it works, the user can't see or choose *which* session comes back.

Decision (user, 2026-12-11): **change the approach completely.** Record each Claude session started in Paiku in a local registry. **File → Restore Previous Session…** opens a modal that lists those sessions with a short title and description. Clicking one runs the resume command. **Claude only** for now; Codex/Cursor later, through the same abstraction.

## Goals

- Every Claude Code session started inside a Paiku Terminal tab is saved locally (session id, cwd, timestamps).
- A picker modal lists them newest first, each with a human-readable title and a short description.
- One click relaunches that session in a Paiku Terminal tab via `claude --resume <id>` in the session's cwd.

## Non-goals

- Codex / cursor-agent support (keep an `agent` field so they can be added later; no UI for them now).
- Restoring the full window layout (tabs/previews) from `previous-session.json`. Normal launch-time `session.json` persistence of tabs/previews stays.
- Editing or renaming sessions, search across transcripts, syncing to the cloud.
- Changing Claude's own storage under `~/.claude/projects`. Paiku only reads it.

## Users & flows

1. The user opens a Paiku Terminal tab and runs `claude`. Paiku records the session (FR1).
2. Later, maybe after a relaunch, the user picks **File → Restore Previous Session…** (⌘⇧O).
3. A modal shows the sessions: title, description, folder, relative time.
4. The user clicks a row (or presses Enter on it) → the modal closes → a **new Terminal tab** opens in that cwd and runs `claude --resume <id>` once the shell is ready. If a Paiku tab already runs that session, focus it instead.
5. With no sessions recorded, the modal shows an empty state explaining how capture works. If the Claude hook is missing, it offers an **Enable Claude session capture** button (FR2).

## Functional requirements

### Capture

- **FR1 Registry:** Paiku-owned file `~/.paiku/claude-sessions.json` (in `paiku-host`, new module e.g. `agent_sessions.rs`, written atomically). Entry: `{ agent: "claude", sessionId, cwd, transcriptPath?, tabId?, createdAt, lastSeenAt, source? }`. Upsert by `sessionId` (bump `lastSeenAt`). Cap at the newest **200** entries.
- **FR2 Capture source:** Claude's `SessionStart` hook (stdin JSON has `session_id`, `cwd`, `transcript_path`, `source`). Reuse the existing capture script (`~/.paiku/hooks/paiku-record-session.sh`, `agent_hooks.rs`), extended or replaced so it **only records when `PAIKU_TAB_ID` is set** (sessions started inside Paiku) and writes the registry above. Install only the Claude part of the hook, idempotently, through the existing marker logic. Never touch codex/cursor configs in this flow.
  - Hook install is opt-in, as today: from the picker's empty state ("Enable Claude session capture"), and **Paiku → Install Agent Hooks…** keeps working.
  - Paiku does not need to be focused for capture. The registry is read when the picker opens.
- **FR3 Fallback (no hook yet):** when the registry is empty, the picker may also show **recent Claude sessions for the current Open Terminal Folder** read from `~/.claude/projects/<slug(cwd)>/*.jsonl`, newest 20, labelled "From Claude history". This makes the feature useful on day one. Slug rule: cwd with `/` and `.` replaced by `-`; verify against real dirs.

### Title / description

- **FR4 Title:** read from the transcript (`transcriptPath`, or `~/.claude/projects/<slug>/<sessionId>.jsonl`). Use the **last `ai-title` entry's `aiTitle`**, else the last `summary` entry's `summary`, else the first real user prompt (not a command/meta/tool-result) truncated to ~60 chars, else `Claude session <first 8 of id>`.
- **FR5 Description:** the first real user prompt, whitespace-collapsed and truncated to ~140 chars. Secondary line: cwd basename (full path in the tooltip) + relative time (`lastSeenAt` or the transcript mtime).
- **FR6 Performance:** read transcripts lazily, at most the first ~256 KiB for the first prompt plus a tail scan (last ~256 KiB) for `ai-title`/`summary`. Never block the main thread long enough to beachball: load on a background thread, then show the list. Mark entries with a missing transcript "transcript missing" and keep them launchable.

### Picker modal

- **FR7 Menu:** **File → Restore Previous Session…** (⌘⇧O) is **always enabled** and opens the picker. Retire the old `previous-session.json` restore apply path from this menu item (`restorePreviousSession:` → open picker). The menu validation that greys it out goes away.
- **FR8 UI:** a sheet or floating panel over the main window, built like Quick Open (`ui/quick_open.rs` conventions: typed `makeFirstResponder`, Esc/Enter via `doCommandBySelector` + key monitor, `orderOut` until shown, chrome tokens from `ui/tokens.rs`, IBM Plex Sans). One row per session: **title** (bold), description, folder · relative time. Newest first. Optional filter field at the top, matching title/description/folder. **Esc / Cancel** closes. **Enter / double-click / Open** launches.
- **FR9 Launch:** open a new Terminal tab (existing ⌘T path) with cwd = the entry's cwd (fall back to workspace or `$HOME` if missing, with a hint). Queue a one-time inject of `claude --resume <sessionId>` through the existing shell-ready gate (`drain_pending_resumes` / `PtyHub::shell_ready`). Tag the tab `agentKind=claude`, `agentSessionId=<id>`. If an existing tab already has that `agentSessionId`, focus that tab and don't inject. Show route Terminal.
- **FR10 Keyboard focus:** while the picker is visible, the terminal key monitor must not steal keys. Use the same bypass as the pack chooser sheet / Quick Open.
- **FR11 Auto-resume pref:** the old launch-time auto-resume (`autoResumeAgentSessions`) is **not** part of this flow. Leave it in place but don't depend on it. If it proves broken or confusing, PM may propose removing it in a follow-up (not in scope).

## Acceptance criteria (p-qa)

Evidence root: `/tmp/paiku-dev-evidence/session-picker/` (`SUMMARY.txt` = smoke log, `RESULT pass=true`; `auto-resume-off/SUMMARY.txt` = same smoke with `autoResumeAgentSessions` off).

- [x] `paiku-host` unit tests: registry upsert/cap/atomic write, title/description extraction (`ai-title` wins, `summary`, first prompt, meta/command lines skipped, **slash-command fallback**, missing file), slug, hook records only with `PAIKU_TAB_ID`. — `cargo test` paiku-host **139 pass**.
- [x] Enable capture from the empty state → exactly one Paiku group per Claude event, idempotent on repeat; no codex/cursor files. — smoke `enable_capture_idempotent ok=true groups=SessionStart=1,SubagentStart=1,SubagentStop=1,SessionEnd=1`, `enable_capture_no_codex_cursor ok=true` (temp HOME), screenshot `01-history-not-installed.png`.
- [x] Running `claude` with `PAIKU_TAB_ID` set → entry with correct cwd + tabId; without `PAIKU_TAB_ID` → not recorded. — real Claude 2.1.345 run with the hook passed via `--settings` (user settings untouched): `/tmp/paiku-dev-evidence/session-picker/real-claude-capture.txt`; script-level `/tmp/paiku-dev-evidence/session-picker/hook-script-e2e.txt`. **Human check:** the same inside a real Paiku tab after clicking **Enable Claude session capture** on the user's machine (modifies the real `~/.claude/settings.json`, so not done by QA).
- [x] ⌘⇧O enabled → picker lists sessions with `ai-title` title + first-prompt description; Esc closes; filter narrows. — smoke `menu_restore_enabled=true`, `ai_title_and_first_prompt ok=true`, `esc_closes ok=true` (real Esc keyDown via `NSApp.sendEvent`), `filter_narrows ok=true`; `02-registry-rows.png`, `03-filter-flaky.png`.
- [x] Enter / click on a row → new tab in the right cwd, `claude --resume <id>` injected **once**. — smoke `enter_launch_new_tab ok=true`, `resume_injected_once ok=true` (also with auto-resume off), `04-resumed-tab.png`, `launch.log`. Verified separately that `claude --resume <id>` keeps the same session id (`source: resume`, `real-claude-capture.txt`). **Human check:** resuming a real conversation from the picker in the user's Paiku.
- [x] Choosing a session already open focuses that tab, no second inject. — `focus_existing_tab ok=true`, `no_second_inject ok=true`.
- [x] Empty registry + workspace → "From Claude history" rows (FR3). — `fr3_history_rows ok=true`, `01-history-not-installed.png`.
- [x] No beachball with 200 entries / large transcripts — rows load on a background thread (`open_session_picker`); host test `picker_handles_200_large_entries_quickly`.
- [x] No regressions — regression smokes in temp HOMEs: Quick Open `/tmp/paiku-dev-evidence/regression-QUICK_OPEN/SUMMARY.txt` (multi-tab, Esc, close-all), typing-forward `/tmp/paiku-dev-evidence/regression-TERMINAL_INPUT/SUMMARY.txt` (pass), selection `/tmp/paiku-dev-evidence/regression-SELECTION/SUMMARY.txt` (pass); `session.json` keeps picker tabs with `agentKind`/`agentSessionId`; ⌘T path (`add_tab`) exercised by the badge smoke; Install Agent Hooks code unchanged.
- [x] `AGENTS.md` + `docs/agent-kb/paiku-terminal.md` (9, 9a, new 9b, hard-rules Restore line) updated; maintenance notes `docs/agent-kb/paiku-claude-sessions.md`.

Missing-cwd fallback (FR9) also smoked: `missing_cwd_falls_back_to_workspace ok=true`, `05-fallback-hint.png`.

## Test plan sketch

TDD in `paiku-host` for the registry, transcript parsing and slugging, using fixtures under `apps/paiku-host/tests/fixtures/claude/`. Native: a dev smoke env (`PAIKU_DEV_SMOKE_SESSION_PICKER=1`) that seeds a temp HOME registry, opens the picker, selects row 0 and writes `SUMMARY.txt` with the injected command. Finish with a manual run against real `claude`.

## Handoff

p-pm → p-dev with this path → p-qa. After PASS → p-helper writes maintenance notes (where the registry, picker and hook live; how to add Codex).

## Appendix — Host API & implementation notes (paiku-host, 2026-12-11)

Host half is done and tested (`cargo test --manifest-path apps/paiku-host/Cargo.toml`). The native picker only needs the calls below.

### Picker data — `paiku_host::agent_sessions`

```rust
pub fn list_picker_entries(home: &Path, workspace_cwd: Option<&Path>) -> Vec<PickerEntry>;
pub fn list_picker_entries_for_user(workspace_cwd: Option<&Path>) -> Vec<PickerEntry>; // uses $HOME

pub struct PickerEntry {
    pub agent: String,                    // "claude"
    pub session_id: String,
    pub title: String,                    // FR4 (≤60 chars, never empty)
    pub description: String,             // FR5 (≤140 chars, may be empty)
    pub cwd: String,                      // launch cwd: run the resume here
    pub transcript_path: Option<PathBuf>,
    pub tab_id: Option<String>,           // Paiku tab that recorded it (registry rows)
    pub last_seen: Option<DateTime<Utc>>, // max(lastSeenAt, transcript mtime); list is sorted by it, newest first
    pub transcript_missing: bool,         // show "transcript missing", keep launchable
    pub source: PickerSource,             // Registry | ClaudeHistory
}
impl PickerEntry { fn resume_command(&self) -> Option<String>; /* "claude --resume <id>" */ fn folder_label(&self) -> String; }
impl PickerSource { fn label(self) -> Option<&'static str>; /* ClaudeHistory → "From Claude history" */ }
pub fn format_relative_time(then: DateTime<Utc>, now: DateTime<Utc>) -> String; // "5 min ago", "yesterday", …
```

- **Blocking I/O:** call `list_picker_entries` on a background thread (FR6), then hop to main to fill the table. Measured: 200 registry rows with ~1.2 MiB transcripts take well under 5 s in a debug build; a real 16-transcript folder takes about 160 ms.
- **Rows:** all registry rows (≤200), newest first. Only when the registry is **empty** and `workspace_cwd` is `Some`, the newest 20 `~/.claude/projects/<slug(workspace)>/*.jsonl` come back as `ClaudeHistory` rows (`agent-*.jsonl` skipped). Pass the Open Terminal Folder (`workspace_cwd`), not a tab cwd.
- **Filter:** do it in the UI over `title` / `description` / `cwd`.
- **FR9 launch:** `cwd` = `entry.cwd` (fall back to workspace / `$HOME` if the dir is gone). Inject `entry.resume_command()` once through the shell-ready gate. Tag the tab `agentKind="claude"`, `agentSessionId=session_id`. Focus an existing tab whose `agentSessionId` matches instead.
- Other helpers: `load_registry(home)`, `upsert_session_at(home, SessionRecord)`, `claude_project_slug(cwd)`, `claude_transcript_path(home, cwd, id)`, `read_transcript_info(path)`, `title_for` / `description_for`.

### Empty-state capture button — `paiku_host::agent_hooks`

```rust
pub fn claude_session_capture_installed() -> bool;            // show "Enable Claude session capture" when false
pub fn install_claude_session_capture() -> Result<PathBuf, String>; // Claude-only, idempotent; returns script path
// *_at(home: &Path) variants exist for tests.
```

- The install writes `~/.paiku/hooks/paiku-claude-hook.sh` and, in `~/.claude/settings.json`, exactly one Paiku group (marker `paiku-agent-hook`) per event in `CLAUDE_HOOK_EVENTS = [SessionStart, SubagentStart, SubagentStop]`. It replaces older Paiku groups, keeps user hooks and other keys, and never touches `~/.codex` or `~/.cursor`. It does not need `claude` on PATH.
- An older install (`paiku-record-session.sh claude`) reports **not installed**, because it never writes the picker registry. The button upgrades it in place.
- **Paiku → Install Agent Hooks…** (`install_agent_hooks`) still installs Codex/Cursor as before. For Claude it now installs the same Claude-only script and events. Launch self-heal (`ensure_agent_hooks_healthy`) also rewrites a missing or stale `paiku-claude-hook.sh` when settings reference it.

### Hook script behaviour — `~/.paiku/hooks/paiku-claude-hook.sh <Event>`

- **No `PAIKU_TAB_ID` → reads stdin, prints nothing, exits 0, writes nothing.** So `claude` run in Terminal.app is never recorded.
- `SessionStart` (python3, under `flock` on `~/.paiku/.claude-sessions.lock`):
  - Upserts `~/.paiku/claude-sessions.json` = `{ "version": 1, "sessions": [ { agent, sessionId, cwd, transcriptPath?, tabId, createdAt, lastSeenAt, source? } ] }`. Times are RFC 3339 UTC with milliseconds. Upsert is by `sessionId`, keeps `createdAt`, and keeps the newest 200. Writes are atomic (tmp + `os.replace`).
  - Also upserts the legacy `~/.paiku/claude-hook-sessions.json`, so the existing tab association / auto-resume keeps working.
  - Clears the tab's subagent markers unless `source == "compact"`.
- `SubagentStart` / `SubagentStop`: bash builtins only (plus `mkdir`/`rm`). They create or remove `~/.paiku/claude-subagents/<tabId>/<agentId>`. Ids are sanitized to `[A-Za-z0-9_-]`. Measured under 50 ms per call.
- The script always exits 0 with no stdout, so it never blocks or alters Claude.

### Subagent badge host state — `paiku_host::agent_subagents` (for the badge spec)

`running_subagent_count(home, tab_id) -> usize` prunes markers older than 2 h. Also `prune_closed_tabs(home, &live_tab_ids)` and `clear_tab(home, tab_id)`. Using one file per running subagent means concurrent hooks never lose an update.

### Verified facts / gotchas

- **Slug:** every non-ASCII-alphanumeric character of the **launch** cwd becomes `-` (`/a/.b` → `-a--b`). This was checked against every dir in a real `~/.claude/projects` (Claude 2.1.345). Transcripts stay under the launch-dir slug even after `cd`, so always resume in `entry.cwd`.
- **Transcript shapes** (Claude 2.1.345): `{"type":"ai-title","aiTitle":…}` is repeated, so the last one wins. `{"type":"summary","summary":…}` is the fallback. User prompts are `type:"user"` with `message.content` as a string or as `[{type:"text"}]` parts. These are skipped: `isMeta`, `isSidechain`, `isCompactSummary`, `tool_result` parts, and text starting with `<command-`, `<local-command`, `<task-notification`, `<system-reminder`, `[Request interrupted`, or `Caveat:`. `<pasted_content>` tags are stripped.
- **Reads are bounded:** first 256 KiB (first prompt and early titles) and last 256 KiB (newest `ai-title` / `summary`). The middle of large transcripts is never read.
- **Not done here (native UI step):** the modal, menu wiring (FR7–FR10), the dev smoke env, and the `AGENTS.md` / `paiku-terminal.md` 9/9a doc updates.
- **Slash-command fallback (CEO decision 2026-12-11, implemented):** when a transcript has no plain user prompt, the description — and the title when there is no `ai-title` / `summary` — is the first slash-command invocation, `/<command-name> <command-args>` whitespace-collapsed and truncated as usual (e.g. `/p-ceo continue on fixes and improvement`). Built-in housekeeping commands (`/model`, `/login`, `/clear`, … — `HOUSEKEEPING_COMMANDS`) are skipped. A later plain prompt still wins. `TranscriptInfo.first_command`; fixture `tests/fixtures/claude/slash-command-only.jsonl`; tests `slash_command_is_description_and_title_fallback_when_no_plain_prompt`, `slash_command_keeps_ai_title_and_loses_to_a_later_plain_prompt`.
- **`SessionEnd` (2026-12-11, badge follow-through):** `CLAUDE_HOOK_EVENTS` now also registers `SessionEnd`, which removes the tab's subagent markers (Claude exited / Ctrl-C mid-run). Older 3-event installs report "not installed" and the picker button upgrades them.

## Native implementation notes (2026-12-11)

- Panel `apps/paiku-native/src/ui/session_picker.rs`; glue + smokes `apps/paiku-native/src/app_session_picker.rs`; menu `restorePreviousSession:` → `open_session_picker` (always enabled). The `previous-session.json` apply path (`apply_restored_session`, `rebuild_after_session_restore`, `TerminalController::restore_previous_session`) was removed.
- Launch: `launch_picker_entry` → `add_agent_tab` (title `Claude · <title>`) + `AppState::queue_picker_resume` (injects through `drain_pending_resumes` even with auto-resume off).
- Fix: a session id captured by the **live** hook poll for a tab with a running PTY is now `mark_agent_resumed` instead of scheduling `claude --resume` into the running agent.
- `PAIKU_TAB_ID` was already exported by `PtyHub` (`pty_term.rs`).
- Smoke: `env -i HOME=/tmp/h PATH=/usr/bin:/bin SHELL=/bin/zsh PAIKU_DEV_SMOKE_SESSION_PICKER=1 [PAIKU_DEV_SMOKE_AUTO_RESUME_OFF=1] paiku-native` (refuses a non-temp HOME).
