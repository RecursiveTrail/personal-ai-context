# Paiku Layered Themes + Polish Implementation Plan

> **For agentic workers:** Execute task-by-task with TDD where noted. Checkboxes for tracking.

**Goal:** Three-layer theming (Workbench / Editor / Terminal) with VS Code–inspired presets; rename Connect MCP → MCP; fix page vertical scrollbars.

**Architecture:** Shared preset catalog defines workbench + editor token packs and terminal `TerminalTheme`. CSS vars: workbench on `.app-shell` / `:root`, editor on preview, terminal as today. Prefs gain `workbenchThemeId` + `editorThemeId`.

**Tech Stack:** React, Vitest, Rust `terminal_prefs`, existing xterm theming.

## Global Constraints

- Three independent layers; header/explorer/other pages = Workbench; preview = Editor; xterm = Terminal.
- Built-ins: `paiku-soft`, `light-plus`, `quiet-light`, `dark-plus`, `solarized-dark`, `monokai`.
- Defaults: all layers `paiku-soft` (legacy terminal `theme` preserved on migrate).
- MCP nav label; route `/connect` unchanged.
- Shell overflow hidden; only inner panes scroll.
- No AGENTS.md/agent-kb unless asked.

## Tasks

### Task 1: Scrollbar fix + MCP rename
- CSS: app-shell / page hosts overflow
- Rename Connect MCP → MCP in App, ConnectMcp, tests, README snippets
- Commit

### Task 2: Preset catalog (TDD)
- `apps/desktop/src/lib/themePresets.ts` — ids, labels, workbenchTokens, editorTokens, terminalTheme
- Tests for catalog completeness and soft defaults
- Commit

### Task 3: Prefs schema (Rust + TS)
- Add `workbench_theme_id`, `editor_theme_id` with serde defaults `paiku-soft`
- Migrate old `theme.preset` `default` still valid for terminal
- Frontend types + load/save
- Commit

### Task 4: Apply themes in UI
- App sets workbench CSS vars from prefs
- FilePreview / terminal workspace uses editor vars
- Terminal keeps xterm + term chrome from terminal theme
- Preferences: three controls
- Commit

### Task 5: Docs, changelog, version 0.2.4, release
- CHANGELOG, README
- Bump package/tauri/cargo to 0.2.4
- Merge main, push, tag, DMG release (no local install)
