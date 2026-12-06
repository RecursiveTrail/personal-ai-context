# Paiku Terminal explorer ergonomics

Date: 2026-12-06  
Status: approved  
Scope: desktop app (`apps/desktop`) — file tree path actions (copy / reveal); terminal cursor visibility, selection, and clipboard; host quality for interactive CLI choice UIs

Related: [2026-12-06 Terminal workspace UX](./2026-12-06-paiku-terminal-workspace-ux-design.md)

## Goal

Make the Terminal workspace easier for everyday agent/CLI work: copy or reveal paths from the file tree, see and trust the terminal cursor while typing, select/copy/paste text naturally, and host interactive “choose one” prompts (Cursor, Claude, inquirer-style TUIs) without mangled layout or stolen keys.

## Decisions

| Choice | Decision |
|--------|----------|
| Slice | Explorer path actions **plus** terminal cursor/selection/clipboard (not a larger Terminal 0.3 pack) |
| Explorer UI | Right-click context menu only (no row ⋯ menu) |
| Copy Path | Workspace-relative (`src/foo.ts`) |
| Copy Absolute Path | Full OS path from backend |
| Reveal | macOS: Reveal in Finder; Windows: Reveal in File Explorer; Linux: Open Containing Folder |
| Cursor | Block cursor by default; high-contrast cursor color from theme; blink on |
| Clipboard | Cmd/Ctrl+C copies selection (else interrupt); Cmd/Ctrl+V pastes; right-click Copy/Paste |
| TUI host | Faithful xterm host (`TERM=xterm-256color`, UTF-8, fit/resize, focus) — do not re-skin agent menus |

## Non-goals

- Split terminals, scrollback search, clickable paths in output, command palette
- “Open in terminal” / `cd` here (follow-up)
- Drag path from tree into terminal (follow-up)
- Preferences UI for cursor style (block-only default this slice)
- Rewriting shell line buffers on Delete when text is selected in xterm (PTY limitation)
- Custom React widgets that replace Claude/Cursor choice UIs
- Pack format, MCP, or Capture sync changes

## Architecture

```text
FileTree right-click
        │
        ├─ Copy Path          → clipboard (relative)
        ├─ Copy Absolute Path → resolve_abs + clipboard
        └─ Reveal…            → show_item_in_folder(abs)

XtermPane
        │
        ├─ theme cursor / cursorAccent / block cursor
        ├─ selection + Copy/Paste (kbd + context menu)
        └─ focus + fit/resize → PTY (arrow keys, menus)
```

## 1. File tree context menu

### Trigger

- `contextmenu` on a file or folder row in the workspace file tree.
- Menu closes on Escape, outside click, or choosing an action.

### Items

| Label | Target | Behavior |
|-------|--------|----------|
| Copy Path | file or folder | `navigator.clipboard.writeText(relativePath)` with `/` separators |
| Copy Absolute Path | file or folder | Resolve via Tauri (`workspaceCwd` + relative → absolute); write absolute string |
| Reveal in Finder / Reveal in File Explorer / Open Containing Folder | file or folder | Platform-native reveal of that path (folder reveals itself; file reveals parent and selects the file when the OS API supports it) |

### Backend

- Add a thin Tauri command (or reuse opener APIs) that:
  1. Joins workspace root + relative path safely (no `..` escape outside workspace).
  2. Returns the absolute path for copy.
  3. Reveals the path in the OS file manager (`showItemInFolder` / equivalent for Tauri 2).
- Relative paths remain the frontend source of truth for Copy Path (no round-trip required).

### Labels

- macOS: **Reveal in Finder**
- Windows: **Reveal in File Explorer**
- Linux: **Open Containing Folder**
- Detect platform once in the frontend (Tauri OS plugin or existing env) so the menu string matches the host.

## 2. Terminal cursor

### Defaults

- `cursorBlink: true`
- `cursorStyle: "block"` (xterm option)
- Theme `cursor` color must contrast against `background`; when applying theme, set xterm `cursor` and a readable `cursorAccent` (not blindly equal to background if that hides the glyph).

### Theme packs

- Soft / Solarized / Monokai chrome tokens already define accent from cursor; verify xterm cursor remains visible on each preset after skinning.
- Custom themes: if cursor ≈ background, nudge cursor toward a high-contrast fallback (e.g. accent or inverted fg).

## 3. Selection and clipboard

### Selection

- Mouse drag selects text in the active xterm pane (xterm default selection).
- Selection highlight uses theme selection colors where configurable.

### Keyboard

| Shortcut | With selection | Without selection |
|----------|----------------|-------------------|
| Cmd/Ctrl+C | Copy selection to clipboard; do **not** send Ctrl+C to PTY | Send Ctrl+C to PTY (interrupt) |
| Cmd/Ctrl+V | Paste clipboard into PTY | Paste clipboard into PTY |
V1 ships Copy and Paste only (no Select-all shortcut in this slice).

### Context menu (terminal)

- Right-click on the xterm pane: **Copy** (enabled when selection non-empty), **Paste**.

### Implementation notes

- Prefer `@xterm/addon-clipboard` if compatible with current `@xterm/xterm` major; otherwise wire `navigator.clipboard` + `term.onSelectionChange` / `term.attachCustomKeyEventHandler`.
- Do not let React key handlers on parent pages swallow arrows, Enter, or Esc while the terminal is focused.

## 4. Host quality for interactive choice UIs

Already present or audit/fix in this slice:

- `TERM=xterm-256color` and UTF-8 `LANG` on shell spawn (keep).
- FitAddon + `terminal_resize` on activate, window resize, and splitter drag (close any gaps so TUI menus get correct cols/rows).
- Focus xterm when the user clicks the pane or switches to a terminal tab.
- No React-level capture of arrow keys / Esc intended for the PTY.

Out of scope: mouse-reporting toggle UI, Nerd Fonts installer, WebGL renderer.

## Testing

- File tree: context menu on file and folder; Copy Path clipboard value; Copy Absolute Path matches backend join; Reveal invokes Tauri command (mocked in unit tests).
- Path safety: rejecting `..` escape attempts in the absolute-path resolver.
- Terminal: theme apply sets block cursor + contrasting cursor color; Copy with selection does not call `terminalWrite` with `\x03`; Paste calls `terminalWrite` with clipboard text.
- Focus: clicking pane focuses xterm (test where practical).

## Out of scope follow-ups

- Open / cd here from tree
- Drag path into terminal
- Scrollback search, split panes, clickable output paths
- Cursor style preference in Preferences
- Mouse reporting for clickable TUI lists
