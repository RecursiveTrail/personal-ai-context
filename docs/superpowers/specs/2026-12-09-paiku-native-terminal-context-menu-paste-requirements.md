# Terminal right-click Paste (context menu) — Requirements

**Date:** 2026-12-09  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.21**
**Related:** Terminal paste invariants [`docs/agent-kb/paiku-terminal.md`](../../agent-kb/paiku-terminal.md) §5c; selection FR7 Option A (0.4.17); prior Tauri ergonomics intent [`2026-12-06-paiku-terminal-explorer-ergonomics-design.md`](2026-12-06-paiku-terminal-explorer-ergonomics-design.md) (Copy/Paste context menu); preview already has right-click menu  
**Target:** **0.4.21** (or next patch)

## Problem

Native TermView supports **⌘V paste** and **⌘C copy selection**, but there is **no right-click context menu** on the terminal grid. Users who paste via trackpad/mouse (or expect Terminal.app / iTerm-style Paste) have no discoverable control. Preview already offers Add to Terminal / Copy location on right-click; the grid feels incomplete by comparison.

## Goals

- Right-click (secondary click) on the **active TermView pane** shows a small context menu with at least **Paste**.
- **Paste** uses the **same** paste path as ⌘V (clipboard prefs allow/ask/deny; inject into focused tab PTY; snap scroll to bottom; selection active-line edit rules).
- Include **Copy** on the same menu when a selection exists (parity with prior product intent and with ⌘C) so the menu is not Paste-only when text is selected.
- Menu must not steal focus permanently, crash, or break typing/scroll after dismiss.

## Non-goals

- Full edit menu (Cut, Select All, Look Up, Services, emoji, “Paste and Match Style”).
- Changing clipboard prefs semantics or shipping Developer ID signing.
- Right-click menus on tree / chrome / session tabs (preview menu already exists).
- Middle-click paste / primary-selection (X11-style).
- Bridging GhosttyKit Metal (deleted).

## Users & flows

1. User secondary-clicks empty terminal → menu shows **Paste** (enabled if clipboard has text and prefs ≠ deny) → Paste → text enters PTY like ⌘V.
2. User drag-selects text → secondary-click → **Copy** + **Paste** → Copy writes selection to clipboard; Paste still works.
3. Prefs `clipboardAccess = deny` → Paste disabled or no-ops without injecting; no NSAlert on the menu hot path for deny.
4. Prefs `ask` → follow existing paste policy (do **not** block with `NSAlert` on the terminal hot path; same as ⌘V). If ask currently silent-allows or skips, do not invent a new modal in this slice — keep ⌘V and menu Paste identical.

## UX / parity

- Labels: **Copy**, **Paste** (Title Case, same as preview menu tone).
- Cream chrome / app menus unchanged.
- Match prior Tauri ergonomics design: right-click Copy (when selection) + Paste — **Y** (user-approved native feature; not a redesign of chrome).
- Secondary click must **not** clear selection before Copy can run (open menu with selection still valid).

## Functional requirements

- **FR1** TermView implements secondary-click (`rightMouseDown:` and/or AppKit menu path) over the grid and presents an `NSMenu` with **Paste** always listed.
- **FR2** **Paste** invokes the existing `TermView::paste()` (or shared helper used by ⌘V) — no duplicate inject logic.
- **FR3** **Copy** appears and is enabled only when there is a non-empty selection; action = existing `copy_selection()` path.
- **FR4** Paste enabled when clipboard has non-empty text and prefs allow paste; disabled or no-op when deny / empty.
- **FR5** After menu action, terminal remains usable: focus returns to TermView (or stays on Terminal route), typing/scroll/⌘V still work.
- **FR6** Do not send PTY mouse/key bytes for the secondary-click that opens the menu (unless mouse reporting later — out of scope).
- **FR7** Control-click (ctrl+left) may open the same menu on macOS trackpads without a right button — acceptable if AppKit maps it; must not inject Ctrl into PTY for that click.

## Performance / reliability

- **PR1** Menu open/dismiss must not ANR or deadlock (no `runModal` nested under Ghostty/term tick for the menu itself — use standard `NSMenu` pop-up).
- **PR2** No panic/abort on empty clipboard, no selection, or deny prefs.
- **PR3** No regression: ⌘V, ⌘C with selection, wheel scroll, drag-select, last-tab recreate, always-forward typing.

## Reliability / anti-regressions

- No WKWebView UI; TermView remains sole product engine.
- No NSAlert on terminal paste hot path (`ask` must not resurrect modal paste prompts on this path).
- Do not break preview right-click menu.
- Pack / MCP / Capture `:8787` untouched.

## Technical constraints

- Touch: primarily `apps/paiku-native/src/term_view.rs` (maybe thin glue in `ui/terminal.rs` if target/action needs AppDelegate).
- Pack format / MCP: **none**.
- Platforms: macOS native first.
- Prefer `NSMenu.popUpContextMenu` / view `menuForEvent:` patterns consistent with preview’s `install_preview_context_menu`.

## Acceptance criteria (for paiku-qa)

- [ ] AC1 Secondary-click on TermView shows menu with **Paste**.
- [ ] AC2 Paste with non-empty clipboard + prefs allow → text appears in shell (same as ⌘V).
- [ ] AC3 With a drag selection, menu shows enabled **Copy**; Copy puts selection on clipboard; ⌘V elsewhere can paste it.
- [ ] AC4 Prefs deny → Paste does not inject into PTY.
- [ ] AC5 After Paste/Copy, user can type immediately in the same tab; scroll still works.
- [ ] AC6 ⌘V / ⌘C paths unchanged in behavior; `cargo test` TermView / host tests still pass.
- [ ] AC7 Preview right-click menu still works (Add to Terminal / Copy location).

## Test plan sketch (for paiku-qa)

- Manual: open Terminal → type → select → right-click Copy → clear line → right-click Paste; toggle Prefs clipboard deny and retry Paste; verify preview menu.
- Automated: unit/helpers if menu enablement extracted; existing `cargo test` for TermView selection/paste helpers.

## Out of scope follow-ups

- Select All / Clear Scrollback / Split pane items.
- Developer ID signing (separate; helps TCC sticky grants).
- Collapsing Check for Updates multi-alert UX.

## Decisions log

- **2026-12-09:** User asked for right-click paste in terminal. Owner includes **Copy** on the same menu for parity with prior ergonomics design and ⌘C (minimal extra scope).

## Handoff

- Next: **paiku-qa** verifies AC1–AC7 + Terminal smoke.
- Parity: **paiku-pm** gate required (Terminal inventory / paste surface) — PM drives to usable PASS.

### paiku-dev implementation note
- Requirements: this doc
- Changed: `apps/paiku-native/src/term_view.rs` — `rightMouseDown:` / control-click → Copy+Paste menu; Paste → `paste()`; Copy → `copy_selection()`
- Tests run: `cargo test --manifest-path apps/paiku-native/Cargo.toml` → 35 passed
- Known gaps: none for AC1–AC7 vs menu path
- Ready for: paiku-qa
