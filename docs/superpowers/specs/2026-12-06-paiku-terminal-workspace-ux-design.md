# Paiku Terminal workspace UX

Date: 2026-12-06  
Status: approved  
Scope: desktop app (`apps/desktop`) — shared Terminal page theme skin, Preferences menu placement, selection line refs into the terminal, resizable workspace panes

Related: [2026-11-29 terminal workspace folder and theme](./2026-11-29-chit-terminal-workspace-theme-design.md) (cwd + theme prefs; path today is `~/.paiku/paiku-terminal.json`).

## Goal

Make `#/terminal` feel like one themed workspace: tree, file preview, and terminal share a polished look; panes are draggable; selected code can be sent to the active terminal as a `path:line` reference; Preferences lives under the Paiku menu after Check for Updates.

## Decisions

| Choice | Decision |
|--------|----------|
| Theme reach | Full Terminal **page** skin (tabs, status, tree, preview chrome, empty state) — not Shelves/Skills/global app chrome |
| Theme tokens | Curated pack per preset (surface, border, muted, accent, selection, etc.), not naive fg/bg-only derivation |
| Presets | Keep Soft (Catppuccin Latte), Solarized Dark, Monokai; custom edits core colors with derived chrome fallbacks |
| Line-ref format | `relative/path:12-34` (single line → `path:12`) |
| Selection source | Text selection in the file preview |
| Add to Terminal | Insert ref into the active session; Copy always available when selection exists |
| No active session | Copy works; Add disabled; optional status “No terminal session” |
| Markdown preview | Line refs from code preview only in V1 |
| Resize | Drag vertical splitters for tree \| preview \| terminal |
| Width persistence | Session-only (not written to `paiku-terminal.json`) |
| Preferences menu | Under Paiku (app) menu after Check for Updates…; remove from File; `CmdOrCtrl+,` unchanged |

## Non-goals

- Persisting pane widths across launches
- App-wide theming outside `#/terminal`
- New preset catalog beyond the three existing ones (polish tokens only)
- Full code editor (multi-cursor, gutter-only selection, LSP)
- Changing pack format, MCP, or Capture sync
- ANSI 16 palette editor in Preferences

## Architecture

```text
TerminalTheme (prefs)
        │
        ├─► toXtermTheme → XtermPane
        └─► chromeTokens(theme) → CSS vars on .terminalPage
                 │
                 ▼
        tree / preview / tabs / status / empty

FilePreview selection → "path:start-end"
        ├─► Add → write to active PTY / terminal input
        └─► Copy → clipboard

Drag splitters → flex widths (session) → xterm refit
Paiku menu: … Updates → Preferences…
```

## 1. Shared theme skin

### Token pack

Each preset defines (in TS, mirrored for tests; Rust prefs schema unchanged for v1):

| Token | Role |
|-------|------|
| `background` | Page / terminal pane base |
| `surface` | Sidebars, tab bar, preview chrome |
| `surfaceElevated` | Hover / selected rows, active tab |
| `border` | Hairlines, splitter track |
| `foreground` | Primary text |
| `muted` | Status, gutters, secondary labels |
| `accent` | Focus / interactive highlight (from cursor or preset accent) |
| `selection` | Text selection in preview |
| `danger` | Error status |

Apply as CSS custom properties on `.terminalPage` (e.g. `--term-bg`, `--term-fg`, …). Descendants consume these instead of global `--surface` / `--outline` where they should follow the terminal theme.

### Custom preset

When `preset === "custom"`, keep user `foreground` / `background` / `cursor` / font fields. Derive remaining chrome tokens with simple rules (e.g. surface = slight shift of background; muted = blend toward fg; accent = cursor; selection = muted-with-alpha). Prefer readable contrast over perfect hue matching.

### xterm

Unchanged path: `toXtermTheme` + existing ANSI maps for the three presets.

### Preferences UI

Existing modal + `TerminalThemePanel` remain the editor. Live apply: updating prefs updates CSS vars and all open xterm panes.

## 2. Resizable panes

### Layout

`.terminalWorkspace` is a horizontal flex row:

1. File tree (optional collapse via existing toggle)
2. Splitter A
3. File preview (omitted when no file open)
4. Splitter B (only when preview is open; when closed, splitter A sits between tree and terminal)
5. Terminal main column

### Interaction

- Pointer drag on splitter updates adjacent flex-basis / width.
- Minimums: tree ~140px (collapsed tree keeps current narrow chrome), preview ~200px, terminal ~200px.
- Cursor `col-resize`; keyboard optional later (not required for v1).
- On width change, call the same xterm fit path used on window resize for the active pane (and preferably all mounted panes).

### Persistence

Do **not** extend `TerminalPrefs` / `paiku-terminal.json` for pane widths in this version. Refresh resets to defaults (current CSS defaults as starting flex).

## 3. Add to Terminal / Copy line refs

### Computing the ref

From code preview (`CodeView`):

1. Read `window.getSelection()` (or equivalent) scoped to the preview body.
2. Map selection endpoints to 1-based line numbers via the line row DOM (each `.fileCodeLine`).
3. Normalize `start ≤ end`.
4. Build `relativePath:start-end` or `relativePath:start` when equal.
5. Path is the preview’s workspace-relative path (forward slashes).

### Actions

When a non-empty selection yields a valid range:

- **Add to Terminal** — write the ref string (plus a trailing space if needed so the next typed char is separate) into the active terminal session via the existing write API. Focus the terminal afterward when possible.
- **Copy** — `navigator.clipboard.writeText(ref)`.

UI: small floating toolbar near the selection on mouseup after a non-collapsed selection; dismiss on Escape, click outside, or selection clear.

No selection → no toolbar.

No active terminal session → Add disabled; Copy still works; optional status “No terminal session”.

### Markdown

V1: line-ref Add/Copy from **code** preview only. Markdown rendered view can ship without this until source-line mapping is solid.

## 4. Preferences menu placement

### macOS

- Remove **Preferences…** from the File submenu.
- Insert **Preferences…** into the Paiku app menu **immediately after** **Check for Updates…** (Updates already sits below About).
- Keep accelerator `CmdOrCtrl+,`.
- Existing `MENU_PREFERENCES` id and `listenOpenPreferences` / modal flow stay.

### Windows / Linux

- Remove Preferences from File.
- Place Preferences after Check for Updates in the same menu that hosts Updates today (Help, or a dedicated app menu if present). Accelerator unchanged.

## Testing

- Theme: switching preset updates CSS vars on `.terminalPage` and xterm theme; Soft/Solarized/Monokai token packs have stable snapshots or explicit expected hex values.
- Splitters: drag changes widths; closing preview collapses to tree|terminal; min widths respected; refit invoked (mock/spy).
- Line refs: selection spanning lines 12–34 yields `file.ts:12-34`; single line yields `file.ts:12`; Copy writes clipboard; Add calls terminal write with active id.
- Menu: Preferences not under File; under Paiku/Help after Updates (platform-specific unit or menu-structure test where feasible).

## Out of scope follow-ups

- Persist splitter positions in prefs
- Markdown source-line mapping for refs
- Additional curated presets
- Keyboard-accessible splitter nudging
