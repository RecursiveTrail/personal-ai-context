# Paiku — Native in-window Terminal route

Date: 2026-12-07  
Status: approved (implementing)  
Scope: `apps/desktop` macOS Terminal workbench  
Related: [libghostty terminal](./2026-12-06-paiku-libghostty-terminal-design.md), [agent-kb paiku-terminal](../../agent-kb/paiku-terminal.md)

## Goal

Replace the React `#/terminal` workbench with an **AppKit-owned Terminal route** (tabs, workspace tree, preview, Ghostty grid) so Metal is no longer a sibling fighting WKWebView. Desk / Skills / Connect stay React.

Success: open Terminal → full native UI, no white Cmd+A flash / overlay hit-test bugs; switch to Shelves → webview returns with React pages intact; UX parity with today’s TerminalPage.

## Decisions

| Choice | Decision |
|--------|----------|
| Scope | **Full Terminal route** (option 2): Rust owns tabs + tree/preview + grid |
| Toolkit | **AppKit** via existing `objc2` stack (same hierarchy as Ghostty) |
| Webview while Terminal active | **Hide WKWebView** (`setHidden(true)`); show native workbench as content sibling filling the window |
| Ghostty parenting | Host views are children of the workbench **terminal pane**, not overlays above WKWebView |
| Non-Terminal routes | Unhide WKWebView; hide workbench; React HashRouter navigates |
| Nav while Terminal active | Native top strip: Terminal / Shelves / Skills / MCP → emit `paiku://navigate` for React |
| Prefs / paste-ask | Native panels/sheets on macOS (parity with ask/allow/deny) |
| Linux / Windows | Keep React `TerminalPage` + `@xterm` (no AppKit workbench) |
| TermView / `PAIKU_GHOSTTY=0` | Workbench still owns chrome; grid falls back to TermView inside the pane |
| Pack / MCP / Capture | Unchanged (local-first) |

## Non-goals

- Rewriting Desk / Skills / Connect in Rust
- Separate Terminal `NSWindow`
- Perfect pixel clone of every CSS detail on day one (match layout and behavior)
- Windows/Linux native workbench in this change

## Architecture

```text
App (Tauri)
  contentView
    ├── WKWebView          (hidden when Terminal route active)
    │     Desk / Skills / Connect / app topbar (non-terminal)
    └── TerminalWorkbench  (AppKit, hidden otherwise)
          ├── NavStrip (Terminal | Shelves | Skills | MCP)
          ├── TabBar + workspace label + New/Close
          └── NSSplitView
                ├── FileTree
                ├── TerminalPane → GhosttyHostView(s) / TermView
                └── FilePreview
```

### Route activation

1. React `App` watches `pathname === "/terminal"` (and `!updateOpen`).
2. Calls `terminal_route_set_active({ active, chrome_obscured })`.
3. Rust: if active → hide webview, show workbench, layout, ensure ≥1 session; else reverse.
4. Native nav to `/shelves` etc. → `app.emit("paiku://navigate", path)` → React `navigate` → deactivates Terminal.

### Session / Ghostty

- Reuse `GhosttyOverlay` / `SurfaceHub` / `TerminalSessions`.
- Bounds come from the workbench terminal pane’s AppKit frame (no React MutationObserver IPC).
- One Ghostty surface per tab `session_id`; hide inactive; free on close.
- Keys: existing AppKit local monitor (host is first responder in pane).

### Restart snapshot

- Rust owns tab list snapshot; expose via existing restart state path or `terminal_restart_snapshot` for Update dialog.
- React Update flow still calls into Rust for terminal tab list when on native route.

## Phases

1. **Shell** — Workbench + nav + tabs + Ghostty in pane; hide webview; React TerminalPage becomes inactive shim on macOS (or removed from tree when native).
2. **Tree / preview** — Splitters, workspace open/clear/cd, tree context actions, preview + add-ref-to-terminal.
3. **Prefs / paste-ask / cleanup** — Native prefs + clipboard prompt; delete macOS React TerminalPage usage; update `docs/agent-kb/paiku-terminal.md`.

## UX parity checklist

- [ ] Multi-tab create / switch / close / empty state
- [ ] Ghostty (or TermView) fills pane; agent TUIs full width
- [ ] Leave Terminal hides workbench; sessions stay alive
- [ ] Workspace open / clear + cd active tab
- [ ] File tree + preview + splitters
- [ ] Prefs themes + clipboard ask/allow/deny + paste prompt
- [ ] Update dialog obscures / hides workbench while open
- [ ] Restart snapshot restore
- [ ] Linux/Windows still use React TerminalPage

## Key files

| Path | Role |
|------|------|
| `apps/desktop/src-tauri/src/terminal_workbench.rs` | Native workbench UI + route active |
| `apps/desktop/src-tauri/src/ghostty_surface.rs` | Parent to pane (not webview overlay) when workbench owns |
| `apps/desktop/src-tauri/src/lib.rs` | `terminal_route_set_active`, navigate emit |
| `apps/desktop/src/App.tsx` | Drive route active; listen navigate; drop TerminalPage on macOS |
| `docs/agent-kb/paiku-terminal.md` | Invariants for native route |
