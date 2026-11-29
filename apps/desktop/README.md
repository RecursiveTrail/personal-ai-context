# Chit

The local consciousness layer and MCP runtime for personal AI agents.

Tauri companion for one on-disk Personal OS pack. The window is a desk for browsing shelves and editing notes. Rust keeps an in-memory index, writes version 1 Markdown, and serves localhost HTTP. Agents talk to the separate `personal-os-mcp` binary.

Pack format matches [docs/pack-format.md](../../docs/pack-format.md). Tool and route shapes are in [docs/mcp-and-api.md](../../docs/mcp-and-api.md#desktop-companion).

## Run

From the repository root, with Node.js 20+ and a stable Rust toolchain (see the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)):

```sh
npm install
npm run tauri:dev -w @personal-os/desktop
# or: npm run build:desktop
```

Cargo output defaults to `$TMPDIR/personal-os-desktop-target` (not `src-tauri/target`). That avoids macOS AppleDouble `._*` sidecars on exFAT checkouts, which break Tauri’s permission codegen. Override with `CARGO_TARGET_DIR` if you want.

The app uses `~/.personal-os/personal-os` (`%USERPROFILE%\.personal-os\personal-os` on Windows). The first launch creates that directory and the default shelf folders: `preferences`, `routines`, `ai-collaboration`, `goals`, `work`, and `personal`. HTTP listens on `127.0.0.1:8787`.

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

- **Home** (`#/`) — full-window three-column desk.
- **Connect MCP** (`#/connect`) — full page with copyable Cursor `mcpServers` JSON for this install.
- **Terminal** (`#/terminal`) — multi-tab interactive shell (defaults to user home cwd, or the selected workspace folder for new tabs). Sessions survive navigating to Home / Connect MCP; quitting Chit ends them. Same trust model as a local terminal (no command sandbox).

Home has three columns:

- **Shelves.** “All notes” plus one entry per shelf.
- **Notes.** Titles in the selected shelf, and **New note**.
- **Editor.** Title, shelf, comma-separated tags, and Markdown body. **Save** writes the pack immediately. **Delete** asks for confirmation, then removes the note immediately. An empty title or shelf cannot be saved.

Terminal workspace and theme:

- **File → Open Folder…** (`⌘O` on macOS, `Ctrl+O` on Windows/Linux) picks a workspace folder for **new** terminal tabs; existing sessions keep their working directory. When no workspace is set (or the saved path is missing), new tabs start in the user home directory.
- **Clear workspace** on the Terminal status strip clears the saved folder so new tabs start in user home again (the strip shows the active workspace path, or `Home` when unset).
- **Theme** on the Terminal status strip toggles a panel with presets (**Default**, **Solarized Dark**, **Monokai**; manual edits switch to **Custom**), font family, font size (`10`–`32`), and foreground, background, and cursor colors, applied live to all open tabs.
- Terminal preferences (workspace folder, theme, and view toggles) persist at `~/.personal-os/chit-terminal.json` (`%USERPROFILE%\.personal-os\chit-terminal.json` on Windows), outside the Personal OS pack.

Minimal chrome and View menu:

- The app header is a compact nav only (Home, Connect MCP, Terminal); the brand block and tagline are gone. The Terminal route uses a compact single-row strip for tabs, the active workspace/cwd, and actions (Theme, Clear workspace).
- **View** menu checkboxes **Show App Header**, **Show Terminal Header**, and **Show Explorer Panel** toggle each region live. Their state is saved under `view` (`showAppHeader`, `showTerminalHeader`, `showExplorerPanel`) in `chit-terminal.json` and stays in sync with the menu through the `terminal://view-prefs` event.

Explorer and skills:

- The Terminal route has a fixed-width Explorer panel on the right with two tabs: **Skills** and **Files**. **Files** is a placeholder for a future file viewer.
- **Skills** lists, searches (title, slug, tags), creates, edits, and deletes skills. Skills are Markdown files at `<pack>/skills/<slug>.md` (so they follow the pack path and travel with the pack folder) with `title`, `tags`, `created`, and `updated` frontmatter and the skill guidance as the body. The folder is created on first use with a seed `writing-skills-guideline.md`. Creating a skill whose slug is taken appends a numeric suffix. Unparseable skill files are skipped and the rest still list. `skills/` is not a shelf; its files are not notes and are not served over MCP or HTTP.
- Clicking a skill inserts `/skill <slug>` plus a newline into the active terminal tab through the same path as typed input (via bracketed paste, so it lands at the prompt and you press Enter to run it). With no active terminal tab, the panel shows an inline error and inserts nothing.

Desk edits and MCP writes both land in the pack immediately. A leftover `_meta/pending/` directory from older builds is ignored; the note scanner skips `_meta/`.

## Cursor MCP

Chit shows this snippet on **Connect MCP** (`#/connect`) (paths filled for this install).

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
