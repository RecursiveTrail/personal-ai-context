# P0 Usable Terminal — Requirements

**Date:** 2026-12-07  
**Owner:** paiku-owner (from paiku-pm FAIL + user escalation)  
**Status:** Ready for paiku-dev  
**Related:** `paiku-pm` inventory; `2026-12-07-paiku-native-app-rewrite-design.md`; reference `apps/desktop/src-tauri/src/terminal_workbench.rs` + `ghostty_surface.rs`

## Problem

The native rewrite is not usable. Open workspace can crash the app. The editor/preview column stays open with no file selected and steals terminal space. Typing into the terminal does not work. Header and footer chrome were redesigned with invented controls instead of matching today’s Paiku.

## Goals

- Make Terminal **actually usable** for daily coding: open folder, type, see a full terminal pane.
- Restore **UX parity** chrome (header + footer) — clone prior labels/layout, no novelty.
- Unblock the user without requiring a switch to Claude/Codex for basic Terminal work.

## Non-goals

- Redesigning nav, toolbars, or status chrome
- New features (Bind agent UI polish, drag splitters, updater CI)
- Shelves / Skills / MCP feature expansion beyond “don’t break them”
- Patching Tauri `terminal_workbench` overlay path

## Users & flows

1. Launch → Terminal → click in pane → type commands; shell responds.
2. **Open…** → pick folder → tree fills; active tab `cd`s; **no crash**.
3. **Clear** → workspace cleared; tree empty prompt; preview gone.
4. No file selected → **no preview column**; terminal uses the space.
5. Select a file → preview appears; **Add to Terminal** / copy ref work as before.

## UX / parity

- Match prior Paiku? **Y** — mandatory. No user-approved redesign.
- **App top nav only:** `Terminal | Shelves | Skills | MCP` (cream).
- **Terminal chrome (reference workbench):**
  - Toolbar: `Prefs` | `Tree` | `Open…` | `Clear` + workspace folder name (not a wall of extra buttons).
  - Tab row: `+` | tab titles | `×` (close focused) | `Add ref`.
  - **Remove invented controls:** `Close tab`, `Focus #`, `Bind agent`, `Tree±`, `Prev±`, path text field, permanent explorer button strip as footer.
- **Footer:** no new mindless button bar. Soft status line only (errors / short status), matching prior feel — not a second toolbar.
- Tree context actions (Copy Path / Copy Absolute Path / Reveal) stay available without a permanent footer of buttons (menu or equivalent that works).
- Preview **Add to Terminal** / **Copy** only when a file is open.

## Functional requirements

- **FR1** Restore header/tab chrome to labels above; wire each control so it works.
- **FR2** `Open…` opens folder picker, sets workspace, reloads tree, `cd`s active tab; must not crash/panic/ANR.
- **FR3** `Clear` clears workspace + selection + preview.
- **FR4** Preview column width is **0 / hidden** when no file is selected.
- **FR5** Ghostty host accepts first responder; keyboard → `ghostty_surface_key` (port behavior from `ghostty_surface.rs`); mouse click focuses pane; user can type.
- **FR6** `TERM=xterm-256color` + `COLORTERM=truecolor` remain.
- **FR7** No RefCell/mutex re-entry panic on Open / resize / route switch.

## Performance requirements

- **PR1** After Open…, UI returns to interactive Terminal without freeze.
- **PR2** Ghostty wakeup/tick/render stay alive while typing.

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; no half-pane
- No `.expect` on recoverable picker/bind failures
- No non-reentrant lock held across re-lock
- Capture `:8787` preferred; graceful fallback if busy
- Do not claim PASS until `paiku-qa` + `paiku-pm` gate

## Technical constraints

- Touch: `apps/paiku-native` (esp. `ui/terminal.rs`, `ghostty_pane.rs`, `app.rs`); host only if workspace prefs need it
- Pack format / MCP: none
- Platforms: macOS native

## Acceptance criteria (for paiku-qa)

- [ ] Launch Terminal; click pane; type `echo hi` + Enter — characters appear and shell runs
- [ ] **Open…** a real folder — no crash; tree lists files; active tab cwd updates
- [ ] **Clear** — tree empty state; preview hidden
- [ ] With no file selected, terminal pane is wide (no empty editor column)
- [ ] Header matches: nav + Prefs/Tree/Open…/Clear + tabs/+ /× /Add ref — **no** Focus#/Bind agent/Tree±/Prev± strip
- [ ] Footer is not a second invented button toolbar
- [ ] `curl http://127.0.0.1:8787/health` while app runs

## Test plan sketch (for paiku-qa)

- Manual: all acceptance bullets on a built `Paiku.app` / `dev:paiku-native`
- Automated: `cargo check` / host tests; smoke launch reaches event loop
- Check `~/.paiku/paiku-crash.log` empty after Open… path

## Out of scope follow-ups

- Drag splitters, agent bind UX polish, updater install helper, AGENTS.md cutover docs

## Handoff

- Next: **paiku-dev** implements against this doc
- Then: **paiku-qa** verifies acceptance + launch smoke
- Parity: **paiku-pm** gate required (inventory Terminal chrome) — previous PASS revoked until this passes

### paiku-pm gate (pre-fix)

- Verdict: **FAIL** until acceptance above is green
- P0 bar for user’s next visit: FR1–FR7 + acceptance checklist

### paiku-dev implementation note
- Requirements: `docs/superpowers/specs/2026-12-07-paiku-native-p0-usable-terminal-requirements.md`
- Changed:
  - `apps/paiku-native/src/ui/terminal.rs` — restore Prefs|Tree|Open…|Clear + workspace label; tab `+`/`×`/`Add ref`; hide preview until file selected; remove invented Focus#/Bind/Tree±/Prev± footer strip
  - `apps/paiku-native/src/ghostty_pane.rs` — port `ghostty_surface_key` / mouse / focus (typing)
  - `apps/paiku-native/src/app.rs` — safe Open folder (try_borrow_mut; no RefCell crash path); close preview action
  - Parity gate doc revoked prior false PASS
- Tests run: `cargo check --manifest-path apps/paiku-native/Cargo.toml` — pass
- Known gaps vs acceptance: manual QA not run yet (Open…, type `echo hi`, preview space)
- Ready for: **paiku-qa**
