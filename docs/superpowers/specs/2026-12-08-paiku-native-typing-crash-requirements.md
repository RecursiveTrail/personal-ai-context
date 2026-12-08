# Terminal typing crash — Requirements (hotfix)

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.14** (QA AC1–AC5 PASS; PM ship)  
**Related:** 0.4.13 ship; click-crash clipboard callbacks; FR1 always-forward keys  
**Release:** Shipped as **0.4.14** (do not retag `v0.4.13`)

## Problem

User crashed **while typing** in Terminal on freshly installed **0.4.13** (`/Applications/Paiku.app`). No fresh DiagnosticReports IPS / empty `paiku-crash.log` at report time (process exit looks like Ghostty abort, not Rust panic). Synthetic System Events typing on 0.4.13 stayed ALIVE once — intermittent or state-dependent (agent TUI / OSC52 / clipboard / double key path).

## Goals

1. Typing in Terminal never aborts the process (Ghostty or TermView).
2. Single key path only (desktop lesson: monitor **or** `keyDown:`, never both).
3. Clipboard callbacks safe (no dangling `CString` ptr; no overlapping complete; prefs allow without modal on hot path if that aborts).
4. Evidence: sustained typing + paste + after preview; process ALIVE ≥15s; rebuild Applications-ready bundle.

## Non-goals

- Retagging 0.4.13; redesign keyboard UX.

## Functional requirements

- **FR1** Diagnose: Console abort reason; compare desktop `ghostty_surface.rs` key monitor (“one path only”); check double-fire; clipboard complete lifetime; `ACTIVE_SURFACE` after tab switch; OSC52 during agent sessions.
- **FR2** Fix root cause; keep always-forward typing after preview.
- **FR3** Structured `step=` logs + crash-log lines for skipped/suppressed paths.
- **FR4** Bump toward **0.4.14** only after QA; interim `/tmp/PaikuUx.app` OK.

## Acceptance criteria

- [x] AC1 Cold launch → type 50+ chars + Enter → ALIVE; shell sees input.
- [x] AC2 Preview open → type in Terminal → ALIVE.
- [x] AC3 Cmd+V paste (allow prefs) → ALIVE; no abort.
- [x] AC4 No double-character echo from dual key paths.
- [x] AC5 Ready bundle for 0.4.14 ship after PASS.

## Handoff

- **paiku-qa** AC1–AC5 **PASS** on `/tmp/PaikuUx.app` (evidence `/tmp/paiku-qa-evidence/typing-crash/`).
- **paiku-pm** ships **0.4.14** (do not retag `v0.4.13`).

---

### paiku-dev implementation note

- **Requirements:** `docs/superpowers/specs/2026-12-08-paiku-native-typing-crash-requirements.md`
- **Root cause (best hypothesis):** Intermittent Ghostty abort while typing on **0.4.13**, classically empty IPS / no Rust panic. Two compounding bugs vs desktop:
  1. **Dual / incomplete key path** — native local monitor only armed `KeyDown`; host still had live `keyDown:`/`keyUp:`/`flagsChanged:`. Desktop monitors `KeyDown|KeyUp|FlagsChanged` and comments that monitor + `keyDown:` double-fires printables. Missing KeyUp/FlagsChanged while preview holds firstResponder also left Ghostty key/mod state stale.
  2. **Clipboard complete hot path** — prefs default/`ask` showed **NSAlert** inside Ghostty `read`/`confirm_read` callbacks (OSC52 / agent). Modal on tick/callback reentrancy + short-lived `CString::as_ptr()` into `complete_clipboard_request` (and incomplete deny on CString fail) match Ghostty abort-without-IPS (#13074-class). Stale Cmd+V comment still claimed callbacks unset.
- **Changed:**
  - `apps/paiku-native/src/app.rs` — monitor mask `KeyDown|KeyUp|FlagsChanged` (desktop parity).
  - `apps/paiku-native/src/ui/terminal.rs` — forward all three event types; wrap forwards in `with_key_monitor_forward`.
  - `apps/paiku-native/src/ghostty_pane.rs` — `forward_key_event`; host key responders **suppress while monitor depth >0** (one path); clipboard complete serialized + **held `CString`**; always complete on deny/fail; **`clipboard_allows_paste_hot`** never modals (`ask`→deny+`step=clipboard_hot`); refresh `ACTIVE_SURFACE` on forward; fix stale Cmd+V comment.
  - `apps/paiku-native/src/term_view.rs` — `forward_key_event` consumes KeyUp/FlagsChanged.
- **Tests run:** `cargo test -p paiku-host --lib` **86/86**; `cargo check` native OK; `npm run build:paiku-native` OK.
- **`/tmp/PaikuUx.app` rebuilt:** **yes** @ 22:27 IST, version **0.4.13**, codesign verify PASS. `/Applications` untouched (0.4.14 after QA).
- **Evidence:** `/tmp/paiku-dev-evidence/typing-crash/` — type burst, Cmd+V (ask prefs), preview+type, OSC52 query, shift/FlagsChanged, ALIVE ≥15s; `fr1_key_forward path=ghostty`; no fresh Paiku IPS; Computer Use blocked (Accessibility). HID double-echo AC4 left for QA.
- **Known gaps vs acceptance:** AC4 human double-echo; live agent TUI HID; Computer Use unavailable this run.
- **Ready for:** **paiku-qa** — **yes**
