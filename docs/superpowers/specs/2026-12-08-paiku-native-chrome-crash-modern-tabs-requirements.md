# Explorer crash fix + modern tabs chrome — Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.11**  
**Related:** Post-0.4.10 install feedback; `paiku-terminal.md` outline/splitter invariants; prior chrome polish

## Problem

After 0.4.10, Terminal UI feels broken: **file explorer clicks/expand crash** the app (tree unusable), **dragging the explorer splitter crashes**, and both the **main route tabs** (Terminal | Shelves | Skills | MCP) and **Terminal session tabs** look rough / non-modern. Users cannot browse files or resize panes safely.

## Goals

- Stop all crashes from outline expand/select and splitter drag (P0).
- Make explorer expand + select files reliably again.
- Modernize **header route tabs** into rounded/pill (circular-feel) selected/unselected states.
- Clean up **Terminal session tab** strip (titles / + / ×) to match that modern chrome language.
- Ship as **0.4.11** after QA + PM PASS.

## Non-goals

- Full redesign of cream palette or Ghostty grid.
- WKWebView / React chrome.
- New iconography pack beyond SF Symbols already in use.
- Pack format / MCP changes.
- ⌘⇧P palette.

## Users & flows

1. Open workspace → click disclosure triangle → folder expands without crash.
2. Click a file → preview opens (or focuses tab); no crash.
3. Drag explorer|preview or preview|terminal splitter → widths change; app stays alive; Ghostty/TermView does not half-pane.
4. Click Shelves / Skills / Terminal / MCP → selected tab reads as a modern rounded/pill control.
5. Terminal tab strip: switch / + / × look consistent and readable.

## UX / parity

- Cream chrome retained; **user-requested** modern rounded/pill header tabs (novelty approved by this feedback).
- Selected route: filled rounded capsule / circular-ish ends, clear contrast; inactive quieter.
- Terminal session tabs: softer pills or segmented look — not raw grey rectangles; active tab obvious.
- Match prior Paiku labels/order: **Terminal | Shelves | Skills | MCP**.

## Functional requirements

### FR1 — Explorer expand/select must not crash (P0)

- `NSOutlineView` disclosure expand/collapse and row select must not panic (no `RefCell` double-borrow, no void `msg_send!` type mismatch, no `performSelector` on void actions).
- Expand loads children within the ~400 cap; select opens/focuses preview as today.
- Same reliability on Skills/Shelves browse outlines.

### FR2 — Splitter drag must not crash (P0)

- `termSplitDragKind:delta:` / browse splitter paths must use `try_borrow_mut` / layouting guards; never hold non-reentrant locks across Ghostty layout.
- Drag updates fractions + relayout; mouseUp persists prefs; app stays ALIVE.

### FR3 — Modern header route tabs

- Rebuild nav tab buttons as **rounded pill / capsule** controls (circular ends), not plain flat text-only rectangles.
- Selected vs unselected visually distinct on cream themes.
- Keep folder-name-first flush layout (no large dead gap).

### FR4 — Terminal session tab strip polish

- Tab titles / + / × restyled for readability and modern soft pills; active tab highlighted.
- Do not reintroduce Add ref on the strip.

## Performance requirements

- PR1: Expand/select/drag must not ANR or beachball Ghostty tick.
- PR2: No layout thrash storms during drag (coalesce as needed).

## Reliability / anti-regressions

- No WKWebView; no dual chrome; no half-pane.
- No `.expect` on recoverable paths.
- Outline void actions: direct `msg_send!` only.
- Capture `:8787` preferred; graceful fallback.
- Log panics to `~/.paiku/paiku-crash.log` with actionable location.

## Technical constraints

- Touch: `apps/paiku-native` (`file_tree.rs`, `splitter.rs`, `terminal.rs`, `browse.rs`, `app.rs` nav, widgets/tokens).
- Pack format / MCP: **none**.
- Platforms: macOS native first.
- Build on T7 `CARGO_TARGET_DIR` if system disk tight; strip `._*` before codesign.

## Acceptance criteria (for paiku-qa)

- [x] AC1 Expand a folder in Terminal explorer — no crash; children appear.
- [x] AC2 Click a file — preview opens/focuses; no crash.
- [x] AC3 Drag explorer splitter and preview splitter — no crash; widths change.
- [x] AC4 Header tabs are rounded/pill modern; selected state obvious; switching routes works.
- [x] AC5 Terminal session tabs look polished (active clear); + / × work.
- [x] AC6 Launch smoke ALIVE; `:8787` health; no new panic lines for expand/select/drag.

## Test plan sketch (for paiku-qa)

- Manual: open repo folder → expand → select → drag splitters → switch header tabs → add/close terminal tabs.
- Capture screenshots of header + terminal tab strip.
- Check `~/.paiku/paiku-crash.log` before/after for new panics.
- Automated: any unit tests for layout guards if added; launch smoke.

## Out of scope follow-ups

- Full SF Symbol tab icons.
- Custom animation library.
- Ghostty Metal zombie reboot dependency.

## Handoff

- **paiku-dev** / **paiku-qa** AC1–AC6: PASS  
- **paiku-pm** parity gate: **PASS** (agent docs updated same turn)  
- Owner ships **0.4.11** (version bump / bundle / release — not this PM turn)

### Owner decisions (locked)

| Topic | Decision |
|-------|----------|
| Priority | Crashes first, then modern pills |
| Header tab look | Rounded/pill / circular-ends — user-requested |
| Needs user ask | **No** |
| Ship | **0.4.11** |

### paiku-dev implementation note
- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-chrome-crash-modern-tabs-requirements.md`
- **Root causes**
  1. **FR1 expand crash:** `NSOutlineView` used `NSTableViewStyle::SourceList` with **cell-based** data source (`objectValueForTableColumn:`). SourceList is view-based-only on modern macOS → expand/disclosure abort. Fixed → `Inset`.
  2. **FR1 select/reveal re-entry:** `selectionDidChange:` synchronously `msg_send!`’d into Terminal open/reveal which called `expandItem`/`selectRowIndexes` mid-callback (RefCell / AppKit re-entry). Fixed → defer select actions on `DispatchQueue::main()`, plus `try_borrow*` in tree source.
  3. **FR2 splitter:** drag/ended paths could panic via nested layout / hard `borrow`; lack of coalesce. Fixed → `try_borrow*`, `layouting` guard, `catch_unwind` + crash log, 1pt coalesce.
  4. **FR3/FR4 chrome:** flat inline buttons; now capsule pills (`cornerRadius = h/2`) for route + session tabs.
- **Changed:** `apps/paiku-native/src/ui/file_tree.rs`, `splitter.rs`, `widgets.rs`, `terminal.rs`, `app.rs`
- **Tests run:** `cargo check` / `cargo build --release` (ok); smoke `/tmp/PaikuDev.app` (`PAIKU_GHOSTTY=0`) PID ALIVE; `:8787` `{"ok":true}`; AX expand `docs`/`src` (2→4 rows) + select `src/main.rs` preview; splitter drag updated `terminalTreeFrac`≈0.34; route switch + `+` tab; **no new** `~/.paiku/paiku-crash.log` panic lines (still 14, all pre-fix).
- **Evidence:** `/tmp/paiku-dev-evidence/chrome-crash-tabs/` (`07-expanded.png` pills + expanded tree + preview; `04-header-and-tabs.png`; `10-two-term-tabs.png`)
- **Version:** left at **0.4.10** (no bump / no ship per brief)
- **Known gaps vs acceptance:** TCC “Documents” sheet may overlay TermView during first smoke (dismiss Don’t Allow); Ghostty path not re-proven here (Metal zombies) — TermView fallback used for crash-freedom.
- **Proposed agent-doc updates (not applied):** note Inset-not-SourceList for cell-based outline + deferred outline select in `docs/agent-kb/paiku-terminal.md` / design-tokens chrome rules after QA PASS.
- **Ready for:** paiku-qa

### paiku-qa report
- Build under test: `/tmp/PaikuDev.app` — CFBundleShortVersionString **0.4.10**; workspace HEAD `3beadfb` (runtime binary from paiku-dev handoff)
- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-chrome-crash-modern-tabs-requirements.md`
- Acceptance criteria: **6 passed / 6 total**
- Launch smoke: **PASS** — PID ALIVE after ~3s; `sample` no `lock_slow`; `curl http://127.0.0.1:8787/health` → `{"ok":true,"notes":1}`; TermView path (`PAIKU_GHOSTTY=0` / fallback status shown)
- Automated:
  - AX Swift helpers: disclosure toggle row counts change without exit; `AXSelectedRows` select `readme.md` → preview tab `● readme.md` + text content; route buttons Shelves/Skills/MCP/Terminal press OK; `+` creates new session tab (`● Terminal 4`)
  - Splitter CGEvent (AX-trusted): `terminalTreeFrac` **0.341 → 0.416**; `terminalPreviewFrac` **0.5 → 0.614**; scroll widths updated; process stayed ALIVE
  - Crash log: **14 lines unchanged** (mtime still `2026-12-08 01:27`; no new panic/expand/select/drag lines)
- Manual / seed evidence (`/tmp/paiku-dev-evidence/chrome-crash-tabs/`):
  - AC1: expand children visible (`07-expanded.png`, expand-result `before=2 mid=3 after=4`; QA re-check toggle 5↔6)
  - AC2: file select opens preview (`main.rs` / `readme.md` tabs)
  - AC3: explorer + preview splitter width deltas (prefs + live frames)
  - AC4: header capsules Terminal|Shelves|Skills|MCP (`11-header-crop` / `04-header-and-tabs` / `09-skills-selected`; AX sizes ~80×30)
  - AC5: session strip + / titles / × polished (`10-two-term-tabs.png`; QA multi-tab Dev1…Terminal 4)
  - AC6: smoke + health + no new crash lines
- Regressions found: **none** for FR1–FR4 scope. Notes (non-blocking): Ghostty Metal path not re-proven this run (TermView fallback); TCC Documents sheet may appear on first open of `/tmp/PaikuDev.app` (dismissible; did not crash).
- paiku-pm parity needed?: **yes** — gate: **pending** (do not ship; version still 0.4.10)
- Verdict: **PASS**
- Next: **hand to paiku-pm to finish gate** (usable PASS → bump/ship **0.4.11**). Do **not** ship from this QA turn.
