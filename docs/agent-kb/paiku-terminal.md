# Paiku Terminal — agent invariants

Read this before changing Terminal / Ghostty / chrome in **either** the native app or the Tauri reference.

## Two codepaths (2026-12-07+)

| Path | Role |
|------|------|
| **`apps/paiku-native` + `apps/paiku-host`** | **macOS product default.** Greenfield Rust + AppKit. **Product grid = PtyHub + libghostty-vt + TermView only** (GhosttyKit Metal `surface_*` **deleted**). No WKWebView. Pipeline: `paiku-owner` → `paiku-dev` → `paiku-qa` → `paiku-pm`. |
| **`apps/desktop` (Tauri)** | **Parity reference** + Linux/Windows. macOS still has `terminal_workbench` / overlay path — do **not** use that as the rewrite vehicle. |

Design: [`docs/superpowers/specs/2026-12-07-paiku-native-app-rewrite-design.md`](../superpowers/specs/2026-12-07-paiku-native-app-rewrite-design.md).

## Native app (`paiku-native`) — hard invariants

1. **No WKWebView / React window UI / hide-webview Ghostty overlays.**
2. **Product term grid = PtyHub + libghostty-vt + TermView only** (`term_view.rs` / `pty_term.rs` / `ghostty_vt.rs`; shipped **0.4.15**; Metal removed **0.4.16**). Measure the real panes box (full width). PTY bytes → `VtTerminal::vt_write`; keys/paste → PTY stdin; resize → vt + PTY winsize; tab close frees vt+PTY. **No engine brand in chrome (0.4.17):** the Terminal status label shows only errors (`Terminal failed: …`) or transient hints (`show_hint` / `clear_hint`) — never a `libghostty-vt` badge; engine name stays in stderr / `backend_name()` for QA. Never empty charcoal. **Selection (0.4.17, FR7 Option A):** mouse drag selects viewport cells (highlight); ⌘C copies; Delete/Backspace or typing with a selection on the **cursor row of the live primary screen** sends caret arrows + DEL (typing then inserts); scrollback / other-row / alt-screen selections are read-only (Delete just clears the highlight); single click on the input line moves the caret via arrows. Selection clears on scroll, resize, tab switch, scrollback growth. Single-row only. Locked-screen QA: `PAIKU_DEV_SMOKE_SELECTION=1` (+ `PAIKU_DEV_SMOKE_WORKSPACE` / `PAIKU_DEV_SMOKE_PREVIEW`, short `PROMPT` in an isolated HOME) drives drag/Delete/type/click through `NSApp.sendEvent` and writes `SUMMARY.txt` to `PAIKU_DEV_SMOKE_EVIDENCE`. **Do not reintroduce** GhosttyKit Metal `ghostty_pane` / `surface_*` / `PAIKU_GHOSTTY`. **Scroll (0.4.15):** TermView `scrollWheel:` (precise + line) drives vt viewport/scrollback — wheel/trackpad reveals history and returns to live bottom; follow-bottom when pinned; type/paste snaps to bottom. **Blank-tab / dead-typing (0.4.16):** `schedule_poll` must keep rescheduling (never strand `poll_armed`); `show_in_parent` → `ensure_vt` + `activate_live_viewport` (unconditional `apply_scroll_bottom` + focus + poll + display) with delayed re-activate; `on_key`/`paste` always `scroll_bottom` before PTY write; clamp empty/overscrolled viewport so short history cannot trap on blank charcoal. **Typing P0:** while Terminal is active, plain keys must **always forward** to TermView (`forward_key_if_needed` / local key monitor) — do **not** bail when preview `NSTextView` or file-tree outline is firstResponder; reclaim terminal focus after `open_or_focus_preview` / closing preview / `show_route(Terminal)`. ⌘C/V/A/X may still pass through when preview/outline is focused. **One key path (0.4.14):** monitor mask is **KeyDown|KeyUp|FlagsChanged**. Clipboard: OS paste via Paiku on the vt path (never NSAlert on hot path).
3. **One chrome bar:** **workspace folder name first** (width hugs text, ~48–220pt clamp), then `Terminal | Shelves | Skills | MCP` flush beside it with a small pad only (no fixed `x=180` gap). Active route tab must use a **rounded pill / capsule** selected style (`rebuild_nav_highlight` takes `Route` — never ignore it; `paint_pill` / `paint_pill_quiet` with `cornerRadius = height/2`). Prefs / Open folder / Clear / **Go to File…** are **menus only**. Terminal **session** tab strip: soft-pill `+` / titles / `×` only (active tab obvious) — **no Add ref** on the strip; path refs via preview **Add to Terminal** / **Copy location**. No Focus# / Bind / permanent footer strips. Requirements (0.4.11): [`2026-12-08-paiku-native-chrome-crash-modern-tabs-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-chrome-crash-modern-tabs-requirements.md).
4. **Preview column only when open preview tabs exist**; otherwise terminal gets the rest after the explorer. Explorer is always present with **Collapse/Expand** (narrow rail ↔ ~25%). On Terminal, put Collapse (`btn_tree`) on the Terminal **root** view — **not** inside the hidden toolbar (`toolbar.setHidden(true)` hides all descendants, so Collapse disappears). Open a folder via **File → Open Terminal Folder…** must update workspace, refresh tree, rebuild nav, and **`show_route(Terminal)`** so it reflects without an extra Terminal click. **Draggable splitters** between tree | preview | terminal (and Skills/Shelves explorer|preview) — defaults: explorer **~25%** (browse ~28%); of the remaining width, preview and terminal each **half** when a file is open. Split fractions persist in `~/.paiku/paiku-terminal.json` (`terminalTreeFrac` / `terminalPreviewFrac` / `browseExplorerFrac`). Splitter drag / end paths: `try_borrow*` + `layouting` guard (never nest resize during drag), 1pt coalesce, `catch_unwind` → crash log — do not hard-`borrow` across Ghostty layout.
5. **File tree UX:** **`NSOutlineView` Inset** style (`ui/file_tree.rs`) — **not** `SourceList`. SourceList is view-based-only on modern macOS and aborts cell-based disclosure expand. Disclosure expand/collapse; select file → preview. Lazy children; cap ~400 nodes. Cream tokens from `ui/tokens.rs`. Folder basename header above the outline; Collapse control on the explorer.
5a. **Outline void actions + deferred select:** invoke `skillsOutlineSelect:` / `shelvesOutlineSelect:` / `termOutlineSelect:` with direct `msg_send!` only. Never `performSelector:withObject:` for void targets — ARM64 UB; selection silently no-ops and Skills/Shelves stay on the empty hint. **Defer** those select actions onto `DispatchQueue::main()` after `selectionDidChange:` (and use `try_borrow*` in the tree source) so open/reveal/`expandItem`/`selectRowIndexes` cannot re-enter mid-callback (RefCell / AppKit crash).
5b. **Preview chrome:** full-bleed scrollable preview with **content padding** (`SPACE_4` text-container inset) and **editor theme** colors from Preferences. Right-click: **Add to Terminal** / **Copy location** (`path` or `path:lines`) / Close. Preview strip: **per-tab inline ×** on each pill (`close_preview_at` / `help=Close preview tab`) — **no** trailing global Close Preview. Last preview close → no-preview layout. Horizontal scroller OK for code lines. Shelves/Skills preview is **read-only** (edit via Terminal). **`*.md` / `*.markdown` / `*.mdx`** open **Markdown preview mode** by default (`set_markdown_preview` — headings/bullets/code, not a plain dump); non-MD keeps gutter + syntect. Terminal **and** Shelves/Skills route every text file through the shared `preview_text::set_text_file_preview` (0.4.17) — do not call `set_code_preview` directly from a browse/open path.
5c. **Terminal paste:** Cmd+V is handled by Paiku (read OS clipboard → inject text into PTY). Do **not** show NSAlert on the terminal hot path. User Cmd+V may prompt via the normal paste path (`clipboard_allows_paste`).
5d. **Shelves / Skills (explorer-first):** shared browse surface (`ui/browse.rs`) — pack/skills folder explorer + read-only MD preview. No New/Save/Delete, no Link/Unlink, no editable title field. Pack skills **auto-symlink** (`paiku-host` `auto_link_pack_skills`) into `~/.claude/skills`, `~/.cursor/skills`, `<workspace>/.cursor/skills`, `~/.agents/skills` (idempotent; skip non-symlink collisions). **Shelves hides top-level `skills/` and `_meta/`** (`workspace_fs::SHELVES_HIDDEN_DIRS` via `FileTreePanel::set_hidden_top_level`; UI filter only — Skills owns `skills/`). **Default skills (0.4.17):** `ensure_pack_layout` / `ensure_skills_dir` seed `p-writing-skill`, `p-helper`, `p-feature-skill` from `apps/paiku-host/resources/default-skills/` as flat `skills/<slug>.md` only when absent; offered slugs are recorded in `<pack>/_meta/default-skills.json` so user edits are never overwritten and deleted defaults are not re-created. Requirements: [`2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md`](../superpowers/specs/2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md).
5e. **⌘P Quick Open + multi-file preview tabs:** **File → Go to File…** (⌘P) → floating `Go to File` panel (`ui/quick_open.rs`) over Terminal. Index root = `AppState.workspace_cwd` (the **Open Terminal Folder** root) only — never a tab cwd, `$HOME`, or the pack (post-update restart falls back to session/prefs workspace, not the first tab's cwd); the indexer does not follow symlinked dirs that resolve outside the root (e.g. pack-linked `.cursor/skills/*`). Re-index on each open via `paiku-host` `index_workspace_files` / `filter_quick_open_paths` — ignore `.git` / `node_modules` / `target` (and peers), cap **2000** indexed / **50** shown. Keyboard-first: type filter, ↑/↓, **Enter** / **Open** confirm, **Esc** / **Cancel** dismiss (wire field-editor `control:textView:doCommandBySelector:` + keyCodes 36/76/53 — button keyEquivalent alone is unreliable while search is focused). No workspace → empty-state in panel (keep menu enabled). Confirm → `open_or_focus_preview` (no duplicate tabs); tree select also add/focus. Preview **tab strip** above the body with **per-file ×**; close last tab → no-preview layout (terminal expands). Focus search with typed `NSWindow::makeFirstResponder` (Bool) — never void `becomeFirstResponder`. Keep panels `orderOut` until shown. Requirements: [`2026-12-08-paiku-native-cmd-p-quick-open-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-cmd-p-quick-open-requirements.md). Preview/input polish (shipped **0.4.13**): [`2026-12-08-paiku-native-preview-terminal-input-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-preview-terminal-input-requirements.md).
5f. **Work-experience UX pack** (preview richness + tab shortcuts + reveal + persist — owner ships **0.4.8**): requirements [`2026-12-08-paiku-native-work-experience-ux-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-work-experience-ux-requirements.md).
   - **Line gutters:** Terminal + Skills/Shelves browse previews show a muted **line-number gutter** for text files (`paiku-host` `preview_highlight` → native `ui/preview_text.rs`). Binary/unreadable → no fake gutter.
   - **Syntect theme highlight:** read-only syntect coloring for common extensions (`rs`, `ts`/`tsx`/`js`/`jsx`, `json`, `md`, `toml`, `sh`/`bash`, `py`, `css`/`html`; plain fallback OK). Palette from Preferences **editor** theme (dark/light readable). Cap work: **256 KiB** / **4000 lines** (`MAX_HIGHLIGHT_BYTES` / `MAX_HIGHLIGHT_LINES`); no WKWebView.
   - **⌘T / ⌘W / last session ×:** **File → New Terminal Tab** (⌘T) = new Terminal tab; **File → Close Tab** (⌘W) closes active **preview** tab first when any are open, else closes focused Terminal tab. Closing the **last** session tab (× or ⌘W) **recreates** a fresh default tab via `ensure_initial_tab` (preserve workspace cwd when possible; never 0 tabs; never Quit).
   - **Reveal-in-tree:** opening/focusing a preview path (tree click, ⌘P confirm, preview tab switch) **expands parents + selects** that relative path in the Terminal outline when it exists under the workspace (non-fatal on miss).
   - **Persist `openPreviews`:** save `openPreviews` + `activePreview` in `~/.paiku/session.json` on quit/`save_session`; relaunch reopens existing paths (skip missing); Clear workspace clears preview tabs.
5g. **Term grid + splitters** (Metal surface **deleted** 0.4.16; historical Metal notes in [`2026-12-08-paiku-native-ghostty-reliability-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-ghostty-reliability-requirements.md)):
   - **Splitters above term grid:** Terminal tree/preview `PaneSplitter`s must live on the window **content view** with frame-based `hitTest` + enough hit width (`SPLIT_HIT_W` ~10pt). Prefer NSEvent/`sendEvent` at measured splitter mid for HID QA.
   - **Route visibility:** hide content-view splitters on non-Terminal routes via Terminal `route_visible` — set **before** `layout_chrome` in `show_route`.
   - **Theme:** Prefs Save → TermView `apply_theme` bg/fg/cursor.
   - **PTY env:** `TERM=xterm-256color`, `COLORTERM=truecolor`, cwd on create.
6. **Open folder must not ANR:** `NSOpenPanel` via `beginSheetModalForWindow` (never blocking `runModal` while Ghostty ticks). Do not rebuild the whole app route on Open. After choosing a folder, clone `focused_tab_id` **before** `inject_to_focused` (Rust 2021 if-let holds `MutexGuard` across the block → parking_lot deadlock / beachball).
7. **One Paiku process** during QA — multiple builds fight over `~/.paiku/` and `:8787`. Prefer `/Applications/Paiku.app` or `dist/Paiku.app` with the binary you just built. Kill stray `paiku-native` / Tauri `personal-os-desktop` before relaunch.
8. **`TERM=xterm-256color` + `COLORTERM=truecolor`.**
9. **Session / prefs:** `~/.paiku/session.json` (includes Terminal `openPreviews` / `activePreview`, per-tab `agentKind` / `agentSessionId`, `autoResumeAgentSessions`), `~/.paiku/previous-session.json`, `~/.paiku/paiku-terminal.json`; workspace falls back from prefs if session lost it. **File → Restore Previous Session** (⌘⇧O): menu enabled only when `previous-session.json` has restorable tabs and/or cwd (`has_restorable_previous_session`); disabled → standard greyed item + no-op. Apply path: load previous → `AppState::apply_restored_session` (workspace/tabs/prefs/`tree_open`/previews, no Terminal `RefCell` required) → `rebuild_after_session_restore` → **`show_route(Terminal)`** so header/tree/tabs/previews update and session save can swap previous↔current. Do not mutate tabs only inside a Terminal borrow and return without UI rebuild (silent no-op). Preferences themes / clipboard / auto-resume use **`NSPopUpButton` selects** — same catalog as desktop (`paiku-soft` … `monokai`). **Save** must **visibly apply**: workbench canvas/surface/ink (nav + pages), editor colors on file preview (incl. syntect palette) / note editors, explorer background, panes host + TermView colors, then close the panel. App menu: **Quit Paiku** (⌘Q).
9a. **Agent restore (cmux-style hooks + auto-resume)** — owner ships **0.4.12**; requirements [`2026-12-08-paiku-native-agent-restore-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-agent-restore-requirements.md).
   - **Install:** **Paiku → Install Agent Hooks…** (`paiku-host` `agent_hooks::install_agent_hooks`) — installs for binaries on PATH (`claude`, `codex`, `cursor`/`cursor-agent`); skips missing with summary; idempotent Paiku-owned entries only (`paiku-agent-hook` marker).
   - **Hook file paths:** Claude → `~/.claude/settings.json` (`hooks.SessionStart`); Codex → `~/.codex/hooks.json` (+ `[features] hooks = true` in `~/.codex/config.toml`); Cursor CLI → `~/.cursor/hooks.json` (`beforeShellExecution` + `sessionStart`). Shared capture script: `~/.paiku/hooks/paiku-record-session.sh` → upserts `~/.paiku/claude-hook-sessions.json` / `codex-hook-sessions.json` / `cursor-hook-sessions.json` (`HookSessionEntry`: `agentSessionId`, optional `tabId` / `cwd` / `lifecycle`).
   - **Capture → tab:** PtyHub sets `PAIKU_TAB_ID` on the shell; agent hook processes inherit it. On activate and while Terminal focused, poll/merge (≥250ms debounce) via `sync_hooks_from_disk` → `record_agent_session`. **Match by `tabId` only (0.4.17)** — entries with `tabId: null` came from agents outside Paiku (e.g. **Cursor IDE chats share `~/.cursor/hooks.json`** with `cursor-agent`) and must never bind by cwd, or relaunch types someone else's session into a Paiku tab. Never assign one session id to every tab.
   - **Hook self-heal + hint (0.4.17):** launch runs `ensure_agent_hooks_healthy` — if agent configs reference the Paiku capture script but `~/.paiku/hooks/paiku-record-session.sh` is missing/stale (e.g. `~/.paiku` reset), rewrite it (never creates hooks for users who never installed). If no config was ever installed and auto-resume is on, show a **one-time** non-blocking Terminal status hint to run **Install Agent Hooks…** (marker `~/.paiku/agent-hooks-hint-shown`). Install's binary lookup also checks GUI-missing dirs (`~/.local/bin`, Homebrew).
   - **Resume-once:** When `autoResumeAgentSessions` is true, queue `schedule_agent_resume_once` and inject **one** command per tab+session for process lifetime (until session id changes): `claude --resume <id>` / `codex resume <id>` / `cursor-agent --resume <id>` (PTY inject). **Shell-ready gate (0.4.17):** `drain_pending_resumes` injects only when the tab's PTY has printed output and been quiet ≥300 ms (`PtyHub::shell_ready`; fallback PTY age ≥8 s); not ready / inject error → requeue (450 ms re-drain + 1.5 s hook poll); tab without PTY waits for activation; closed tab drops. Evidence line per inject: `/tmp/paiku-dev-evidence/agent-restore/resume-inject.log`. Pref **off** → layout restore only, no inject. ⌘⇧O applies layout then follows the same pref. Do not re-inject on every focus flip.
   - **Quit / update persistence (0.4.17):** `applicationWillTerminate` **and** the updater exit path run `sync_hooks_from_disk` + `save_session`. A post-update restart snapshot is ignored when `session.json` has tabs (keeps tab ids + agent ids).
10. **Parity over novelty** — `paiku-pm` gate; FAIL if chrome is redesigned or basics break.

### Native build / run

```sh
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${TMPDIR:-/tmp}/paiku-native-target}"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"

cargo test --manifest-path apps/paiku-host/Cargo.toml --lib
cargo check --manifest-path apps/paiku-native/Cargo.toml
npm run dev:paiku-native
npm run build:paiku-native   # dist/Paiku.app (+ DMG via bundle script)
# After fixes: recreate/sign the app (do NOT only overwrite the Mach-O — that breaks codesign
# and Finder shows “Paiku can’t be opened” / launchd error 162).
./scripts/bundle-paiku-native.sh
rm -rf /Applications/Paiku.app && cp -R dist/Paiku.app /Applications/
codesign --force --deep --sign - /Applications/Paiku.app && xattr -cr /Applications/Paiku.app
open /Applications/Paiku.app
```

If pack path is on a sleeping external volume, launch falls back to `~/Paiku` after 2s instead of hanging.

## Tauri reference (`apps/desktop`) — legacy macOS workbench

| Layer | Owns |
|------|------|
| **macOS native workbench** (`terminal_workbench.rs`) | Full `#/terminal` route: nav, tabs, file tree, preview, Ghostty/TermView. **Hides WKWebView** while active. |
| React `App` | `terminal_route_set_active`; Desk / Skills / Connect stay React. |
| React `TerminalPage` | **Linux/Windows** (and macOS if route-active returns false) |
| `@xterm` | Non-macOS / Ghostty init miss |

GhosttyKit (Tauri reference only): `apps/desktop/src-tauri/vendor/GhosttyKit.xcframework`. **Not** linked from `apps/paiku-native` (Metal surface deleted; `PAIKU_GHOSTTY` ignored/unused).

**libghostty-vt (1.0.2, sole product engine since 0.4.15 / Metal gone 0.4.16):** `apps/paiku-native/vendor/ghostty-vt.xcframework` + `src/ghostty_vt.rs` (`VtTerminal` + viewport scroll APIs). `build.rs` pins version via `vendor/ghostty-vt.VERSION` and links **only** `libghostty-vt.a`. TermView paints from `VtTerminal` (grid_ref / viewport / plain snapshot) and handles `scrollWheel:`; `TermViewHost::backend_name()` → `libghostty-vt`. Unit smoke: `cargo test --manifest-path apps/paiku-native/Cargo.toml --bin paiku-native ghostty_vt` + `term_view::` (incl. scroll viewport tests).

### Tauri hard invariants (do not regress on that path)

1. Hide WKWebView on Terminal; no hidden web xterm underlay when native owns.
2. Keyboard → `ghostty_surface_key`; mouse Y-flip; `OPEN_URL`.
3. Measure panes box; `chromeObscured` / `.modalBackdrop` for modals.
4. Keep Open/Clear, tree/preview, clipboard prefs, restart snapshot.

### Tauri build / test

```sh
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${TMPDIR:-/tmp}/personal-os-desktop-target}"
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer

npm test -w @personal-os/desktop -- src/App.test.tsx
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib
npm run tauri:dev -w @personal-os/desktop
```

## Related

- Native rewrite: [`2026-12-07-paiku-native-app-rewrite-design.md`](../superpowers/specs/2026-12-07-paiku-native-app-rewrite-design.md)
- Chrome tabs / splitters / Restore: [`2026-12-07-paiku-native-chrome-tabs-splitters-ux-requirements.md`](../superpowers/specs/2026-12-07-paiku-native-chrome-tabs-splitters-ux-requirements.md)
- ⌘P Quick Open + preview tabs: [`2026-12-08-paiku-native-cmd-p-quick-open-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-cmd-p-quick-open-requirements.md)
- Work-experience UX (gutter / syntect / ⌘T⌘W / reveal / persist previews): [`2026-12-08-paiku-native-work-experience-ux-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-work-experience-ux-requirements.md)
- Preview close / MD preview / theme highlight / terminal typing (0.4.13): [`2026-12-08-paiku-native-preview-terminal-input-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-preview-terminal-input-requirements.md)
- Ghostty click/clipboard crash fix (0.4.13): [`2026-12-08-paiku-native-terminal-click-crash-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-terminal-click-crash-requirements.md)
- Terminal typing-crash hotfix (0.4.14): [`2026-12-08-paiku-native-typing-crash-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-typing-crash-requirements.md)
- Usability stabilize / icon / HID resize (0.4.13): [`2026-12-08-paiku-native-usability-stabilization-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-usability-stabilization-requirements.md)
- Ghostty reliability + TermView fallback (0.4.9): [`2026-12-08-paiku-native-ghostty-reliability-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-ghostty-reliability-requirements.md)
- Explorer crash fix + modern pill tabs (0.4.11): [`2026-12-08-paiku-native-chrome-crash-modern-tabs-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-chrome-crash-modern-tabs-requirements.md)
- Agent restore hooks + auto-resume (0.4.12): [`2026-12-08-paiku-native-agent-restore-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-agent-restore-requirements.md)
- Release ship notes (0.4.13): [`2026-12-08-paiku-native-0.4.13-release-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-0.4.13-release-requirements.md)
- Release ship notes (0.4.14): [`2026-12-08-paiku-native-0.4.14-release-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-0.4.14-release-requirements.md)
- Release ship notes (0.4.15): [`2026-12-08-paiku-native-0.4.15-release-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-0.4.15-release-requirements.md)
- Blank-tab / dead-typing fix (shipped 0.4.16): [`2026-12-09-paiku-native-vt-blank-typing-requirements.md`](../superpowers/specs/2026-12-09-paiku-native-vt-blank-typing-requirements.md)
- Remove Ghostty Metal / GhosttyKit (shipped 0.4.16): [`2026-12-09-paiku-native-remove-ghostty-metal-requirements.md`](../superpowers/specs/2026-12-09-paiku-native-remove-ghostty-metal-requirements.md)
- Polish / restore reliability / browse MD / default skills / TermView selection (0.4.17): [`2026-12-09-paiku-native-polish-restore-skills-requirements.md`](../superpowers/specs/2026-12-09-paiku-native-polish-restore-skills-requirements.md)
- Terminal route (Tauri): [`2026-12-07-paiku-native-terminal-route-design.md`](../superpowers/specs/2026-12-07-paiku-native-terminal-route-design.md)
- libghostty-vt + AppKit terminal (shipped 0.4.15): [`2026-12-08-paiku-native-libghostty-vt-terminal-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-libghostty-vt-terminal-requirements.md)
- libghostty-vt scrollback wheel/trackpad (0.4.15): [`2026-12-08-paiku-native-vt-terminal-scroll-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-vt-terminal-scroll-requirements.md)
- Ghostty embed: [`2026-12-06-paiku-libghostty-terminal-design.md`](../superpowers/specs/2026-12-06-paiku-libghostty-terminal-design.md)
- P0 usable Terminal requirements: [`2026-12-07-paiku-native-p0-usable-terminal-requirements.md`](../superpowers/specs/2026-12-07-paiku-native-p0-usable-terminal-requirements.md)
