# Paiku Native App Rewrite — Design

**Date:** 2026-12-07  
**Status:** Approved for implementation  
**Product gate:** `.cursor/skills/paiku-pm/`

## Problem

The Tauri + React + AppKit/Ghostty hybrid produced dual chrome, half-painted panes, and fragile hide-webview overlays. Repeated patches on `terminal_workbench` / overlay Ghostty made the terminal worse. We need ultimate Ghostty performance and cmux-like agent restore without fighting WKWebView.

## Goals

1. Greenfield **Rust + AppKit** `Paiku.app` — **no Tauri, no WKWebView, no React desktop UI**.
2. **Full feature and UX parity** with today’s Paiku (Terminal, Shelves, Skills, MCP, menus, updates, Capture sync).
3. **Ghostty** as the terminal grid (in-process AppKit; no webview sibling).
4. **Agent session restore** for Claude Code, Codex, and Cursor CLI (cmux-inspired).
5. Capture web app unchanged; native host still serves `127.0.0.1:8787`.

## Non-goals

- Redesigning product flows during the rewrite
- Linux/Windows native AppKit ports in this program (deferred)
- Changing pack format or MCP tool contracts

## Architecture

```text
Paiku.app (Rust + AppKit)
├── App shell (nav, menus, prefs, updates)
├── Terminal (Ghostty tabs, tree, preview, workspace)
├── Shelves / Skills / Connect (native UI)
└── paiku-host (library)
    ├── pack store + watch
    ├── HTTP :8787
    ├── skills + links
    ├── workspace_fs
    ├── session + agent hooks
    └── personal-os-mcp (sibling binary)
```

### Process model

- Single macOS app binary; `NSApplication` entry.
- GhosttyKit / libghostty surfaces parented into a dedicated term panes view in the **only** UI window stack (no WKWebView).
- Host logic extracted from `apps/desktop/src-tauri` into a reusable library consumed by the native app and MCP binary.
- Packaging via cargo-bundle / Xcode; updater ported from `updater.rs` off Tauri APIs.

### Explicit discard

- Tauri WKWebView as UI host
- React `TerminalPage` / Desk / Skills / Connect as macOS runtime
- Hide-webview workbench, hitTest swizzle, CSS-bounds Ghostty hosting
- Dual React + native toolbars

## UX parity

- Nav order: **Terminal | Shelves | Skills | MCP**; default Terminal.
- Cream Paiku chrome; dark grid only inside the term pane.
- Terminal keeps tree, preview, Add ref, Open/Clear, Prefs — handy while coding.
- Labels and flows match `apps/desktop/README.md`.

## Terminal (from scratch)

- One Ghostty surface per tab; hide inactive; free on close.
- Measure the real panes box; full-bleed fill; no half-width agent TUI.
- Keyboard → Ghostty key API; mouse Y-flip; text inject for paste/cd/refs/skills.
- `TERM=xterm-256color`, `COLORTERM=truecolor`.
- TermView only as compile-time emergency fallback if GhosttyKit missing — not the product default path for shipping when Kit is present.

## Agent restore (cmux-inspired)

1. On quit / before update restart: write `~/.paiku/session.json` (tabs, titles, cwd, focus, workspace).
2. Agent hooks write `~/.paiku/<agent>-hook-sessions.json` with native session IDs for Claude, Codex, Cursor CLI.
3. On launch: restore layout; after shell ready, if `autoResumeAgentSessions`, run:
   - `claude --resume <id>`
   - `codex resume <id>`
   - `cursor-agent --resume <id>`
4. Manual **Restore Previous Session** (⌘⇧O).
5. Pref disables auto-resume without clearing layout restore.

## Delivery slices

1. `paiku-pm` skill + this design  
2. Native shell + host boot (`:8787`, pack, menus)  
3. Ghostty Terminal v1 (tabs, Open/Clear)  
4. Terminal explorer (tree/preview/splitters/refs/themes/clipboard)  
5. Agent restore  
6. Shelves  
7. Skills  
8. Connect MCP  
9. Updater + installers; retire Tauri as default macOS runtime  
10. Full `paiku-pm` sign-off  

Each slice requires a **paiku-pm parity gate** before “done.”

## Testing / acceptance

- Manual: no dual nav; Ghostty fills pane; nav between all four surfaces.
- `curl http://127.0.0.1:8787/health` while app runs.
- Relaunch restores tabs; agent tabs resume when hooks present.
- Capture sync still works against native host.
- Final inventory in `.cursor/skills/paiku-pm/parity-checklist.md` all checked.

## Doc hygiene

After Terminal lands, propose updates to `AGENTS.md` and `docs/agent-kb/paiku-terminal.md` (ask before editing per repo rules).
