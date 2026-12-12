# Claude sessions, ⌘⇧O picker, subagent badge — maintenance notes

Shipped as Unreleased (2026-12-11). Requirements:
[session picker](../superpowers/specs/2026-12-11-paiku-native-claude-session-picker-requirements.md),
[subagent badge](../superpowers/specs/2026-12-11-paiku-native-subagent-count-badge-requirements.md).
Terminal invariants: [`paiku-terminal.md`](paiku-terminal.md) items 9, 9a, 9b.

## Where things live

| Piece | File | Notes |
|-------|------|-------|
| Hook script (written on install) | `paiku-host/src/agent_hooks.rs` → `~/.paiku/hooks/paiku-claude-hook.sh <Event>` | No-op unless `PAIKU_TAB_ID` is set. `SessionStart` (python3 + flock) upserts the registry + legacy `claude-hook-sessions.json` and clears the tab's subagent markers unless `source == compact`. `SubagentStart/Stop` touch/remove marker files (bash only, < 50 ms). `SessionEnd` (Claude exits, `/clear`, Ctrl-C) removes the tab's marker dir so the badge never sticks. Always exit 0, no stdout. |
| Hook install | `install_claude_session_capture[_at]`, `claude_session_capture_installed[_at]`, `CLAUDE_HOOK_EVENTS` | One Paiku group (marker `paiku-agent-hook`) per event in `~/.claude/settings.json`; replaces older Paiku groups, keeps user hooks. `install_agent_hooks` (menu) uses the same Claude path; launch self-heal rewrites a missing script. |
| Registry + transcript parsing | `paiku-host/src/agent_sessions.rs` | `~/.paiku/claude-sessions.json` (`version: 1`, ≤200 rows, atomic write). `read_transcript_info` reads only the first and last 256 KiB. Title: last `ai-title` → last `summary` → first prompt → first slash command → `Claude session <id8>`. Description: first prompt → first slash command (`/name args`; `HOUSEKEEPING_COMMANDS` such as `/model`, `/login` are skipped). `list_picker_entries[_for_user]` is the only call the UI needs. Fixtures: `paiku-host/tests/fixtures/claude/*.jsonl`. |
| Subagent state | `paiku-host/src/agent_subagents.rs` | Marker per running subagent: `~/.paiku/claude-subagents/<tabId>/<agentId>`. `running_subagent_count` prunes > 2 h; `prune_closed_tabs`; `clear_tab`. |
| Picker panel | `paiku-native/src/ui/session_picker.rs` | Pure helpers `filter_entries` / `meta_line` (unit tested). Generation counter drops stale background loads. |
| Picker glue + smokes | `paiku-native/src/app_session_picker.rs` (child module of `app.rs`, `#[path]`) | `open_session_picker` (background load), `launch_picker_entry`, `picker_launch_cwd`, `refresh_subagent_badges`, both dev smokes. |
| Menu / actions | `app.rs` `restorePreviousSession:` / `sessionPicker{Confirm,Cancel,PickRow,EnableCapture}:`; `validateMenuItem` keeps ⌘⇧O enabled | |
| Resume gate | `ui/terminal.rs` `drain_pending_resumes`; `state.rs` `queue_picker_resume`, `picker_resume_tabs`, `injected_resumes`, `mark_agent_resumed` | Picker tabs inject even with auto-resume off. |
| Badge paint | `ui/terminal.rs` `rebuild_tabs` + `subagent_badge_text` / `subagent_badge_tooltip`; `refresh_subagent_counts` | Called from the 1.5 s hook poll while Terminal is front — never from key handling. |

## How to change it safely

- **Never test against the real `~/.claude/settings.json` or `~/.paiku`.** Use the `*_at(home)` host functions, or run the app with `HOME=/tmp/...` (both smokes refuse otherwise). To exercise a real `claude` without touching user settings, pass the hook via `claude --settings <json>` with `HOME=<tmp>` inside the hook command (see `/tmp/paiku-dev-evidence/session-picker/real-claude-capture.txt` for the recipe used on 2026-12-11).
- Re-run: `cargo test --manifest-path apps/paiku-host/Cargo.toml`, `cargo test --manifest-path apps/paiku-native/Cargo.toml`, then
  `env -i HOME=/tmp/h PATH=/usr/bin:/bin SHELL=/bin/zsh PAIKU_DEV_SMOKE_SESSION_PICKER=1 $CARGO_TARGET_DIR/debug/paiku-native` (and `PAIKU_DEV_SMOKE_SUBAGENT_BADGE=1`). Each ends with `RESULT pass=…` in `SUMMARY.txt`.
- Claude transcript shapes change between Claude Code versions. When titles look wrong, add a fixture from a real (scrubbed) transcript and a test before touching `scan_lines`.
- The slug rule (`claude_project_slug`: every non-ASCII-alphanumeric char → `-`) was verified against Claude 2.1.345. Always resume in the **launch** cwd; transcripts stay under it.
- `claude --resume <id>` keeps the same session id (verified 2.1.345, `source: resume`), so the resumed tab keeps its `agentSessionId`. If a future version forks a new id, the live-capture rule (`mark_agent_resumed` in `poll_agent_hooks`) stops a second inject.

## Adding Codex (or another agent)

1. **Capture:** extend the hook script with a Codex branch (Codex hooks live in `~/.codex/hooks.json`; see the existing `install_agent_hooks` Codex path) that writes rows with `agent: "codex"` into the same registry, or a sibling `codex-sessions.json` merged by `load_registry`. Keep the `PAIKU_TAB_ID` guard.
2. **Rows:** `SessionRecord.agent` already exists. Teach `list_picker_entries` to resolve Codex transcripts (`~/.codex/sessions/...`) for title/description, or fall back to `fallback_title`.
3. **Resume:** `PickerEntry::resume_command` delegates to `paiku_host::session::resume_command(agent, id)`, which already returns `codex resume <id>`. Nothing in the native launch path is Claude-specific except the tab title prefix (`picker_tab_title`) — make it use the agent name.
4. **UI:** add an agent label to `meta_line` when more than one agent is present. Do not add Cursor: `cursor-agent` ids from the shared `~/.cursor/hooks.json` are not trustworthy (0.4.18).
5. **Subagent badge:** only Claude has `SubagentStart/Stop`; leave other agents at 0.

## Pitfalls

- Do not read transcripts on the main thread (200 rows × large transcripts can take seconds in debug builds).
- Do not route picker keys to the terminal: every new modal must be added to the `install_terminal_key_monitor` / `focus_terminal_if_active` bypass.
- Removing a tab must keep calling `agent_subagents::clear_tab`, or a closed tab's dir lingers until the next poll prune.
- The `previous-session.json` file is still written; nothing applies it any more. Remove it only with a product decision.
