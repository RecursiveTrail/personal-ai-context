# AGENTS.md — Personal Context OS

Personal Context OS captures preferences, routines, goals, and AI collaboration guidance as a portable Markdown pack. Agents query that pack over MCP or HTTP. Version 1 is local-only: the capture app stores notes in the browser until the user downloads `personal-os-plugin.zip`. That zip is a local plugin for Claude Code, Cursor, and Codex / ChatGPT desktop. The context server is inside it and reads `plugin/personal-os/`. Import merges that zip, or an older pack-only zip, back into the browser after a summary.

**Paiku** is the local consciousness layer and MCP runtime. On macOS the **default product path is the greenfield native app** (`apps/paiku-native` + `apps/paiku-host`): Rust + AppKit, Ghostty terminal, no Tauri/WKWebView UI. `apps/desktop` remains the **Tauri reference** for UX parity (and Linux/Windows until those ports exist). Both serve Capture sync at `127.0.0.1:8787` and ship `personal-os-mcp`.

## Read order

1. This file
2. [`docs/agent-kb/`](docs/agent-kb/README.md) for agent-facing guidance
3. **Before any Paiku Terminal / Ghostty / chrome change:** [`docs/agent-kb/paiku-terminal.md`](docs/agent-kb/paiku-terminal.md)
4. Existing product docs under [`docs/`](docs/) when you need contracts or deep detail

Do not treat this file or `docs/agent-kb/` as a second source of truth for pack format, MCP/HTTP, or architecture — link to and update the canonical docs instead.

## Repository map

| Path | Role |
|------|------|
| [`packages/pack-core`](packages/pack-core/README.md) | Shared pack types, parse/serialize, manifest, search, Node loader |
| [`apps/capture`](apps/capture/README.md) | React/Vite capture UI, `localStorage`, plugin zip export/import; syncs to Paiku at `127.0.0.1:8787` when online |
| [`apps/context-mcp`](apps/context-mcp/README.md) | stdio MCP server + optional read-only HTTP API; also bundled into the plugin zip |
| [`apps/paiku-host`](apps/paiku-host) | Shared Rust host library: pack store, `:8787` HTTP, skills, workspace_fs, session/hooks, terminal prefs |
| [`apps/paiku-native`](apps/paiku-native) | **macOS Paiku.app (greenfield):** Rust + AppKit, Ghostty panes, Shelves/Skills as pack explorers + read-only MD preview, MCP, menus, updater; no WKWebView |
| [`apps/desktop`](apps/desktop/README.md) | **Paiku Tauri reference:** on-disk pack, desk/Skills/Terminal/Connect; macOS hybrid workbench (parity source); Linux/Windows React+xterm |
| [`fixtures/personal-os`](fixtures/personal-os) | Version 1 example pack used by tests |
| [`.cursor/skills/paiku-*`](.cursor/skills) | Pipeline skills: `paiku-owner` → `paiku-dev` → `paiku-qa` → `paiku-pm` (parity gate + **drives to usable PASS**, no idle handoff) |

## Essential commands

```sh
npm install
npm test
npm run build
npm run build:desktop
npm run build:paiku-native

npm run dev -w @personal-os/capture
npm run dev -w @personal-os/context-mcp -- --pack ./fixtures/personal-os
npm run tauri:dev -w @personal-os/desktop          # Tauri reference
npm run dev:paiku-native                            # macOS native Paiku (preferred)
```

Node.js 20+ (desktop/native also need Rust; Tauri needs [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)). Prefer workspace-scoped commands (`-w @personal-os/...`) for focused work. See [`docs/development.md`](docs/development.md).

For **native** Paiku:

```sh
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${TMPDIR:-/tmp}/paiku-native-target}"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
```

For **Tauri** Terminal experiments, use `$TMPDIR/personal-os-desktop-target` and the same `DEVELOPER_DIR`. Details: [`docs/agent-kb/paiku-terminal.md`](docs/agent-kb/paiku-terminal.md).

**Do not run multiple Paiku builds at once** — they fight over `~/.paiku/` (session + terminal prefs) and `:8787`.

After copying a new binary into `/Applications/Paiku.app`, **always** `codesign --force --deep --sign - /Applications/Paiku.app` (and `xattr -cr`). Overwriting the Mach-O alone breaks the signature and Finder shows “Paiku can’t be opened”.

## Hard rules

- **Local-first V1:** no accounts, hosted note storage, Drive/cloud sync, or embeddings/semantic search unless the user explicitly expands scope. Localhost Paiku sync (`127.0.0.1:8787`) is in scope — see [Capture ↔ Paiku sync](docs/agent-kb/workflows.md#capture--paiku-sync). Without Paiku, re-export the plugin zip to refresh an unpacked pack.
- **Pack format is the contract** between capture and server. Change it via TDD in `pack-core`, then fixtures, then consumers. Canonical spec: [`docs/pack-format.md`](docs/pack-format.md).
- Keep `@personal-os/pack-core` browser-safe; parsing/`node:*` stay behind `/parse` and `/node` entry points.
- Put shared server behavior in `packService.ts`; keep MCP and HTTP adapters thin.
- **macOS product default = `apps/paiku-native`:** no WKWebView / React desktop UI / hide-webview Ghostty overlays. **Product Terminal (shipped 0.4.16):** `PtyHub` + **libghostty-vt** + AppKit **TermView** painter (`term_view.rs`) only — **no** GhosttyKit Metal `surface_*` / `PAIKU_GHOSTTY`. Measure the real panes box; never empty charcoal. UX parity over novelty (`paiku-pm`). Full invariants: [`docs/agent-kb/paiku-terminal.md`](docs/agent-kb/paiku-terminal.md).
- **Terminal layout reliability:** **Terminal splitters** sit on the window **content view** above the term grid (frame `hitTest`, ~10pt hit width) or explorer resize silently no-ops. Prefs theme Save applies to TermView colors. (Historical Metal `surface_*` reliability notes: [`2026-12-08-paiku-native-ghostty-reliability-requirements.md`](docs/superpowers/specs/2026-12-08-paiku-native-ghostty-reliability-requirements.md) — path **deleted** in native.)
- **libghostty-vt (shipped 0.4.15; sole engine):** Vendored **1.0.2** at `apps/paiku-native/vendor/ghostty-vt.xcframework`; `build.rs` static-links `libghostty-vt.a` only (`cfg(ghostty_vt)` — **no** GhosttyKit). `src/ghostty_vt.rs` → `VtTerminal`; `term_view.rs` paints from vt (PTY → `vt_write`; keys → PTY; resize winsize; per-tab free); `backend_name()` = `libghostty-vt`. **Scroll:** `scrollWheel:` + vt viewport/scrollback (wheel/trackpad history; follow-bottom; type/paste snap). Specs: [`docs/superpowers/specs/2026-12-08-paiku-native-libghostty-vt-terminal-requirements.md`](docs/superpowers/specs/2026-12-08-paiku-native-libghostty-vt-terminal-requirements.md), [`docs/superpowers/specs/2026-12-08-paiku-native-vt-terminal-scroll-requirements.md`](docs/superpowers/specs/2026-12-08-paiku-native-vt-terminal-scroll-requirements.md), remove-Metal: [`docs/superpowers/specs/2026-12-09-paiku-native-remove-ghostty-metal-requirements.md`](docs/superpowers/specs/2026-12-09-paiku-native-remove-ghostty-metal-requirements.md).
- **Open folder must not ANR:** sheet `beginSheetModalForWindow` (not `runModal` while Ghostty ticks); clone `focused_tab_id` before `inject_to_focused` (Mutex deadlock); cap tree entries (~400). File tree = **`NSOutlineView` Inset** style (`ui/file_tree.rs`) — **not** `SourceList` (SourceList is view-based-only and crashes cell-based expand). Open shows the tree with the **folder basename** as a header above it. Outline selection / void AppKit actions must use direct `msg_send!` — never `performSelector:withObject:` (ARM64 UB → silent no-op). **Defer** outline select handlers onto `DispatchQueue::main()` (do not open/reveal/expand synchronously inside `selectionDidChange:`). Preview right-click: Add to Terminal / **Copy location** (`path:lines`). Cmd+V paste is handled by Paiku (never forward to Ghostty without clipboard callbacks). Chrome tokens: `ui/tokens.rs` / [`docs/agent-kb/paiku-design-tokens.md`](docs/agent-kb/paiku-design-tokens.md).
- **⌘P Go to File (Quick Open):** **File → Go to File…** (⌘P) opens a floating panel over Terminal (`ui/quick_open.rs`). Index via `paiku-host` `index_workspace_files` — skip `.git/` / `node_modules/` / `target/` (and peers), cap ~2000 indexed / ~50 shown; re-index on each open. Filter + ↑/↓; **Enter** / **Open** confirm; **Esc** / **Cancel** dismiss (field-editor `doCommandBySelector` + key monitor — do not rely on button keyEquivalent alone). No workspace → empty-state in panel (still discoverable). Confirm opens into the Terminal **preview tab strip** (multi-file; **per-tab ×**; no duplicate tabs; tree select add/focus; close last → no-preview). First-responder on search: typed `makeFirstResponder` (Bool), never void `becomeFirstResponder`.
- **Work-experience UX (0.4.8):** Terminal + Skills/Shelves previews use **line-number gutters** + read-only **syntect** highlight (`paiku-host` `preview_highlight` → `ui/preview_text.rs`; editor-theme palette; Prefs Save reapplies; cap ~256 KiB / 4000 lines; no WKWebView). **`*.md` / `*.markdown` / `*.mdx`** open **Markdown preview mode** by default (`set_markdown_preview`). Opening/focusing a preview path **reveals/selects** it in the Terminal outline (expand parents; non-fatal). Preview tabs **persist** as `openPreviews` / `activePreview` in `~/.paiku/session.json` (skip missing on restore; Clear workspace clears). **File → New Terminal Tab** (⌘T); **File → Close Tab** (⌘W) closes active preview first else Terminal tab; closing the **last** session tab **recreates** a default tab (never 0 panes / never Quit).
- **Terminal typing / preview / last-tab (0.4.13):** While Terminal is active, plain keys **always forward** to TermView (`forward_key_if_needed`) even when preview or outline held firstResponder; reclaim focus after preview open/close. Preview strip uses **per-tab ×** only (no trailing global Close Preview). **`*.md` / `*.markdown` / `*.mdx`** open Markdown preview by default; non-MD keeps gutter + syntect. Closing the last session tab recreates a default tab. Requirements: [`docs/superpowers/specs/2026-12-08-paiku-native-preview-terminal-input-requirements.md`](docs/superpowers/specs/2026-12-08-paiku-native-preview-terminal-input-requirements.md), [`docs/superpowers/specs/2026-12-08-paiku-native-terminal-click-crash-requirements.md`](docs/superpowers/specs/2026-12-08-paiku-native-terminal-click-crash-requirements.md) (shipped **0.4.13**).
- **Terminal typing crash hotfix (0.4.14):** Local key monitor must arm **KeyDown|KeyUp|FlagsChanged** (not KeyDown alone). Forward all three via one path to TermView. Clipboard paste via Paiku Cmd+V path; hot-path prefs `ask` must **not** show NSAlert on the terminal hot path. Requirements: [`docs/superpowers/specs/2026-12-08-paiku-native-typing-crash-requirements.md`](docs/superpowers/specs/2026-12-08-paiku-native-typing-crash-requirements.md) (shipped **0.4.14**).
- **libghostty-vt default + scroll (0.4.15):** Product grid is PtyHub + libghostty-vt + TermView only. Wheel/trackpad scrolls scrollback and returns to live bottom; keys/paste still work after scroll. Requirements: [`docs/superpowers/specs/2026-12-08-paiku-native-0.4.15-release-requirements.md`](docs/superpowers/specs/2026-12-08-paiku-native-0.4.15-release-requirements.md) (shipped **0.4.15**).
- **Blank-tab / dead-typing + Metal delete (0.4.16):** New-tab poll/`activate_live_viewport`, always `scroll_bottom` on type/paste, empty-history viewport clamp; GhosttyKit Metal/`PAIKU_GHOSTTY` removed. Requirements: [`docs/superpowers/specs/2026-12-09-paiku-native-vt-blank-typing-requirements.md`](docs/superpowers/specs/2026-12-09-paiku-native-vt-blank-typing-requirements.md), [`docs/superpowers/specs/2026-12-09-paiku-native-remove-ghostty-metal-requirements.md`](docs/superpowers/specs/2026-12-09-paiku-native-remove-ghostty-metal-requirements.md) (shipped **0.4.16**).
- **One chrome bar** on native: **workspace folder name first** (hug text width, ~48–220pt clamp), then `Terminal | Shelves | Skills | MCP` flush beside it (≈8–12pt pad — no fixed `x=180` gap) with **rounded pill / capsule** selected-route highlight via `rebuild_nav_highlight(Route)` + `paint_pill` (`cornerRadius = h/2`; no Tree tab). Explorer **Collapse/Expand** lives on the explorer itself (Terminal: `btn_tree` on the Terminal **root**, not the hidden toolbar — AppKit hides descendants of `setHidden(true)`). Terminal **session** tabs `+` / titles / `×` use the same soft-pill language (active clear) — **no tab-strip Add ref**; path refs via preview **Add to Terminal** / **Copy location**. Prefs / Open folder / **Go to File…** via **menus**; **File → Open Terminal Folder…** must refresh workspace + tree, rebuild nav, and **`show_route(Terminal)`**. Draggable tree|preview|terminal + Skills/Shelves explorer|preview splitters; drag paths must use `try_borrow*` + `layouting` guard (+ coalesce / `catch_unwind`); fractions persist in `~/.paiku/paiku-terminal.json` (`terminalTreeFrac` / `terminalPreviewFrac` / `browseExplorerFrac`). Preview column shows a **multi-file tab strip** when files are open (⌘P or tree). Shelves/Skills: pack folder explorer + **read-only** MD preview (edit in Terminal; no in-app New/Save/Delete/Link CRUD chrome). Pack skills **auto-symlink** into `~/.claude/skills`, `~/.cursor/skills`, workspace `.cursor/skills`, `~/.agents/skills`. **File → Restore Previous Session** (⌘⇧O): enabled only when `~/.paiku/previous-session.json` is restorable; apply via `apply_restored_session` → Terminal rebuild → `show_route(Terminal)` (no-op when disabled). App menu: **Quit Paiku** (⌘Q). Prefs themes must **visibly apply** to chrome, preview, tree, Ghostty, and TermView fallback (`ui/theme.rs`). Explorer crash + modern pills (PM PASS → owner ships **0.4.11**): [`docs/superpowers/specs/2026-12-08-paiku-native-chrome-crash-modern-tabs-requirements.md`](docs/superpowers/specs/2026-12-08-paiku-native-chrome-crash-modern-tabs-requirements.md).
- **Agent restore (0.4.12):** **Paiku → Install Agent Hooks…** installs Paiku-owned hooks for agents on PATH (`claude` / `codex` / `cursor-agent`; skip + report missing; idempotent). Hook configs: Claude `~/.claude/settings.json` (`hooks.SessionStart`); Codex `~/.codex/hooks.json` (+ `[features] hooks = true` in `~/.codex/config.toml`); Cursor CLI `~/.cursor/hooks.json` (`beforeShellExecution` + `sessionStart`). Capture script `~/.paiku/hooks/paiku-record-session.sh` upserts `~/.paiku/<agent>-hook-sessions.json`. Live merge (activate + ≥250ms poll) → `record_agent_session` / tab `agentKind`+`agentSessionId` in `~/.paiku/session.json` (match by `tabId` via `PAIKU_TAB_ID` **only** — no cwd fallback since 0.4.17, because Cursor IDE chats share `~/.cursor/hooks.json` and write `tabId: null`; never broadcast one id to every tab). With Prefs `autoResumeAgentSessions` **on**, after shell ready inject **once** per tab+session: `claude --resume <id>` / `codex resume <id>` only (**0.4.18:** no `cursor-agent --resume` — Cursor IDE/Grok ids are not trusted); pref **off** restores layout only (no inject). Cursor hook files are not merged onto tabs. ⌘⇧O follows the same pref after layout restore. Full invariants: [`docs/agent-kb/paiku-terminal.md`](docs/agent-kb/paiku-terminal.md). Requirements: [`docs/superpowers/specs/2026-12-08-paiku-native-agent-restore-requirements.md`](docs/superpowers/specs/2026-12-08-paiku-native-agent-restore-requirements.md) (PM PASS → owner ships **0.4.12**).
- **Cursor/Grok resume off (0.4.18):** Auto-resume injects Claude/Codex only. `resume_command` returns `None` for `cursor` / `cursor-agent`; `associations_from_hook_files` skips the cursor hook file (shared IDE/Grok noise). Layout restore unchanged.
- **Polish / restore / skills (0.4.17):** ⌘P indexes **only** the Open Terminal Folder root (`workspace_cwd`; never a tab cwd / `$HOME` / pack; indexer skips symlinked dirs leaving the root). Restore: launch self-heals a missing capture script when agent configs reference it + one-time Install Agent Hooks hint; resume inject waits for **shell ready** (output + 300 ms quiet, 8 s fallback; requeue on not-ready/error); hook ids bind by `tabId` only; quit **and** updater exit sync hooks + save session; post-update restart snapshot never overrides `session.json` tabs. Shelves hides top-level `skills/` + `_meta/`; Shelves/Skills `.md` open Markdown preview via shared `set_text_file_preview`. Terminal chrome shows **no** `libghostty-vt` badge (status label = errors/hints only). TermView **FR7 Option A**: drag-select + ⌘C; Delete/typing on an active-input-line selection edits via arrows+DEL; click on the input line moves the caret; scrollback/alt-screen selections read-only; single-row only. Default pack skills `p-writing-skill` / `p-helper` / `p-feature-skill` seeded once (`resources/default-skills/`, marker `_meta/default-skills.json`; user edits/deletes respected). Release Install block = verbatim unpinned `main` scripts from `docs/development.md` (no `PAIKU_VERSION=`). Requirements: [`docs/superpowers/specs/2026-12-09-paiku-native-polish-restore-skills-requirements.md`](docs/superpowers/specs/2026-12-09-paiku-native-polish-restore-skills-requirements.md).
- **Do not silently break Terminal product features** while touching the grid: workspace Open/Clear + active-tab `cd`, file tree/preview (incl. ⌘P Quick Open scoped to the Terminal folder + per-tab preview ×, MD preview-first, line gutters, syntect, reveal-in-tree, persisted `openPreviews`, ⌘T/⌘W + last-tab recreate, always-forward typing), libghostty-vt TermView product pane (only engine; selection/caret edits; no engine badge), themes, clipboard prefs, multi-tab session lifecycle, agent restore (hooks / capture→tab / resume-once / `autoResumeAgentSessions`), restart snapshot, Skills, Connect MCP, or Capture sync.
- **Tauri `apps/desktop`:** still valid for parity reference and non-macOS; do not patch `terminal_workbench` overlay path as the native rewrite vehicle.

## Doc hygiene (required)

After **substantive** work (features, APIs, pack format, architecture, or agent workflows), **ask** whether to update `AGENTS.md` and/or `docs/agent-kb/` — unless a standing exception applies.

- **Paiku pipeline standing rule:** when `paiku-owner` / `paiku-dev` / `paiku-qa` / `paiku-pm` ships a change or new behavior, update this file and the relevant `docs/agent-kb/` entries **in the same turn**. `paiku-pm` fails the parity gate if those updates are missing. See [`.cursor/skills/paiku-pm/SKILL.md`](.cursor/skills/paiku-pm/SKILL.md).
- Otherwise: do **not** update those files silently; propose a short list and wait for yes/no.
- Explicit “update agent docs” requests: do that in the same turn.
- Details: [`docs/agent-kb/keeping-docs-current.md`](docs/agent-kb/keeping-docs-current.md)

## Canonical docs

- [Architecture](docs/architecture.md)
- [Pack format](docs/pack-format.md)
- [MCP and HTTP API](docs/mcp-and-api.md)
- [Development](docs/development.md)
- [Paiku terminal invariants (agent-kb)](docs/agent-kb/paiku-terminal.md)
- [Native rewrite design](docs/superpowers/specs/2026-12-07-paiku-native-app-rewrite-design.md)
- [Design spec](docs/superpowers/specs/2026-09-04-personal-context-os-design.md)
- [Plugin bundle design](docs/superpowers/specs/2026-10-21-plugin-bundle-design.md)
- [Changelog](CHANGELOG.md)
