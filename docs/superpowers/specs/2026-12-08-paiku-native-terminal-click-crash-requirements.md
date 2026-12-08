# Terminal click crash — Requirements (hotfix)

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.13** (QA PASS; user approved release)  
**Related:** preview-terminal-input (FR1 focus/keys); Ghostty mouse path  
**Release:** Shipped as **0.4.13** (do not retag `v0.4.12`).

## Problem

User clicked in the Terminal pane and the app **crashed** (process exit). No fresh DiagnosticReports `*.ips` was found at report time; `/tmp/PaikuUx.app` @ 21:41 did not reproduce under System Events click (including after opening `README.md`). `/Applications/Paiku.app` @ 20:20 is an older binary than the FR1 rebuild — user may have been on either build. Click-to-focus must never abort the process.

## Goals

- Clicking the Terminal pane (Ghostty or TermView) focuses and delivers mouse without crash/panic/abort.
- Structured log line on mouse-down path failures; never `.expect` / unwind across FFI.
- Evidence: click after cold launch + click after preview open; process stays ALIVE ≥15s.

## Non-goals

- Release / version bump without approval.
- Fixing unrelated Ghostty selection quirks (stale mouseMoved) unless they cause the crash.

## Users & flows

1. Launch Paiku → click Terminal grid → focused, typed/click works, no quit.
2. Open a file preview → click back into Terminal → no crash.

## UX / parity

- Match prior Paiku: click focuses terminal; cream chrome unchanged.

## Functional requirements

- **FR1** Diagnose crash: Console/`log show`, stderr, any `EXC_`/`panic`/`abort` (Ghostty `surface_mouse_*`, Metal, focus, key-monitor interaction). Note which binary (Applications vs `/tmp/PaikuUx.app`).
- **FR2** Harden `GhosttyHostView` / `TermView` `mouseDown`/`focus_and_mouse`/`claim_focus` so null surface, bad coords, or Ghostty FFI cannot take down the process (catch where safe; null-checks; no re-entrant layout panic).
- **FR3** If crash is specific to stale Applications binary, rebuild and install evidence build to `/tmp/PaikuUx.app` (and optionally stage for Applications **only after** user OK — do not overwrite `/Applications` without approval).
- **FR4** Regression: FR1 typing after preview still works; splitters still hitTest above Ghostty.

## Performance / reliability

- No main-thread deadlock on click.
- Ghostty tick/wakeup stays alive after click.
- `:8787` bind unchanged (graceful if busy).

## Acceptance criteria (paiku-qa)

- [ ] AC1 Cold launch → click Terminal → ALIVE; focus claimed (log or FR).
- [ ] AC2 Open preview → click Terminal → ALIVE ≥15s.
- [ ] AC3 Typing still works after those clicks (Ghostty or TermView).
- [ ] AC4 No new crash report for the repro path; structured reason if mouse FFI skipped.
- [ ] AC5 No release without user approval.

## Test plan sketch

- Manual: user-reported path (click in pane).
- Automated/smoke: System Events / NSEvent click + poll PID; `PAIKU_GHOSTTY=0` TermView path once.
- Capture stderr to `/tmp/paiku-click-crash.log`.

## Out of scope follow-ups

- Install to `/Applications` until user approves.
- Full Ghostty upstream mouseMoved delivery patches unless required for crash.

## Handoff

- Next: **paiku-qa** AC1–AC5 on `/tmp/PaikuUx.app` @ `0.4.12`.
- **paiku-pm** light gate if Terminal inventory notes change.
- Owner/pm: cut GitHub release **after** QA PASS; version bump TBD (**0.4.13** if 0.4.12 already published).

---

### paiku-dev implementation note

- **Requirements:** `docs/superpowers/specs/2026-12-08-paiku-native-terminal-click-crash-requirements.md`
- **Root cause (best hypothesis):** Native Ghostty runtime left clipboard callbacks `None` (`supports_selection_clipboard: false`) while desktop registers read/write/confirm. Ghostty **aborts** when clipboard is requested without callbacks (known Cmd+V path; mouse selection / selection-clipboard write is the same class). Explains process exit without Rust panic / fresh DiagnosticReports.
- **Changed:**
  - `apps/paiku-native/src/ghostty_pane.rs` — clipboard callbacks + `ACTIVE_SURFACE`; `supports_selection_clipboard=true`; mouse/focus null/finite guards; `guard_objc` catch_unwind; structured `step=` skip/panic logs; clear surface before free.
  - `apps/paiku-native/src/term_view.rs` — mouseDown catch_unwind + `step=` logs; safe `remove`.
  - `apps/paiku-native/src/app.rs` — key monitor uses `try_borrow` on window/quick_open/state.
- **Tests run:** `cargo test` host lib **86/86**; native **9/9**.
- **`/tmp/PaikuUx.app` rebuilt:** **yes** @ 22:11 IST, version **0.4.12**, codesign verify PASS. `/Applications` untouched.
- **Evidence:** `/tmp/paiku-dev-evidence/terminal-click-crash/` — Ghostty cold click + preview click ALIVE ≥15s; TermView (`PAIKU_GHOSTTY=0`) click/splitter/last-tab recreate ALIVE; nm shows clipboard cbs; no new Paiku IPS; log show no abort/panic.
- **Known gaps vs acceptance:** AC3 typing-after-click left for QA HID proof (FR1 path unchanged).
- **Ready for:** **paiku-qa** — **yes**

