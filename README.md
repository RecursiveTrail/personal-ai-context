# Paiku

**Paiku** is a local AI workbench: a desktop app for your personal context pack, plus a terminal, skills, and MCP so agents can read and write that context on your machine.

It is not a chat app. Notes live as Markdown shelves on disk (`~/Paiku` by default). You edit them in Paiku, run CLIs in its terminal, and connect Cursor / Claude Code / similar tools over MCP.

This GitHub repository (`RecursiveTrail/personal-ai-context`) also contains the shared **Personal Context OS** pack format, a browser capture app, and a Node MCP server used for plugin-zip workflows.

Requires **macOS** for the Paiku desktop app (Apple Silicon builds are published today). Node.js 20+ is only needed if you develop from source or use the capture/plugin path.

---

## What Paiku is

| Piece | Role |
|-------|------|
| **Shelves & notes** | Personal preferences, routines, goals, work context — grouped in folders (shelves), edited as Markdown |
| **Skills** | Short agent instructions under `<pack>/skills/`; optional **Link to…** symlink into an agent’s skills folder |
| **Terminal** | Multi-tab local shell (file tree + preview) so agent CLIs stay next to your context |
| **Connect MCP** | Copy a setup prompt (or Cursor JSON) so tools talk to `personal-os-mcp` against your pack |
| **Local sync HTTP** | Optional: browser capture app syncs notes to Paiku at `127.0.0.1:8787` |

Everything stays on your machine. No account. Pack format is version 1 Markdown — see [docs/pack-format.md](docs/pack-format.md).

---

## Install (macOS)

Release builds are ad-hoc signed (not Apple-notarized). Prefer the CLI installer so Gatekeeper does not report the app as “damaged”:

```sh
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.sh | bash
```

That downloads the latest matching DMG, installs **`/Applications/Paiku.app`**, clears quarantine, and launches Paiku.

Optional:

```sh
PAIKU_VERSION=0.2.0 curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.sh | bash
```

If you already copied the app from a DMG:

```sh
xattr -cr /Applications/Paiku.app && open -a Paiku
```

Releases: [github.com/RecursiveTrail/personal-ai-context/releases](https://github.com/RecursiveTrail/personal-ai-context/releases)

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
4. **Connect MCP** (`#/connect`) — copy the setup prompt into Claude Code / Cursor CLI / Antigravity, or expand the Cursor `mcpServers` JSON. Point `--pack` at `~/Paiku` (or your chosen pack).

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
