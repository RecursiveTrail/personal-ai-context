# Paiku

Public page: [https://recursivetrail.github.io/paiku-app/](https://recursivetrail.github.io/paiku-app/). Capture is at `#capture`.

**Paiku** is a local AI workbench: a desktop app for your personal context pack, plus a terminal, skills, and MCP so agents can read and write that context on your machine.

It is not a chat app. Notes live as Markdown shelves on disk (`~/Paiku` by default). You edit them in Paiku, run CLIs in its terminal, and connect Cursor / Claude Code / similar tools over MCP.

This GitHub repository (`RecursiveTrail/paiku-app`) also contains the shared **Personal Context OS** pack format, a browser capture app, and a Node MCP server used for plugin-zip workflows.

Paiku desktop builds are published for **macOS** (Apple Silicon today), **Linux** (x86_64 AppImage), and **Windows** (x64). Node.js 20+ is only needed if you develop from source or use the capture/plugin path.

---

## What Paiku is

| Piece | Role |
|-------|------|
| **Shelves & notes** | Personal preferences, routines, goals, work context — grouped in folders (shelves), edited as Markdown |
| **Skills** | Short agent instructions under `<pack>/skills/`; optional **Link to…** symlink into an agent’s skills folder |
| **Terminal** | Multi-tab local shell (file tree + preview) so agent CLIs stay next to your context |
| **MCP** | Copy a setup prompt (or Cursor JSON) so tools talk to `personal-os-mcp` against your pack |
| **Local sync HTTP** | Optional: browser capture app syncs notes to Paiku at `127.0.0.1:8787` |

Everything stays on your machine. No account. Pack format is version 1 Markdown — see [docs/pack-format.md](docs/pack-format.md).

---

## Install

Release builds are unsigned/ad-hoc. Prefer the CLI installers so OS warnings are handled consistently.

**macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/paiku-app/main/scripts/install-paiku.sh | bash
```

**Linux (x86_64)**

```sh
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/paiku-app/main/scripts/install-paiku-linux.sh | bash
```

**Windows (x64, PowerShell)**

```powershell
irm https://raw.githubusercontent.com/RecursiveTrail/paiku-app/main/scripts/install-paiku.ps1 | iex
```

Optional version pin: `PAIKU_VERSION=x.y.z` (Unix) or `$env:PAIKU_VERSION='x.y.z'` (Windows).

Linux/Windows assets ship on releases built after the desktop release workflow lands; older tags may be macOS-only.

Releases: [github.com/RecursiveTrail/paiku-app/releases](https://github.com/RecursiveTrail/paiku-app/releases)

---

## How to use Paiku

### First launch

1. Open **Paiku**. It creates **`~/Paiku`** as your pack root (path stored in `~/.paiku/paiku.json`).
2. Use **File → Change Pack Folder…** if you want the pack somewhere else.
3. **View → Open Pack Folder** reveals the pack in Finder.

### Everyday flow

1. **Terminal** (`#/terminal`) — default home. Open a folder for the workspace (**File → Open Terminal Folder…**), run your agent CLIs, browse files in the side tree.
2. **Shelves** (`#/shelves`) — create notes in a shelf (e.g. `preferences`, `work`). Empty shelves stay hidden until they have a note. The empty detail pane explains shelves and offers **Create note** / **New shelf**.
3. **Skills** (`#/skills`) — write Markdown skills; **Link to…** symlinks one into another tool’s skills directory.
4. **MCP** (`#/connect`) — copy the setup prompt into Claude Code / Cursor CLI / Antigravity, or expand the Cursor `mcpServers` JSON. Point `--pack` at `~/Paiku` (or your chosen pack).

### Updates

**Paiku → Check for Updates…** (below About on macOS) checks GitHub Releases and can download/install the next macOS build.

### Capture browser (optional)

The Vite capture app can sync notes into a running Paiku over localhost. See [apps/capture/README.md](apps/capture/README.md). Zip export (`personal-os-plugin.zip`) remains the plugin path for agents that do not use Paiku.

---

## Develop from this repo

```sh
npm install
npm run tauri:dev -w @personal-os/desktop   # Paiku desktop
npm run dev -w @personal-os/capture         # browser capture
```

| Path | Role |
|------|------|
| [`apps/desktop`](apps/desktop/README.md) | **Paiku** (Tauri) |
| [`apps/capture`](apps/capture/README.md) | Browser capture + zip export/import |
| [`apps/context-mcp`](apps/context-mcp/README.md) | Node MCP / HTTP (plugin zip) |
| [`packages/pack-core`](packages/pack-core/README.md) | Shared pack types and search |
| [`fixtures/personal-os`](fixtures/personal-os) | Example pack for tests |

More detail: [AGENTS.md](AGENTS.md), [docs/architecture.md](docs/architecture.md), [docs/mcp-and-api.md](docs/mcp-and-api.md), [docs/development.md](docs/development.md), [CHANGELOG.md](CHANGELOG.md).
