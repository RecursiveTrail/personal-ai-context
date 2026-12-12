# Paiku native — running Claude subagent count per Terminal tab (requirements)

Status: **Shipped 0.4.22** (PM PASS 2026-12-11) — live in-Paiku real-`claude` run marked human-check · Owner: p-ceo · Date: 2026-12-11 · Size: small · Depends on: the session-picker Claude hook (`2026-12-11-paiku-native-claude-session-picker-requirements.md`)

## Problem

When Claude Code runs subagents (Agent tool, including background agents), the user can't tell how many are still running without asking Claude for a status. Paiku should show that count at a glance.

## Feasibility (verified 2026-12-11)

Installed Claude Code **2.1.345** has hook events **`SubagentStart`** and **`SubagentStop`**, and their payloads include `agent_id` (plus `session_id`, `agent_transcript_path`). Hook processes inherit `PAIKU_TAB_ID` from the Paiku shell, so counts can be tied to tabs exactly. p-dev should confirm the payload fields against a real run before coding.

## Goals

- Each Paiku Terminal session tab running Claude shows the number of subagents currently running in that tab, e.g. a small `2 agents` / `⚙ 2` capsule in the tab pill. When the count is 0, it shows nothing.

## Non-goals

- No subagent names, progress, or list UI (count only). Codex/Cursor are out of scope.
- No notifications or sounds when agents finish.
- No polling of Claude transcripts as the primary signal.

## Functional requirements

- **FR1 Hook:** the Claude hook install (same opt-in path and idempotent marker as the session picker: picker empty-state button + **Install Agent Hooks…**) also registers `SubagentStart` and `SubagentStop`. They call a Paiku script that **only acts when `PAIKU_TAB_ID` is set** and must exit in < 50 ms with no output (never block or slow Claude).
- **FR2 State:** `~/.paiku/claude-subagents.json`, or one small file per tab under `~/.paiku/subagents/<tabId>.json`; the dev picks whichever is race-safe with concurrent hooks (prefer atomic write-rename / one file per agent). It holds the set of running `agent_id`s per tab with start timestamps. `SubagentStart` adds the id; `SubagentStop` removes it.
- **FR3 Stale safety:** drop entries older than **2 h**, entries whose tab is closed, and all entries for a tab when the tab's Claude session changes or a new `SessionStart` with `source=startup` arrives for that tab. The badge must never stay stuck above 0 after Claude exits. Clear the tab's set when its PTY's foreground `claude` process exits, if cheaply detectable; otherwise rely on the SessionStart/age rules.
- **FR4 UI:** each Terminal session tab pill shows the count as a muted capsule after the title when > 0 (design tokens from `ui/tokens.rs`; must not break equal-width pill truncation or `×`). Tooltip: `N Claude subagents running`. Refresh with the existing hook poll (≥ 250 ms debounce while Terminal is focused); a read error shows nothing.
- **FR5 No hot-path cost:** reads happen off the key path. No NSAlert, and no change to typing/paste/scroll behaviour.

## Acceptance criteria (p-qa)

Evidence root: `/tmp/paiku-dev-evidence/subagent-badge/` (`SUMMARY.txt` → `RESULT pass=true`).

- [x] Unit tests: add/remove/idempotent start+stop, stale pruning (age, closed tab, SessionStart reset), unknown stop no-op, concurrent writes — `paiku_host::agent_subagents` + `agent_hooks` tests (paiku-host **139 pass**, incl. new `hook_session_end_clears_tab_subagents_only`); native `subagent_badge_hidden_at_zero_and_counts_otherwise`.
- [x] Hook install in an isolated HOME adds exactly one Paiku `SubagentStart` and one `SubagentStop` (plus `SessionStart`, `SessionEnd`), idempotent; nothing recorded without `PAIKU_TAB_ID` — `/tmp/paiku-dev-evidence/session-picker/SUMMARY.txt` (`enable_capture_idempotent`), `/tmp/paiku-dev-evidence/session-picker/hook-script-e2e.txt`.
- [x] 2 → 1 → 0 — real Claude 2.1.345 with two parallel subagents (hook via `--settings`, temp HOME): marker dir went 1 → 2 → 1 → 0 (`/tmp/paiku-dev-evidence/subagent-badge/real-claude-subagent-events.log`); UI badge 2 → 1 → hidden driven by the real 1.5 s poll from seeded markers (`badge_shows_2/1`, `badge_hidden_at_0`; `01-badge-2.png`, `02-badge-1.png`, `03-badge-0.png`). **Human check:** the same live in a Paiku tab after enabling capture for real.
- [x] Quitting `claude` mid-run clears the badge — new `SessionEnd` hook: real run, SIGINT with 2 subagents running → markers 2 → 0 (`/tmp/paiku-dev-evidence/subagent-badge/real-claude-quit-midrun.txt`); plus 2 h stale prune (`stale_marker_pruned`), tab close (`closed_tab_markers_pruned`), orphan tab dir pruned by the poll, session change in the tab (`session_change_clears`).
- [x] Other tabs unaffected; pill truncation and × still work; no typing regressions — `second_tab_badge_only ok=true`, `04-second-tab-1.png` (badge sits before ×, title centred), × closed the tab in the smoke; typing-forward / selection regression smokes pass (see session-picker spec).

## Implementation notes (2026-12-11)

- Badge paint: `TerminalController::rebuild_tabs` (`ui/terminal.rs`) — muted `⚙ N` capsule (`subagent_badge_text`), tooltip `N Claude subagents running` (singular for 1) on the capsule and the pill; the pill widens by 2× the badge slot so the centred title never overlaps the capsule or ×.
- Refresh: `schedule_next_hook_poll` (1.5 s, Terminal front, ≥250 ms debounce path) → `refresh_subagent_badges` → `refresh_subagent_counts` (prune closed tabs, count, repaint only on change). No key-path reads, no alerts.
- FR3 hook-up: `close_tab_by_id` → `agent_subagents::clear_tab`; `AppState::record_agent_session` clears on a session-id change; hook clears on non-compact `SessionStart` and on `SessionEnd`.
- Smoke: `PAIKU_DEV_SMOKE_SUBAGENT_BADGE=1` (temp HOME enforced).

## Handoff

p-pm → p-dev → p-qa, after the session-picker hook work lands (it shares the Claude hook install). Update `AGENTS.md` and `docs/agent-kb/paiku-terminal.md` (9a hooks) in the same turn.
