# Remove Ghostty Metal surface — Requirements

**Date:** 2026-12-09  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.16** (QA Metal AC3 + binary ACs PASS; PM ship)  
**User decision:** Ghostty Metal opt-in (`PAIKU_GHOSTTY=1`) is **not needed** — it never worked; **delete it**. Product Terminal stays **libghostty-vt + AppKit + PtyHub** only.  
**Related:** 0.4.15 ship; libghostty-vt B-only; scroll

## Problem

Paiku still carries the GhosttyKit **Metal `surface_*` embed** behind `PAIKU_GHOSTTY=1`. That path caused abort/crash loops and is unused as product. Dead code, dual link cost, and docs that still mention Metal opt-in confuse the real engine (libghostty-vt).

## Goals

1. **Delete** Ghostty Metal surface integration from `apps/paiku-native` (no opt-in flag).
2. Default (only) Terminal = **libghostty-vt + TermView + PtyHub**.
3. Drop GhosttyKit vendor/link from native build if nothing else needs it.
4. Update agent docs / inventory in the same turn as the ship (or with this slice).
5. Ship as **0.4.16** after QA (user wants metal gone — include release in handoff unless they say HOLD).

## Non-goals

- Removing **libghostty-vt** (that stays).
- Bringing back WKWebView / xterm.js.
- Re-implementing Metal “for fun.”

## Users & flows

1. Launch Paiku → Terminal works (vt) with no `PAIKU_GHOSTTY` env.
2. Setting `PAIKU_GHOSTTY=1` is a no-op (ignored) or unset from docs.
3. Scroll / type / paste still work.

## UX / parity

- Cream chrome unchanged; engine status remains `libghostty-vt + AppKit`.

## Functional requirements

- **FR1** Remove `ghostty_pane` / Metal surface show path from `ui/terminal.rs` and related call sites.
- **FR2** Remove `PAIKU_GHOSTTY` / `ghostty_metal_experimental_enabled` / `use_ghostty_metal` branching.
- **FR3** Remove or stop linking GhosttyKit (`vendor/GhosttyKit*`, `cfg(ghostty_kit)`, `build.rs` kit link) from **paiku-native** if unused.
- **FR4** Keep libghostty-vt link + TermView paint/scroll/PTY.
- **FR5** `cargo test` native + host green; rebuild `/tmp/PaikuVt.app`.
- **FR6** Docs: AGENTS.md / `paiku-terminal.md` / inventory — Metal surface deleted; vt-only.

## Acceptance criteria

- [ ] AC1 Default launch: `Terminal engine: libghostty-vt + AppKit`; no `ghostty surface ok`.
- [ ] AC2 `PAIKU_GHOSTTY=1` does not create a Metal surface (ignored or env unused).
- [ ] AC3 Type + scroll still work; ALIVE.
- [ ] AC4 Native binary no longer requires GhosttyKit fat lib for Terminal (vt remains).
- [ ] AC5 Ship **0.4.16** after PASS (CHANGELOG + Applications) unless user HOLD.

## Handoff

- **paiku-dev** implements.
- **paiku-qa** AC1–AC4.
- **paiku-pm** gate + ship **0.4.16** (user asked to delete Metal — treat as approve ship after PASS).

### paiku-dev implementation note

- Requirements: `docs/superpowers/specs/2026-12-09-paiku-native-remove-ghostty-metal-requirements.md`
- Changed:
  - Deleted `apps/paiku-native/src/ghostty_pane.rs`, `ghostty_ffi.rs`, `ghostty_sys.rs`, `vendor/GhosttyKit.xcframework`
  - `build.rs` / `main.rs` / `ui/terminal.rs` → PtyHub + libghostty-vt + TermView only (`PAIKU_GHOSTTY` unused)
  - Docs: `AGENTS.md`, `apps/paiku-native/README.md`, `docs/agent-kb/paiku-terminal.md`, inventory T2, overview, workflows
- Tests run:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib` → 86 passed
  - `cargo test --manifest-path apps/paiku-native/Cargo.toml` → 17 passed
- Bundle: `/tmp/PaikuVt.app` @ 0.4.15 (adhoc codesign); `/Applications/Paiku.app` untouched — **no ship** (PM → 0.4.16 after QA)
- Smoke evidence (`/tmp/paiku-dev-evidence/remove-ghostty-metal/`):
  - Default + `PAIKU_GHOSTTY=1`: ALIVE; `:8787` ok; `Terminal engine: libghostty-vt + AppKit`; no `ghostty surface ok`
  - `nm` `ghostty_surface*=0`; `otool -L` no Metal/GhosttyKit
- Known gaps vs acceptance: interactive type/scroll HID left for **paiku-qa** (AC3)
- Ready for: **paiku-qa**
