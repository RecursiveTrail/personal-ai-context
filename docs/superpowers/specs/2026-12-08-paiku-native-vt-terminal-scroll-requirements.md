# libghostty-vt Terminal scroll — Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Ready for paiku-qa  

**Related:** B-only libghostty-vt terminal; `/Applications/Paiku.app` installed from PaikuVt  
**User report:** Cannot scroll within Terminal (trackpad/mouse wheel)  
**Release:** User approved — after scroll QA PASS, ship **0.4.15** (libghostty-vt default + scroll). Do **not** retag 0.4.14. Install `/Applications` as part of ship.

## Problem

Product Terminal now paints via AppKit + libghostty-vt (`TermView`). Scroll wheel / trackpad does nothing — no `scrollWheel:` handler and `ghostty_vt` exposes no viewport/scrollback API yet — so users cannot review history above the live prompt.

## Goals

1. Trackpad / mouse wheel scrolls the terminal viewport through scrollback (and back to bottom).
2. Optional: keyboard PageUp/PageDown / shift+wheel if cheap with same API.
3. Stay on libghostty-vt + AppKit (no Metal surface, no Chromium).
4. Rebuild installable `/tmp/PaikuVt.app`; reinstall `/Applications` after QA if user already uses Applications.

## Non-goals

- Perfect Ghostty.app scroll UX / kinetic bounce.
- Release/tag unless user asks.
- Changing default engine back to Metal.

## Users & flows

1. Generate output (`ls -la`, `seq 1 200`) → scroll up → see earlier lines → scroll down to live prompt.
2. Typing after scroll still works; new output may pin-to-bottom when at bottom (parity with normal terminals).

## UX / parity

- Match prior Paiku / common terminal: wheel scrolls history; at bottom follows output.
- Cream chrome unchanged.

## Functional requirements

- **FR1** Implement `scrollWheel:` on TermView (precise + line deltas).
- **FR2** Expose scrollback/viewport in `ghostty_vt` / paint path (libghostty-vt scroll APIs or maintain viewport offset over stored scrollback/screen).
- **FR3** Paint uses scrolled viewport; clamp offsets; “follow bottom” when offset=0.
- **FR4** Do not break keys/paste/resize/preview→type.
- **FR5** Bundle `/tmp/PaikuVt.app`; note on this doc.

## Acceptance criteria

- [ ] AC1 `seq 1 200` (or similar) → wheel/trackpad scrolls up; earlier lines visible.
- [ ] AC2 Scroll to bottom → live prompt visible; new output visible when at bottom.
- [ ] AC3 Type after scrolling still works; ALIVE.
- [ ] AC4 Engine still `libghostty-vt + AppKit` (no Metal default).
- [ ] AC5 After PASS: **paiku-pm** ships **0.4.15** (bump, CHANGELOG, tag, `gh release`, `/Applications` install). User pre-approved release once scroll is fixed.

## Handoff

- **paiku-dev** (+ Antigravity OK for TermView scrollWheel) against this doc.
- Then **paiku-qa** AC1–AC5.
- Light **paiku-pm** parity + **ship 0.4.15** (user pre-approved after scroll fix) — drive to usable PASS then ship; no idle.
- Do not ship before scroll AC1–AC4 PASS.

### paiku-dev implementation note
- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-vt-terminal-scroll-requirements.md`
- Changed:
  - `apps/paiku-native/src/ghostty_vt.rs` — `scroll_delta` / `scroll_bottom` / `scroll_top` / `viewport_active` / `scrollbar`; product scrollback 8 MiB / 10k lines; unit test `scroll_viewport_delta_reveals_history`
  - `apps/paiku-native/src/term_view.rs` — `scrollWheel:` (precise + line); PageUp/PageDown; VIEWPORT grid paint; follow-bottom + type/paste snap; bridge scroll parity
- Tests run: `cargo test` paiku-native **18/18**; `cargo test -p paiku-host --lib` **86/86**; smoke `/tmp/PaikuVt.app` ALIVE, `:8787` ok, backend `libghostty-vt + AppKit`, `lock_slow=no`
- Bundle: **`/tmp/PaikuVt.app`** @ **0.4.14** (codesign verify PASS). **`/Applications/Paiku.app` untouched.**
- Evidence: `/tmp/paiku-dev-evidence/vt-scroll/`
- Known gaps vs acceptance: AC1–AC4 need **paiku-qa** manual wheel/`seq` HID (dev unit+smoke only)
- Ready for: **paiku-qa** → then **paiku-pm** ship **0.4.15** (user pre-approved **after** scroll QA PASS; do not retag 0.4.14)
- paiku-dev: **no tag / no gh release / Applications untouched** this turn
- Antigravity (`term_view.rs` scroll polish + verification): added scrolled-up scrollbar thumb (`NSBezierPath` when `!vt.viewport_active()`), snap-to-bottom (`apply_scroll_bottom()`) on `on_key` / `paste`, and `native_vt_scrollback_viewport_round_trip`; re-verified `cargo test --manifest-path apps/paiku-native/Cargo.toml` (`18 passed; 0 failed`), `/tmp/PaikuVt.app` (`0.4.14`, `codesign --verify --deep --strict` valid on disk), and evidence under `/tmp/paiku-dev-evidence/vt-scroll/` (`SUMMARY.txt`, `tests.txt`, `codesign.txt`, `version.txt`).

