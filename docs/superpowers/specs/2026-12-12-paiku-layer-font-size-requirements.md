# Layer font size — Requirements

**Date:** 2026-12-12
**Owner:** paiku-owner
**Status:** Implemented — ready for paiku-qa. The user unparked this slice and asked to finish it on its own. The editable theme JSON editor stays a separate pending task.
**Related:** Preferences (`apps/paiku-native/src/ui/prefs.rs`), `paiku-host` `terminal_prefs.rs`, TermView (`apps/paiku-native/src/term_view.rs`), preview (`apps/paiku-native/src/ui/preview_text.rs`), chrome tokens (`apps/paiku-native/src/ui/tokens.rs`)

## Problem

Preferences says “Choose a preset for each layer” and offers a color preset for Workbench, Editor, and Terminal. There is no font-size control on any layer.

The terminal theme already stores `fontSize` (10–32), and the Tauri reference exposes it, but native TermView paints Menlo at a fixed 13pt and never reads that value. Saving a terminal color preset replaces the whole theme, so a stored size is reset to the preset default (15 for Paiku Soft, 14 for the others). File preview is split: code preview borrows the terminal size, while Markdown body is fixed at 13.5pt with hardcoded heading sizes. Chrome (nav, trees, tabs, Shelves, Skills, MCP) is fixed at 13 / 12 / 11pt.

## Goals

- Each Preferences layer has its own font size, saved with the theme preset.
- Save applies that size to the matching surface and leaves the other two layers alone.
- Choosing a new color preset keeps the font size already chosen for that layer.
- An existing `~/.paiku/paiku-terminal.json` still loads. Missing size keys keep today’s look.

## Non-goals

- Font family picker. Terminal stays Menlo. Chrome stays IBM Plex Sans. Preview body stays the system font; code stays fixed-pitch.
- A different size per tab, per shelf, or per file.
- Live update before Save. Close without Save discards the draft, same as theme presets.
- Tauri Preferences UI. macOS product is native.
- Menu bar menus, system alerts, and the Preferences panel’s own type. Those stay at today’s sizes so the panel layout does not jump while editing.
- WKWebView, a React prefs window, or a pack-format change.

## Users & flows

1. User opens **Paiku → Preferences…** and sees Workbench, Editor, and Terminal, each with its preset and a Font size popup.
2. User sets Workbench to 16, Editor to 18, Terminal to 13, and clicks **Save**. Nav, trees, and tab titles grow. The open Markdown or code preview grows. The terminal grid repaints at 13pt and the shell winsize updates. Clipboard and auto-resume are unchanged.
3. User changes only the Terminal color preset and Saves. Terminal colors change. Terminal font size stays where they set it.
4. User clicks **Close** without Save. The window and the file stay as they were.

## UX / parity

- Labels stay the three layers already in Preferences: **Workbench**, **Editor**, **Terminal**.
- Each layer is a preset popup plus a **Font size** popup. Popups, not free-text fields. That matches this panel (theme, clipboard, and auto-resume are already selects).
- Workbench hint stays “app shell, header, shelves, skills, MCP, file explorer.” Editor hint stays “file preview.” Terminal hint stays “shell.”
- Font size options:
  - Workbench: 11–18. Default **13** (today’s `FONT_UI`).
  - Editor: 11–24. Default **14** (Markdown body is 13.5 today; 14 is the nearest integer).
  - Terminal: 10–32. Default is the stored `theme.fontSize`, clamped. Paiku Soft’s preset value is **15**.
- Cream chrome, pill tabs, and the route order do not change.
- Match prior Paiku? **No** for the new controls. User-approved change: a font size on each existing layer. Terminal grid alignment: native starts using the stored terminal size. A stock Paiku Soft file already says 15, while the grid has been painting 13. After this ships, the grid uses 15 until the user picks another size. That is expected, so the popup and the grid show the same number.

## Functional requirements

- **FR1.** Preferences shows a Font size popup on Workbench, Editor, and Terminal. Save writes all three. Close does not.
- **FR2.** Persist on `TerminalPrefs` in `~/.paiku/paiku-terminal.json`:
  - `workbenchFontSize` (camelCase), default 13, clamp 11–18.
  - `editorFontSize`, default 14, clamp 11–24.
  - Terminal size remains `theme.fontSize`, clamp 10–32 (`MIN_FONT_SIZE` / `MAX_FONT_SIZE`).
  - Missing keys on an old file use those defaults. A corrupt file still falls back to defaults.
- **FR3.** Workbench size is the chrome base. Tree text is base − 1. Small chrome text is base − 2, and never below 10. Apply it to the main window: route pills and the folder name, Terminal session tab titles, preview-tab titles, Terminal / Shelves / Skills trees, Shelves and Skills headers, banners, MCP Connect body and prompt, Quick Open rows, and the session picker rows. Row, tab, and tree-row heights grow with the base so glyphs are not clipped (`ROW_H`, `TAB_H`, and tree row height scale from the 13pt metrics). Preview pills may keep truncating; the tooltip still shows the full name.
- **FR4.** Editor size is the preview base for Terminal, Shelves, and Skills. Code preview (gutter + syntect) uses it and stops reading `theme.fontSize`. Markdown body uses it. Headings, fenced code, and the small metadata line scale from that base by the current ratios against 13.5 (h1 18, h2 15.5, h3 14, code 12.5, small 11.5). Save repaints the open preview. Non-Markdown files stay gutter + syntect.
- **FR5.** Terminal size is TermView’s Menlo point size. `sync_font` measures cell width and height from that size. Save resizes every live tab’s grid and updates the PTY winsize. Scrollback remains. The caret, selection, and typing still work. The pane is not blank and not a half pane.
- **FR6.** Changing a color preset keeps that layer’s font size. Replacing `theme` with `preset_theme` must copy colors and the preset id only, and must keep `fontSize` and `fontFamily`. Workbench and editor sizes are already separate fields and must not change when any preset changes.
- **FR7.** The three sizes are independent. Saving a larger editor size does not change chrome or the terminal grid, and the reverse.

## Performance requirements

- **PR1.** Save stays on the main thread and must not hold a lock the terminal tick needs. No hang, no deadlock, no empty grid after the font change.
- **PR2.** Font application is one relayout and one grid resize per Save, not a per-keystroke path.

## Reliability / anti-regressions

- No WKWebView UI. No second chrome.
- No `.expect` on prefs load or save.
- Theme Save still reapplies workbench, editor, and terminal colors.
- Clipboard access and auto-resume stay as they are.
- Terminal typing, scroll, preview, last-tab recreate, and agent restore are unchanged aside from the new sizes.
- The Tauri `terminal_prefs.rs` copy is not the macOS product. This slice does not add Tauri controls. If that crate rewrites `paiku-terminal.json`, it must round-trip `workbenchFontSize` and `editorFontSize` instead of dropping them.

## Technical constraints

- Touch: `apps/paiku-host/src/terminal_prefs.rs`, `apps/paiku-native/src/ui/prefs.rs`, chrome layout that reads `FONT_UI` / `FONT_TREE` / `FONT_SMALL`, `preview_text.rs`, `term_view.rs` font measure and resize. The Tauri prefs struct only as far as FR’s round-trip note requires.
- Pack format / MCP contract impact: none.
- Platforms: macOS native first.

## Acceptance criteria (for paiku-qa)

- [ ] Preferences shows Font size on Workbench, Editor, and Terminal. Save persists each value. Close without Save leaves the file and the window unchanged.
- [ ] An old prefs file with no `workbenchFontSize` or `editorFontSize` loads as 13 and 14. Out-of-range values clamp (workbench 11–18, editor 11–24, terminal 10–32).
- [ ] Workbench 16pt grows nav, session tabs, trees, Shelves, Skills, and MCP text, and rows are tall enough that labels are not clipped. Editor and terminal text stay at their own sizes.
- [ ] Editor 18pt grows the open Markdown preview (body and headings) and a code preview, on Terminal and on Shelves or Skills. Chrome and the terminal grid do not grow.
- [ ] Terminal 13pt (and a second try at 20pt) changes the grid, and the shell’s width and height in characters follow. The pane stays filled. Typing and scroll still work.
- [ ] Saving a different Terminal color preset keeps the terminal font size. Workbench and editor sizes stay put.
- [ ] Stock Paiku Soft with stored `fontSize` 15 paints the grid at 15 after launch, matching the popup.

## Test plan sketch (for paiku-qa)

- Automated: `cargo test -p paiku-host` for defaults, clamp, old JSON, and preset-keeps-font-size. `cargo check` native after the prefs and TermView changes.
- Manual: Preferences Save and Close. One size per layer, then a preset change. Open a `.md` and a non-md file. Resize check in the shell (`echo $COLUMNS` is not required; a visible reflow is). Light and dark presets still apply colors.

## Out of scope follow-ups

- Font family on any layer.
- Per-tab sizes.
- Tauri Preferences controls for workbench and editor size.
- Rebuilding `/Applications/Paiku.app` only if the user asks to see it in the installed app.

## Handoff

- Next: **paiku-qa** verifies the acceptance criteria above.
- Parity: **paiku-pm** gate required before done — Preferences, Terminal, preview, Shelves, Skills, and MCP are inventory surfaces.

### paiku-dev implementation note
- Requirements: `docs/superpowers/specs/2026-12-12-paiku-layer-font-size-requirements.md`
- Changed: `apps/paiku-host/src/terminal_prefs.rs` (sizes, clamps, `chrome_type_scale`, `editor_type_scale`, `apply_terminal_preset`), `apps/desktop/src-tauri/src/terminal_prefs.rs` and `lib.rs` round-trip, `apps/paiku-native` Preferences popups plus chrome, preview, and TermView application (`ui/prefs.rs`, `ui/tokens.rs`, `ui/terminal.rs`, `ui/preview_text.rs`, `term_view.rs`, and the Shelves/Skills/MCP/banner/quick-open/session-picker layouts that read the chrome scale).
- Tests run: `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib -- terminal_prefs` (11 passed). `cargo check --manifest-path apps/paiku-native/Cargo.toml` passed.
- Known gaps vs acceptance: not exercised in the running app yet. Stock Paiku Soft still stores terminal `fontSize` 15, so the grid paints 15 after this build until the user picks another size.
- Ready for: paiku-qa
