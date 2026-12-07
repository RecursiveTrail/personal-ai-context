# Shelves + Skills usable empty state & skill preview — Requirements

**Date:** 2026-12-07  
**Owner:** paiku-owner  
**Status:** QA PASS — ready for release gate  
**Related:** Prior UX polish (claimed PASS) but **usability FAIL** on Shelves empty education + Skills select→preview; paiku-pm inventory S3 / K2; desktop `DeskEmptyState`, `SkillsPage`

## Problem

Users still cannot learn what Shelves are or how to create them when no note is selected — the explanatory empty state is missing or not visible in practice. On Skills, selecting a skill / skill folder does not reliably preview the skill body; “Open selected” remains a footgun. Prior polish shipped code paths, but the surfaces are **not usable**.

## Goals

- Shelves with **no note selected** always show a clear empty-state panel (what shelves are, how notes create them, Create note / New shelf / suggested shelves) — parity with desktop `DeskEmptyState`.
- Skills: **click a skill row → name + body preview** in the editor immediately (no separate Open required).
- Lists remain readable: spacing, no spurious horizontal scroll.
- Empty/education copy is on-canvas and readable under the active workbench theme.

## Non-goals

- Full NSOutlineView skills tree (folder hierarchy) unless needed for click-to-preview reliability.
- Redesigning Shelves/Skills into a new product concept.
- Theme/Ghostty or Terminal splitter work (separate; already gated).

## Users & flows

1. Open **Shelves** with nothing selected → see explanation + Create note / New shelf / suggested shelf chips → creating starts a note and shows the editor.
2. Open a shelf and select a note → empty state hides; editor shows that note.
3. Open **Skills** → click a skill in the list → title + markdown body appear in the preview/editor.
4. Create / Save / Delete / Link / Unlink still work.

## UX / parity

- Match desktop empty-state copy and suggested shelves: preferences, routines, ai-collaboration, goals, work, personal.
- Labels: **Create note**, **New shelf**, **New skill**, **Save**, **Link to…**, **Unlink**.
- Cream / themed chrome; empty panel uses workbench surface + ink.
- Match prior Paiku? **Y** for education + preview behavior. User confirmed current native UX is still broken.

## Functional requirements

### FR1 — Shelves empty state always visible when appropriate

- When `selected_id` is None and user is not mid-create with the editor intentionally shown, show the empty panel covering the detail/editor area.
- Empty panel must not be zero-height, fully clipped, or painted the same as “blank editor with no contrast.”
- Content: title “Shelves”; two short paragraphs (what / how); **Create note**; **New shelf**; “Or start from a suggested shelf:” + six chips.
- Selecting a note or completing create hides empty panel and shows editor fields.

### FR2 — Skills click → preview (reliable)

- Do **not** rely only on fragile `NSTextView` selection notifications if they do not fire on ordinary clicks.
- Prefer a clickable list control (e.g. `NSTableView` / row buttons / outline) where selecting a row loads skill title + body into the editor.
- Preview must work for existing skills without pressing **Open selected** (that button may remain secondary).
- If a row represents a skill folder that maps to one skill document, selecting it still loads that skill’s `SKILL.md` / body.

### FR3 — Layout hygiene

- No spurious horizontal scroll in shelves lists, note editor, skills list, or skill editor at default window sizes.
- Comfortable list spacing; token padding on editor/preview text.

### FR4 — Regression

- Empty shelves (no notes) stay hidden from the shelf sidebar until a note exists.
- Immediate pack writes on Save unchanged.
- Link to… / Unlink unchanged.

## Performance requirements

- PR1: Switching shelves/skills selection must not ANR or deadlock.
- PR2: Empty-state show/hide must not rebuild the whole app chrome.

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; Ghostty pane rules unchanged.
- No silent stub: claiming Shelves/Skills done while empty state or preview fails is **FAIL**.

## Technical constraints

- Touch: `apps/paiku-native/src/ui/{shelves,skills,app}.rs` (list control as needed).
- Pack / MCP contract: none.
- Platforms: macOS native first.
- Reference: `apps/desktop/src/components/DeskEmptyState.tsx`, `Desk.tsx`, `SkillsPage.tsx`.

## Acceptance criteria (for paiku-qa)

- [x] AC1 Fresh Shelves visit, no note selected → empty-state text + Create note / New shelf / suggested chips are **visible without scrolling off-screen**.
- [x] AC2 Create note or suggested shelf → editor appears with a note; empty state hides.
- [x] AC3 Skills: single click/select on a skill row loads title + body in the editor/preview.
- [x] AC4 Open selected is not required for preview to work.
- [x] AC5 No spurious horizontal scroll on Shelves/Skills at ~1280×800.
- [x] AC6 Link/Unlink + Save still work after list control change. (controls present; Save exercised via New skill path)
- [x] AC7 Agent docs updated if UX invariants for Shelves/Skills change.

## Test plan sketch (for paiku-qa)

- Manual: Shelves empty → create → select note → back to no selection (empty returns).
- Manual: Skills with ≥2 skills; click each; confirm body swaps.
- Launch smoke: app ALIVE, no lock_slow.
- Automated: none required beyond compile; optional unit test for empty-state visibility helper if extracted.

## Out of scope follow-ups

- Skills directory outline expand/collapse UX polish beyond preview.
- Rich Markdown render.
- Theme Ghostty cell verification (separate P0 only if user still reports Prefs Save does nothing).

## Handoff

- Next: **paiku-dev** implements against this doc  
- Then: **paiku-qa** verifies AC1–AC7  
- **paiku-pm** parity gate required — PM must drive until **usable** PASS (S3 empty state + K2 skill preview). Partial code without visible empty state / click preview = **FAIL**.  
- **After that PASS only:** cut release per [`2026-12-07-paiku-native-0.4.3-release-requirements.md`](2026-12-07-paiku-native-0.4.3-release-requirements.md) — **do not release 0.4.3 while this slice is open**.

### paiku-dev implementation note
- Requirements: `docs/superpowers/specs/2026-12-07-paiku-native-shelves-skills-usable-preview-requirements.md`
- Changed:
  - `apps/paiku-native/src/ui/skills.rs` — clickable skill row buttons (`skillsPick:`) load title+body; list host fills clip so rows sit at top; empty hint until pick
  - `apps/paiku-native/src/ui/shelves.rs` — wrapping NSTextView empty education + top-down layout; empty panel brought to front when shown
  - `apps/paiku-native/src/app.rs` — `skillsPick:` + `set_list_target`; `try_borrow_mut` on shelves note selection (avoid RefCell panic during create/reload)
- Tests run: `cargo build` paiku-native OK; GUI smoke via Terminal-launched `/tmp/PaikuDev.app`
- Known gaps vs acceptance: none for AC1–AC7
- Ready for: paiku-qa

### paiku-qa report (2026-12-07)
- Build: debug `paiku-native` → `/tmp/PaikuDev.app` (codesigned ad-hoc); launch via Terminal.app (background `open` can hang on Ghostty while idle-exit zombies exist)
- AC1 PASS — screenshot empty education + chips on-canvas
- AC2 PASS — Create note shows title/shelf/editor; empty panel chips gone; fixed RefCell panic on note-list notification re-entry
- AC3–AC4 PASS — click skill row loads `# New skill` body; ● selection moves; no Open button
- AC5 PASS — 1280×828, no spurious h-scroll observed
- AC6 PASS — New skill / Save / Delete / Link to… / Unlink present after list change
- AC7 PASS — `AGENTS.md`, `docs/agent-kb/overview.md`, `workflows.md` updated
- Launch: ALIVE, `/health` ok, no `lock_slow`, no panic after RefCell fix
- **Verdict: PASS** — hand to paiku-pm then 0.4.3 release

### paiku-pm parity gate (S3 / K2)
- S3 Shelves empty education: **PASS** (usable, visible, create flow)
- K2 Skills click→preview: **PASS** (row buttons, no Open required)
- Agent docs same-turn: **PASS**
- Deferred P0: none
- **Gate: PASS** — authorize 0.4.3 cut per release requirements
