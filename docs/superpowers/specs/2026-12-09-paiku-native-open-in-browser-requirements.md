# Open HTML / Markdown in default browser — Requirements

**Date:** 2026-12-09  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.21**
**Related:** Tree/preview context menu [`2026-12-09-paiku-native-preview-pills-tree-context-menu-requirements.md`](2026-12-09-paiku-native-preview-pills-tree-context-menu-requirements.md); `updater::open_url` / `open` helper; TermView has **no** OSC-8 / clickable URL support today  
**Target:** **0.4.21** (extend explorer menu) or **0.4.22** if 0.4.21 already locked

## Problem

Users often want to preview `*.html` / `*.htm` (and sometimes `*.md` / `*.markdown` / `*.mdx`) in their **system default browser**. Paiku only opens these in the in-app read-only preview. Separately: the **terminal grid does not support clickable links** (no OSC 8 hyperlink underline/click, no auto-detect http(s) open-on-click) — agents that print URLs still require copy/paste.

## Goals

- Right-click on a qualifying **file** in Terminal / Shelves / Skills explorers (and preview body menu where useful) offers **Open in Browser**.
- Action opens the file via the OS default handler for `file://` / `open <path>` (user’s default browser for HTML; for Markdown, whatever the OS assigns — typically browser or Markdown viewer if registered).
- Document clearly: **in-terminal clickable URLs are out of this slice** (follow-up).

## Non-goals

- Implementing OSC 8 hyperlink parsing / click-to-open URLs inside TermView (explicit follow-up).
- Embedding a WebKit browser pane in Paiku.
- Choosing a specific browser binary (always **user default** via `open` / `NSWorkspace.open`).
- Converting Markdown to HTML before open.
- Opening folders in the browser.

## Users & flows

1. Right-click `docs/index.html` in Terminal tree → **Open in Browser** → default browser shows the file.
2. Right-click `README.md` → **Open in Browser** → OS opens with default app for `.md` (often a browser or editor — acceptable).
3. Right-click `.rs` / folder → menu item **hidden or disabled**.
4. Preview open on an HTML file → preview context menu also offers **Open in Browser** (parity).

## UX / parity

- Label: **Open in Browser** (Title Case).
- Place near Reveal in Finder on the explorer menu; on preview menu near Add to Terminal / Copy location.
- Cream chrome unchanged.

## Functional requirements

- **FR1** Explorer context menu: if selected/clicked path is a **file** whose extension is one of `html`, `htm`, `md`, `markdown`, `mdx` (case-insensitive), show enabled **Open in Browser**.
- **FR2** On invoke: resolve absolute path under workspace/pack root (confine); call OS open (`open <abs>` on macOS / `NSWorkspace.openFile` / existing `open_url`/`open_path` pattern with `file://` or path). No custom browser argv.
- **FR3** Preview context menu: when active preview path matches FR1 extensions, include the same item; open that file.
- **FR4** Failure (missing file, open error): non-fatal alert or status hint — do not crash.
- **FR5** Do **not** claim terminal URL click support in this slice.

## Performance / reliability

- Open is async/OS-handled; must not ANR TermView tick.
- Confine path — no escape via `..`.

## Reliability / anti-regressions

- Existing tree menu items unchanged.
- Typing / paste / preview tabs unchanged.
- No WKWebView.

## Technical constraints

- Touch: `file_tree` menu construction, `terminal` preview menu, AppDelegate action; reuse `updater::open_path` or `std::process::Command::new("open")`.
- Pack format / MCP: none.
- Platforms: macOS native first (`open`).

## Acceptance criteria (for paiku-qa)

- [ ] AC1 Right-click `.html` → Open in Browser present and opens default browser with the file.
- [ ] AC2 Right-click `.md` → Open in Browser present and OS opens the file.
- [ ] AC3 Right-click `.rs` or folder → item absent or disabled.
- [ ] AC4 Preview menu on HTML/MD offers Open in Browser.
- [ ] AC5 Outside-root / missing file does not crash.
- [ ] AC6 TermView still has no clickable http links (document as known; not a regression — never shipped).

## Test plan sketch

- Manual: HTML + MD from Terminal tree and preview menu; confirm browser/app frontmost.
- Automated: extension helper unit test (which extensions enable the item).

## Out of scope follow-ups

- **P1:** OSC 8 / regex http(s) click or ⌘-click open URL from TermView scrollback.
- Open selection if selection text is a URL.
- “Open with…” browser picker.

## Decisions log

- **2026-12-09:** User asked whether terminal supports links and whether HTML/MD can open in default browser via right-click. Owner: **links in term = not supported today**; **Open in Browser for html/md = yes, this slice**.

## Handoff

- Next: **paiku-qa** AC1–AC6.
- Parity: **paiku-pm** (explorer / preview menus) — drive to usable PASS.

### paiku-dev implementation note
- Requirements: this doc
- Changed: explorer + preview menus **Open in Browser**; `is_browser_openable_path` + `open` via default OS handler; validateMenuItem disables for non-html/md
- Tests run: extension unit test + `cargo test --manifest-path apps/paiku-native/Cargo.toml`
- Known gaps: TermView still has no clickable http links (FR5 / AC6 intentional); Shelves/Skills menu still uses Terminal workspace open path (same gap as rename/delete)
- Ready for: paiku-qa
