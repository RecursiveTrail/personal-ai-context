# Paiku embedded terminal

Date: 2026-11-29  
Status: approved for planning  
Scope: desktop app (`apps/desktop`) — interactive multi-tab shell on `#/terminal`

## Goal

Give Paiku a real interactive terminal so users can run any CLI inside the app (Claude Code, Cursor CLI, ChatGPT CLI, shell tools, etc.) without leaving the companion.

## Decisions

| Choice | Decision |
|--------|----------|
| Purpose | General interactive shell (PTY), not a single-app launcher |
| Placement | Full page route `#/terminal` with topbar link **Terminal** |
| Starting cwd | User home directory |
| Session lifetime | Persist across in-app navigation; die on Paiku quit |
| Tabs | Multiple sessions in v1 (create / close) |
| Implementation | xterm.js in React + Rust PTY manager via `portable-pty` |
| Output encoding | `terminal://data` carries UTF-8 text (lossy for rare non-UTF8 bytes is acceptable in v1) |
| Scrollback across routes | Terminal UI stays mounted (hidden) when leaving `#/terminal`, so xterm scrollback and focus state survive navigation |
| Shell | `$SHELL` when set; otherwise platform default (`/bin/zsh` macOS, `powershell`/`cmd` Windows, `/bin/bash` Linux) |
| Pack / MCP | Unchanged — terminal does not touch pack format or MCP tools |

## Non-goals

- Cwd or shell pickers, split panes, session restore after app relaunch
- One-click launch shortcuts for Claude / Cursor / ChatGPT
- Skills registry, Git sync
- Sandboxed or allowlisted command execution
- Terminal in browser capture
- Changes to pack format, MCP, or HTTP sync

## Architecture

```text
Topbar: Home | Connect MCP | Terminal
                │
                ▼
         #/terminal (full page)
         ┌─────────────────────────────┐
         │ [Tab1] [Tab2] [+]           │
         │ ┌─────────────────────────┐ │
         │ │ xterm.js (active tab)   │ │
         │ └─────────────────────────┘ │
         └────────────┬────────────────┘
                      │ Tauri commands + events
                      ▼
         Rust TerminalSessions (Tauri process)
         - session id → PTY
         - cwd = user home
         - lives for app lifetime
```

Sessions are owned by the Tauri process. Leaving `#/terminal` does not kill PTYs; the React Terminal view stays mounted but hidden so scrollback continues. Quitting Paiku closes all PTYs. The pack store, HTTP sync, and `personal-os-mcp` stay independent of the terminal.

## UI

### Chrome

1. Add **Terminal** to `deskNav` → `#/terminal` (same `NavLink` / `isActive` pattern as Home and Connect MCP).

### Terminal page (`#/terminal`)

1. Full height under the topbar (same app-shell flex pattern as desk / connect).
2. Tab strip: titles `Terminal 1`, `Terminal 2`, …; **+** creates a session; **×** closes and kills that PTY.
3. Active tab fills remaining space with xterm (dark terminal chrome). Fit addon resizes on container / window resize.
4. First visit auto-creates one session if none exist.
5. If all tabs are closed: empty state with short copy and **New terminal**.

### Out of UI scope

No cwd path control, shell selector, command palette, or agent-specific launch buttons.

## Rust API and data flow

### Commands

| Command | Behavior |
|---------|----------|
| `terminal_list` | Return `{ id, title }[]` for live sessions |
| `terminal_create` | Spawn PTY; cwd = home; return `{ id, title }` |
| `terminal_write` | `{ id, data }` → write to that PTY |
| `terminal_resize` | `{ id, cols, rows }` |
| `terminal_close` | Kill PTY and remove from the session map |

### Events

| Event | Payload |
|-------|---------|
| `terminal://data` | `{ id, data }` — UTF-8 PTY output for xterm |
| `terminal://exit` | `{ id, code? }` — shell exited |

### Frontend flow

- App shell keeps the Terminal view mounted for the app lifetime (hidden when route ≠ `#/terminal`) so PTY output keeps feeding xterm and scrollback survives navigation.
- First mount: `terminal_list`; if empty, `terminal_create`.
- xterm `onData` → `terminal_write`.
- PTY reader → `terminal://data` → xterm instance for that session id.
- Fit / window resize → `terminal_resize` (also when Terminal becomes visible again).
- Tab close → `terminal_close`.
- On `terminal://exit`: remove that tab and show a brief inline status line under the tab strip (v1: no “exited” zombie tab).

### Errors

- Create failure (missing shell / PTY): inline status under the tab strip; do not leave an empty dead tab.
- Write / resize for unknown id: no-op (return ok / ignore); do not panic.
- App quit: tear down all sessions.

### Security

Local-only, same trust model as the user’s own terminal. No command sandbox or allowlist in v1. Document this in the desktop README.

## Testing

- **Rust:** create → list → close; unknown-id write/resize safe; exit removes session.
- **Frontend:** Terminal nav → `#/terminal`; create/close tabs; empty state; auto-create when list empty (Tauri mocked).
- **Manual:** run interactive CLIs; navigate away and back (session intact); resize; multi-tab; quit leaves no orphaned shell processes.

## Docs

- Update `apps/desktop/README.md` and `CHANGELOG.md` when implementing.
- Ask before changing `AGENTS.md` / `docs/agent-kb/` (doc hygiene).
