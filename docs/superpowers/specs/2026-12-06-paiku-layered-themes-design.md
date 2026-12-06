# Paiku layered themes, MCP rename, and page scroll fix

Date: 2026-12-06  
Status: approved (ship)  
Scope: desktop (`apps/desktop`) — three independent theme layers with VS Code–inspired built-ins; rename Connect MCP → MCP; remove spurious page-level vertical scrollbars

## Goal

Let users theme **Workbench** (app shell, header, nav, shelves, skills, MCP, file explorer), **Editor** (file preview), and **Terminal** (xterm) independently, with coherent built-in presets. Also rename the Connect MCP nav item to **MCP** and stop whole-page vertical scrollbars on Terminal / Shelves / Skills / MCP.

## Decisions

| Choice | Decision |
|--------|----------|
| Layers | **Three:** Workbench, Editor, Terminal |
| Header / explorer / other pages | All use **Workbench** tokens |
| File preview | **Editor** tokens only |
| xterm | **Terminal** theme (existing `TerminalTheme` + ANSI maps) |
| Built-in presets | Shared catalog; each preset defines all three layers’ token packs |
| Preferences | Three dropdowns (Workbench / Editor / Terminal), same preset list; terminal still allows custom font/colors when Terminal preset is Custom |
| Defaults | All three layers = `paiku-soft` (current Soft / Catppuccin Latte look) |
| Persistence | Extend `~/.paiku/paiku-terminal.json`: `workbenchThemeId`, `editorThemeId`, keep `theme` as terminal |
| Scroll | App shell + page hosts `overflow: hidden`; only intentional inner panes scroll |
| Nav label | **MCP** (route `/connect` unchanged) |

## Built-in presets (VS Code–inspired)

| Id | Inspiration | Character |
|----|-------------|-----------|
| `paiku-soft` | Current Soft / Catppuccin Latte | Default light, soft surfaces |
| `light-plus` | VS Code Light+ | Clean bright light, blue accent |
| `quiet-light` | Quiet Light | Warm paper light |
| `dark-plus` | VS Code Dark+ | Neutral dark workbench |
| `solarized-dark` | Solarized Dark | Existing terminal solarized, matched UI |
| `monokai` | Monokai | Existing terminal monokai, matched UI |

Each preset provides:

- **Workbench:** canvas, surface, surfaceLow, surfaceElevated, ink, inkMuted, outline, line, primary, danger, …
- **Editor:** background, foreground, gutter, lineHighlight, border, selection (maps to `--editor-*`)
- **Terminal:** existing `TerminalTheme` fields + ANSI via `toXtermTheme`

Selecting a Workbench preset does **not** auto-change Editor/Terminal (independent). First-run / migrate: if only legacy `theme` exists, set workbench + editor ids to `paiku-soft` and keep terminal `theme` as today (map old `default` → soft terminal colors).

## Preferences UI

Preferences modal sections:

1. **Workbench** — preset `<select>`
2. **Editor** — preset `<select>`
3. **Terminal** — existing `TerminalThemePanel` (presets include the shared catalog ids; custom still supported)

Live apply: workbench vars on `document.documentElement` (or `.app-shell`); editor vars on `.filePreviewPane` / preview host; terminal as today on page + xterm.

## Scrollbar fix

- `.app-shell { height: 100%; overflow: hidden; }`
- Visible page hosts (desk, skills, connect, terminal) fill remaining height with `min-height: 0; overflow: hidden`
- Inner columns/panes that need scroll keep `overflow: auto`
- No document-level scrollbar when content fits the window

## MCP rename

- Nav link text: **MCP**
- `aria-label` / region name: **MCP**
- Tests and README strings updated; route stays `/connect`

## Non-goals

- Per-syntax token editor (TextMate scopes)
- Syncing three layers when one changes (optional “Apply to all” later)
- Separate explorer-only theme (explorer = workbench)
- Changing pack format / MCP protocol

## Testing

- Preset catalogs expose expected ids; applying workbench updates CSS vars on shell
- Editor vars on preview; terminal theme still drives xterm
- Prefs load/save new ids with backward-compatible defaults
- Nav shows MCP; App test updated
- Layout: app-shell overflow hidden (CSS assertion or smoke)

## Follow-ups

- “Apply theme to all layers” button
- High-contrast / accessibility themes
- Syntax highlighting theme for code preview
