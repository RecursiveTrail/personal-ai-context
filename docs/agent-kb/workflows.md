# Workflows

Step-by-step procedures live in [`docs/development.md`](../development.md). This file is a map of the loops agents hit most often.

## Capture → pack → MCP

Plugin / Node MCP path (no Paiku required):

1. Run capture: `npm run dev -w @personal-os/capture`
2. Save notes. **Import PDF** fills the note field from a text-layer PDF; review it, then save. The PDF is not stored, and scanned pages are not read. Details: [`apps/capture/README.md`](../../apps/capture/README.md).
3. **Download pack** saves `personal-os-plugin.zip`. Unzip it. The pack is `plugin/personal-os/` (shelves + `_meta/`). The outer folder is the local marketplace. **Install guide** in the app, and `INSTALL.md` in the zip, cover Claude Code, Cursor, and Codex / ChatGPT desktop. **Import plugin** merges that zip, or an older `personal-os.zip`, after a summary. A pack without `_meta/shelves.json` adds missing shelves only; it does not rename shelves already in the browser.
4. For local development, build and run MCP against a pack path (or use fixtures):

```sh
npm run build -w @personal-os/pack-core
npm run build -w @personal-os/context-mcp
npm run dev -w @personal-os/context-mcp -- --pack ./fixtures/personal-os
```

5. Point the MCP client at the same server + `--pack` path; reload the client after config changes
6. Without Paiku, browser storage does not update the unpacked plugin folder — re-export and replace that folder when notes change, then restart or `reload_pack`

Details: root [`README.md`](../../README.md), [`docs/mcp-and-api.md`](../mcp-and-api.md).

## Capture ↔ Paiku sync

When Paiku is running (`npm run dev:paiku-native`, `npm run tauri:dev -w @personal-os/desktop`, or an installed `/Applications/Paiku.app`):

1. Capture shows **Companion online** when `http://127.0.0.1:8787/health` succeeds; otherwise **Offline (local only)**.
2. On load and window focus, capture `POST`s `localStorage` notes to `/sync` and replaces the browser store with the merged list.
3. Merge is last-write-wins on `updated`. Equal timestamps take the incoming note only when content differs; identical notes are not rewritten. `created` is kept from the first copy stored. Notes only on the companion stay.
4. HTTP sync / PUT / DELETE and MCP `upsert_note` / `delete_note` all apply to the on-disk pack immediately (no approval queue).
5. Capture deletes send best-effort `DELETE /notes/:id` when Paiku is up. A delete while Paiku was down is not inferred from a missing id and can return on the next sync — remove it in the desk or with `DELETE /notes/:id`.
6. Zip export remains the plugin install path for `apps/context-mcp`. For Cursor against Paiku’s pack, use **Connect MCP** (native Connect surface or Tauri `#/connect`) for resolved `personal-os-mcp` + pack paths.
7. **One Paiku only** — do not run native + Tauri together; they share `~/.paiku/` and fight for `:8787`.

Details: [`apps/capture/README.md`](../../apps/capture/README.md#paiku-companion-sync), [`docs/mcp-and-api.md`](../mcp-and-api.md#desktop-companion-paiku).

## Paiku Skills and Terminal workspace

Before changing Terminal / Ghostty / chrome, read **[`paiku-terminal.md`](paiku-terminal.md)**. Prefer implementing on **`apps/paiku-native`** for macOS. Slice requirements: [`2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md`](../superpowers/specs/2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md).

1. **Skills:** Markdown under `<pack>/skills/*.md` (frontmatter + body). Native UI: explorer on `skills/` + read-only MD preview (`ui/browse.rs` / `ui/skills.rs`). No New/Save/Delete/Link/Unlink chrome. Auto-symlink (`Host::auto_link_skills_to_agents`) into `~/.claude/skills`, `~/.cursor/skills`, `<workspace>/.cursor/skills`, `~/.agents/skills` on launch/pack change. Edit from Terminal.
2. **Shelves:** Explorer on the pack root + read-only MD preview for note files (`ui/shelves.rs`). No in-app note CRUD toolbars. Edit from Terminal. Empty shelves stay hidden at the pack layer until they have notes.
3. **Terminal workspace:** **Open…** / **Clear** via File menu. Active tab gets `cd`; new tabs inherit workspace (**File → New Terminal Tab** / ⌘T). **File → Close Tab** / ⌘W closes preview first else Terminal tab; closing the **last** session tab recreates a default tab (never 0 panes / never Quit). While Terminal is focused, typing always reaches Ghostty/TermView even after opening a preview (always-forward key monitor). Open uses a **sheet** (not blocking `runModal`) and must **`show_route(Terminal)`** so header + tree reflect without an extra Terminal click. **Restore Previous Session…** (⌘⇧O) is always enabled and opens the Claude session picker (see [`paiku-claude-sessions.md`](paiku-claude-sessions.md)). **Go to File…** (⌘P) Quick Open (`ui/quick_open.rs` + host `index_workspace_files`) — ignore `.git`/`node_modules`/`target`, caps 2000/50, Enter/Open confirm, Esc/Cancel dismiss; empty-state if no folder.
3a. **Agent restore:** **Paiku → Install Agent Hooks…** writes Paiku-owned hooks for agents on PATH (Claude / Codex / Cursor CLI; skip missing). Hooks → `~/.paiku/<agent>-hook-sessions.json`; Paiku merges onto tabs (`PAIKU_TAB_ID` / cwd) into `session.json`. Prefs `autoResumeAgentSessions`: **on** → after shell ready inject resume once (`claude --resume` / `codex resume` / `cursor-agent --resume`); **off** → layout only. ⌘⇧O follows the same pref. Details: [`paiku-terminal.md`](paiku-terminal.md) §9a; requirements [`2026-12-08-paiku-native-agent-restore-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-agent-restore-requirements.md).
4. **Explorer / preview:** Always available on Terminal with **Collapse/Expand** on the explorer (no Tree nav). Terminal Collapse control must stay on the Terminal **root**, not a hidden toolbar. Preview when open-file tabs exist — **multi-file tab strip** with **per-tab ×** (no trailing global Close Preview; ⌘P or tree add/focus; no duplicates; close last → no-preview; **reveal/select in outline**; persist `openPreviews`/`activePreview` in `session.json`). Body: **`*.md` → Markdown preview mode** by default; otherwise **line gutter + syntect** (`preview_highlight` / `preview_text`; editor theme; Prefs Save reapplies; large-file cap) on Terminal and Skills/Shelves. Path refs via preview **Add to Terminal** / **Copy location** (no terminal-tab-strip **Add ref**). Cap tree listing ~400; skip heavy dirs. Outline select → direct `msg_send!` (never `performSelector` for void). Drag-resize Terminal tree|preview|terminal and Skills/Shelves explorer|preview; fractions in `~/.paiku/paiku-terminal.json`.
5. **macOS product grid:** `PtyHub` + `libghostty-vt` + AppKit `TermView` in `paiku-native` (`term_view.rs` / `ghostty_vt.rs`; GhosttyKit Metal surface **deleted** for 0.4.16). Splitters sit on the window content view above the term grid; Prefs theme Save applies to TermView. Tauri `terminal_workbench` / WKWebView hide path is **reference only** — do not extend that overlay war for the rewrite. Specs: [`2026-12-08-paiku-native-libghostty-vt-terminal-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-libghostty-vt-terminal-requirements.md), [`2026-12-09-paiku-native-remove-ghostty-metal-requirements.md`](../superpowers/specs/2026-12-09-paiku-native-remove-ghostty-metal-requirements.md).

## Change the pack contract

1. Start with a failing focused test in `pack-core`
2. Smallest implementation fix; keep browser entry safe (`/parse` and `/node` for gray-matter / `node:*`)
3. Update `fixtures/personal-os` and [`docs/pack-format.md`](../pack-format.md)
4. Note compatibility impact in `CHANGELOG.md`
5. Run pack-core tests, then `npm test` / `npm run build`

Full checklist: [Change the pack contract with TDD](../development.md#change-the-pack-contract-with-tdd).

## Add a default shelf

Custom on-disk shelves need no code. UI defaults require `DEFAULT_SHELVES`, fixture note + manifest, UI confirmation, pack-format/docs/changelog, then full test/build.

Full checklist: [Add a default shelf](../development.md#add-a-default-shelf).

## Add an MCP operation

1. Implement + test in `packService.ts`
2. Register in `mcpTools.ts` (+ tests); add HTTP parity in `httpApi.ts` if intended
3. Update [`docs/mcp-and-api.md`](../mcp-and-api.md) and `apps/context-mcp/README.md`
4. If pack semantics change, update `pack-core` first

Full checklist: [Add an MCP operation](../development.md#add-an-mcp-operation).

## After the work

If the change was substantive, ask before updating agent docs — see [`keeping-docs-current.md`](keeping-docs-current.md). If the user already asked to keep agent docs current, update `AGENTS.md` / `docs/agent-kb/` in the same turn.
