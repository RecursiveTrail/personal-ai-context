# Chit

The local consciousness layer and MCP runtime for personal AI agents.

Tauri companion for one on-disk Personal OS pack. The window is a desk for browsing shelves and editing notes. Rust keeps an in-memory index, writes version 1 Markdown, and serves localhost HTTP. Agents talk to the separate `personal-os-mcp` binary.

Pack format matches [docs/pack-format.md](../../docs/pack-format.md). Tool and route shapes are in [docs/mcp-and-api.md](../../docs/mcp-and-api.md#desktop-companion).

## Install (macOS)

Chit release DMGs are ad-hoc signed (not Apple-notarized). Finder installs often show **“Chit is damaged”**; use the CLI installer instead — it copies into `/Applications` and clears quarantine:

```sh
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-chit.sh | bash
```

Pin a version with `CHIT_VERSION=0.1.9` (optional). Requires `curl`, `hdiutil`, `ditto`, and `python3` (stock on macOS).

## Run

From the repository root, with Node.js 20+ and a stable Rust toolchain (see the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)):

```sh
npm install
npm run tauri:dev -w @personal-os/desktop
# or: npm run build:desktop
```

Cargo output defaults to `$TMPDIR/personal-os-desktop-target` (not `src-tauri/target`). That avoids macOS AppleDouble `._*` sidecars on exFAT checkouts, which break Tauri’s permission codegen. Override with `CARGO_TARGET_DIR` if you want.

On first launch, Chit asks you to **choose a pack folder** (that folder is the pack root). The path is saved in `~/.personal-os/chit.json`. If you already have a legacy pack at `~/.personal-os/personal-os`, Chit reuses it and persists that path. Shelf folders are created when you save notes into them — empty default shelves are not pre-created. HTTP listens on `127.0.0.1:8787`.

```sh
curl -s http://127.0.0.1:8787/health
```

A healthy process returns `{"ok":true,"notes":N}`.

Rust tests and the MCP binary:

```sh
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml
cargo build --bin personal-os-mcp --manifest-path apps/desktop/src-tauri/Cargo.toml
```

`cargo test` checks parse, store, sync, HTTP, and MCP behavior. It does not record timings. Reads after load use the in-memory index; a cold start for a few hundred notes is intended to land around half a second.

The debug binary is under `$TMPDIR/personal-os-desktop-target/debug/personal-os-mcp` when using the default target dir. It requires `--pack` and loads its own index. After capture or another process writes the pack, call `reload_pack`. The Tauri process watches the directory itself (250ms debounce, then a full reload).

## Desk

Hash routes and a capture-aligned topbar:

| Route | Purpose |
|-------|---------|
| `#/terminal` | Default launch route — multi-tab PTY; workspace file tree + preview |
| `#/shelves` | Shelves and notes desk |
| `#/skills` | Pack-backed skills under `<pack>/skills` (create/edit/preview Markdown) |
| `#/connect` | Copyable setup prompt for Claude / Cursor CLI / Antigravity; Cursor JSON is secondary |

- **Terminal** (`#/terminal`) — default on launch; multi-tab interactive shell. Sessions survive navigating away; quitting Chit ends them. Same trust model as a local terminal (no command sandbox).
- **Shelves** (`#/shelves`) — full-window three-column desk.
- **Skills** (`#/skills`) — list/create/edit/delete Markdown skills with Edit | Preview. **Link to…** creates a symlink of a skill into a folder you pick (for example an agent skills directory); **Unlink** removes that symlink only. Skills are not shelves and do not change the pack-format contract for notes.
- **Connect MCP** (`#/connect`) — full page with a copyable setup prompt for Claude / Cursor CLI / Antigravity; Cursor `mcpServers` JSON remains under a collapsed section.

## Updates

**Chit → Check for Updates…** (below About on macOS; Help on other platforms) queries the public GitHub Releases latest API for this repo (no gist, no silent install). A quiet check also runs once on launch and may show a dismissible banner.

On macOS, when a newer release includes a matching DMG (`aarch64` / `x86_64`, else `universal`), the dialog offers **Download**, then **Install & Restart**. Cancel during download aborts the request and deletes the partial file. Install uses a detached post-exit helper: Chit saves restart state, exits, then the helper mounts the DMG, replaces the running `.app`, and relaunches. After relaunch, Chit restores the prior route and recreates terminal tabs (title + cwd only — no scrollback or running processes).

Unpackaged builds (`tauri:dev`) and non-macOS can still report an update and open the release page; in-app replace requires a packaged `.app`.

Shelves desk has three columns:

- **Shelves.** “All notes” plus shelves that contain at least one note (`skills/` and `_meta/` are never listed).
- **Notes.** Titles in the selected shelf, and **New note**.
- **Detail.** When nothing is selected, an explainer describes shelves and offers **Create note** / **New shelf** (plus suggested shelf chips). Otherwise: title, shelf, tags, Markdown body. **Save** writes immediately. **Delete** asks for confirmation. An empty title or shelf cannot be saved.

Menus and folders:

- **View → Open Pack Folder** reveals the current pack root (notes + `skills/`) in the OS file manager.
- **File → Change Pack Folder…** picks a new pack root and persists it in `chit.json`.
- **File → Open Terminal Folder…** (`⌘O` / `Ctrl+O`) sets the terminal workspace folder (not the pack). The **active** tab receives a shell `cd`; **new** tabs start in that folder. When no workspace is set (or the saved path is missing), new tabs start in the user home directory.
- On Terminal, the topbar shows the open folder name (or `Home`) and browser-style session tabs.
- With a workspace open, the left **file tree** lists files and folders (skipping heavy dirs such as `node_modules` and `.git`). Click a file for a split read-only preview; `.md` is rendered as Markdown.
- **File → Preferences…** (⌘,) opens terminal theme settings (default **Soft / Catppuccin Latte**, plus Solarized Dark and Monokai).
- Terminal preferences persist at `~/.personal-os/chit-terminal.json`; pack path and skill links persist at `~/.personal-os/chit.json`.

Desk edits and MCP writes both land in the pack immediately. A leftover `_meta/pending/` directory from older builds is ignored; the note scanner skips `_meta/`.

## Cursor MCP

Chit shows this snippet on **Connect MCP** (`#/connect`) (paths filled for this install).

Connect leads with a copyable agent prompt; the JSON below is the Cursor settings fallback (paths filled in-app).

Point `personal-os-mcp` at the companion pack, or at any version 1 directory such as `fixtures/personal-os`:

```json
{
  "mcpServers": {
    "personal-os": {
      "command": "/ABS/PATH/to/personal-os-mcp",
      "args": [
        "--pack",
        "/ABS/PATH/to/.personal-os/personal-os"
      ]
    }
  }
}
```

Stdout is the MCP stream. Diagnostics go to stderr.

Read tools match the Node server: `list_shelves`, `search_context`, `get_note`, and `reload_pack`. There is no `list_pending` tool.

Writes apply immediately:

- `upsert_note` with `{ "id"?, "title", "shelf", "body", "tags"? }` creates a note when `id` is omitted and updates when `id` is set. The return value is the saved note object (`id`, `title`, `shelf`, `tags`, `created`, `updated`, `body`, `path`). Omit `tags` on an update to keep the tags already on that note. An empty title or shelf is a tool error.
- `delete_note` with `{ "idOrPath" }` returns `{ "ok": true }` when the note was removed and `{ "ok": false }` when it was not found. An empty `idOrPath` is a tool error.

## Capture sync

With the companion up, the capture app `POST`s its `localStorage` notes to `http://127.0.0.1:8787/sync`. HTTP writes apply immediately. Each id keeps the note whose `updated` timestamp is newer (equal timestamps take the incoming note only when the content differs; identical notes are not rewritten). `created` is kept from the first copy stored. Notes that exist only on the server stay. Deleting a note in capture sends a best-effort `DELETE /notes/:id` when the companion is up. A delete made while the companion was down is not sent and the note returns on the next sync; delete it in the desk or with `DELETE /notes/:id` once the companion is up. Zip export remains the plugin install path for `apps/context-mcp`.

## Branding

App icon source: `src-tauri/app-icon-source.png`. Regenerate platform icons with:

```sh
npx tauri icon src-tauri/app-icon-source.png --output src-tauri/icons
```
