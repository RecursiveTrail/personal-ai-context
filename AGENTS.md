# AGENTS.md — Personal Context OS

Personal Context OS captures preferences, routines, goals, and AI collaboration guidance as a portable Markdown pack. Agents query that pack over MCP or HTTP. Version 1 is local-only: the capture app stores notes in the browser until the user downloads `personal-os-plugin.zip`. That zip is a local plugin for Claude Code, Cursor, and Codex / ChatGPT desktop. The context server is inside it and reads `plugin/personal-os/`. Import merges that zip, or an older pack-only zip, back into the browser after a summary. Optionally, `apps/desktop` ships as **Paiku** — the local consciousness layer and MCP runtime for personal AI agents — a Tauri companion that owns an on-disk pack, serves write-capable Rust MCP (`personal-os-mcp`), and syncs with capture over localhost.

## Read order

1. This file
2. [`docs/agent-kb/`](docs/agent-kb/README.md) for agent-facing guidance
3. **Before any Paiku Terminal / overlay / Ghostty / xterm change:** [`docs/agent-kb/paiku-terminal.md`](docs/agent-kb/paiku-terminal.md)
4. Existing product docs under [`docs/`](docs/) when you need contracts or deep detail

Do not treat this file or `docs/agent-kb/` as a second source of truth for pack format, MCP/HTTP, or architecture — link to and update the canonical docs instead.

## Repository map

| Path | Role |
|------|------|
| [`packages/pack-core`](packages/pack-core/README.md) | Shared pack types, parse/serialize, manifest, search, Node loader |
| [`apps/capture`](apps/capture/README.md) | React/Vite capture UI, `localStorage`, plugin zip export/import; syncs to Paiku at `127.0.0.1:8787` when online |
| [`apps/context-mcp`](apps/context-mcp/README.md) | stdio MCP server + optional read-only HTTP API; also bundled into the plugin zip |
| [`apps/desktop`](apps/desktop/README.md) | **Paiku** Tauri companion: on-disk pack, desk (`#/`), **Skills** (`#/skills`, `<pack>/skills`), **Terminal** (`#/terminal` with workspace file tree; macOS GhosttyKit Metal or NSView overlay), Connect MCP (`#/connect`), immediate MCP writes, localhost sync HTTP, Rust `personal-os-mcp` (read/write) |
| [`fixtures/personal-os`](fixtures/personal-os) | Version 1 example pack used by tests |

## Essential commands

```sh
npm install
npm test
npm run build
npm run build:desktop

npm run dev -w @personal-os/capture
npm run dev -w @personal-os/context-mcp -- --pack ./fixtures/personal-os
npm run tauri:dev -w @personal-os/desktop
```

Node.js 20+ (desktop also needs Rust and [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)). Prefer workspace-scoped commands (`-w @personal-os/...`) for focused work. See [`docs/development.md`](docs/development.md).

For Paiku Terminal work, set `CARGO_TARGET_DIR` to a local disk (default scripts use `$TMPDIR/personal-os-desktop-target`) and, when linking GhosttyKit, `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`. Details: [`docs/agent-kb/paiku-terminal.md`](docs/agent-kb/paiku-terminal.md).

## Hard rules

- **Local-first V1:** no accounts, hosted note storage, Drive/cloud sync, or embeddings/semantic search unless the user explicitly expands scope. Localhost Paiku sync (`127.0.0.1:8787`) is in scope — see [Capture ↔ Paiku sync](docs/agent-kb/workflows.md#capture--paiku-sync). Without Paiku, re-export the plugin zip to refresh an unpacked pack.
- **Pack format is the contract** between capture and server. Change it via TDD in `pack-core`, then fixtures, then consumers. Canonical spec: [`docs/pack-format.md`](docs/pack-format.md).
- Keep `@personal-os/pack-core` browser-safe; parsing/`node:*` stay behind `/parse` and `/node` entry points.
- Put shared server behavior in `packService.ts`; keep MCP and HTTP adapters thin.
- **Paiku native terminal (macOS):** default is GhosttyKit Metal when the vendored xcframework is present; otherwise NSView `TermView` over the Paiku PTY. Force TermView with `PAIKU_GHOSTTY=0`. Never a hidden web xterm underlay when native owns. App modals must hide the overlay (`chromeObscured` and/or `.modalBackdrop`) or the dialog paints underneath. Measure the **panes** box (not an empty abspos host) or agent TUIs get half-width. Full invariants: [`docs/agent-kb/paiku-terminal.md`](docs/agent-kb/paiku-terminal.md).
- **Do not silently break Terminal product features** while touching the grid: workspace Open/Clear + active-tab `cd`, file tree/preview, themes, clipboard prefs, pane splitters, multi-tab session lifecycle, restart snapshot, Skills, Connect MCP, or Capture sync.

## Doc hygiene (required)

After **substantive** work (features, APIs, pack format, architecture, or agent workflows), **ask** whether to update `AGENTS.md` and/or `docs/agent-kb/`.

- Do **not** update those files silently.
- Propose a short list of what would change, then wait for yes/no.
- Details: [`docs/agent-kb/keeping-docs-current.md`](docs/agent-kb/keeping-docs-current.md)

Exception: when the user explicitly asks to update agent docs (this file / `docs/agent-kb/`), do that update in the same turn.

## Canonical docs

- [Architecture](docs/architecture.md)
- [Pack format](docs/pack-format.md)
- [MCP and HTTP API](docs/mcp-and-api.md)
- [Development](docs/development.md)
- [Paiku terminal invariants (agent-kb)](docs/agent-kb/paiku-terminal.md)
- [Design spec](docs/superpowers/specs/2026-09-04-personal-context-os-design.md)
- [Plugin bundle design](docs/superpowers/specs/2026-10-21-plugin-bundle-design.md)
- [Changelog](CHANGELOG.md)
