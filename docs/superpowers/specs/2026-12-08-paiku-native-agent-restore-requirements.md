# Agent restore (cmux-style) — Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.12**  
**Related:** Design agent restore; `paiku-pm` Agent restore inventory; `apps/paiku-host` `session.rs`; post-0.4.11

## Problem

Layout restore (`session.json`, ⌘⇧O, auto-resume pref) exists, but **agent session IDs never get captured**: `record_agent_session` is unused, no hook files under `~/.paiku/`, and relaunch cannot run `claude --resume` / `codex resume` / `cursor-agent --resume`. Users lose Claude/Codex/Cursor CLI conversations across quit even though the product promised cmux-like restore.

## Goals

- Capture native agent session IDs via installable hooks (Claude, Codex, Cursor CLI).
- Persist them under `~/.paiku/<agent>-hook-sessions.json` and onto tab state in `session.json`.
- On relaunch (when auto-resume is on), after the shell is ready, inject the correct resume command into the matching tab.
- Keep layout restore + manual **Restore Previous Session** working; pref can disable agent resume without clearing layout.
- Ship as **0.4.12** after QA + PM PASS.

## Non-goals

- Restoring scrollback / live process memory.
- Full cmux agent matrix (Grok, Gemini, Amp, …) — Claude / Codex / Cursor CLI only this slice.
- WKWebView / React chrome.
- Pack format / MCP contract changes.
- Fixing host Metal UE zombies / reboot-only Ghostty AC1 (unchanged caveat).

## Users & flows

1. User runs **Paiku → Install Agent Hooks…** (or equivalent once-on-launch if missing) → hooks install for agents found on PATH; summary of installed/skipped.
2. User starts `claude` / `codex` / `cursor-agent` in a Terminal tab → hook writes session id (+ tab/cwd when available) to `~/.paiku/…-hook-sessions.json`; Paiku associates id with that tab.
3. Quit → relaunch → tabs/cwd/workspace restore; with auto-resume on, each tab with a known agent session gets its resume one-liner injected after shell ready (once, not in a loop).
4. Prefs: turn off auto-resume → layout still restores; no resume inject.
5. **File → Restore Previous Session** (⌘⇧O) still applies previous layout; agent resume follows the same pref.

## UX / parity

- Cream chrome; Terminal | Shelves | Skills | MCP unchanged.
- Match prior Paiku / design? **Y** for resume commands and pref semantics; **Install Agent Hooks** is new but required by design (cmux-equivalent) — owner-approved.
- Labels: prefer **Install Agent Hooks…** under Paiku menu; Prefs keep existing auto-resume control (`autoResumeAgentSessions`).

## Functional requirements

### FR1 — Hook install (P0)

- Provide a host API + native menu action to install agent hooks for **claude**, **codex**, **cursor** / **cursor-agent** when the binary is on PATH (skip + report when missing).
- Hooks must write/upsert into `~/.paiku/<agent>-hook-sessions.json` using the existing `HookSessionEntry` shape (`agentSessionId`, optional `tabId`, `cwd`, `lifecycle`).
- Idempotent re-install; do not clobber unrelated user hook config beyond the Paiku-owned hook entry.
- Document exact hook file locations per agent in code comments / agent-kb after ship (PM).

### FR2 — Capture → tab association (P0)

- When a hook file updates (poll on activate / short interval while Terminal focused, or file watch), merge entries onto matching tabs (`AppState::record_agent_session` or equivalent) so `session.json` persists `agentKind` + `agentSessionId`.
- Prefer match by `tabId` when present; else by cwd + most recent entry; never assign one session id to every tab blindly.
- `record_agent_session` must be reachable from a live path (not dead code).

### FR3 — Auto-resume after shell ready (P0)

- If `autoResumeAgentSessions` is true, after a tab’s shell is ready on launch/restore, inject **one** resume command via existing inject path:
  - `claude --resume <id>`
  - `codex resume <id>`
  - `cursor-agent --resume <id>`
- Do not re-inject on every focus flip; mark tab resumed for this process lifetime (or until session id changes).
- Works for Ghostty **and** TermView+PTY fallback.

### FR4 — Pref + manual restore (parity)

- Pref disable → no resume inject; layout restore unchanged.
- ⌘⇧O / Restore Previous Session remains enabled only when previous session is restorable; applies layout then follows FR3.

### FR5 — Tests

- Host unit tests: hook upsert/load round-trip; `resume_command` matrix; install is idempotent / skips missing binaries (temp HOME).
- Native: no panic on missing hooks; smoke that menu action exists and reports.

## Performance requirements

- PR1 Launch remains interactive; hook file watch/poll must not block main thread (debounce ≥250ms).
- PR2 Resume inject only after shell ready (no race that types into a dead PTY).
- PR3 Ghostty tick / panes fill unchanged; no half-pane.

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; no half-pane
- No `.expect` on recoverable hook I/O
- No non-reentrant lock held across re-lock / inject
- Capture `:8787` preferred; graceful fallback if busy
- Do not silently stub Install Hooks as “done” without writing files

## Technical constraints

- Touch: `apps/paiku-host` (`session` + new hooks install module), `apps/paiku-native` (menu, merge/poll, resume-once)
- Pack format / MCP contract impact: **none**
- Platforms: macOS native first
- Inspiration: https://cmux.com/docs/session-restore — Paiku paths stay under `~/.paiku/`

## Acceptance criteria (for paiku-qa)

- [x] AC1 Install Agent Hooks writes at least one hook integration when `claude` or `codex` or `cursor-agent` is on PATH; skipped agents reported; re-run idempotent.
- [x] AC2 After a simulated/fixture hook write with `tabId` + session id, app associates id onto that tab and persists in `session.json` (or equivalent evidence).
- [x] AC3 With auto-resume on and a tab carrying `agentKind`+`agentSessionId`, relaunch injects the correct resume command once (log or terminal evidence); with pref off, no inject.
- [x] AC4 ⌘⇧O still restores previous layout when available; disabled when not.
- [x] AC5 Launch smoke: app ALIVE, `:8787` health, Terminal panes filled (Ghostty or TermView fallback), no new crash-log panics from this slice.
- [x] AC6 `cargo test` for host session/hooks + relevant native tests PASS.

## Test plan sketch (for paiku-qa)

- Manual: Install hooks → inspect `~/.paiku/*-hook-sessions.json` / agent hook config; fixture upsert → quit/relaunch with auto-resume on/off; ⌘⇧O.
- Automated: `cargo test` in `paiku-host` (session + hooks); native compile/smoke launch of `/tmp/PaikuDev.app` or `dist/Paiku.app`.
- One Paiku process only during smoke.

## Out of scope follow-ups

- Additional agents (Gemini, Grok, Amp, …)
- Scrollback replay
- Signed resume-command allowlists beyond the three builtins
- `cmux hooks setup` compatibility layer

## Handoff

- Next: **paiku-owner** ships **0.4.12** (version bump / release) — do not ship from PM
- QA: **PASS** (2026-12-08) — AC1–AC6; evidence `/tmp/paiku-qa-evidence/agent-restore/`
- PM: **PASS** (2026-12-08) — parity gate + same-turn `AGENTS.md` / `docs/agent-kb/` (Install Hooks paths, capture→tab, resume-once, pref semantics)

### paiku-dev implementation note

- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-agent-restore-requirements.md`
- Version left at **0.4.11** (owner ships 0.4.12)
- Changed:
  - `apps/paiku-host/src/agent_hooks.rs` (new): install Claude/Codex/Cursor hooks, PATH skip, idempotent Paiku-owned entries, association helpers, capture script → `~/.paiku/<agent>-hook-sessions.json`
  - `apps/paiku-host/src/lib.rs`: export `agent_hooks`
  - `apps/paiku-host/src/session.rs`: existing `resume_command` / upsert (unchanged contracts; covered by tests)
  - `apps/paiku-native/src/state.rs`: live `record_agent_session`, `sync_hooks_from_disk`, pending resume queue + resume-once keys
  - `apps/paiku-native/src/ui/menus.rs` + `app.rs`: **Paiku → Install Agent Hooks…**, activate/poll merge (≥250ms debounce), deferred resume drain via AppDelegate (no TerminalController ptr across runloop)
  - `apps/paiku-native/src/ui/terminal.rs`: resume-once queue, `drain_pending_resumes`, inject Ghostty + TermView paths
  - `ghostty_pane.rs` / `pty_term.rs`: `PAIKU_TAB_ID` env for hook→tab association
- Tests run:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib` → **86 passed**
  - `cargo build --release` paiku-native → ok; `/tmp/PaikuDev.app` **0.4.11**
  - Smoke: `PAIKU_DEV_SMOKE_AGENT_RESTORE=1 PAIKU_GHOSTTY=0 /tmp/PaikuDev.app/Contents/MacOS/Paiku` → install cursor / skip missing; associate fixture; resume inject `claude --resume smoke-claude-sess`; `:8787` health `{"ok":true}`; no new crash-log panics
- Evidence: `/tmp/paiku-dev-evidence/agent-restore/` (`smoke-install.txt`, `smoke-log.txt`, `smoke-resume.txt`, `resume-inject.txt`, hook config samples, `health.json`)
- Known gaps vs acceptance:
  - Live Claude/Codex binary resume not exercised on this machine (not on PATH); Cursor hook install verified; host tests cover all three install paths with fakes
  - Manual ⌘⇧O / Prefs auto-resume off still need human confirm in QA (code paths wired; smoke covers pref-off schedule no-op + restore menu enabled flag)
  - Agent-kb hook location docs deferred to PM per FR1
- Ready for: **paiku-qa**

### paiku-qa notes (2026-12-08)

- Build: `/tmp/PaikuDev.app` **0.4.11**; one Paiku process (strays killed first)
- Evidence: `/tmp/paiku-qa-evidence/agent-restore/` (+ re-ran `/tmp/paiku-dev-evidence/agent-restore/` smoke)
- **AC1 PASS** — `PAIKU_DEV_SMOKE_AGENT_RESTORE=1`: `Installed: cursor` / `Skipped: claude, codex` (`cursor-agent` on PATH); `~/.cursor/hooks.json` + `~/.paiku/hooks/paiku-record-session.sh`; marker count stable on re-install (2→2); host `install_skips_missing_and_is_idempotent` PASS
- **AC2 PASS** — smoke `associated=true`; `smoke-session.json` tab `0a293af6…` → `agentKind=claude` / `agentSessionId=smoke-claude-sess`; host association fixtures PASS
- **AC3 PASS** — pref ON relaunch log: `paiku agent-resume inject … cmd=claude --resume smoke-claude-sess` once; pref OFF relaunch: no inject lines (`pref-off.log` / `pref-on.log`)
- **AC4 PASS** — File → Restore Previous Session via AX menu: `restore-fired.txt` `done ui_ok=true workspace=/tmp/paiku-qa-restore-target`; session restored to 3 tabs; without `previous-session.json` restorable=false / with file true; menu item + `validateMenuItem` wired; host `restorable_requires_tabs_or_cwd` PASS
- **AC5 PASS** — ALIVE (no `lock_slow`); `:8787` `{"ok":true}`; TermView+PTY fill with `PAIKU_GHOSTTY=0` (Ghostty `surface_new` fail logged — known Metal/UE caveat, not slice panic); no new panic entries from this slice
- **AC6 PASS** — `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib` → **86 passed**; no native unit tests in slice
- Caveats for PM: live Claude/Codex binaries not on PATH (skip path verified); agent-kb hook location docs still deferred to PM; version remains 0.4.11 until owner ships 0.4.12
- Verdict: **PASS** — Ready for **paiku-pm**: **yes** (do not ship yet)

### paiku-pm parity gate (2026-12-08)

- Slice: Agent restore (cmux-style hooks + auto-resume)
- Features touched: Agent restore inventory; Terminal session/prefs; Paiku menu (Install Agent Hooks…); File → Restore Previous Session; `autoResumeAgentSessions`
- Checklist items verified: layout `session.json`; hooks under `~/.paiku/` + Install menu; resume-once after shell ready; ⌘⇧O; pref off = no inject
- Usability smoke (touched surfaces): [x] pass — QA AC1–AC6 evidence `/tmp/paiku-qa-evidence/agent-restore/` (install/skip summary, capture→tab in `smoke-session.json`, pref-on inject once / pref-off none, AX restore 3 tabs, ALIVE + `:8787`, host 86 tests)
- UX checks: [x] single chrome  [x] no half-pane  [x] cream parity  [x] labels match (`Install Agent Hooks…`)
- Agent docs updated same turn (`AGENTS.md` / `docs/agent-kb/`): [x] yes
- Anti-regressions clear: [x] yes
- Gaps / follow-ups: live Claude/Codex PATH exercise deferred (skip path + host fakes covered); host Metal/UE Ghostty caveat unchanged; version stays 0.4.11 until owner ships
- Completion: drove to PASS without idle handoff? [x] yes
- Verdict: **PASS** — ready for owner to ship **0.4.12** (PM does not ship)
