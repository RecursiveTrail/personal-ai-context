# Preview tab pills + explorer file/folder context menu — Requirements

**Date:** 2026-12-09  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.21**
**Related:** Preview strip `rebuild_preview_tabs` ([`terminal.rs`](../../../apps/paiku-native/src/ui/terminal.rs)); preview right-click Add to Terminal / Copy location; tree currently has **no** row context menu; prior Tauri ergonomics Copy Path / Reveal [`2026-12-06-paiku-terminal-explorer-ergonomics-design.md`](2026-12-06-paiku-terminal-explorer-ergonomics-design.md); host `fs_write` / workspace confine  
**Target:** **0.4.21** (with dock icons + IBM Plex Sans + terminal paste menu if batched)

## Problem

1. Preview file pills size width from the full basename (`len * 7.2 + 40`, clamp 76–168). Long names **draw under / over the per-tab ×**, so close hits miss and labels look broken. Pills are **unequal widths**, which makes the strip noisy.
2. Terminal / pack explorers lack a **file & folder context menu**. Users need Copy path, Copy relative path, Rename, Delete, Add to Terminal, Reveal in Finder without hunting chrome buttons.

## Goals

- Preview pills: **fixed equal width** for all open tabs; title **truncates** (middle or tail ellipsis) so text **never overlaps** the ×; **tooltip / hover** shows the full basename (or relative path).
- × remains a dedicated hit target (~18×18) inside the pill with reserved trailing padding.
- Right-click (secondary click) on **every file or folder** in explorers offers:
  - **Copy Path** (absolute)
  - **Copy Relative Path** (workspace- or pack-relative, `/` separators)
  - **Rename…**
  - **Delete…** (confirm)
  - **Add to Terminal** (files; folders = `cd` / path inject — see FR)
  - **Reveal in Finder**
- Same menu family on Terminal tree and Shelves/Skills browse trees (path root differs).

## Non-goals

- Multi-select tree ops; drag-drop move; New File/New Folder wizards (follow-up).
- Git status badges; bulk trash.
- Changing soft-pill visual language (still cream pills).
- In-app Markdown WYSIWYG edit (still Terminal / external).

## Users & flows

1. Open several long-named files via tree/⌘P → pills same width; names ellipsize; × always clickable; hover pill → full name tooltip.
2. Right-click file in Terminal tree → Copy Relative Path → clipboard has e.g. `apps/paiku-native/src/app.rs`.
3. Right-click → Rename… → sheet/panel → file renames on disk → tree reloads; open preview tab path updates if that file was open.
4. Right-click → Delete… → confirm → file removed; preview tab closes if open.
5. Right-click folder → Reveal in Finder opens that folder; Delete/Rename with confirm; Add to Terminal injects `cd` to that folder (or absolute path — pick one, document).
6. Shelves/Skills: same menu against pack paths; destructive ops confirm; do not bypass pack layout rules (`_meta` reserved).

## UX / parity

- Cream chrome; IBM Plex Sans on menu chrome if that slice ships first (menus can stay system).
- Labels (Title Case): **Copy Path**, **Copy Relative Path**, **Rename…**, **Delete…**, **Add to Terminal**, **Reveal in Finder**.
- Match prior Tauri ergonomics for copy/reveal — **Y**. Rename/Delete are **user-approved** additions (previously explorers were read-mostly with edit-in-Terminal; destructive needs confirm).
- Preview pill width: **constant** token (e.g. ~120–140pt) for all tabs; horizontal scroll of the strip OK if many tabs.

## Functional requirements

### FR1 — Equal-width truncated preview pills

- All preview pills use the **same width** (token).
- Title area width = pill width − leading pad − **reserved × column**; draw truncated title only in that rect (no overlap).
- Tooltip (`setToolTip`) = full basename; optional longer relative path if basename ambiguous.
- Active/inactive styling unchanged (`style_session_pill`).

### FR2 — Tree / browse context menu

- Secondary-click on outline row (file or folder) shows `NSMenu` for that path.
- **Copy Path** → absolute path string on clipboard.
- **Copy Relative Path** → path relative to Terminal workspace root or pack browse root.
- **Reveal in Finder** → `open -R` / `NSWorkspace.activateFileViewerSelecting` (file selects in parent; folder opens/reveals self).
- **Add to Terminal**:
  - File: existing Add to Terminal path-ref behavior (parity with preview menu).
  - Folder: inject `cd <quoted-abs-or-rel>` into focused tab (or paste path — prefer `cd`).
- **Rename…**: modal/sheet with current name; validate no path escape; `rename` within parent; refresh tree; update `openPreviews` / active preview if renamed file was open.
- **Delete…**: confirm alert (name + irreversible); delete file or empty/non-empty folder policy: **files always**; **folders** require confirm “Delete folder and contents?”; confine to workspace/pack root (reuse host confine helpers); refresh tree; close preview tabs under deleted paths.

### FR3 — Safety

- Refuse rename/delete outside workspace/pack root (`..`, symlink escape).
- Never delete `_meta` wholesale from UI; if user targets reserved system dirs, block with message.
- No NSAlert on non-destructive copy/reveal hot path beyond the menu itself.

## Performance / reliability

- Menu open must not ANR; tree reload after rename/delete must not deadlock selection handlers (defer off `selectionDidChange` as today).
- Truncation layout must not thrash TermView tick.

## Reliability / anti-regressions

- ⌘P, per-tab ×, MD preview-first, typing forward, last-tab recreate unchanged.
- Preview body context menu (Add to Terminal / Copy location) remains.
- Pack format contract unchanged.

## Technical constraints

- Touch: `apps/paiku-native/src/ui/terminal.rs` (pills), `file_tree.rs` / `browse.rs` (menu), AppDelegate actions; host `workspace_fs` / `fs_write` if rename/delete helpers need confinement.
- Pack / MCP: none required for Terminal workspace; pack explorers use pack root confine.
- Platforms: macOS native first.

## Acceptance criteria (for paiku-qa)

- [ ] AC1 With a long basename open, pill title does not draw on/under ×; × closes that tab.
- [ ] AC2 All preview pills share the same width; hover/tooltip shows full name.
- [ ] AC3 Right-click file: Copy Path / Copy Relative Path put correct strings on clipboard.
- [ ] AC4 Reveal in Finder selects/shows the item.
- [ ] AC5 Add to Terminal works for file; folder `cd` (or documented inject) works.
- [ ] AC6 Rename updates disk + tree (+ open preview path if applicable).
- [ ] AC7 Delete with confirm removes item; cancels leave disk unchanged; open preview for deleted file closes.
- [ ] AC8 Menu works on folders and on Shelves/Skills trees (pack root).
- [ ] AC9 Path escape / outside-root rename-delete refused.

## Test plan sketch

- Manual: long names in preview strip; full context menu matrix on file + folder in Terminal and Skills.
- Automated: confine/rename helpers unit tests; optional truncation width helper test.

## Out of scope follow-ups

- New File / New Folder.
- Undo trash / Move to Trash vs rm.
- Multi-tab pill drag reorder.

## Decisions log

- **2026-12-09:** User: truncate preview names so × never overlaps; equal pill size; hover full name; file/folder menu with copy absolute/relative, rename, delete, add to terminal, reveal in Finder.
- **2026-12-09:** Rename/Delete allowed in explorers with confirm (overrides earlier “no CRUD chrome” for Skills/Shelves list UI — context menu only, no New/Save toolbar return).

## Handoff

- Next: **paiku-qa** AC1–AC9.
- Parity: **paiku-pm** (Terminal preview + explorers) — drive to usable PASS.

### paiku-dev implementation note
- Requirements: this doc
- Changed: fixed-width truncated preview pills + tooltip; outline context menu (Copy Path/Relative, Add to Terminal, Reveal, Rename…, Delete…); rename/delete confined under workspace
- Tests run: native 35 passed (incl. truncate helper)
- Known gaps: Shelves/Skills trees show the same menu, but rename/delete/copy handlers currently resolve against **Terminal workspace** outline — pack-root ops for browse surfaces need a follow-up for full AC8
- Ready for: paiku-qa
