# Overview

Personal Context OS joins apps with a **filesystem pack** contract. Capture writes Markdown notes into `personal-os-plugin.zip`. The Node context server is bundled in that zip and also runs from this repo (read-only MCP/HTTP).

**Paiku** is the local consciousness layer and MCP runtime: on-disk pack, write-capable MCP, localhost sync with the capture browser. On macOS the **shipped path is `apps/paiku-native`** (Rust + AppKit + Ghostty). `apps/desktop` (Tauri) remains the UX parity reference and the Linux/Windows shell until those are ported.

## Components

| Component | Responsibility |
|-----------|----------------|
| `packages/pack-core` | Note/manifest/shelf-file types, serialize/parse, search, Node filesystem load |
| `apps/capture` | GitHub Pages public landing page at `/` (Capture desk at `#capture`); speech, typing, and text-layer PDF import; `localStorage`, library edit, plugin zip export and import; syncs to Paiku when `127.0.0.1:8787` is up |
| `apps/context-mcp` | Load pack at startup; MCP stdio + optional HTTP; business logic in `packService.ts`; bundled into the plugin zip |
| `apps/paiku-host` | Shared Rust host: pack store/watch, `:8787` HTTP + Capture `/sync`, skills, workspace_fs, session/hooks, terminal prefs |
| `apps/paiku-native` (**Paiku macOS**) | Greenfield AppKit app: Terminal (Ghostty), Shelves, Skills, Connect MCP, menus, updater; no WKWebView. Invariants: [`paiku-terminal.md`](paiku-terminal.md) |
| `apps/desktop` (**Paiku Tauri reference**) | Tauri companion for parity + non-macOS: desk/Skills/Terminal/Connect, same host concerns historically in `src-tauri` |
| `fixtures/personal-os` | Known pack for tests; update when contracts or default shelves change |

## Files are the contract

Capture and server do not share a database. Compatibility depends on [`docs/pack-format.md`](../pack-format.md). Hand-maintained packs are valid. Localhost sync with Paiku still moves the same Markdown notes — not a private DB-shaped contract.

## V1 boundaries (non-goals)

Do not add unless the user explicitly expands scope:

- Accounts, hosted/server-side note storage
- Cloud/Drive sync (localhost Paiku sync is in scope; see [workflows](workflows.md#capture--paiku-sync))
- Native mobile apps
- Embeddings / semantic search
- Auto shelf classification

See architecture non-goals and the design spec decision log for the full list.

## Native UX (current product chrome)

Prior polish delivery lock: [`docs/superpowers/specs/2026-12-07-paiku-native-ux-polish-quit-themes-requirements.md`](../superpowers/specs/2026-12-07-paiku-native-ux-polish-quit-themes-requirements.md).

Explorer-first Shelves/Skills + header chrome: [`docs/superpowers/specs/2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md`](../superpowers/specs/2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md).

Chrome tabs / splitters / open-folder / Restore (PM PASS → owner ships **0.4.6**): [`docs/superpowers/specs/2026-12-07-paiku-native-chrome-tabs-splitters-ux-requirements.md`](../superpowers/specs/2026-12-07-paiku-native-chrome-tabs-splitters-ux-requirements.md).

⌘P Quick Open + multi-file preview tabs (PM PASS → owner ships **0.4.7**): [`docs/superpowers/specs/2026-12-08-paiku-native-cmd-p-quick-open-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-cmd-p-quick-open-requirements.md).

Work-experience UX pack — gutters / syntect / ⌘T⌘W / reveal-in-tree / persist `openPreviews` (PM PASS → owner ships **0.4.8**): [`docs/superpowers/specs/2026-12-08-paiku-native-work-experience-ux-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-work-experience-ux-requirements.md).

Ghostty reliability + TermView fallback + diagnostics + theme apply (PM PASS → owner ships **0.4.9**): [`docs/superpowers/specs/2026-12-08-paiku-native-ghostty-reliability-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-ghostty-reliability-requirements.md).

Explorer crash fix + modern pill tabs — Inset outline (not SourceList), deferred select, splitter `try_borrow*`/`layouting` guards, pill header/session tabs (PM PASS → owner ships **0.4.11**): [`docs/superpowers/specs/2026-12-08-paiku-native-chrome-crash-modern-tabs-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-chrome-crash-modern-tabs-requirements.md).

Agent restore — Install Agent Hooks, capture→tab, resume-once, `autoResumeAgentSessions` (shipped **0.4.12**): [`docs/superpowers/specs/2026-12-08-paiku-native-agent-restore-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-agent-restore-requirements.md).

Terminal typing after preview, per-tab preview ×, MD preview-first, last-tab recreate, Ghostty clipboard click-crash fix, usability stabilize / brand icon (shipped **0.4.13**): [`docs/superpowers/specs/2026-12-08-paiku-native-0.4.13-release-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-0.4.13-release-requirements.md).

Terminal typing-crash hotfix — full key-monitor mask, one key path, clipboard OSC complete safety (shipped **0.4.14**): [`docs/superpowers/specs/2026-12-08-paiku-native-0.4.14-release-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-0.4.14-release-requirements.md).

Product Terminal = PtyHub + libghostty-vt + AppKit TermView (Metal opt-in shipped off in **0.4.15**, deleted in **0.4.16**) + wheel/trackpad scrollback: [`docs/superpowers/specs/2026-12-08-paiku-native-0.4.15-release-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-0.4.15-release-requirements.md).

Blank-tab / dead-typing / scroll-stuck fix + Ghostty Metal delete (shipped **0.4.16**): [`docs/superpowers/specs/2026-12-09-paiku-native-vt-blank-typing-requirements.md`](../superpowers/specs/2026-12-09-paiku-native-vt-blank-typing-requirements.md), [`docs/superpowers/specs/2026-12-09-paiku-native-remove-ghostty-metal-requirements.md`](../superpowers/specs/2026-12-09-paiku-native-remove-ghostty-metal-requirements.md).

Polish / restore reliability / browse MD / default skills / TermView selection (shipped **0.4.17**): ⌘P scoped to the Terminal folder; resume inject gated on shell-ready + hook ids bound by `tabId` only + hook self-heal/hint; Shelves hides `skills/` + `_meta/`; Shelves/Skills `.md` → Markdown preview; no `libghostty-vt` chrome badge; TermView select/Delete/click-to-caret (Option A); seeded `p-writing-skill` / `p-helper` / `p-feature-skill`; unpinned release Install block — [`docs/superpowers/specs/2026-12-09-paiku-native-polish-restore-skills-requirements.md`](../superpowers/specs/2026-12-09-paiku-native-polish-restore-skills-requirements.md).

Bundled software-dev team skills (shipped **0.4.20**): `p-ceo` / `p-grill` / `p-pm` / `p-dev` / `p-qa` (+ helpers); project-agnostic bootstrap; grill for clarity; `p-helper` for research + maintenance notes — [`docs/superpowers/specs/2026-12-09-paiku-native-bundled-dev-team-skills-requirements.md`](../superpowers/specs/2026-12-09-paiku-native-bundled-dev-team-skills-requirements.md).

Agent scroll, one-dialog updater, Claude session picker, and subagent badge (shipped **0.4.22**): wheel scrolls full-screen agents; Check for Updates shows one dialog; ⌘⇧O opens the Claude session picker; tab pills show `⚙ N` while subagents run — [`docs/agent-kb/paiku-claude-sessions.md`](paiku-claude-sessions.md).

GitHub-style Markdown preview and per-layer font size (shipped **0.4.23**): `.md` previews paint headings, lists, tables, code, links, and local images; Preferences Font size is independent for Workbench, Editor, and Terminal. A missing Terminal folder asks you to choose another.

Terminal / explorer polish (shipped **0.4.21**): TermView Copy/Paste context menu; equal truncated preview pills; explorer rename/delete/copy/reveal/Add to Terminal/Open in Browser; dock collapse icons; IBM Plex Sans chrome — see `2026-12-09-paiku-native-*-requirements.md` under specs.

Native UX: Quit ⌘Q; header **folder basename (hug width) then flush** `Terminal | Shelves | Skills | MCP` as **rounded pills** (selected capsule clear; no Tree tab; no tab-strip **Add ref**); Terminal session strip same soft-pill language; Open Terminal Folder → Terminal + tree/header refresh; **File → Go to File…** (⌘P) Quick Open with ignores/caps + Enter/Esc/Open/Cancel; Terminal preview **multi-tab strip** (tree/⌘P add-or-focus; reveal in outline; close last → no-preview; **persisted** `openPreviews`/`activePreview`; **line gutter + syntect** from editor theme; **⌘T/⌘W**); **`PtyHub` + `libghostty-vt` + `TermView`** pane grid (`TermView` only; GhosttyKit Metal surface deleted); Shelves/Skills are **pack explorers + read-only preview** (`.md` → Markdown preview, other text → gutter/highlight; Shelves hides `skills/` + `_meta/`; edit via Terminal; no in-app CRUD/Link chrome); pack skills (incl. seeded `p-*` defaults) **auto-symlink** to Claude/Cursor/Agents skill dirs; MCP copy feedback; preview padding; **Prefs themes apply** to nav/pages/preview/tree + TermView colors; Prefs/Open/Clear/Go to File are menus; **persisted** draggable splitters (Terminal + browse; `paiku-terminal.json`; drag uses `try_borrow*` + `layouting` guard); **Restore Previous Session…** (⌘⇧O) always enabled → Claude session picker ([`paiku-claude-sessions.md`](paiku-claude-sessions.md)); **Paiku → Install Agent Hooks…** + Prefs `autoResumeAgentSessions` (layout always; resume inject once when on, after shell ready, for hook ids bound by `PAIKU_TAB_ID`). Outline: **Inset** (not SourceList); void actions direct `msg_send!` only; **defer** select off `selectionDidChange:` (see [`paiku-terminal.md`](paiku-terminal.md)).

## Dig deeper

- [`paiku-native-feature-inventory.md`](paiku-native-feature-inventory.md) — durable native acceptance list (usable PASS/FAIL) for QA/PM
- [`docs/architecture.md`](../architecture.md) — diagrams, data flows, deferred work
- [`docs/pack-format.md`](../pack-format.md) — shelves, frontmatter, manifest
- [`docs/superpowers/specs/2026-12-07-paiku-native-app-rewrite-design.md`](../superpowers/specs/2026-12-07-paiku-native-app-rewrite-design.md) — native rewrite
- [`docs/superpowers/specs/2026-09-04-personal-context-os-design.md`](../superpowers/specs/2026-09-04-personal-context-os-design.md) — product decisions
- [`docs/superpowers/specs/2026-12-07-paiku-native-ux-polish-quit-themes-requirements.md`](../superpowers/specs/2026-12-07-paiku-native-ux-polish-quit-themes-requirements.md) — UX polish requirements
- [`docs/superpowers/specs/2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md`](../superpowers/specs/2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md) — explorer-first Skills/Shelves + chrome
