# Changelog

All notable changes are documented here. This project follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Fixed

- Importing an older pack without `_meta/shelves.json` adds missing shelves and leaves existing shelf names, descriptions, and colors as they are.
- An imported note whose path is already used gets a numeric suffix, and Mac archive junk is ignored.

### Added

- Chit Terminal: minimal app and terminal headers (no brand block), a right-side Explorer panel with **Skills** and a placeholder **Files** tab, and **View → Show App Header / Show Terminal Header / Show Explorer Panel** toggles saved in `~/.personal-os/chit-terminal.json`.
- Chit skills: Markdown skills live in `<pack>/skills/` (seeded with `writing-skills-guideline.md`) and can be created, edited, searched, and deleted from the Skills tab. Clicking a skill inserts `/skill <slug>` into the active terminal tab.
- Chit: capture-aligned navigation with Home at `#/` and a full-page **Connect MCP** route at `#/connect`, where Cursor `mcpServers` JSON uses resolved `personal-os-mcp` and pack paths; the full-window desk remains on Home, and MCP writes apply immediately with the approval queue removed.

## [0.1.3] - 2026-11-29

### Added

- Chit Terminal: **File → Open Folder…** (⌘O / Ctrl+O) sets the workspace cwd for new tabs; **Clear workspace** returns new tabs to home. Theme panel with presets (Default, Solarized Dark, Monokai) plus font/size/colors, persisted at `~/.personal-os/chit-terminal.json`.

## [0.1.2] - 2026-11-29

### Added

- Chit: embedded multi-tab terminal at `#/terminal` (xterm.js + Rust PTY) starting in the user home directory; sessions persist across in-app navigation.
- Desktop app branded as **Chit** — the local consciousness layer and MCP runtime for personal AI agents — with a new app icon.
- Tauri desktop companion (`apps/desktop`) serves a local pack at `~/.personal-os/personal-os` over HTTP on `127.0.0.1:8787` and reloads that folder when files change. Pack format stays version 1. The window is a desk for browsing shelves, editing Markdown, and creating or deleting notes; those saves and deletes write the pack immediately.
- `personal-os-mcp` exposes the read tools plus `upsert_note` and `delete_note`. MCP writes apply immediately: `upsert_note` returns the saved note; `delete_note` returns `{ "ok": true }` or `{ "ok": false }`. There is no `list_pending` tool.
- Capture syncs notes to the companion with last-write-wins on `updated` when `127.0.0.1:8787` is reachable. Zip export remains the plugin install path. HTTP sync, PUT, and DELETE apply immediately. Deleting a note in capture sends a best-effort `DELETE /notes/:id`, so it stays deleted while the companion is up. A note deleted while the companion was down is not inferred from a missing id and returns on the next sync; remove it in the desktop desk or with `DELETE /notes/:id`. Sync keeps each note's `created`, skips identical notes instead of rewriting them, and `personal-os-mcp` now reloads when the pack changes on disk.
- Download pack now saves `personal-os-plugin.zip`, a plugin bundle with the pack at `plugin/personal-os`.
- Install guide in the capture app and `INSTALL.md` in the zip for Claude Code, Cursor, and Codex / ChatGPT desktop.
- Import plugin merges a plugin zip or an older `personal-os.zip` after a summary.
- Optional `_meta/shelves.json` stores shelf names, descriptions, and colors; the server ignores it and pack `version` stays 1.
- Default `work` and `personal` shelves in the capture desk and ledger.
- Longer dictation keep-alive so pauses can continue without losing earlier transcript text.
- MCP/HTTP shelf listing includes empty on-disk shelf folders.
- `reload_pack` MCP tool and `POST /reload` HTTP endpoint to re-read an unpacked pack after export.

## [0.1.0] - 2026-09-04

### Added

- Browser-local capture, editing, deletion, and persistence for Personal OS notes.
- Browser SpeechRecognition capture with type/paste fallback.
- Downloadable `personal-os.zip` containing atomic Markdown notes and a version 1 manifest.
- Browser-safe pack types, parsing, serialization, manifest generation, and deterministic keyword/shelf search.
- Node filesystem pack loading with corrupt-note isolation.
- Read-only MCP tools: `list_shelves`, `search_context`, and `get_note`.
- Optional read-only HTTP endpoints for health, shelves, search, and note retrieval.
- Fixture pack and automated workspace test suites.
