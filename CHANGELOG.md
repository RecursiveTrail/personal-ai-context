# Changelog

All notable changes are documented here. This project follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [0.4.23] - 2026-12-12

### Added

- Markdown files in Terminal, Shelves, and Skills render like a GitHub document: headings, paragraphs, emphasis, code, quotes, lists, task lists, tables, rules, and links. A local image next to the note is shown. A remote image stays as its alt text.
- Preferences has a **Font size** popup on Workbench (11–18), Editor (11–24), and Terminal (10–32). Save applies that layer only. A terminal color preset keeps the terminal font size.

### Changed

- The public GitHub project is `RecursiveTrail/paiku-app`. The GitHub Pages site opens on a Paiku landing page, set in IBM Plex Sans, with a screenshot of the app behind the title. The page does not link to Capture.
- If the open Terminal folder was deleted or renamed, Paiku stays open and asks which folder to open. The folder panel starts in the nearest directory that still exists.

Pack format: **unchanged**.

## [0.4.22] - 2026-12-12

### Added

- **File → Restore Previous Session…** (⌘⇧O) now opens a **Claude session picker**: every Claude Code session started in a Paiku Terminal tab is listed newest first with its title, first prompt (or first slash command, e.g. `/p-ceo continue …`), folder and time. Filter, ↑/↓, Enter / click to open. Opening a session starts a new Terminal tab in its folder and runs `claude --resume <id>` once the shell is ready; a session already open in a tab is focused instead. The menu item is always enabled.
- Picker empty state offers **Enable Claude session capture** (Claude-only hook in `~/.claude/settings.json`, idempotent). Before anything is captured, the picker lists recent Claude sessions for the open Terminal folder ("From Claude history").
- Terminal tab pills show a muted **`⚙ N`** capsule while N Claude subagents are running in that tab (tooltip "N Claude subagents running"); it disappears at 0, when the tab closes, when Claude exits (new `SessionEnd` hook), or when the tab's Claude session changes.

### Changed

- The old `previous-session.json` layout restore is no longer applied from ⌘⇧O (normal launch restore of tabs / previews is unchanged).

### Fixed

- Terminal: the mouse wheel / trackpad now scrolls full-screen AI agents (Claude Code, which runs on the alternate screen with mouse reporting). Wheel events are reported to the app (SGR 1006 or legacy X10) when it enables mouse tracking; on the alternate screen without mouse tracking (less, vim) the wheel sends ↑/↓ (alternate scroll, DECCKM-aware). **Shift+wheel** always scrolls Paiku's own scrollback.
- Terminal: new output no longer moves the view while you are scrolled up; typing / paste still snaps to the live bottom.
- Terminal: scrollback budget raised to 40 MiB / 20,000 lines so long, wide agent sessions keep their first lines.
- Agent hooks: a Claude session captured *live* in a tab is no longer followed by a `claude --resume` typed into that same running session.
- **Paiku → Check for Updates…** shows at most one dialog: no blocking "Checking…" alert, the menu item reads "Checking for Updates…" and is disabled while a check or download runs (a second click does nothing), and each check ends in one result alert or one **Download & Install** / **Later** prompt.

### Developer

- QA hooks: `PAIKU_DEV_PTY_TRACE=<dir>` (raw PTY bytes per tab), `PAIKU_DEV_SMOKE_SCROLL=1` (wheel smoke, `apps/paiku-native/scripts/dev-wheel-tui.py`), `PAIKU_DEV_SMOKE_UPDATER=1` with `PAIKU_DEV_FAKE_REMOTE_VERSION` / `PAIKU_DEV_FAKE_NO_DMG` / `PAIKU_DEV_FAKE_UPDATE_FAIL` / `PAIKU_DEV_FAKE_UPDATE_DELAY_MS`.
- QA hooks: `PAIKU_DEV_SMOKE_SESSION_PICKER=1` (+ `PAIKU_DEV_SMOKE_AUTO_RESUME_OFF=1`) and `PAIKU_DEV_SMOKE_SUBAGENT_BADGE=1` — both refuse to run unless `HOME` is a temp dir.

Pack format: **unchanged**.

## [0.4.21] - 2026-12-09

### Added

- Terminal grid right-click / control-click context menu: **Copy** (when selection) + **Paste** (same path as ⌘V).
- Preview file pills: **equal width**, truncated titles that do not overlap ×; tooltip shows full name.
- Explorer context menu: Copy Path / Copy Relative Path, Add to Terminal, Reveal in Finder, Rename…, Delete…, **Open in Browser** (HTML / Markdown).
- Preview context menu: **Open in Browser** for HTML / Markdown.
- Explorer collapse control uses **dock-to-left / dock-to-right** style icons (not chevrons).
- Chrome UI font: bundled **IBM Plex Sans** (TermView mono unchanged).

### Known gaps

- Shelves/Skills explorer menus share Terminal workspace handlers for some path ops (pack-root follow-up).
- TermView still has no clickable http(s) / OSC 8 links.

Pack format: **unchanged**.

## [0.4.20] - 2026-12-09

### Added

- Bundled software-dev team skills (project-agnostic): **`p-ceo`**, **`p-grill`**, **`p-pm`**, **`p-dev`**, **`p-qa`** seeded as folder skills with the app.
- **`p-grill`**: clarify vague work until goals / non-goals / done-when are clear.
- **`p-ceo` / `p-pm`**: use **`p-helper`** for research and for **maintenance notes** after large features; invoke **`p-grill`** when the ask is vague.
- **`p-helper`**: research-for-team and post-feature maintenance-notes guidance; pack notes prefer `shelves/`.
- **`p-feature-skill`**: pipeline points at the `p-*` team (including grill/helper).

Pack format: **unchanged** (seed list growth only).

## [0.4.19] - 2026-12-09

### Added

- Pack layout: canonical **`shelves/<shelf>/`** for notes and **`skills/<slug>/SKILL.md`** for folder skills (legacy top-level shelves and flat `skills/<slug>.md` remain dual-read). New notes write under `shelves/`.
- First launch with no saved pack: **Choose Pack Folder…** sheet — no silent bind to `~/Paiku` or `~/.personal-os/personal-os`.
- Skills link issues and optional legacy shelf migrate: copyable Terminal commands (**Copy command** / **Add to Terminal**).
- Default skills seed as folders (`p-writing-skill`, `p-helper`, `p-feature-skill`); auto-link as directory symlinks.

### Changed

- Shelves explorer roots at `pack/shelves` (Skills already roots at `pack/skills`).
- MCP Connect frames MCP as an optional add-on (agents can use pack files directly).
- Folder click in Shelves/Skills does not open preview; file click does. Markdown preview skips duplicate title when body H1 matches frontmatter.

Pack format: **version 1 additive** (`shelves/` preferred; legacy top-level shelves still readable).

## [0.4.18] - 2026-12-09

### Fixed

- Agent auto-resume no longer runs for **cursor** / `cursor-agent` (on many Macs that binary is Grok Build; Cursor IDE Task/chat ids from shared hooks are not resumable). Claude and Codex resume unchanged. Cursor hook files are not merged onto tabs, so they cannot flip-flop with Claude and spam resume injects.

Pack format: **unchanged**.

## [0.4.17] - 2026-12-09

### Fixed

- Agent resume after quit → relaunch: launch self-heals a missing/stale `~/.paiku/hooks/paiku-record-session.sh` when agent configs still reference it (the hooks were firing into nothing, so no session ids were captured); resume injects wait for the tab's shell prompt (output seen + quiet) instead of a fixed delay and are never dropped when the PTY is not ready; quit and the updater exit sync hook sessions before saving; post-update relaunch keeps `session.json` tab ids/agent ids instead of the id-less restart snapshot. Install Agent Hooks also finds CLIs in `~/.local/bin`, `/opt/homebrew/bin`, etc. when Paiku is launched from Finder. One-time non-blocking Terminal hint when hooks were never installed.
- ⌘P Quick Open indexes only the Terminal folder: symlinked dirs that leave it (e.g. auto-linked pack skills) are not walked; post-update relaunch no longer derives the workspace from a tab cwd.
- Agent resume no longer resumes the wrong session: hook session ids bind to a Paiku tab only by `PAIKU_TAB_ID`. Before, a `tabId`-less entry (e.g. a Cursor IDE chat, which shares `~/.cursor/hooks.json`) matched a tab by cwd and relaunch typed `cursor-agent --resume <IDE chat id>` into it.
- Shelves hides the top-level pack `skills/` and `_meta/` folders (Skills tab unchanged; UI filter only).
- Shelves / Skills open `.md` / `.markdown` / `.mdx` in Markdown preview mode, same as Terminal.

### Added

- Terminal selection: drag to select text (⌘C copies); Delete/Backspace or typing over a selection on the active input line edits it in one gesture; clicking on the input line moves the caret there. Scrollback and full-screen app selections are read-only.
- Default pack skills: `p-writing-skill`, `p-helper`, and `p-feature-skill` are seeded into pack `skills/` once and auto-linked into agent skill folders. Edited or deleted defaults are left alone (`_meta/default-skills.json`).

### Changed

- Terminal chrome no longer shows the `libghostty-vt + AppKit` engine badge; the engine name stays in logs / `backend_name()`.
- Release checklist: the GitHub Release Install block is unpinned and owner-canonical (no `PAIKU_VERSION=`), guarded by `scripts/test_paiku_release_asset.py`.

Pack format: **unchanged**.

## [0.4.16] - 2026-12-09

### Fixed

- Terminal blank new-tab / dead typing / scroll-stuck on libghostty-vt: poll loop keeps armed across hide; `activate_live_viewport` on show; typing always `scroll_bottom` before PTY write; empty-history viewport clamp so short scrollback cannot trap on blank rows.

### Removed

- GhosttyKit Metal `surface_*` path entirely (`ghostty_pane` / GhosttyKit.xcframework / `PAIKU_GHOSTTY`). Product Terminal is **PtyHub + libghostty-vt + AppKit TermView** only.

Pack format: **unchanged**.

## [0.4.15] - 2026-12-09

### Changed

- Product Terminal defaults to **PtyHub + libghostty-vt + AppKit TermView** (no Chromium). Ghostty Metal `surface_*` remains opt-in via `PAIKU_GHOSTTY=1` only.

### Added

- Terminal wheel/trackpad **scrollback**: scroll up through history and back to the live bottom; follow-bottom when pinned; typing/paste snaps to bottom.

Pack format: **unchanged**.

## [0.4.14] - 2026-12-08

### Fixed

- Terminal typing abort: local key monitor covers **KeyDown|KeyUp|FlagsChanged** (desktop parity); Ghostty host responders suppress while monitor depth > 0 so printables take **one path** only.
- Ghostty clipboard / OSC52 complete path: serialize completes, hold `CString` for the call lifetime, always complete on deny/fail; prefs `ask` on the hot path never shows an NSAlert (deny + `step=clipboard_hot`).

Pack format: **unchanged**.

## [0.4.13] - 2026-12-08

### Fixed

- Terminal typing after preview/outline focus: plain keys **always forward** to Ghostty/TermView while Terminal is active; focus reclaims after preview open/close.
- Ghostty click/selection no longer aborts when clipboard callbacks are unset (clipboard read/write wired; no Cmd+V forward without callbacks).
- Closing the **last** Terminal session tab recreates a default tab (never 0 panes / never Quit).

### Changed

- Preview strip uses **per-tab ×** only (no trailing global Close Preview).
- `*.md` / `*.markdown` / `*.mdx` open **Markdown preview mode** by default; non-MD keeps gutter + theme syntect.
- Usability stabilize: explorer HID resize above Ghostty, brand `.icns` in bundle/`/Applications`, cream chrome / module polish.

Pack format: **unchanged**.

## [0.4.12] - 2026-12-08

### Added

- **Paiku → Install Agent Hooks…** installs Claude / Codex / Cursor CLI hooks (skip missing PATH binaries) that write session IDs under `~/.paiku/<agent>-hook-sessions.json`.
- Auto-resume after shell ready injects `claude --resume` / `codex resume` / `cursor-agent --resume` once per tab when `autoResumeAgentSessions` is on.

### Fixed

- Agent session capture was dead code (`record_agent_session` unused); hooks now associate IDs onto tabs and persist in `session.json`.

Pack format: **unchanged**.

## [0.4.11] - 2026-12-08

### Fixed

- Terminal file explorer expand/select no longer crashes (Inset outline style; deferred selection off the AppKit callback stack).
- Dragging the explorer/preview splitter no longer crashes (layout reentrancy guards + unwind catch around layout).

### Changed

- Header route tabs (`Terminal | Shelves | Skills | MCP`) and Terminal session tabs use modern pill / circular chrome.

Pack format: **unchanged**.

## [0.4.10] - 2026-12-08

### Fixed

- `install-paiku.sh`: pin with `PAIKU_VERSION=0.4.x` no longer 404s on `/tags/0.4.x` (prefers `v`-prefixed tags; quieter curl).
- Installer and in-app update helper ad-hoc `codesign` after replace.
- **Check for Updates…** shows progress/result alerts (checking → download → install/up-to-date/error) instead of appearing to do nothing; semver compare for “newer”.

Pack format: **unchanged**.

## [0.4.9] - 2026-12-08

### Fixed

- Ghostty surface create: defer until windowed, retain app config, attach Metal host to content view, pass shell/env/scale — reduces false `ghostty_surface_new` failures.
- Structured Ghostty failure diagnostics (step, frame size, attach target, `ue_zombie_procs` Metal-wedge hint).

### Added

- Usable **TermView + PTY** fallback that fills the panes box when Ghostty cannot start (`PAIKU_GHOSTTY=0` or surface miss); Preferences theme Save applies to Ghostty and TermView.

Pack format: **unchanged**.

## [0.4.8] - 2026-12-08

### Added

- Preview **line-number gutters** and **theme-aware syntax highlighting** (syntect) on Terminal and Skills/Shelves read-only previews.
- **⌘T** New Terminal Tab and **⌘W** Close Tab (closes active preview tab first, then Terminal tab).
- Reveal/select opened files in the Terminal outline; **persist open preview tabs** across quit/relaunch.

Pack format: **unchanged**.

## [0.4.7] - 2026-12-08

### Added

- **File → Go to File…** (**⌘P**) Quick Open over the Terminal workspace: filter paths, Enter/Open to preview, Esc/Cancel to dismiss.
- Multi-file Terminal preview via a tab strip (open several files, switch, close; closing the last restores the no-preview layout).
- Host workspace file index with ignores (`.git`, `node_modules`, `target`, …) and result caps.

Pack format: **unchanged**.

## [0.4.6] - 2026-12-07

### Changed

- Header: folder name and route tabs are flush; active **Terminal | Shelves | Skills | MCP** tab uses a browser-style selected highlight.
- Splitter widths persist in `~/.paiku/paiku-terminal.json`; Skills/Shelves explorers gain explorer|preview drag resize (Terminal tree|preview|term unchanged).
- **File → Open Terminal Folder…** switches to Terminal and refreshes header/tree immediately.
- Tab-strip **Add ref** removed; use preview **Add to Terminal** / **Copy location**.
- **Restore Previous Session** enabled only when `previous-session.json` is restorable; restore applies workspace/tabs.

Pack format: **unchanged**.

## [0.4.5] - 2026-12-07

### Fixed

- **About Paiku** menu item was disabled (no action). Wired to the standard AppKit About panel (`orderFrontStandardAboutPanel:`).

Pack format: **unchanged**.

## [0.4.4] - 2026-12-07

### Changed

- **Skills** and **Shelves** are explorer-first: pack folder tree + read-only Markdown preview; edit from Terminal. Removed in-app New/Save/Delete, Link/Unlink, and editable title chrome.
- Header chrome: **workspace folder name first**, then `Terminal | Shelves | Skills | MCP`. **Tree** nav tab removed; explorers use Collapse/Expand (chevron) on Terminal, Skills, and Shelves.
- Pack skills **auto-symlink** into default agent skill dirs (`~/.claude/skills`, `~/.cursor/skills`, `~/.agents/skills`, plus workspace `.cursor/skills` when set); idempotent, skips non-symlink collisions.

### Fixed

- Skills/Shelves `.md` selection preview: outline void actions now use direct `msg_send!` (ARM64-safe) instead of `performSelector:withObject:`.
- Terminal Collapse control was parented under a hidden toolbar — moved onto the Terminal root so Collapse/Expand is usable.

Pack format: **unchanged**.

## [0.4.3] - 2026-12-07

### Added

- **Shelves** empty-state education when no note is selected (what shelves are, how notes create them, Create note / New shelf, suggested shelf chips).
- **Skills** clickable list rows → title + body preview immediately (no separate Open).

### Changed

- Terminal header trim: Prefs / Open… / Clear moved to menus; nav is `Terminal | Shelves | Skills | MCP | Tree`.
- Draggable tree / preview / terminal splitters (explorer defaults to ~25%; remainder splits when preview is open).
- Preferences themes apply to workbench chrome, preview/tree, and Ghostty (`~/.paiku/ghostty-theme.conf`) on Save — not save-only.

### Fixed

- Shelves create/reload no longer panics on note-list selection re-entry (`RefCell already borrowed`).
- Skills list no longer pins rows to the bottom of an undersized scroll document.

Pack format: **unchanged**.

## [0.4.2] - 2026-12-07

### Fixed

- Launch `SIGABRT` when `:8787` was already taken (hung prior instance): no longer `.expect` on host bind — falls back to an ephemeral port or shows an alert.
- Launch/layout `RefCell` re-entry: skip nested `windowDidResize` during bootstrap/layout; use `try_borrow_mut` + layouting guard.
- Panic hook writes to `~/.paiku/paiku-crash.log` for post-mortem.

## [0.4.1] - 2026-12-07

### Fixed

- Native app hung at launch (“Application Not Responding”): `show_route(*state.route.lock())` held a non-reentrant `parking_lot` mutex across `show_route`, which locked the same mutex again. Drop the guard before the call.

## [0.4.0] - 2026-12-07

### Added

- Greenfield **Paiku native** macOS app (`apps/paiku-native`) — Rust + AppKit, no Tauri/WKWebView; Ghostty terminal (wakeup/tick + render), Shelves/Skills/MCP with resize layout, Capture `:8787`, cmux-style session restore (Claude/Codex/Cursor CLI), deferred Install & Restart. Host library: `apps/paiku-host`. Product gate skill: `.cursor/skills/paiku-pm/`. Dev: `npm run dev:paiku-native` / `npm run build:paiku-native` (emits `dist/Paiku.app` + `Paiku_native_*.dmg`). `install-paiku.sh` prefers native DMG assets when present.

## [0.3.14] - 2026-12-07

### Fixed

- Blank Terminal after the native workbench cutover: `ghostty_surface_new` fails on this GhosttyKit embed (workbench and overlay). Workbench now fills the pane with **TermView + PTY** (`PAIKU_GHOSTTY=0`) so the grid works; GhosttyKit remains available when `PAIKU_GHOSTTY` is unset and surface creation succeeds again.

## [0.3.13] - 2026-12-07

### Fixed

- Terminal pane was a thin Ghostty strip: `NSSplitView` overwrote manual pane frames after layout, and a transparent workbench left WKWebView bleeding through. Workbench now uses a plain body host, opaque backgrounds, and hides WKWebView while Terminal is active.

### Changed

- Update UI on the native Terminal route is a dimmed AppKit screen over Ghostty (no WKWebView swap / Ghostty hide). Desk/Skills/MCP still use the React Update dialog.

## [0.3.12] - 2026-12-07

### Fixed

- Startup crash on macOS: workbench `layout_chrome` called `f64::clamp` with min > max when the window was still 0×0.

## [0.3.11] - 2026-12-07

### Fixed

- Update dialog (and other chrome-obscured UI) was unclickable on macOS Terminal: workbench hide now runs on the main queue, Ghostty hosts are occluded, and WKWebView is brought frontmost so Close/Download receive hits.

## [0.3.10] - 2026-12-07

### Added

- Native Terminal prefs (theme cycle + clipboard ask/allow/deny) and paste-ask `NSAlert` on macOS workbench; Preferences menu opens the native panel while Terminal is active. Ghostty clipboard confirm respects those prefs.

## [0.3.9] - 2026-12-07

### Changed

- macOS Terminal is a **native AppKit workbench** (`terminal_workbench`): tabs, file tree, preview, and Ghostty in a dedicated pane. WKWebView is hidden on `#/terminal` so Metal is no longer an overlay sibling (fixes the hybrid z-order / Cmd+A class of bugs). Desk / Skills / Connect stay React; native nav emits `paiku://navigate`. Linux/Windows keep React `TerminalPage` + xterm.

## [0.3.8] - 2026-12-07

### Fixed

- Ghostty hot path: wakeup drain loop (`TICK_PENDING` + single main-queue retick) instead of flooding `async` per wakeup or dropping mid-tick work; key path encodes via `surface_key` only and paints through `ACTION_RENDER` (no per-key sync `app_tick`/`surface_draw`).
- Ghostty hit-testing without reparent spam: `attach_above_webview` only reorders when the host is not already topmost; identical-bounds IPC still runs that cheap check (webview above Metal painted the empty React host white); when the native grid owns the pane, WKWebView hit-tests pass through host frames so chrome outside the pane still works.
- Ghostty Cmd+A: ⌘ chords leave `.text` null so `select_all` binds; after ⌘A/C/V/X force paint and re-assert Metal above WKWebView so select-all does not flash a white empty pane.

## [0.3.7] - 2026-12-07

### Fixed

- Ghostty keyboard: all typing via `ghostty_surface_key` (SurfaceView `keyAction`); printable `.text` on the key event; Enter/Tab/Backspace/arrows leave `.text` null so the encoder owns them. `ghostty_surface_text` is paste/agent-inject only (per-key paste broke Enter/Backspace). Local monitor always consumes while a host is armed (no double-fire / WKWebView steal). Correct `consumed_mods`, real `flagsChanged` press/release, no per-key `makeFirstResponder` thrash.
- Ghostty paint: every wakeup schedules `app_tick` (coalescing froze the grid after first paint); force layout before `set_size`/`draw`; kick follow-up draws after resize; draw after key events so ZLE echo paints immediately.
- Ghostty mouse/links: re-assert host as topmost subview on identical bounds (zPosition paints above WKWebView but hit-testing uses sibling order); mouse Y flipped to Ghostty top-left; `mouse_pos` before `mouse_button`; honor `GHOSTTY_ACTION_OPEN_URL` with system `open` so OSC 8 Cmd+click works.

## [0.3.6] - 2026-12-06

### Fixed

- Ghostty typing for real: stop routing keys through `interpretKeyEvents` from the local monitor (that only NSBeeped); inject via `ghostty_surface_text` like Ghostty’s own `sendText`, honor `GHOSTTY_ACTION_RENDER` with `surface_draw`, and flush with refresh/draw/tick after each key.

## [0.3.5] - 2026-12-06

### Fixed

- Ghostty typing: use AppKit `interpretKeyEvents` + minimal `NSTextInputClient` (`insertText` / newline / delete), stop calling `makeFirstResponder` on every identical bounds tick (that thrash ate keys), and only re-arm the key-host pointer when the pane stays visible.

## [0.3.4] - 2026-12-06

### Fixed

- Ghostty terminal typing: inject plain printable keys via `ghostty_surface_text`, always re-arm the native key host when the pane is visible (including identical bounds after a hide flicker), and keep click hits on the host view so focus sticks.

## [0.3.3] - 2026-12-06

### Changed

- macOS Terminal defaults to GhosttyKit when `vendor/GhosttyKit.xcframework` is present: single Ghostty-owned shell per tab (no dual portable-pty); keys via AppKit monitor; write/paste/`cd` inject into the visible surface; clipboard callbacks; bounds dedupe. Opt out with `PAIKU_GHOSTTY=0` (TermView). Missing kit still builds TermView; Ghostty init failure falls back to web xterm.

## [0.3.2] - 2026-12-06

### Fixed

- Restore the working macOS `TermView` terminal by default. GhosttyKit embed (0.3.0–0.3.1) claimed the pane but swallowed keyboard input / failed to paint for many sessions; it is now opt-in via `PAIKU_GHOSTTY=1` until the embed is reliable.

## [0.3.1] - 2026-12-06

### Fixed

- macOS Ghostty terminal lag and broken typing: stop calling `set_size` / `makeFirstResponder` / full refresh on every identical bounds IPC (MutationObserver spam); coalesce Ghostty `app_tick`; only focus on tab show/click; dedupe React surface reports.
- Keyboard input for the native grid goes through an AppKit local event monitor into libghostty — not JS/WKWebView (xterm is not mounted when native owns).

## [0.3.0] - 2026-12-06

### Added

- macOS Terminal uses GhosttyKit (libghostty) Metal rendering as the primary grid: per-tab surfaces, retina sizing, keyboard/mouse/scroll, theme light/dark scheme, modal hide, and agent-friendly `TERM`/`COLORTERM` plus working-directory on shell spawn.
- Paste and `terminal_write` inject into the visible Ghostty surface so agents land on the same shell the user sees.

### Changed

- Paiku desktop version bumped to 0.3.0 for the Ghostty terminal cut.

## [0.2.9] - 2026-12-06

### Fixed

- Check for Updates (and other app modals) hide the native terminal overlay so the dialog is visible on the Terminal route.

## [0.2.8] - 2026-12-06

### Fixed

- Native macOS terminal overlay tracks the pane on scroll/viewport changes and hides the web xterm canvas underneath so the grid no longer looks like a floating layer.

## [0.2.7] - 2026-12-06

### Fixed

- Native macOS terminal grid aligns to the pane, draws upright, and sizes columns from a real monospace font (CSS font stacks no longer collapse the grid to ~15 columns).

## [0.2.6] - 2026-12-06

### Added

- macOS draws the terminal grid in a native view over the existing pane, with keys going straight to the PTY. Tabs, the file tree, themes, and preferences stay in the page. Selection on that grid is not in this slice yet.
- Markdown preview selection offers Add to Terminal and Copy, using approximate source line numbers (`path:line` or `path:start-end`).
- Preferences has Appearance and Settings tabs. Settings controls terminal clipboard access: Ask (Allow once or Allow this app), Allow this app, or Don't allow.

### Changed

- Terminal paste and program clipboard requests follow the clipboard setting. Ask is the default.

### Fixed

- Terminal paste inserts clipboard text on Cmd/Ctrl+V. macOS no longer shows a Paste button first.
- Copy Absolute Path in the file tree copies the full path on click.

## [0.2.5] - 2026-12-06

### Fixed

- Workbench preset now themes the header, file explorer, and the rest of the app shell. The terminal preset applies only to the terminal pane.
- Importing an older pack without `_meta/shelves.json` adds missing shelves and leaves existing shelf names, descriptions, and colors as they are.
- An imported note whose path is already used gets a numeric suffix, and Mac archive junk is ignored.

## [0.2.4] - 2026-12-06

### Added

- Layered themes: independent Workbench, Editor, and Terminal presets (Paiku Soft, Light+, Quiet Light, Dark+, Solarized Dark, Monokai).
- File tree: Copy Path, Copy Absolute Path, Reveal in Finder / File Explorer / Open Containing Folder.

### Changed

- Nav label **Connect MCP** renamed to **MCP**.

### Fixed

- Spurious vertical scrollbars on Terminal, Shelves, Skills, and MCP page hosts.
- Terminal: visible block cursor; Cmd/Ctrl+C/V copy/paste with selection-aware interrupt.

## [0.2.3] - 2026-12-06

### Added

- Terminal page uses curated theme chrome (tree, preview, tabs).
- Draggable splitters between tree, preview, and terminal.
- Select code in preview → Add to Terminal / Copy as `path:lines`.

### Changed

- Preferences… lives under Paiku/Help after Check for Updates….

## [0.2.2] - 2026-12-06

### Added

- Linux AppImage installer (`scripts/install-paiku-linux.sh`) and Windows NSIS installer (`scripts/install-paiku.ps1`), plus CI to publish those assets on version tags.
- Soft notebook app icon with transparent background.

## [0.2.1] - 2026-12-06

### Fixed

- macOS update helper no longer follows the DMG `Applications → /Applications` symlink when locating `Paiku.app` (that path made Chit 0.1.9’s in-app update to Paiku fail with `ditto: … identical`).
- `install-paiku.sh` uses the same non-following lookup and removes a leftover `/Applications/Chit.app`.

## [0.2.0] - 2026-12-06

### Changed

- Desktop app renamed from **Chit** to **Paiku**. Bundle id `app.paiku.desktop`; default pack folder `~/Paiku`; config under `~/.paiku/` (`paiku.json`, terminal + restart state). Legacy `~/.personal-os/personal-os` and `chit.json` are still detected and migrated.
- macOS CLI installer is now `scripts/install-paiku.sh` (`install-chit.sh` remains as a thin redirect).

## [0.1.9] - 2026-12-06

### Fixed

- Chit updater: available-update payloads now expose camelCase `assetUrl` / `assetDigest`, so **Download** no longer fails with a missing `assetUrl` argument.

### Changed

- **Check for Updates…** moved from File to the Chit app menu (below About on macOS; Help elsewhere).

## [0.1.8] - 2026-12-06

### Added

- Chit: first-launch **Choose Pack Folder** (selected folder is the pack root); path persisted in `~/.personal-os/chit.json`. Legacy `~/.personal-os/personal-os` is reused when present.
- Chit: **View → Open Pack Folder**, **File → Change Pack Folder…**, and skills **Link to…** / **Unlink** (symlink into a user-chosen directory).
- Chit desk empty state explains shelves and offers **Create note** / **New shelf** plus suggested shelf chips.

### Changed

- Chit no longer pre-creates empty default shelf folders; the sidebar lists only shelves that contain notes (and never `skills` / `_meta`).
- **File → Open Folder…** renamed to **Open Terminal Folder…** to distinguish it from the pack.

## [0.1.7] - 2026-12-06

### Added

- Chit **Connect MCP**: copyable setup prompt for Claude / Cursor CLI / Antigravity; Cursor `mcpServers` JSON moved to a collapsed secondary section.
- Chit: **File → Check for Updates…** (and a quiet launch check) against GitHub Releases latest — download the matching macOS DMG with optional digest verify, install via a post-exit helper, and relaunch restoring route plus terminal tabs (title/cwd; no scrollback). No auto-install; non-macOS opens the release page.

### Changed

- Chit launches on **Terminal** by default; nav **Home** renamed to **Shelves** (`#/shelves`).
- Default terminal theme is **Soft / Catppuccin Latte**; **File → Preferences…** opens theme settings (Clear workspace control removed from the Terminal chrome).
- Terminal session tabs use a browser-style strip; file tree / preview use soft light chrome.

## [0.1.6] - 2026-12-06

### Changed

- Chit topbar: removed brand/tagline; Terminal shows open-folder name and session tabs in the header.
- Default terminal theme is **Agent (Catppuccin Mocha)** with full ANSI colors and 15px font for long agent transcripts.
- Terminal file tree and file preview use a VS Code Dark–style chrome (tabs, gutters, markdown preview).

## [0.1.5] - 2026-12-06

### Added

- Chit **Skills** route (`#/skills`): browse, create, edit, delete, and Markdown-preview skills stored in `<pack>/skills/*.md`.
- Chit Terminal: collapsible workspace **file tree** with split read-only file preview (Markdown rendered for `.md`).
- Chit Terminal: changing **Open Folder** / **Clear workspace** runs `cd` in the **active** terminal tab (new tabs already used the workspace cwd).
- Desk note delete uses an in-app confirm dialog instead of `window.confirm`.

## [0.1.3] - 2026-11-29

### Added

- Chit Terminal: **File → Open Folder…** (⌘O / Ctrl+O) sets the workspace cwd for new tabs; **Clear workspace** returns new tabs to home. Theme panel with presets (Default, Solarized Dark, Monokai) plus font/size/colors, persisted at `~/.personal-os/chit-terminal.json`.

## [0.1.2] - 2026-11-29

### Added

- Chit: embedded multi-tab terminal at `#/terminal` (xterm.js + Rust PTY) starting in the user home directory; sessions persist across in-app navigation.
- Desktop app branded as **Chit** — the local consciousness layer and MCP runtime for personal AI agents — with a new app icon.
- Tauri desktop companion (`apps/desktop`) serves a local pack at `~/.personal-os/personal-os` over HTTP on `127.0.0.1:8787` and reloads that folder when files change. Pack format stays version 1. The window is a desk for browsing shelves, editing Markdown, and creating or deleting notes; those saves and deletes write the pack immediately.
- `personal-os-mcp` exposes the read tools plus `upsert_note` and `delete_note`. MCP writes apply immediately: `upsert_note` returns the saved note; `delete_note` returns `{ "ok": true }` or `{ "ok": false }`. There is no `list_pending` tool.
- Capture syncs notes to the companion with last-write-wins on `updated` when `127.0.0.1:8787` is reachable. Zip export remains the plugin install path. HTTP sync, PUT, and DELETE apply immediately. Deleting a note in capture sends a best-effort `DELETE /notes/:id`, so it stays deleted while the companion is up. A note deleted while the companion was down is not inferred from a missing id and returns on the next sync; remove it in the desktop desk or with `DELETE /notes/:id`. Sync keeps each note's `created`, skips identical notes instead of rewriting them, and `personal-os-mcp` now reloads when the pack changes on disk.
- Download pack now saves `personal-os-plugin.zip`, a plugin bundle with the pack at `plugin/personal-os`.
- Install guide in the capture app and `INSTALL.md` in the zip for Claude Code, Cursor, and Codex / ChatGPT desktop.
- Import plugin merges a plugin zip or an older `personal-os.zip` after a summary.
- Optional `_meta/shelves.json` stores shelf names, descriptions, and colors; the server ignores it and pack `version` stays 1.
- Default `work` and `personal` shelves in the capture desk and ledger.
- Longer dictation keep-alive so pauses can continue without losing earlier transcript text.
- MCP/HTTP shelf listing includes empty on-disk shelf folders.
- `reload_pack` MCP tool and `POST /reload` HTTP endpoint to re-read an unpacked pack after export.

## [0.1.0] - 2026-09-04

### Added

- Browser-local capture, editing, deletion, and persistence for Personal OS notes.
- Browser SpeechRecognition capture with type/paste fallback.
- Downloadable `personal-os.zip` containing atomic Markdown notes and a version 1 manifest.
- Browser-safe pack types, parsing, serialization, manifest generation, and deterministic keyword/shelf search.
- Node filesystem pack loading with corrupt-note isolation.
- Read-only MCP tools: `list_shelves`, `search_context`, and `get_note`.
- Optional read-only HTTP endpoints for health, shelves, search, and note retrieval.
- Fixture pack and automated workspace test suites.
