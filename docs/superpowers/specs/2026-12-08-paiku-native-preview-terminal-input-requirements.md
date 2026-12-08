# Preview close / MD preview / theme highlight / terminal input — Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.13** (QA PASS + PM parity PASS)  
**Related:** Per-tab terminal close; work-experience UX (syntect); inventory T* / preview  
**Release:** Shipped as **0.4.13** (user approved 2026-12-08)

## Problem

Daily Terminal UX still breaks critical loops: **typing into the terminal does nothing** (P0); the **file preview** still uses a **single trailing ×** instead of per-tab close (same fix we just shipped for session tabs); **Markdown** does not open in a clear preview mode as previously decided; **theme-based syntax highlight** is missing or not visibly applied in the preview “editor”; and the **last Terminal tab** feels unclosable (× no-op) without recreating a fresh tab.

## Goals

1. **P0** — Keyboard input reaches the focused Terminal session (Ghostty **or** TermView fallback).
2. Preview strip: **per-file ×** on each preview tab pill; remove trailing global preview ×.
3. Opening `.md` (tree / ⌘P) opens **Markdown preview mode** by default (read-only rendered or dedicated MD preview path — not a surprise plain dump with no affordance).
4. Preview uses **editor-theme–aware syntax highlight** for code (existing syntect path); MD preview should look intentional.
5. Closing the **last** Terminal session tab **recreates** a fresh default tab (user can “close” it; never Quit; never leave zero panes).

## Non-goals

- Full VS Code editable buffer / LSP.
- WKWebView for MD (prefer AppKit / existing preview_text path unless MD needs a thin native renderer).
- Release / version bump without approval.

## Users & flows

1. Focus Terminal → type → characters appear in pane (Ghostty or TermView).
2. Open 2+ files → each preview pill has ×; close one leaves others.
3. Open `README.md` → lands in MD preview mode immediately.
4. Prefs editor theme Save → code preview colors update.
5. One Terminal tab left → × closes it and a new empty Terminal tab appears.

## UX / parity

- Match session-tab close pattern for preview pills.
- Cream chrome unchanged; dark only in term panes.
- MD: preview-first (prior product decision).

## Functional requirements

### FR1 — Terminal typing (P0)

- Key events reach focused Ghostty surface **or** TermView when on fallback.
- Diagnose first-responder / Ghostty host hit-test / overlay eating keys / paste path.
- Evidence: type or inject visible characters after focus Terminal.

### FR2 — Preview per-tab close

- Each preview tab pill has inline × closing **that** path.
- Remove `btn_close_preview` trailing global × (or hide permanently once FR2 works).
- Last preview close restores no-preview layout (terminal expands).

### FR3 — Markdown opens preview mode

- Tree select / ⌘P confirm of `*.md` → MD preview mode by default.
- Non-MD keeps code/text preview with gutters/highlight as today.

### FR4 — Theme-based syntax highlight

- Code preview continues/fixes syntect using **editor** theme palette; Prefs Save reapplies.
- Visible difference light vs dark editor themes on a `.rs`/`.ts` file.

### FR5 — Last Terminal tab close

- × on the sole remaining session tab closes it and **spawns a replacement** default tab (cwd/workspace preserved when possible). Never 0 tabs; never Quit.

## Acceptance criteria

- [ ] AC1 Focus Terminal → typing produces output (Ghostty or TermView).
- [ ] AC2 Preview tabs each have ×; no trailing global preview ×; mid-close works.
- [ ] AC3 Open `.md` → preview mode (not ambiguous plain dump).
- [ ] AC4 Code file shows theme-aware highlight; Prefs editor theme Save updates it.
- [ ] AC5 Close last Terminal tab → new default tab appears; app stays usable.
- [ ] AC6 Launch ALIVE; `:8787` ok; no release.

## Handoff

- Prefer **Antigravity** for FR2–FR5; if FR1 needs deeper Ghostty focus work, **paiku-dev** may take FR1 in parallel.
- Then light **paiku-qa**
- **paiku-pm** if inventory preview/terminal wording changes
- Owner: **no release** until user approves

---

## Implementation Note (2026-12-08 — `/tmp/PaikuUx.app` @ `0.4.12`)

Implemented FR1–FR5 locally (no git tag, no release, version unchanged at `0.4.12`):
- **FR1 (P0 Terminal typing & first-responder):**
  - `ghostty_pane.rs`: Added `performKeyEquivalent:` (handles `Ctrl+*` chords + `Cmd+C/V/A/X` when focused), scheduled `drain_ghostty_ticks()` after `send_key` on `KeyDown`, logged failed `makeFirstResponder`, and added `focus_active()`, `active_host_ptr()`, and `forward_key_down()`.
  - `term_view.rs`: Added `acceptsFirstMouse:`, `performKeyEquivalent:`, `focus_active()`, `view_ptr()`, and `forward_key_down()`.
  - `ui/terminal.rs` & `ui/quick_open.rs` & `app.rs`: Added `windowDidBecomeKey:`, restored key window & active terminal focus on `QuickOpen::hide`, `Prefs::hide`, `termClosePreview`, `termClosePreviewAt`, and `show_route(Route::Terminal)`, plus a local `NSEventMask::KeyDown` monitor (`install_terminal_key_monitor`) that reclaims focus and forwards keys when Terminal is active and a non-text responder (window/button) holds focus (leaving `file_tree` outline and `preview` text view untouched when focused).
- **FR2 (Preview per-tab close):** Removed `btn_close_preview` trailing button in `ui/terminal.rs`; added `close_preview_at` / `close_preview_path`, inline `18×18pt` `×` (`termClosePreviewAt:`) on each preview tab pill, and ensured last preview close restores no-preview layout.
- **FR3 (Markdown preview mode):** Added `set_markdown_preview` in `ui/preview_text.rs` (frontmatter metadata header, scaled bold headings, bullets, blockquotes, monospace code/inline code, word-wrapping `widthTracksTextView`); `TerminalController::preview_file` opens `*.md`/`*.markdown`/`*.mdx` in MD preview mode by default.
- **FR4 (Theme-based syntax highlight):** Updated `paiku-host/src/preview_highlight.rs` (`TypeScript`→`JavaScript` and `TOML`→`YAML` syntax fallbacks + expanded scope rules for sections/tags/property-names/booleans/headings), fixed `build_attributed` default foreground in `ui/preview_text.rs`, and painted `preview_scroll` background with `editor.editor.background` in `ui/terminal.rs` & `ui/browse.rs` so Prefs Save reapplies cleanly across light and dark themes.
- **FR5 (Last Terminal tab close):** Updated `TerminalController::close_tab_by_id` to always remove the closed tab's Ghostty surface and PTY, then call `ensure_initial_tab()` + `save_session()` when the last tab closes (spawning a fresh default tab, preserving workspace cwd, never 0 tabs / never Quit).
- **Verification:** `cargo test --manifest-path apps/paiku-host/Cargo.toml` (86/86 passed) and `cargo test --manifest-path apps/paiku-native/Cargo.toml` (9/9 passed); bundled and ad-hoc signed `/tmp/PaikuUx.app` (`0.4.12`, `codesign --verify --deep --strict` passed). Ready for light QA.

### paiku-dev implementation note (FR1 only)

- Requirements: this doc **FR1 / AC1** (P0 Terminal typing). Stay **0.4.12**; no release.
- Root cause: local KeyDown monitor **skipped** forwarding when preview `NSTextView` or file-tree outline was firstResponder — read-only preview/outline swallowed typing after tree/⌘P open. Desktop Ghostty pattern is **always consume** while a terminal host is armed.
- Changed (FR1-focused; avoid FR2–FR5 preview UI):
  - `ui/terminal.rs` — `forward_key_if_needed` always routes plain keys to Ghostty/TermView; ⌘C/V/A/X still pass through when preview/outline focused; `open_or_focus_preview` reclaims `focus_terminal_pane`; FR1 key evidence once.
  - `ghostty_pane.rs` — skip `makeFirstResponder` thrash when already FR; log + evidence on claim.
  - `term_view.rs` — same claim_focus guard + evidence.
  - `app.rs` — FR1 smoke `PAIKU_DEV_SMOKE_TERMINAL_INPUT` + monitor comment (always-consume path).
- Tests / evidence:
  - `cargo check --manifest-path apps/paiku-native/Cargo.toml` ok
  - Smoke: `PAIKU_GHOSTTY=0 PAIKU_DEV_SMOKE_TERMINAL_INPUT=1` → `/tmp/paiku-dev-evidence/fr1-terminal-input/SUMMARY.txt` **`RESULT pass=true`**; `key-forward.txt` path=termview; `termview-focus.txt` makeFirstResponder ok=true; firstResponder stays `PaikuTermView` after preview open.
- Known gaps: Ghostty Metal path not re-proven this smoke (debug build without GhosttyKit link; TermView fallback is in-scope for AC1). Live Ghostty uses the same always-forward monitor + `forward_key_down`.
- **Ready for qa on FR1?** **yes**

