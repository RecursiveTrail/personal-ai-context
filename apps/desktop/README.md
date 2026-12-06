# Paiku

Local AI workbench and personal context layer for agents.

Paiku is a Tauri desktop app around one on-disk Personal OS pack: shelves and notes, skills, a multi-tab terminal, and MCP connect. Rust keeps an in-memory index, writes version 1 Markdown, and serves localhost HTTP (`127.0.0.1:8787`). Agents talk to the bundled `personal-os-mcp` binary.

Pack format: [docs/pack-format.md](../../docs/pack-format.md). Tools and routes: [docs/mcp-and-api.md](../../docs/mcp-and-api.md#desktop-companion). Product overview: [root README](../../README.md).

## What you get

| Surface | What it does |
|---------|----------------|
| **Shelves** | Browse and edit Markdown notes grouped by shelf (only shelves with notes appear) |
| **Skills** | Create/edit skills under `<pack>/skills`; **Link to…** / **Unlink** for agent skill folders |
| **Terminal** | Multi-tab PTY. On macOS: GhosttyKit Metal when vendored, else NSView (web xterm is a lazy fallback only; hide native for app modals via `chromeObscured` / `.modalBackdrop`). Agent invariants: [docs/agent-kb/paiku-terminal.md](../../docs/agent-kb/paiku-terminal.md). Tabs, tree, preview, and themes stay in the page. File-tree Copy Path / Reveal, clipboard access in Preferences → Settings, and preview selection → `path:lines` Add/Copy (default launch route) |
| **MCP** | Copyable setup prompt for Claude / Cursor CLI / Antigravity; Cursor JSON secondary |
| **Updates** | **Paiku → Check for Updates…** against GitHub Releases |

Default pack root: **`~/Paiku`**. Config: `~/.paiku/paiku.json` (and `paiku-terminal.json`). Legacy `~/.personal-os/` paths are still reused when present.

## Install

Release builds are unsigned/ad-hoc. Prefer the CLI installers so OS warnings are handled consistently.

**macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.sh | bash
```

**Linux (x86_64)**

```sh
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku-linux.sh | bash
```

**Windows (x64, PowerShell)**

```powershell
irm https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.ps1 | iex
```

Optional version pin: `PAIKU_VERSION=x.y.z` (Unix) or `$env:PAIKU_VERSION='x.y.z'` (Windows). Full install notes are in the [root README](../../README.md#install).

If you still have **Chit** installed, do not use its in-app updater for the Paiku rename — run the macOS CLI installer above (it removes `/Applications/Chit.app`).

## How to use

1. **Launch** — pack at `~/Paiku` (created if needed). Change it with **File → Change Pack Folder…**; reveal it with **View → Open Pack Folder**.
2. **Terminal** (`#/terminal`) — open a workspace with **File → Open Terminal Folder…**; run agent CLIs; drag splitters to resize tree / preview / terminal; right-click the file tree for **Copy Path**, **Copy Absolute Path**, or Reveal in Finder / File Explorer / Open Containing Folder; select text in the terminal to copy/paste with Cmd/Ctrl+C/V (C without a selection still interrupts; clipboard access is Preferences → Settings); select code in the preview to **Add to Terminal** or **Copy** as `path:lines`.
3. **Shelves** (`#/shelves`) — **Create note** / **New shelf**; empty shelves stay hidden until they have a note. **Save** writes immediately.
4. **Skills** (`#/skills`) — write Markdown skills; **Link to…** symlinks into another tool’s skills directory.
5. **MCP** (`#/connect`) — copy the setup prompt (or Cursor `mcpServers` JSON) pointing `personal-os-mcp` at your pack.

Desk edits and MCP writes both land in the pack immediately. Capture can sync over `http://127.0.0.1:8787` when Paiku is running.

```sh
curl -s http://127.0.0.1:8787/health
# {"ok":true,"notes":N}
```

## Develop from source

Node.js 20+ and a stable Rust toolchain ([Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)):

```sh
npm install
npm run tauri:dev -w @personal-os/desktop
# or: npm run build:desktop
```

Cargo output defaults to `$TMPDIR/personal-os-desktop-target` (avoids AppleDouble `._*` on exFAT checkouts). Override with `CARGO_TARGET_DIR` if needed.

```sh
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml
cargo build --bin personal-os-mcp --manifest-path apps/desktop/src-tauri/Cargo.toml
```

Debug `personal-os-mcp` lives under `$TMPDIR/personal-os-desktop-target/debug/` when using the default target dir. It requires `--pack`. After external pack writes, call `reload_pack`. The Tauri process watches the pack (250ms debounce, full reload).

### Desk routes

| Route | Purpose |
|-------|---------|
| `#/terminal` | Default — multi-tab PTY; themed tree + preview; path copy/reveal; block cursor + clipboard; draggable panes; selection line refs |
| `#/shelves` | Shelves and notes |
| `#/skills` | Pack-backed skills |
| `#/connect` | MCP setup prompt + Cursor JSON |

Menus: **File → Change Pack Folder…**, **Open Terminal Folder…**; **View → Open Pack Folder**; **Paiku → Check for Updates…**, then **Preferences…** (Workbench / Editor / Terminal themes; Help menu on non-macOS).

On macOS, when a newer release includes a matching DMG (`aarch64` / `x86_64`, else `universal`), the dialog can **Download** then **Install & Restart**. Unpackaged builds and non-macOS can still open the release page.

### Cursor MCP

Connect leads with a copyable agent prompt; JSON fallback (paths filled in-app):

```json
{
  "mcpServers": {
    "personal-os": {
      "command": "/ABS/PATH/to/personal-os-mcp",
      "args": [
        "--pack",
        "/ABS/PATH/to/Paiku"
      ]
    }
  }
}
```

Stdout is the MCP stream. Diagnostics go to stderr.

Read tools: `list_shelves`, `search_context`, `get_note`, `reload_pack`. Writes: `upsert_note`, `delete_note` (immediate).

### Capture sync

Capture `POST`s notes to `http://127.0.0.1:8787/sync`. Newer `updated` wins; deletes use `DELETE /notes/:id` when Paiku is up. Zip export remains the plugin path for `apps/context-mcp`.

### Branding

App icon source: `src-tauri/app-icon-source.png`. Regenerate:

```sh
npx tauri icon src-tauri/app-icon-source.png --output src-tauri/icons
```
