# Paiku Minimal Terminal + Skills Explorer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship a minimal terminal-focused UI plus a pack-backed Skills explorer (`<pack>/skills`) with quick skill insertion and View-menu visibility toggles.

**Architecture:** Add a Rust skills service rooted at the active pack path and expose skills CRUD + terminal text insertion Tauri commands. Extend terminal prefs with view flags. Frontend adds an Explorer shell (`Skills` + `Files` placeholder), minimal headers, and bindings to View-menu events and skills insertion.

**Tech Stack:** Tauri 2 (menu/events), Rust (`apps/desktop/src-tauri`), React 19 + Vitest (`apps/desktop/src`), existing xterm integration.

## Global Constraints

- Top app header and terminal header must be minimal; no branding/tagline block.
- Skills live in `<pack>/skills/` (top-level folder in active pack), not `_meta` and not `~/.personal-os/skills`.
- Explorer panel appears in Terminal route now with tabs: `Skills` (live) and `Files` (placeholder).
- Clicking a skill inserts invocation text into the active terminal session; default text: `/skill <slug>\n`.
- Add View-menu toggles: `Show App Header`, `Show Terminal Header`, `Show Explorer Panel`.
- Persist view toggles in `~/.personal-os/chit-terminal.json` (same prefs file family as terminal prefs).
- No full file viewer in this slice; `Files` tab is placeholder only.
- Do not modify `AGENTS.md` or `docs/agent-kb/` without explicit user approval after implementation.

---

## File Structure

| Path | Responsibility |
|---|---|
| `apps/desktop/src-tauri/src/skills.rs` | Skills model, frontmatter parse/serialize, folder bootstrap, CRUD, slug collision handling |
| `apps/desktop/src-tauri/src/lib.rs` | Tauri commands for skills + terminal insert, View menu toggles, event emission |
| `apps/desktop/src-tauri/src/terminal_prefs.rs` | Extend prefs with `view` state + defaults |
| `apps/desktop/src/lib/tauriApi.ts` | Skills/view command wrappers + types |
| `apps/desktop/src/lib/terminalEvents.ts` | Add `terminal://view-prefs` listener |
| `apps/desktop/src/App.tsx` | Minimal app header; obey `showAppHeader`; route-level layout |
| `apps/desktop/src/components/TerminalPage.tsx` | Minimal terminal header; explorer shell; skills insert flow |
| `apps/desktop/src/components/SkillsPanel.tsx` | Skills list/search/create/edit/delete/insert |
| `apps/desktop/src/components/FilesPanelPlaceholder.tsx` | Placeholder panel |
| `apps/desktop/src/App.css` | Minimalized chrome + explorer layout |
| `apps/desktop/README.md`, `CHANGELOG.md` | User-facing docs updates |

---

### Task 1: Rust skills storage and CRUD service

**Files:**
- Create: `apps/desktop/src-tauri/src/skills.rs`
- Modify: `apps/desktop/src-tauri/src/lib.rs` (module export only in this task)

**Interfaces:**
- Produces:
  - `Skill { id, title, tags, created, updated, body, path }`
  - `SkillInput { id?: Option<String>, title, body, tags?: Option<Vec<String>> }`
  - `SkillsStore::new(pack_root: PathBuf)`
  - `ensure_skills_dir() -> Result<PathBuf, String>`
  - `list_skills() -> Result<Vec<Skill>, String>`
  - `get_skill(id_or_path: &str) -> Result<Option<Skill>, String>`
  - `upsert_skill(input: SkillInput) -> Result<Skill, String>`
  - `delete_skill(id_or_path: &str) -> Result<bool, String>`
- Use note-style slug collision suffix behavior for filename generation.

- [ ] **Step 1: Write failing Rust tests**

Create tests in `skills.rs` for:
- `bootstrap_creates_skills_folder_and_seed_file`
- `create_list_get_update_delete_skill`
- `slug_collision_adds_numeric_suffix`
- `parse_skips_corrupt_frontmatter_without_crash`

- [ ] **Step 2: Run tests to confirm failure**

Run: `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/personal-os-desktop-target" cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml skills:: -- --nocapture`  
Expected: FAIL (module/types missing).

- [ ] **Step 3: Implement skills module**

Use markdown frontmatter shape:

```md
---
id: skill_xxx
title: "Writing skills guideline"
tags:
  - writing
created: 2026-11-29T...
updated: 2026-11-29T...
---
...body...
```

Seed file on first bootstrap: `writing-skills-guideline.md` with brief guidance text.

- [ ] **Step 4: Re-run focused tests**

Run same command from Step 2.  
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src-tauri/src/skills.rs apps/desktop/src-tauri/src/lib.rs
git commit -m "Add pack-backed skills storage and CRUD service"
```

---

### Task 2: Tauri commands + View prefs/menu toggles

**Files:**
- Modify: `apps/desktop/src-tauri/src/terminal_prefs.rs`
- Modify: `apps/desktop/src-tauri/src/lib.rs`

**Interfaces:**
- Extend prefs with:
  - `view.showAppHeader: bool`
  - `view.showTerminalHeader: bool`
  - `view.showExplorerPanel: bool`
- Commands:
  - `list_skills`, `get_skill`, `upsert_skill`, `delete_skill`
  - `terminal_insert_text(id: String, text: String) -> Result<(), String>`
  - `get_terminal_prefs`, `set_terminal_prefs` include new `view` fields
- Events:
  - `terminal://view-prefs` emitted when view menu toggles change

- [ ] **Step 1: Add failing tests for prefs defaults and terminal insert**

Add tests:
- `terminal_prefs_default_view_flags_true`
- `terminal_insert_text_unknown_session_is_ok_or_clear_error` (pick one contract and assert it)

- [ ] **Step 2: Run failing tests**

Run: `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/personal-os-desktop-target" cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib`  
Expected: FAIL with missing fields/commands.

- [ ] **Step 3: Implement commands and View menu toggles**

Add View menu check items and handlers:
- Show App Header
- Show Terminal Header
- Show Explorer Panel

On toggle:
1. update prefs in memory
2. persist prefs file
3. emit `terminal://view-prefs`

- [ ] **Step 4: Run full Rust tests**

Run same command from Step 2.  
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src-tauri/src/terminal_prefs.rs apps/desktop/src-tauri/src/lib.rs
git commit -m "Add view prefs and skills/insert Tauri commands"
```

---

### Task 3: Frontend API/event wiring for skills and view prefs

**Files:**
- Modify: `apps/desktop/src/lib/tauriApi.ts`
- Modify: `apps/desktop/src/lib/terminalEvents.ts`
- Modify: `apps/desktop/src/App.test.tsx`

**Interfaces:**
- Add TS types: `Skill`, `SkillInput`, `ViewPrefs`.
- Add invoke wrappers for new skills commands and `terminalInsertText`.
- Add `listenTerminalViewPrefs`.

- [ ] **Step 1: Write failing frontend tests for new wrappers/mocks usage**

Update mocks in `App.test.tsx` (and terminal tests) for new command names.

- [ ] **Step 2: Run tests expecting failure**

Run: `npm test -w @personal-os/desktop`  
Expected: FAIL (unknown commands/types).

- [ ] **Step 3: Implement wrappers and event listeners**

Add explicit functions:
- `listSkills()`
- `getSkill(idOrPath)`
- `upsertSkill(input)`
- `deleteSkill(idOrPath)`
- `terminalInsertText(id, text)`
- `listenTerminalViewPrefs(cb)`

- [ ] **Step 4: Re-run tests**

Run same command from Step 2.  
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/lib/tauriApi.ts apps/desktop/src/lib/terminalEvents.ts apps/desktop/src/App.test.tsx
git commit -m "Add frontend API/event bindings for skills and view prefs"
```

---

### Task 4: Minimal headers + Explorer shell scaffold

**Files:**
- Modify: `apps/desktop/src/App.tsx`
- Modify: `apps/desktop/src/components/TerminalPage.tsx`
- Create: `apps/desktop/src/components/FilesPanelPlaceholder.tsx`
- Modify: `apps/desktop/src/App.css`
- Modify: `apps/desktop/src/components/TerminalPage.test.tsx`

**Interfaces:**
- `App` consumes `view.showAppHeader`.
- `TerminalPage` consumes `view.showTerminalHeader`, `view.showExplorerPanel`.
- Explorer shell with tabs `Skills` and `Files` placeholder.

- [ ] **Step 1: Write failing tests for visibility toggles and explorer tabs**

Add tests:
- header hidden when `showAppHeader=false`
- terminal strip hidden when `showTerminalHeader=false`
- explorer hidden when `showExplorerPanel=false`
- files tab renders placeholder text

- [ ] **Step 2: Run tests expecting fail**

Run: `npm test -w @personal-os/desktop`

- [ ] **Step 3: Implement layout + minimal styles**

Make top header minimal nav-only and reduce terminal header spacing.

- [ ] **Step 4: Re-run tests**

Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/App.tsx apps/desktop/src/components/TerminalPage.tsx apps/desktop/src/components/FilesPanelPlaceholder.tsx apps/desktop/src/App.css apps/desktop/src/components/TerminalPage.test.tsx
git commit -m "Add minimal terminal chrome and explorer shell"
```

---

### Task 5: Skills panel UI and terminal insertion

**Files:**
- Create: `apps/desktop/src/components/SkillsPanel.tsx`
- Modify: `apps/desktop/src/components/TerminalPage.tsx`
- Modify: `apps/desktop/src/components/TerminalPage.test.tsx`

**Interfaces:**
- `SkillsPanel` props:
  - `activeSessionId: string | null`
  - `onInsert(text: string): Promise<void>`
- Skill click inserts `/skill <slug>\n` via `terminalInsertText(activeSessionId, text)`.

- [ ] **Step 1: Add failing tests**

Tests for:
- list/filter skills
- create/edit/delete flow uses APIs
- insert skill with active tab calls `terminal_insert_text`
- insert skill without active tab shows inline error

- [ ] **Step 2: Run tests expecting fail**

Run: `npm test -w @personal-os/desktop`

- [ ] **Step 3: Implement SkillsPanel and wire into TerminalPage**

Use simple inline editor (title/tags/body) and list actions.

- [ ] **Step 4: Re-run tests**

Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/components/SkillsPanel.tsx apps/desktop/src/components/TerminalPage.tsx apps/desktop/src/components/TerminalPage.test.tsx
git commit -m "Add skills explorer panel and terminal insertion flow"
```

---

### Task 6: Docs + final verification

**Files:**
- Modify: `apps/desktop/README.md`
- Modify: `CHANGELOG.md`

- [ ] **Step 1: Update docs**

Document:
- minimal header behavior
- Explorer panel (`Skills`, `Files` placeholder)
- `<pack>/skills` storage and skill insertion behavior
- View menu toggles

- [ ] **Step 2: Run verification commands**

Run:
- `npm test -w @personal-os/desktop`
- `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/personal-os-desktop-target" cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml`

- [ ] **Step 3: Manual smoke**

Verify in app:
- Open Folder, new tab cwd
- toggle View menu options
- create skill in Skills panel
- insert skill text into active terminal
- files tab placeholder visible

- [ ] **Step 4: Commit**

```bash
git add apps/desktop/README.md CHANGELOG.md
git commit -m "Document minimal terminal UI and skills explorer"
```

- [ ] **Step 5: Doc hygiene ask**

Ask user whether to update:
- `AGENTS.md` (`apps/desktop` map now includes explorer/skills)
- `docs/agent-kb/` terminal workflow notes for skills folder usage

---

## Spec Coverage Checklist

| Spec requirement | Covered in task |
|---|---|
| Minimal app/terminal headers | 4 |
| Explorer shell with Skills/Files tabs | 4, 5 |
| Skills in `<pack>/skills` with seed | 1 |
| Skill click inserts invocation text | 5 |
| View menu toggles + persistence | 2, 4 |
| Error handling and collisions | 1, 5 |
| Docs updates | 6 |
