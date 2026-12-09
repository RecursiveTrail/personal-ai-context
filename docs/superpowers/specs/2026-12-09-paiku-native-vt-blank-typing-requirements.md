# libghostty-vt blank tab / typing / scroll-stuck — Requirements

**Date:** 2026-12-09  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.16** (QA AC1–AC5 PASS; PM ship)  
**Related:** 0.4.15 vt+scroll; remove-metal slice (secondary — do not block this P0)  
**User report (0.4.15 Applications):** Could not type in Terminal; opening a **new** tab showed **blank**; not fullscreen — suspects viewport **scrolled into empty history**. Weird reliability bugs remain.

## Problem

Daily Terminal on libghostty-vt still fails basic trust: **new tab can paint blank**, and **typing appears dead**. Likely causes (investigate, don’t assume only one): (1) viewport stuck scrolled up into empty/scrollback so the live prompt is off-screen; (2) new-tab VT/PTY/show path never paints or never focuses; (3) key monitor / first-responder not forwarding after scroll or tab create; (4) caret hidden while “scrolled” even when content is empty.

## Goals

1. **New Terminal tab** always shows a live shell prompt in the visible pane (never blank charcoal/empty grid as the only UI).
2. **Typing always works** when Terminal route is front — if scrolled into history, **first keystroke snaps to bottom** and characters reach the PTY (already intended; must actually work).
3. Empty scrollback must not leave viewport “scrolled up” looking blank.
4. Evidence on `/tmp/PaikuVt.app` then reinstall `/Applications` after QA; ship **0.4.16** with this fix (+ metal delete if ready, else follow-up).

## Non-goals

- Metal Ghostty surface revival.
- Chromium/xterm.
- Perfect kinetic scroll UX.

## Users & flows

1. Cold launch → see prompt → type → works.
2. **File → New Terminal Tab** / ⌘T → immediate visible prompt → type works.
3. Scroll up into history → type a letter → snaps to bottom → char appears.
4. Scroll up on short/empty history → still see prompt (no blank trap).

## UX / parity

- Match normal terminal: blank new tab is a **bug**, not a feature.
- Status remains `libghostty-vt + AppKit`.

## Functional requirements

- **FR1** Diagnose blank new-tab: `show_in_parent` / `ensure_vt` / first paint / focus / zero-size frame / viewport offset.
- **FR2** On new tab activate: force `scroll_bottom`, `setNeedsDisplay`, `claim_focus` / key path armed.
- **FR3** Typing path: ensure key monitor + `apply_scroll_bottom` before PTY write always runs for printable keys (and verify it works when `!viewport_active()`).
- **FR4** If scrollback empty / viewport would show blank rows, clamp to bottom (never leave user staring at empty history).
- **FR5** Regression: resize, paste, existing scroll AC still hold.
- **FR6** Bundle `/tmp/PaikuVt.app`; note on this doc. Reinstall Applications after QA PASS.

## Acceptance criteria

- [ ] AC1 ⌘T / New Terminal Tab → visible prompt within 1s; not blank.
- [ ] AC2 Type on new tab → characters echo / shell receives input.
- [ ] AC3 Scroll up then type → snaps to bottom; typing works; pane not stuck blank.
- [ ] AC4 Cold launch typing works.
- [ ] AC5 Launch ALIVE; engine libghostty-vt; no release until QA PASS then ship **0.4.16**.

## Handoff

- **paiku-dev** (+ Antigravity OK) — **P0 ahead of metal-delete** if conflict.
- Then **paiku-qa** AC1–AC5.
- **paiku-pm** gate + ship **0.4.16** after PASS (user wants reliability; include metal delete if already landed).

## Implementation & Verification Note (2026-12-09)

- **Code (`apps/paiku-native/src/term_view.rs`, `paiku-dev` + Antigravity):**
  - **FR1/FR2 (`show_in_parent` + poll loop):** `schedule_poll` now keeps rescheduling across hidden view states (never stranding `poll_armed = true`); `show_in_parent` initializes `ensure_vt(session_id)` before `resize_grid()`, calls `activate_live_viewport()` (unconditional `apply_scroll_bottom()` + `claim_focus()` + `poll_output()` + `setNeedsDisplay(true)`), and schedules follow-up activations (+50ms / +250ms) via `schedule_live_activate` for delayed shell prompts.
  - **FR3 (`apply_scroll_bottom`):** always pins `vt.scroll_bottom()` unconditionally in `on_key` / `paste` before writing to PTY.
  - **FR4 (empty history / overscroll clamp):** added `VtTerminalApi::scrollback_rows`, `clamp_viewport_if_blank`, `NativeVt::snapshot_grid` `plain_screen` fallback when pinned cells appear empty, `BridgeVtTerminal::scroll_delta` safe clamp, and `scroll_accum` reset when `apply_scroll_delta` clamps to `viewport_active()`.
- **Tests:**
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib` — `86 passed; 0 failed`.
  - `cargo test --manifest-path apps/paiku-native/Cargo.toml` — `19 passed; 0 failed` (`native_empty_history_scroll_clamps_to_bottom`, `bridge_empty_history_scroll_clamps_to_bottom`, `native_overscroll_stays_readable_or_repins`, `bridge_scroll_past_history_clamps_or_stays_readable`, `bridge_scroll_delta_unpins_and_repins`, `native_vt_scrollback_viewport_round_trip`).
- **Bundle & signing:** `/tmp/PaikuVt.app` rebuilt (`0.4.15`, `codesign --verify --deep --strict` valid on disk; `/Applications/Paiku.app` untouched, no release/tag).
- **Dev smoke (not QA):** open `/tmp/PaikuVt.app` → ALIVE (`NSApplication run` in `sample`), `:8787` health `ok`, engine strings `libghostty-vt + AppKit`, no Metal/GhosttyKit restore. Interactive AC1–AC4 (⌘T prompt, type, scroll→type) remain for **paiku-qa**.
- **Evidence:** `/tmp/paiku-dev-evidence/vt-blank-typing/` (`SUMMARY.txt`, `tests.txt`, `smoke.txt`, `codesign.txt`, `version.txt`).
- **Ready for:** **paiku-qa** (AC1–AC5) → then **paiku-pm** ship **0.4.16**.

### paiku-dev implementation note
- Requirements: `docs/superpowers/specs/2026-12-09-paiku-native-vt-blank-typing-requirements.md`
- Changed: `apps/paiku-native/src/term_view.rs` (poll/show/scroll/type pin+clamp); `apps/paiku-native/src/ui/terminal.rs` (`add_tab` relayout + focus). Metal not restored.
- Tests run: host **86/86**; native **19/19**; smoke `/tmp/PaikuVt.app` ALIVE + `:8787` ok + `libghostty-vt + AppKit`
- Evidence: `/tmp/paiku-dev-evidence/vt-blank-typing/`
- Known gaps vs acceptance: interactive HID AC1–AC4 for paiku-qa
- Ready for: paiku-qa → paiku-pm ship **0.4.16** after PASS
