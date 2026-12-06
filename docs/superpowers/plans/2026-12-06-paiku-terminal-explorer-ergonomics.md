# Paiku Terminal Explorer Ergonomics Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add file-tree Copy Path / Copy Absolute Path / Reveal-in-OS actions, and fix terminal cursor visibility plus selection copy/paste so interactive CLI menus work reliably.

**Architecture:** Reuse `workspace_fs::resolve_under_root` for safe absolute paths; add Tauri commands for resolve + OS reveal; React context menu on `FileTree`. Terminal fixes stay in `XtermPane` / `terminalTheme` (block cursor, contrast, clipboard key handling) without new PTY protocol.

**Tech Stack:** React 19 + Vitest; Tauri 2 + `portable-pty`; `@xterm/xterm` (+ optional `@xterm/addon-clipboard` if version-compatible). Spec: `docs/superpowers/specs/2026-12-06-paiku-terminal-explorer-ergonomics-design.md`.

## Global Constraints

- Slice = explorer path actions **plus** terminal cursor/selection/clipboard only.
- Explorer UI = right-click context menu only (no row ⋯).
- Copy Path = workspace-relative with `/`; Copy Absolute Path = OS absolute from backend.
- Reveal labels: macOS **Reveal in Finder**; Windows **Reveal in File Explorer**; Linux **Open Containing Folder**.
- Cursor = block + blink; high-contrast vs background.
- Cmd/Ctrl+C copies when selection exists (else interrupt to PTY); Cmd/Ctrl+V pastes; terminal right-click Copy/Paste.
- Do not re-skin agent choice UIs; host them faithfully (`TERM=xterm-256color`, fit/resize, focus).
- No Select-all shortcut, no cd-here, no scrollback search, no split panes in this slice.
- Do not edit `AGENTS.md` / `docs/agent-kb/` until asked after the last task.
- Ignore `._*` AppleDouble files under `apps/desktop` on exFAT.

## File structure

| Path | Role |
| --- | --- |
| `apps/desktop/src-tauri/src/workspace_fs.rs` | Existing resolve; add reveal helper tests as needed |
| `apps/desktop/src-tauri/src/lib.rs` | `resolve_workspace_path`, `reveal_workspace_path` commands |
| `apps/desktop/src/lib/tauriApi.ts` | Frontend wrappers |
| `apps/desktop/src/lib/revealLabel.ts` | Platform reveal menu label |
| `apps/desktop/src/lib/revealLabel.test.ts` | Label unit tests |
| `apps/desktop/src/components/FileTree.tsx` | Context menu UI |
| `apps/desktop/src/components/FileTree.test.tsx` | Menu / clipboard / invoke tests |
| `apps/desktop/src/lib/terminalTheme.ts` | Cursor contrast + block-friendly theme |
| `apps/desktop/src/lib/terminalTheme.test.ts` | Contrast / cursorAccent tests (create if missing) |
| `apps/desktop/src/components/XtermPane.tsx` | Block cursor, clipboard keys, context menu, focus |
| `apps/desktop/src/components/XtermPane.test.tsx` | Clipboard key behavior tests |
| `apps/desktop/src/App.css` | Context menu styles (`--term-*` when under terminal page) |
| `apps/desktop/README.md` / `CHANGELOG.md` | Docs |
| Spec status → `approved` |

---

### Task 1: Resolve + reveal Tauri commands (TDD)

**Files:**
- Modify: `apps/desktop/src-tauri/src/workspace_fs.rs` (optional thin `absolute_path_string` helper)
- Modify: `apps/desktop/src-tauri/src/lib.rs`
- Test: extend `workspace_fs` tests; cargo test for reveal command string building if extracted

**Interfaces:**
- Consumes: `workspace_fs::resolve_under_root`, `require_workspace_root`
- Produces:
  - `resolve_workspace_path(relative_path: String) -> Result<String, String>` — absolute path string
  - `reveal_workspace_path(relative_path: String) -> Result<(), String>` — OS reveal
  - Pure helper (recommended): `pub fn reveal_command(path: &Path) -> Result<(String, Vec<String>), String>` returning program + args per OS for testability

- [ ] **Step 1: Write failing Rust tests for reveal_command**

In `workspace_fs.rs` tests (or new `reveal.rs` module), add:

```rust
#[test]
fn reveal_command_shape() {
    let p = PathBuf::from("/tmp/example/file.ts");
    let (prog, args) = reveal_command(&p).unwrap();
    #[cfg(target_os = "macos")]
    {
        assert_eq!(prog, "open");
        assert_eq!(args, vec!["-R".into(), p.to_string_lossy().into()]);
    }
    #[cfg(target_os = "windows")]
    {
        assert_eq!(prog, "explorer");
        assert!(args.iter().any(|a| a.contains("file.ts")));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // xdg-open parent directory
        assert_eq!(prog, "xdg-open");
        assert_eq!(args.len(), 1);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

```sh
cd apps/desktop/src-tauri && CARGO_TARGET_DIR=/tmp/paiku-desktop-target cargo test reveal_command_shape -- --nocapture
```

Expected: FAIL (undefined `reveal_command`)

- [ ] **Step 3: Implement reveal_command + Tauri commands**

```rust
pub fn reveal_command(path: &Path) -> Result<(String, Vec<String>), String> {
    #[cfg(target_os = "macos")]
    {
        return Ok(("open".into(), vec!["-R".into(), path.to_string_lossy().into_owned()]));
    }
    #[cfg(target_os = "windows")]
    {
        // explorer /select,<path> — path must not be separately arg-split incorrectly
        let arg = format!("/select,{}", path.to_string_lossy());
        return Ok(("explorer".into(), vec![arg]));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent()
                .map(|p| p.to_path_buf())
                .ok_or_else(|| "no parent directory".to_string())?
        };
        return Ok(("xdg-open".into(), vec![dir.to_string_lossy().into_owned()]));
    }
    #[allow(unreachable_code)]
    Err("reveal not supported on this OS".into())
}
```

Wire in `lib.rs`:

```rust
#[tauri::command]
async fn resolve_workspace_path(
    relative_path: String,
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
) -> Result<String, String> {
    let root = require_workspace_root(&prefs.lock())?;
    let abs = workspace_fs::resolve_under_root(&root, &relative_path)?;
    Ok(abs.to_string_lossy().into_owned())
}

#[tauri::command]
async fn reveal_workspace_path(
    relative_path: String,
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
) -> Result<(), String> {
    let root = require_workspace_root(&prefs.lock())?;
    let abs = workspace_fs::resolve_under_root(&root, &relative_path)?;
    let (prog, args) = workspace_fs::reveal_command(&abs)?;
    std::process::Command::new(prog)
        .args(args)
        .spawn()
        .map_err(|e| format!("reveal failed: {e}"))?;
    Ok(())
}
```

Register both in `invoke_handler`. Reuse existing escape rejection from `resolve_under_root`.

- [ ] **Step 4: Run tests**

```sh
cd apps/desktop/src-tauri && CARGO_TARGET_DIR=/tmp/paiku-desktop-target cargo test reveal_command_shape -- --nocapture
CARGO_TARGET_DIR=/tmp/paiku-desktop-target cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml workspace_fs::
```

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src-tauri/src/workspace_fs.rs apps/desktop/src-tauri/src/lib.rs
git commit -m "$(cat <<'EOF'
Add workspace path resolve and OS reveal commands.

EOF
)"
```

---

### Task 2: FileTree context menu (TDD)

**Files:**
- Create: `apps/desktop/src/lib/revealLabel.ts`
- Create: `apps/desktop/src/lib/revealLabel.test.ts`
- Modify: `apps/desktop/src/lib/tauriApi.ts`
- Modify: `apps/desktop/src/components/FileTree.tsx`
- Create: `apps/desktop/src/components/FileTree.test.tsx`
- Modify: `apps/desktop/src/App.css`
- Modify: `apps/desktop/src/App.test.tsx` invoke mock switch if needed for new commands

**Interfaces:**
- Consumes: `resolveWorkspacePath`, `revealWorkspacePath` from tauriApi
- Produces:
  - `export function revealLabel(os: "macos" | "windows" | "linux"): string`
  - FileTree context menu with Copy Path / Copy Absolute Path / Reveal…

- [ ] **Step 1: Write failing revealLabel + FileTree tests**

`revealLabel.test.ts`:

```ts
import { describe, expect, it } from "vitest";
import { revealLabel } from "./revealLabel";

describe("revealLabel", () => {
  it("returns platform-specific copy", () => {
    expect(revealLabel("macos")).toBe("Reveal in Finder");
    expect(revealLabel("windows")).toBe("Reveal in File Explorer");
    expect(revealLabel("linux")).toBe("Open Containing Folder");
  });
});
```

`FileTree.test.tsx` (mock `listWorkspaceDir`, `resolveWorkspacePath`, `revealWorkspacePath`, clipboard):

- Render with `workspaceCwd="/tmp/ws"`, load a file row `src/a.ts`
- `fireEvent.contextMenu` on the file button
- Expect menu with **Copy Path**, **Copy Absolute Path**, and reveal label
- Click Copy Path → clipboard `src/a.ts`
- Click Copy Absolute Path → invoke resolve → clipboard absolute
- Click Reveal → invoke `reveal_workspace_path` with relative path

- [ ] **Step 2: Run tests to verify fail**

```sh
npm test -w @personal-os/desktop -- --run src/lib/revealLabel.test.ts src/components/FileTree.test.tsx
```

Expected: FAIL

- [ ] **Step 3: Implement**

```ts
// revealLabel.ts
export function revealLabel(os: "macos" | "windows" | "linux"): string {
  switch (os) {
    case "macos":
      return "Reveal in Finder";
    case "windows":
      return "Reveal in File Explorer";
    case "linux":
      return "Open Containing Folder";
  }
}
```

Detect OS via `@tauri-apps/plugin-os` **only if already a dependency**; otherwise:

```ts
export function detectOs(): "macos" | "windows" | "linux" {
  const ua = navigator.userAgent.toLowerCase();
  if (ua.includes("mac")) return "macos";
  if (ua.includes("win")) return "windows";
  return "linux";
}
```

(Keep detection in `revealLabel.ts` or FileTree; prefer one exported `detectOs` for tests to mock.)

`tauriApi.ts`:

```ts
export const resolveWorkspacePath = (relativePath: string) =>
  invoke<string>("resolve_workspace_path", { relativePath });

export const revealWorkspacePath = (relativePath: string) =>
  invoke<void>("reveal_workspace_path", { relativePath });
```

`FileTree.tsx`: on context menu, `preventDefault`, store `{ path, x, y }` menu state; render a positioned `role="menu"` with three `menuitem` buttons. Copy Path uses `entry.path` as-is (already `/`). Absolute uses `resolveWorkspacePath`. Reveal uses `revealWorkspacePath`. Dismiss on Escape / outside click.

CSS: `.fileTreeMenu` using `--term-*` vars with fallbacks (menu is under `.terminalPage`).

- [ ] **Step 4: Run tests**

```sh
npm test -w @personal-os/desktop -- --run src/lib/revealLabel.test.ts src/components/FileTree.test.tsx
```

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/lib/revealLabel.ts apps/desktop/src/lib/revealLabel.test.ts apps/desktop/src/lib/tauriApi.ts apps/desktop/src/components/FileTree.tsx apps/desktop/src/components/FileTree.test.tsx apps/desktop/src/App.css apps/desktop/src/App.test.tsx
git commit -m "$(cat <<'EOF'
Add file tree context menu for copy path and reveal.

EOF
)"
```

---

### Task 3: Terminal cursor visibility (TDD)

**Files:**
- Modify: `apps/desktop/src/lib/terminalTheme.ts`
- Create or modify: `apps/desktop/src/lib/terminalTheme.test.ts`
- Modify: `apps/desktop/src/components/XtermPane.tsx`

**Interfaces:**
- Produces: `toXtermTheme` returns contrasting `cursor` / `cursorAccent`; Terminal constructed with `cursorStyle: "block"`, `cursorBlink: true`

- [ ] **Step 1: Write failing theme tests**

```ts
import { describe, expect, it } from "vitest";
import { DEFAULT_THEME, presetTheme, toXtermTheme } from "./terminalTheme";

describe("toXtermTheme cursor contrast", () => {
  it("keeps Soft cursor distinct from background", () => {
    const t = toXtermTheme(DEFAULT_THEME);
    expect(t.cursor).toBe("#dc8a78");
    expect(t.cursor).not.toBe(t.background);
    expect(t.cursorAccent).toBeTruthy();
  });

  it("nudges custom cursor when equal to background", () => {
    const t = toXtermTheme({
      preset: "custom",
      fontFamily: "monospace",
      fontSize: 14,
      foreground: "#eee",
      background: "#111",
      cursor: "#111",
    });
    expect(t.cursor).not.toBe("#111");
  });
});
```

- [ ] **Step 2: Run to verify fail**

```sh
npm test -w @personal-os/desktop -- --run src/lib/terminalTheme.test.ts
```

Expected: FAIL (missing file or no nudge)

- [ ] **Step 3: Implement**

In `toXtermTheme`:

- Always set `cursorStyle` is an **option** on `Terminal`, not ITheme — set in `XtermPane`: `cursorStyle: "block"`, `cursorBlink: true`.
- For ITheme: if `theme.cursor` equals `theme.background` (case-insensitive), set cursor to `theme.foreground` (or accent `#dc8a78` fallback).
- Set `cursorAccent` to `theme.background` when cursor ≠ background; if that still fails contrast for block glyph, use `theme.foreground` as cursor and `theme.background` as accent.

Apply `cursorStyle: "block"` in the `new Terminal({...})` options and when theme updates if xterm allows `term.options.cursorStyle = "block"`.

- [ ] **Step 4: Run tests**

```sh
npm test -w @personal-os/desktop -- --run src/lib/terminalTheme.test.ts src/components/XtermPane.test.tsx
```

Expected: PASS (update XtermPane tests if they assert constructor options — add expectation for `cursorStyle: "block"` when practical via mock)

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/lib/terminalTheme.ts apps/desktop/src/lib/terminalTheme.test.ts apps/desktop/src/components/XtermPane.tsx apps/desktop/src/components/XtermPane.test.tsx
git commit -m "$(cat <<'EOF'
Use a visible block cursor with contrast-safe theme colors.

EOF
)"
```

---

### Task 4: Terminal selection copy/paste (TDD)

**Files:**
- Modify: `apps/desktop/src/components/XtermPane.tsx`
- Modify: `apps/desktop/src/components/XtermPane.test.tsx`
- Modify: `apps/desktop/src/App.css` (terminal context menu if needed)
- Optionally add `@xterm/addon-clipboard` only if it installs cleanly against `@xterm/xterm@^6`; otherwise manual handlers (preferred if addon lag)

**Interfaces:**
- Produces: `attachCustomKeyEventHandler` behavior; right-click Copy/Paste menu on pane

- [ ] **Step 1: Write failing tests**

Extend `XtermPane.test.tsx` with a mock Terminal that records `attachCustomKeyEventHandler`, `getSelection`, `hasSelection`, and writes:

```ts
it("Cmd/Ctrl+C with selection copies and does not terminalWrite \\x03", async () => {
  // mount active pane; simulate handler with hasSelection true
  // expect clipboard.writeText called with selection text
  // expect invoke terminal_write NOT called with "\u0003"
});

it("Cmd/Ctrl+C without selection allows default (returns true / does not prevent)", async () => {
  // handler returns true so xterm sends data path — or document that we return false only when copying
});

it("Cmd/Ctrl+V pastes clipboard via terminalWrite", async () => {
  // stub clipboard.readText → "hello"
  // expect terminalWrite(sessionId, "hello")
});
```

Match existing XtermPane mock style in the test file.

- [ ] **Step 2: Run to verify fail**

```sh
npm test -w @personal-os/desktop -- --run src/components/XtermPane.test.tsx
```

Expected: FAIL

- [ ] **Step 3: Implement in XtermPane**

```ts
term.attachCustomKeyEventHandler((ev) => {
  const meta = ev.metaKey || ev.ctrlKey;
  if (ev.type !== "keydown" || !meta) return true;
  const key = ev.key.toLowerCase();
  if (key === "c" && term.hasSelection()) {
    const text = term.getSelection();
    void navigator.clipboard.writeText(text);
    ev.preventDefault();
    return false; // do not send to PTY
  }
  if (key === "v") {
    ev.preventDefault();
    void navigator.clipboard.readText().then((text) => {
      if (text) void terminalWrite(sessionId, text);
    });
    return false;
  }
  return true;
});
```

Add pane `onContextMenu`: preventDefault; show small menu Copy (disabled if `!hasSelection()`) / Paste. On Copy: clipboard from `getSelection()`. On Paste: `readText` → `terminalWrite`.

Ensure clicking the pane calls `term.focus()`.

- [ ] **Step 4: Run tests**

```sh
npm test -w @personal-os/desktop -- --run src/components/XtermPane.test.tsx
```

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/components/XtermPane.tsx apps/desktop/src/components/XtermPane.test.tsx apps/desktop/src/App.css
git commit -m "$(cat <<'EOF'
Add terminal selection copy and paste shortcuts.

EOF
)"
```

---

### Task 5: Focus + fit audit for TUI menus

**Files:**
- Modify: `apps/desktop/src/components/XtermPane.tsx` and/or `TerminalPage.tsx` only if gaps found
- Modify tests if new behavior

**Interfaces:**
- No new public API; ensure activate / splitter resize / click focus already trigger fit + `terminal_resize`

- [ ] **Step 1: Audit code paths**

Verify all of:

1. Tab become `active` → fit + resize + focus (exists)
2. Window / ResizeObserver → fit + resize (exists)
3. Splitter pointerup → `window.dispatchEvent(new Event("resize"))` (from prior UX work) — confirm still present
4. Click on `.xtermPane` → `term.focus()`

List any missing path and fix with a minimal change + test.

- [ ] **Step 2: Add/adjust test for click-focus if missing**

```ts
it("focuses the terminal on pointer down when active", async () => {
  // mock term.focus; fire pointerDown on pane; expect focus called
});
```

- [ ] **Step 3: Run focused tests**

```sh
npm test -w @personal-os/desktop -- --run src/components/XtermPane.test.tsx src/components/TerminalPage.test.tsx
```

Expected: PASS

- [ ] **Step 4: Commit (only if code changed)**

```bash
git add apps/desktop/src/components/XtermPane.tsx apps/desktop/src/components/TerminalPage.tsx apps/desktop/src/components/XtermPane.test.tsx
git commit -m "$(cat <<'EOF'
Ensure terminal focus and fit for interactive CLI menus.

EOF
)"
```

If audit finds nothing to change, write that in the task report and skip the commit.

---

### Task 6: Docs + changelog + spec status

**Files:**
- Modify: `CHANGELOG.md` (Unreleased)
- Modify: `apps/desktop/README.md` (short notes)
- Modify: `docs/superpowers/specs/2026-12-06-paiku-terminal-explorer-ergonomics-design.md` — Status: `approved`
- Commit the plan file if still untracked: `docs/superpowers/plans/2026-12-06-paiku-terminal-explorer-ergonomics.md`

- [ ] **Step 1: Edit docs**

Unreleased bullets:

- File tree: Copy Path, Copy Absolute Path, Reveal in Finder / File Explorer / Open Containing Folder
- Terminal: visible block cursor; Cmd/Ctrl+C/V copy/paste with selection-aware interrupt

- [ ] **Step 2: Run focused tests once**

```sh
npm test -w @personal-os/desktop -- --run src/lib/revealLabel.test.ts src/lib/terminalTheme.test.ts src/components/FileTree.test.tsx src/components/XtermPane.test.tsx
```

Expected: PASS

- [ ] **Step 3: Commit**

```bash
git add CHANGELOG.md apps/desktop/README.md docs/superpowers/specs/2026-12-06-paiku-terminal-explorer-ergonomics-design.md docs/superpowers/plans/2026-12-06-paiku-terminal-explorer-ergonomics.md
git commit -m "$(cat <<'EOF'
Document Terminal explorer path actions and clipboard fixes.

EOF
)"
```

---

## Spec coverage (self-review)

| Spec requirement | Task |
| --- | --- |
| Context menu Copy Path (relative) | 2 |
| Copy Absolute Path + safe resolve | 1–2 |
| Reveal with platform labels | 1–2 |
| Block cursor + contrast | 3 |
| Cmd/Ctrl+C/V + terminal context menu | 4 |
| TERM/fit/focus for CLI menus | 5 (audit) + existing spawn |
| Docs / changelog | 6 |

No Select-all, no cd-here, no agent menu restyling.
