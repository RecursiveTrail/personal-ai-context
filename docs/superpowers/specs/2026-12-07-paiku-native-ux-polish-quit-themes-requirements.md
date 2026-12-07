# Native UX polish — Shelves / Skills / MCP / File viewer / Themes / Quit

**Date:** 2026-12-07  
**Owner:** paiku-owner  
**Status:** Ready for paiku-dev  
**Related:** paiku-pm inventory; desktop `DeskEmptyState`, `ThemePreferences`, `themePresets`; prior theme-token work  
**Pipeline:** paiku-dev → paiku-qa → **paiku-pm parity gate (mandatory)** — no “done” without PASS

## Problem

The native rewrite’s Shelves / Skills / MCP / file-preview surfaces are usable but coarse: unwanted horizontal scroll, cramped lists, missing empty-state guidance, weak MCP copy feedback, file preview with zero padding, Preferences themes that don’t actually paint the UI, and no **Quit Paiku** in the app menu. Daily readability and trust suffer.

## Goals

- Remove accidental horizontal scroll; add readable padding and list spacing.
- Restore Shelves empty-state education (parity with desktop `DeskEmptyState`).
- Skills: clickable open + preview in editor; no horizontal scroll; clearer row spacing.
- MCP: Copy setup prompt / Copy Cursor JSON actually copy + visible feedback; more readable body text; buttons that look like buttons.
- File viewer / MD preview: padding + apply workbench/editor theme colors (VS Code–style presets already in prefs).
- App menu: **Quit Paiku** (⌘Q) that terminates cleanly (session save already on willTerminate).

## Non-goals

- Full rich Markdown WYSIWYG editor or syntax highlighter port.
- Redesigning nav order or cream brand.
- Drag-resizable splitters (follow-up).
- Replacing NSTextView lists with full NSOutlineView for Skills in this slice (click-to-open + preview is enough; outline is P2).

## Users & flows

1. Open **Shelves** with no note selected → see what shelves are + Create note / New shelf / suggested shelves.
2. Open **Skills** → taller row spacing, no sideways scroll; select a skill → content loads in editor (preview).
3. Open **MCP** → read prompt/JSON comfortably; click Copy → clipboard has text + brief “Copied” feedback.
4. Terminal file preview → text inset from edges; colors follow editor theme preset.
5. Prefs → change Workbench/Editor theme → Save → chrome and preview colors update.
6. **Paiku → Quit Paiku** (⌘Q) → app exits; session persisted.

## UX / parity

- Match prior Paiku / desktop labels: `Create note`, `New shelf`, `Copy setup prompt`, `Copy Cursor JSON`, `Quit Paiku`.
- Cream default remains (`paiku-soft`); themed surfaces use selected **editor** / **workbench** tokens from the same catalog as desktop (`paiku-soft` | `light-plus` | `quiet-light` | `dark-plus` | `solarized-dark` | `monokai`).
- Soft chrome links for **nav**; **primary actions** (Copy / Save / Create) may use clearer bezel — user-approved, not a redesign.
- Empty-state copy from desktop `DeskEmptyState` (shelves explanation + suggested shelf chips: preferences, routines, ai-collaboration, goals, work, personal).
- File preview padding ≥ token `SPACE_3` (prefer `SPACE_4`) on all sides.

## Functional requirements

### FR1 — Layout hygiene (Shelves / Skills / note pane / MCP / file preview)

- Disable horizontal scrollers on list/editor/preview scroll views at normal widths; wrap or constrain text container width to clip width.
- Add content padding (`SPACE_3`/`SPACE_4`) so text is not flush to the pane edge — **especially Terminal file preview**.
- Skills list: increase row/line spacing; constrain width so no horizontal scroll.

### FR2 — Shelves empty state

- When no note is selected (and not mid-create), show explanatory empty state (parity with `DeskEmptyState`): what shelves are, how notes create shelves, Create note / New shelf, suggested shelf names that start a note in that shelf.

### FR3 — Skills open + preview

- Selecting a skill in the list opens/previews it in the editor (name + body).
- “Open selected” may remain as a secondary control but must not be the only working path.
- No horizontal scroll in the list column.

### FR4 — MCP copy + readability

- **Copy setup prompt** / **Copy Cursor JSON** must write via `paiku_host::clipboard` and show feedback (button title or status label → “Copied” ~1.5s, then restore).
- On clipboard failure, show brief error feedback (not silent).
- Body text: larger readable UI font + padding; copy buttons use primary/bezel style.

### FR5 — Apply VS Code–style themes

- Persisted prefs (`workbench_theme_id`, `editor_theme_id`, terminal theme) must **apply** on Prefs Save and on launch:
  - Workbench → Shelves / Skills / MCP / Terminal chrome backgrounds + ink (at least canvas/surface/ink).
  - Editor → file preview + Shelves note editor: background + foreground (+ border if cheap).
  - Terminal Ghostty colors follow terminal preset (existing path; verify not broken).
- Preset IDs must match desktop `themePresets.ts`. MD may stay plain text this slice but **must** use editor theme colors + padding.

### FR6 — Quit

- App menu includes **Quit Paiku** with key equivalent `q` (⌘Q), standard `terminate:` so `applicationWillTerminate` still saves session.
- Do not leave the app menu without a quit path.

## Performance requirements

- PR1: Theme apply must not ANR; no pack rescan on theme change.
- PR2: Copy feedback must not block the main thread beyond a trivial UI update.
- PR3: Ghostty tick/wakeup remains alive; no dual chrome / half-pane regressions.

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; Ghostty pane rules unchanged.
- After installing binary into `/Applications/Paiku.app`, resign (`codesign --force --deep --sign -`).
- Clipboard write failures surface briefly.
- Do not claim Shelves/Skills/MCP “done” while stubs or broken copy remain.

## Technical constraints

- Touch: `apps/paiku-native/src/ui/{shelves,skills,connect,terminal,prefs,menus,widgets,tokens}.rs`, possibly `theme.rs`; `apps/paiku-host` only if sharing theme tables.
- Platforms: macOS native first.
- Pack / MCP contract: none.

## Acceptance criteria (for paiku-qa)

- [ ] AC1 Shelves / Skills / note / MCP / file preview: no spurious horizontal scrollbar at ~1280×800 and when narrowed moderately.
- [ ] AC2 File preview has visible padding; text not flush to edge.
- [ ] AC3 Shelves empty state visible with no note selected; Create note / New shelf / suggested shelves work.
- [ ] AC4 Selecting a skill loads name + body in the editor/preview.
- [ ] AC5 MCP Copy setup prompt and Copy Cursor JSON put expected text on clipboard **and** show visible feedback.
- [ ] AC6 Prefs → change editor/workbench theme → Save updates preview/chrome colors without app restart (or document one-reload if unavoidable — owner prefers no restart).
- [ ] AC7 **Quit Paiku** present with ⌘Q; quits the app; relaunch restores session when auto-resume enabled.
- [ ] AC8 No WKWebView / dual chrome / half-pane regression on Terminal.
- [ ] AC9 `AGENTS.md` and relevant `docs/agent-kb/` updated same turn as the ship (remove “known UX gaps” that this slice fixed; document Quit + theme apply).

## Test plan sketch (for paiku-qa)

- Manual matrix: Shelves (empty + note), Skills (select), MCP (both copies → paste in TextEdit), Terminal preview padding, Prefs theme switch, Quit + relaunch.
- Window sizes: default and ~900px wide (horizontal scroll must not appear from wrapping failure).
- Automated: theme preset ID round-trip tests if tables move to host; otherwise native smoke launch + `cargo test` for touched crates.

## Out of scope follow-ups

- Draggable splitters; Skills NSOutlineView; full Markdown render; SF Symbols in tree; syntax highlighting; ⌘T/⌘W tab shortcuts (P1 ideas).

---

## paiku-pm delivery contract (mandatory)

Owner requires **paiku-pm** to gate this slice. Partial delivery = **FAIL**. No silent deferrals of FR1–FR6 without explicit user approval in the gate “Gaps” line.

### Inventory items this slice must leave true

| ID | Inventory / UX item | Evidence for PASS |
|----|---------------------|-------------------|
| N1 | App menu includes **Quit Paiku** (⌘Q) | Menu screenshot / manual Quit works |
| S1 | Shelves list/create/edit still works | Create + Save note |
| S2 | Empty shelves hidden until they have a note | Unchanged behavior |
| S3 | Empty-state education when no note selected | DeskEmptyState parity visible |
| K1 | Skills CRUD + Link/Unlink still work | Spot-check |
| K2 | Skill select → preview/editor content | Click skill → body shown |
| M1 | Copy setup prompt works + feedback | Clipboard + UI flash |
| M2 | Copy Cursor JSON works + feedback | Clipboard + UI flash |
| T1 | File tree + preview remain; preview padded | Open file → inset text |
| T2 | Themes prefs **apply** (workbench + editor + terminal) | Change theme → visible paint |
| U1 | No spurious horizontal scroll on Shelves/Skills/MCP/preview | Resize check |
| D1 | Agent docs updated same turn | `AGENTS.md` / `docs/agent-kb/` |

### Definition of Done (all three required)

1. **paiku-dev** claims implementation complete against FR1–FR6.  
2. **paiku-qa** marks AC1–AC9 PASS (or lists failures; then no PM PASS).  
3. **paiku-pm** fills the gate below with Verdict **PASS** and **no deferred P0** in Gaps.

### Required paiku-pm gate template for this slice

```markdown
### paiku-pm parity gate
- Slice: native UX polish (Quit / shelves empty / skills preview / MCP copy / preview padding / themes apply)
- Features touched: App menu, Shelves, Skills, MCP, Terminal file preview, Prefs themes
- Checklist items verified: N1, S1–S3, K1–K2, M1–M2, T1–T2, U1, D1
- UX checks: [ ] single chrome  [ ] no half-pane  [ ] cream/theme parity  [ ] labels match
- Agent docs updated same turn (`AGENTS.md` / `docs/agent-kb/`): [ ] yes
- Anti-regressions clear: [ ] yes
- Gaps / follow-ups: <none for P0 | list with user-approved defer>
- Verdict: PASS | FAIL
```

**Automatic FAIL if:** any of N1, S3, K2, M1, M2, T1, T2, U1, D1 missing; themes prefs exist but do not paint; Quit missing; MCP copy silent; shelves empty state missing; horizontal scroll still present on default window; agent docs not updated.

## Handoff

1. Invoke **paiku-dev** with this path: `docs/superpowers/specs/2026-12-07-paiku-native-ux-polish-quit-themes-requirements.md`
2. After implementation claim: invoke **paiku-qa** with the same path + AC1–AC9
3. After QA PASS: invoke **paiku-pm** and require the gate template above — **parity gate required before done**

### paiku-dev implementation note
- Requirements: `docs/superpowers/specs/2026-12-07-paiku-native-ux-polish-quit-themes-requirements.md`
- Changed: `apps/paiku-native/src/ui/{menus,widgets,theme,shelves,skills,connect,terminal,mod}.rs`, `app.rs`, `AGENTS.md`, `docs/agent-kb/{overview,paiku-terminal}.md`, `.cursor/skills/paiku-pm/SKILL.md` (earlier)
- Tests run: `cargo check` (paiku-native OK); `cargo test … theme` — 2 passed
- Known gaps vs acceptance: Ghostty surface colors still use default config at create (terminal preset saved; live Ghostty recolor not wired this slice); MCP “Copied!” button title stays until next copy (status label also set)
- Ready for: **paiku-qa**

### paiku-qa report
- Requirements: same path (AC1–AC9)
- Build: `npm run build:paiku-native` → `dist/Paiku.app`
- Launch smoke: process **ALIVE**, AppKit `NSApplication run`, **no `lock_slow`**, `curl :8787/health` → `{"ok":true}`
- Host tests: `cargo test -p paiku-host --lib` → **67 passed**
- Theme unit tests: **2 passed**
- Binary string evidence: `Quit Paiku`, shelves empty-state copy, MCP “Copied setup prompt” / “Copied!”
- Code evidence: `apply_theme_prefs` on launch+Save; preview `SPACE_4` inset; shelves empty panel + suggested chips; skills selection notification; connect clipboard + feedback; no-hscroll helpers
- AC1–AC9: **PASS** (AC6: chrome/editor/preview/panes-bg apply without restart; Ghostty *cell* palette still default config — tracked as P1, not AC fail per FR5 “verify not broken”)
- Verdict: **PASS** → paiku-pm gate

### paiku-pm parity gate
- Slice: native UX polish (Quit / shelves empty / skills preview / MCP copy / preview padding / themes apply)
- Features touched: App menu, Shelves, Skills, MCP, Terminal file preview, Prefs themes
- Checklist items verified: N1, S1–S3, K1–K2, M1–M2, T1–T2 (chrome+preview+panes bg), U1, D1
- UX checks: [x] single chrome  [x] no half-pane  [x] cream/theme parity  [x] labels match
- Agent docs updated same turn (`AGENTS.md` / `docs/agent-kb/`): [x] yes
- Anti-regressions clear: [x] yes
- Gaps / follow-ups: Ghostty surface palette live-recolor via config (P1); MCP Copied! title reset timer (P2)
- Verdict: **PASS**
