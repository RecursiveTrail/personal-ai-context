# Chrome tabs, splitters, open-folder refresh, Add ref, Restore — Requirements

**Date:** 2026-12-07  
**Owner:** paiku-owner  
**Status:** Shipped in **0.4.6** (QA PASS + paiku-pm parity PASS)  
**Related:** Post-0.4.5 install feedback; `paiku-pm` inventory (nav, Terminal tree/preview/splitters, menus); `docs/agent-kb/paiku-terminal.md`; prior explorer-first slice

## Problem

After 0.4.5, daily Terminal UX still feels unfinished: header tabs sit far from the folder name with a dead gap, and the active route is hard to see (nav rebuild ignores route highlight). Opening a Terminal folder often looks like a no-op until the user clicks **Terminal**. Drag-resize of tree / preview / terminal is expected (and partially present) but Skills/Shelves explorers and discoverability still lag. **Add ref** on the tab strip is opaque. **Restore Previous Session** stays enabled even when there is nothing useful to restore. Separately, the file preview is a plain text dump — users want editor-like affordances (line numbers, theme-aware formatting/syntax) without turning Paiku into VS Code this slice.

## Goals

- Tight, browser-style route tabs next to the folder name with an obvious selected state.
- Reliable drag-resize for Terminal tree | preview | Ghostty; same explorer|preview drag on Skills/Shelves.
- Opening a Terminal folder updates header + Terminal explorer immediately and lands the user on Terminal.
- Remove or replace the useless-feeling tab-bar **Add ref**; keep useful path insertion via preview actions.
- Disable **Restore Previous Session** when no restorable session exists.
- Scope a **follow-up** editor-preview slice (line numbers / light syntax / theme) — not blocking this chrome slice.

## Non-goals

- Full VS Code / LSP / IntelliSense / minimap / multi-cursor in preview.
- Replacing Ghostty with a code editor for the terminal grid.
- True “syntax highlight agent transcripts in Ghostty” beyond existing terminal theme / ANSI (Ghostty owns the grid).
- WKWebView / React chrome.
- Pack format changes.
- Redesigning Shelves/Skills back to CRUD.

## Users & flows

1. Glance at header: folder basename, then tabs flush beside it; active tab reads as selected (browser-style).
2. On Terminal: drag the tree|preview and preview|terminal handles to resize; Collapse still works; widths persist for the session (prefer prefs if cheap).
3. On Skills/Shelves: drag explorer|preview splitter similarly.
4. **File → Open Terminal Folder…** (any route) → header folder name updates, app switches to **Terminal**, tree rooted at that folder is visible without an extra Terminal click.
5. Select a file in the tree → use preview **Add to Terminal** / **Copy location** for path refs; no mysterious tab-bar **Add ref**.
6. **File → Restore Previous Session** is enabled only when a restorable prior session exists; otherwise disabled (greyed).

## UX / parity

- Labels remain **Terminal | Shelves | Skills | MCP**; cream chrome; folder name still **first**.
- Selected tab: browser-style (filled/underlined or contrasting surface + stronger weight) — must be obvious on cream themes. Inactive tabs quieter.
- Gap: tabs start immediately after folder label + small padding (≈8–12pt), not a fixed `x = 180` dead zone. Folder label width hugs text (with a max clamp).
- Match prior Paiku? **Partial** — tighter tabs + selected highlight are user-requested polish; Add ref removal from tab strip is user-requested (preview actions remain).
- Splitters: visible hit target (~6px), cursor affordance, no ANR / half-pane Ghostty.

## Functional requirements

### FR1 — Header tab layout + selected state

- Layout: `[folder basename][pad][Terminal][Shelves][Skills][MCP]` with no large empty gap between folder and first tab.
- Folder label width ≈ text width (min/max clamp, e.g. ~48–220pt), not a fixed 160pt that forces tabs right.
- `rebuild_nav_highlight` (or equivalent) **must** apply a distinct selected style for the active `Route` (today `let _ = route` is unacceptable).
- Soft text / cream-compatible; not loud pill clusters.

### FR2 — Drag resize panes

- Terminal: keep/fix draggable splitters tree ↔ preview ↔ terminal; Collapse/Expand still works; dragging must update fractions and relayout Ghostty without deadlock/ANR.
- Skills/Shelves (`PackBrowseController`): add explorer ↔ preview drag splitter (same interaction language as Terminal).
- Persist split fractions in `~/.paiku/` terminal prefs when straightforward; else session-stable is OK (document choice).

### FR3 — Open Terminal Folder reflects immediately

- After successful folder pick: update `workspace_cwd`, refresh Terminal tree, **rebuild nav folder label**, and **`show_route(Terminal)`** so the user sees the new folder without clicking Terminal.
- If already on Terminal, still refresh header + tree in place.
- Do not ANR on sheet completion (existing `beginSheetModalForWindow` path).

### FR4 — Add ref

- **Remove** the Terminal tab-strip **Add ref** button.
- Keep preview (and/or tree context) **Add to Terminal** / **Copy location** (`path:lines`) as the path-ref mechanism.
- Optional status/tooltip education only if a flow becomes unclear — no replacement mystery button on the tab bar.

### FR5 — Restore Previous Session enablement

- Menu item **Restore Previous Session** enabled only when a restorable session snapshot exists (e.g. non-empty prior tabs/cwd/agent hooks in `~/.paiku/session.json` / documented restore source).
- When disabled: standard AppKit disabled appearance; action must no-op if somehow invoked.
- Re-evaluate enablement on launch, after save/quit paths, and when session file changes if cheap; otherwise refresh on menu open / route show.

## Performance requirements

- PR1: Nav rebuild / tab highlight must not beachball; avoid full window relayout storms.
- PR2: Splitter drag stays on main-thread event path but must not deadlock Ghostty tick / mutex re-entry.
- PR3: Open-folder completion must not block the sheet callback with slow FS beyond existing patterns.

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; no half-pane Ghostty.
- No `.expect` on recoverable paths.
- No non-reentrant lock held across re-lock (`focused_tab_id` / inject rules unchanged).
- Capture `:8787` preferred; graceful fallback if busy.
- Outline void actions: direct `msg_send!` only (no `performSelector:withObject:`).
- Do not break multi-tab Terminal, Collapse/Expand, preview Add/Copy, auto-link, or Capture sync.

## Technical constraints

- Touch: `apps/paiku-native` (`app.rs` nav, `terminal.rs`, `browse.rs`, `splitter.rs`, `menus.rs` / menu validation).
- Pack format / MCP: **none**.
- Platforms: macOS native first.

## Acceptance criteria (for paiku-qa)

- [x] AC1 Folder name and first tab are adjacent (small pad only); no large dead gap.
- [x] AC2 Active route tab is visually distinct; switching Terminal/Shelves/Skills/MCP updates highlight.
- [x] AC3 Terminal: drag tree and preview splitters changes widths; Ghostty remains usable (no ANR / half-pane).
- [x] AC4 Skills and Shelves: drag explorer|preview splitter changes widths.
- [x] AC5 From Shelves or Skills, **Open Terminal Folder…** updates header name, switches to Terminal, shows tree for that folder without an extra Terminal click.
- [x] AC6 Tab strip has **no** **Add ref** button; preview Add to Terminal / Copy location still work when a file is selected.
- [x] AC7 **Restore Previous Session** disabled with no restorable session; enabled when one exists; restore still works when enabled.
- [x] AC8 Launch smoke ALIVE; `:8787` health or fallback; no `lock_slow`.

## Test plan sketch (for paiku-qa)

- Manual: screenshot header before/after on each route; drag splitters on Terminal + Skills; open folder while on Skills.
- Manual: confirm Add ref gone; preview path actions work.
- Manual: delete/rename session fixture or fresh prefs → Restore disabled; after quit with tabs → enabled.
- Automated: host tests unchanged unless prefs helpers added; `cargo check` / launch smoke.

## Out of scope follow-ups (owned next)

### Editor / preview richness (P1 — separate requirements)

User ask #4: VS Code-like preview — line numbers, formatting, syntax highlight per theme; ideally something analogous in Terminal.

Owner decision for product sequencing:

- **This slice:** do **not** implement full editor syntax.
- **Next P1 brief (after this ships):** read-only preview gains **line numbers** + theme-aware editor chrome; optional **lightweight** syntax for Markdown/code (e.g. syntect or similar) mapped to workbench/editor theme tokens.
- **Terminal:** improve Ghostty **theme token** application only; do **not** promise VS Code syntax highlighting inside the PTY/agent stream in V1.

### Explicitly deferred

- Multi-arch release CI.
- Rich MD WYSIWYG editing.

## Handoff

- Next: **paiku-dev** implements against this doc  
- Then: **paiku-qa** verifies AC1–AC8 + launch smoke  
- Parity: **paiku-pm** parity gate required before done — PM must drive until usable PASS (nav, Terminal splitters/preview, menus). No idle handoff.

### Owner product calls (no further user ask required for this slice)

| # | Feedback | Decision |
|---|----------|----------|
| 1 | Tab gap + selected state | In scope — FR1 |
| 2 | Drag resize explorer/editor/terminal | In scope — FR2 (fix Terminal + add Skills/Shelves) |
| 3 | Open folder not reflected | In scope — FR3 (`show_route(Terminal)` + nav/tree refresh) |
| 4 | Editor syntax / line numbers | **P1 follow-up**, not this slice |
| 5 | Add ref useless | Remove tab-bar button; keep preview path actions — FR4 |
| 6 | Restore always enabled | Enable only when restorable — FR5 |

### paiku-dev implementation note

- Requirements: `docs/superpowers/specs/2026-12-07-paiku-native-chrome-tabs-splitters-ux-requirements.md`
- Changed:
  - `apps/paiku-native/src/app.rs` — hug folder label + flush tabs; `rebuild_nav_highlight` uses `Route` selected style; Open Terminal Folder → `show_route(Terminal)`; browse/terminal split drag + ended persist; Restore validate/enable; removed `termAddRef`
  - `apps/paiku-native/src/ui/terminal.rs` — removed tab-bar Add ref; load/persist split fracs; restore from `previous-session.json`
  - `apps/paiku-native/src/ui/browse.rs` / `skills.rs` / `shelves.rs` — explorer|preview `PaneSplitter` + prefs persist
  - `apps/paiku-native/src/ui/splitter.rs` — cursor affordance + `paneSplitDragEndedKind:` + `SPLIT_BROWSE`
  - `apps/paiku-native/src/ui/menus.rs` — target wiring + Restore enable helper
  - `apps/paiku-host/src/terminal_prefs.rs` — `terminalTreeFrac` / `terminalPreviewFrac` / `browseExplorerFrac` (persisted in `~/.paiku/paiku-terminal.json`)
  - `apps/paiku-host/src/session.rs` — `has_restorable_previous_session` / `session_is_restorable`
  - Agent docs: `AGENTS.md`, `docs/agent-kb/paiku-terminal.md`, `apps/paiku-native/README.md`
- Tests run:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib -- terminal_prefs` → 8 passed
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib -- session::` → 3 passed
  - Full host lib: 70 passed; 1 pre-existing unrelated fail (`pack::note::tests::round_trips_all_fixture_notes` / `.cursor/skills/new-skill.md` missing shelf)
  - `cargo build --release` paiku-native OK
  - Smoke: `/tmp/PaikuDev.app` codesigned; launch ALIVE; `:8787` health `{"ok":true}`; binary has no `Add ref` string
- Evidence: `/tmp/paiku-dev-evidence/ac1-ac6-header-no-addref.png` (PaikuDev; Terminal selected highlight; tab strip `+`/title/`×` only; TCC dialog may overlay)
- Persistence choice: **prefs** (`paiku-terminal.json` split fractions), not session-only
- Known gaps vs acceptance: manual drag/open-folder/Restore enablement still need interactive QA (AC3–AC5, AC7); no version bump / ship
- Ready for: paiku-qa

### paiku-qa report (prior — FAIL AC7 apply)
- Build under test: `/tmp/PaikuDev.app` (CFBundleShortVersionString `0.4.5`, binary mtime 2026-12-07 23:52)
- Acceptance criteria: **7 passed / 8 total** (AC7 FAIL on restore apply — enable OK, invoke no-op)
- Verdict: **FAIL** → returned to paiku-dev

### paiku-dev implementation note (AC7 restore apply)

- Requirements: `docs/superpowers/specs/2026-12-07-paiku-native-chrome-tabs-splitters-ux-requirements.md`
- Root cause: Restore menu invoke was a silent no-op. `previous-session.json` stayed untouched after AXPress/⌘⇧O (so `show_route`/`save_session` never completed). Likely failure modes addressed: (1) `terminal.borrow_mut()` during restore could abort before nav/session persist; (2) restore only mutated tab state inside the terminal borrow and did not sync prefs / guarantee UI rebuild; (3) menu action/target re-asserted on validate so invoke cannot hit a stale target.
- Fix:
  - Apply snapshot via `AppState::apply_restored_session` first (workspace/tabs/prefs/`tree_open`) with no terminal RefCell required
  - Refresh Terminal with `try_borrow_mut` + `rebuild_after_session_restore` (tabs/tree/activate/relayout)
  - Then `show_route(Terminal)` so nav folder label updates and session save swaps previous↔current correctly
  - `validateMenuItem:` re-sets Restore action/target; explicit ⌘⇧O modifier mask
  - Removed accidental `fixtures/personal-os/.cursor/` symlink junk (breaks pack note tests) — not staged/committed
- Changed:
  - `apps/paiku-native/src/app.rs` — restore handler + validate re-wire + breadcrumb
  - `apps/paiku-native/src/state.rs` — `apply_restored_session`
  - `apps/paiku-native/src/ui/terminal.rs` — `rebuild_after_session_restore`
  - `apps/paiku-native/src/ui/menus.rs` — ⌘⇧O modifier mask
- Tests run:
  - `cargo build --release --manifest-path apps/paiku-native/Cargo.toml` OK
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib -- session::` → 3 passed
  - `/tmp/PaikuDev.app` rebuilt + `codesign --force --deep --sign -`; launch health `{"ok":true}`
- Evidence (prove restore changes workspace):
  - `/tmp/paiku-dev-evidence/restore-fired.txt` → `done ui_ok=true workspace=/Volumes/T7/.../personal-ai-context`
  - `/tmp/paiku-dev-evidence/ac7-restore-ax.txt` / `ac7-restore-proof.txt` — header `personal-ai-context`, tab `● Restored Tab`
  - `/tmp/paiku-dev-evidence/ac7-restore-after.png` — folder + Restored Tab + tree for repo
- Known gaps vs acceptance: AC1–AC6/AC8 already passed prior QA; only AC7 re-verify needed. Breadcrumb file write left for QA proof.
- Ready for: paiku-qa

### paiku-qa report (re-verify AC7 — PASS)
- Build under test: `/tmp/PaikuDev.app` (CFBundleShortVersionString `0.4.5`, adhoc codesign; binary mtime **2026-12-08 00:09**; PID 57619 via `open`)
- Requirements: `docs/superpowers/specs/2026-12-07-paiku-native-chrome-tabs-splitters-ux-requirements.md`
- Acceptance criteria: **8 passed / 8 total** (AC1–AC6/AC8 stand from prior PASS; AC7 re-verified; AC5/AC8 spot-checked this run)
- Launch smoke: **PASS** — ALIVE; `curl http://127.0.0.1:8787/health` → `{"ok":true,"notes":1}`; `lock_slow_hits=0` (`/tmp/paiku-qa-evidence/ac8-spot.txt`)
- Automated: `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib -- session::` → **3 passed**; host `has_restorable_previous_session()` returns true for live previous fixture
- Manual checks (this run):
  - AC7 disable: empty `{}` previous → Restore **enabled=false**; missing previous → **enabled=false** (`ac7-disable-empty.txt`, `ac7-disable-missing.txt`)
  - AC7 enable: restorable previous → **enabled=true** (pre-invoke + after route refresh) (`ac7-reverify.txt`, `ac7-enable-after-refresh.txt`)
  - AC7 apply: AXPress **Restore Previous Session** while on `/tmp/paiku-qa-openfolder` / `Terminal 1` with previous → `personal-ai-context` / `Restored Tab` → header+tab update; `restore-fired.txt` `done ui_ok=true workspace=.../personal-ai-context`; `session.json` swapped (`ac7-reverify.txt`)
  - AC5 spot: from Shelves → Open Terminal Folder → `/tmp/paiku-qa-openfolder` → header+tree (`hello.txt`) without extra Terminal click (`ac5-spot.txt`)
- Regressions found: **none**
- paiku-pm parity needed?: **yes** — gate: **pending** (QA unblocked; PM must finish parity gate)
- Verdict: **PASS**
- Next: **hand to paiku-pm to finish gate** (do not ship from QA)

#### Per-AC results (current)

| AC | Result | Evidence |
|----|--------|----------|
| AC1 Folder↔tab gap | **PASS** | Prior QA (`ac1-geometry.txt` gap_pt=10) — stands |
| AC2 Selected route highlight | **PASS** | Prior QA screenshots — stands |
| AC3 Terminal splitter drag | **PASS** | Prior QA — stands |
| AC4 Skills/Shelves splitter | **PASS** | Prior QA (Skills proven) — stands |
| AC5 Open folder → Terminal | **PASS** | Prior + spot re-verify `/tmp/paiku-qa-evidence/ac5-spot.txt` (Shelves→openfolder header+tree) |
| AC6 No Add ref; preview Add/Copy | **PASS** | Prior QA — stands |
| AC7 Restore enablement + restore | **PASS** | Disable empty/missing; enable when restorable; **AXPress apply** changes workspace/tabs (`/tmp/paiku-qa-evidence/ac7-reverify.txt`, `/tmp/paiku-dev-evidence/restore-fired.txt`, session swap). Dev seed PNG `/tmp/paiku-dev-evidence/ac7-restore-after.png` consistent |
| AC8 Launch / :8787 | **PASS** | Spot `/tmp/paiku-qa-evidence/ac8-spot.txt` — ALIVE, health ok, no `lock_slow` |

#### Ready for paiku-pm?
**Yes** — overall PASS; parity gate still required before product done / ship.

### paiku-pm parity gate
- Slice: Chrome tabs / splitters / open-folder / Add ref / Restore
- Features touched: nav (flush tabs + selected highlight); Terminal splitters/preview; menus (Open Terminal Folder → Terminal; Restore enable+apply); Skills/Shelves explorer|preview splitters; no tab-strip Add ref
- Checklist items verified: App shell/nav (labels/order, cream chrome, menus); Terminal (tabs, Ghostty fill, Open/tree/preview/splitters, preview Add/Copy, themes prefs path, session restore menu); Agent restore (manual Restore from `previous-session.json`); Skills/Shelves (browse splitters)
- Usability smoke (touched surfaces): [x] pass — AC1–AC8 evidence under `/tmp/paiku-qa-evidence/` + `/tmp/paiku-dev-evidence/` (gap≈10pt; route highlight; splitter width deltas + persisted fracs; Shelves→Open folder→Terminal; no Add ref; Restore disable/enable/apply; ALIVE + `:8787`)
- UX checks: [x] single chrome  [x] no half-pane  [x] cream parity  [x] labels match
- Agent docs updated same turn (`AGENTS.md` / `docs/agent-kb/`): [x] yes
- Anti-regressions clear: [x] yes
- Gaps / follow-ups: Editor/preview line numbers + light syntax (**P1**, owner-approved out of scope); version bump / ship **0.4.6** owned by paiku-owner (not PM)
- Completion: drove to PASS without idle handoff? [x] yes
- Verdict: **PASS**
- Ready to ship 0.4.6: **yes** (owner ships; PM does not ship)
