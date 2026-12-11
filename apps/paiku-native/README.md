# Paiku Native (macOS)

Greenfield **Rust + AppKit** Paiku — no Tauri, no WKWebView, no React desktop UI.

Product Terminal is **PtyHub + libghostty-vt + AppKit TermView** (`vendor/ghostty-vt.xcframework`). GhosttyKit Metal surface was removed (never product).

## Surfaces

| Nav | Role |
|-----|------|
| Terminal | libghostty-vt TermView tabs, Open/Clear, tree/preview, preview path refs, session restore |
| Shelves | Pack explorer + read-only MD preview |
| Skills | Pack skills explorer + read-only MD preview |
| MCP | Setup prompt + Cursor JSON |

Host: pack watch + `http://127.0.0.1:8787` (Capture sync). Product gate: `.cursor/skills/paiku-pm/`.

## Develop

```sh
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${TMPDIR:-/tmp}/paiku-native-target}"
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer

cargo test --manifest-path apps/paiku-host/Cargo.toml
cargo run --manifest-path apps/paiku-native/Cargo.toml
# or:
./scripts/run-paiku-native.sh
```

Bundle (ad-hoc):

```sh
./scripts/bundle-paiku-native.sh
```

## Session restore

- Layout: `~/.paiku/session.json` (tabs, cwds, previews, per-tab `agentKind` / `agentSessionId`) — restored automatically on launch.
- **File → Restore Previous Session…** (⌘⇧O, always enabled) opens the **Claude session picker** (`src/ui/session_picker.rs`, glue in `src/app_session_picker.rs`): newest-first list of Claude sessions started in Paiku tabs, with title (Claude's `ai-title` → `summary` → first prompt → first slash command), first prompt / slash command, folder and relative time. Filter field, ↑/↓, **Enter** / click / **Open** launches, **Esc** / **Cancel** closes. Rows load on a background thread (`paiku_host::agent_sessions::list_picker_entries_for_user`).
- Launch opens a **new Terminal tab** in the session's cwd (falls back to the Open Terminal Folder / `$HOME` with a hint when the folder is gone) and types `claude --resume <id>` **once** after the shell is ready — even when `autoResumeAgentSessions` is off. If a tab already runs that session it is focused instead.
- Capture registry: `~/.paiku/claude-sessions.json`, written by `~/.paiku/hooks/paiku-claude-hook.sh` (Claude `SessionStart`, only when `PAIKU_TAB_ID` is set — Paiku exports it to every tab's shell). Empty registry + open folder → "From Claude history" rows from `~/.claude/projects/<slug>/`. No capture hook → the picker shows **Enable Claude session capture** (Claude-only, idempotent; edits `~/.claude/settings.json`).
- Subagent badge: the same hook's `SubagentStart` / `SubagentStop` (cleared on `SessionEnd`) keep `~/.paiku/claude-subagents/<tabId>/<agentId>` markers; the Terminal tab pill shows a muted `⚙ N` capsule while N > 0.
- Legacy: `~/.paiku/previous-session.json` is still written but no longer applied from the menu. Hook files `~/.paiku/{claude,codex,cursor}-hook-sessions.json` keep launch auto-resume (`claude --resume`, `codex resume`; no Cursor).
- Dev smokes (temp `HOME` only): `PAIKU_DEV_SMOKE_SESSION_PICKER=1` → `/tmp/paiku-dev-evidence/session-picker/SUMMARY.txt`; `PAIKU_DEV_SMOKE_SUBAGENT_BADGE=1` → `/tmp/paiku-dev-evidence/subagent-badge/SUMMARY.txt`.

## Relation to `apps/desktop`

`apps/desktop` remains the legacy Tauri app until installers fully switch. macOS default build path is moving to this native binary.
