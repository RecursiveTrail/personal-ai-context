# Paiku terminal workspace folder and theme

Date: 2026-11-29  
Status: approved for planning  
Scope: desktop app (`apps/desktop`) — Open Folder for new-tab cwd; terminal theme presets + basics with persist

## Goal

Let users pick a workspace folder (VS Code–like File menu + shortcut) so **new** terminal tabs start in that directory, and customize terminal appearance (presets plus font/size/colors) from a panel on `#/terminal`, with settings saved on disk.

## Decisions

| Choice | Decision |
|--------|----------|
| Open Folder effect | Sets cwd for **new** tabs only; existing sessions unchanged |
| Default cwd | User home when no workspace is set |
| UI / shortcut | Native **File → Open Folder…**; **⌘O** (macOS) / **Ctrl+O** (Windows/Linux) |
| Clear workspace | Control on Terminal status strip (new tabs return to home) |
| Theme depth | Presets + basics: font family, font size, foreground, background, cursor |
| Theme UI | Panel/drawer on Terminal page; live apply to all open panes |
| Persistence | `~/.personal-os/chit-terminal.json` (outside the pack) |
| Implementation | `tauri-plugin-dialog` + native menu; prefs module in Rust; xterm options from React |

## Non-goals

- File tree / explorer, opening files in an editor
- `cd` into the active tab when folder changes
- Prefs inside pack `_meta/`
- ANSI 16 palette editor, opacity, cursor style knobs
- App-wide Paiku UI theming / full `#/settings` route
- Pack format, MCP, or HTTP sync changes

## Architecture

```text
File → Open Folder… (⌘O / Ctrl+O)
        │
        ▼
 tauri-plugin-dialog (folder)
        │
        ▼
 TerminalPrefs { workspaceCwd, theme }
        │  load/save ~/.personal-os/chit-terminal.json
        ▼
 terminal_create(cwd = workspaceCwd ?? home)
        │
        ▼
 xterm panes ← theme (fontFamily, fontSize, fg/bg/cursor)
```

Native File menu lives in the Tauri window menu. Theme panel is React-only on `#/terminal`. Pack store / MCP / HTTP stay independent.

## Open Folder

1. **File → Open Folder…** opens a native directory picker.
2. On confirm, write `workspaceCwd` to prefs and show the path on the Terminal status strip.
3. Cancel → no-op.
4. **Clear workspace** on the status strip sets `workspaceCwd` to null; new tabs use home again.
5. `terminal_create` reads current prefs for cwd; the UI does not pass an override path in v1.

## Theme

### Prefs shape

```json
{
  "workspaceCwd": null,
  "theme": {
    "preset": "default",
    "fontFamily": "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace",
    "fontSize": 14,
    "foreground": "#f5f0eb",
    "background": "#1e1b19",
    "cursor": "#f5f0eb"
  }
}
```

### Presets (v1)

| Id | Role |
|----|------|
| `default` | Current Paiku dark terminal |
| `solarized-dark` | Solarized Dark–inspired fg/bg/cursor |
| `monokai` | Monokai-inspired fg/bg/cursor |

Selecting a preset fills the five basic fields. Editing any field after that sets `preset` to `"custom"`.

### Panel

- **Theme** control on the Terminal tab strip opens a drawer/side panel.
- Controls: preset `<select>`, font family text, font size number (clamped 10–32), three color inputs.
- Changes apply immediately to all mounted `XtermPane`s; prefs write is debounced (~300ms).

## Rust / Tauri API

| Command / piece | Behavior |
|-----------------|----------|
| Prefs load/save | Read/write `~/.personal-os/chit-terminal.json`; missing/corrupt → defaults |
| `get_terminal_prefs` | Return current prefs |
| `set_terminal_prefs` | Validate + persist + return saved prefs |
| `pick_workspace_folder` | Folder dialog → update `workspaceCwd` → return path or null if cancel |
| `clear_workspace_folder` | Clear `workspaceCwd` → return prefs |
| `terminal_create` | Spawn with `workspaceCwd` if set, else home |
| Native menu | File → Open Folder…; accelerator CmdOrCtrl+O invokes `pick_workspace_folder` in Rust and emits `terminal://prefs` so the UI refreshes the path strip |

### Errors

- Dialog cancel: no error, no prefs change.
- Invalid hex / out-of-range font size: reject field or clamp; inline status on panel.
- Prefs I/O failure: keep in-memory defaults; show brief status.

## Testing

- **Rust:** prefs round-trip; defaults on missing file; create uses workspace cwd when set; clear restores home; unknown write paths unchanged.
- **Frontend:** theme panel updates xterm options; path strip after pick/clear (dialog mocked); Terminal visible path / Clear control.
- **Manual:** File → Open Folder, ⌘O/Ctrl+O, new tab cwd, theme presets + tweaks survive relaunch, existing tabs keep old cwd.

## Docs

- Update `apps/desktop/README.md` and `CHANGELOG.md` when implementing.
- Ask before changing `AGENTS.md` / `docs/agent-kb/` (doc hygiene).
