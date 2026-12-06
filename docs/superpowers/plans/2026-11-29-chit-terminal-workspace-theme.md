# Paiku Terminal Workspace Folder + Theme Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add File → Open Folder (⌘O/Ctrl+O) so new terminal tabs start in a chosen workspace cwd, plus a Terminal theme panel (presets + font/size/colors) persisted to `~/.personal-os/chit-terminal.json`.

**Architecture:** Rust `TerminalPrefs` load/save JSON under `~/.personal-os/`; `terminal_create` uses `workspaceCwd` when set. Native File menu + `tauri-plugin-dialog` update prefs and emit `terminal://prefs`. React Terminal page shows path/clear and a Theme drawer; `XtermPane` applies theme options live. Spec: `docs/superpowers/specs/2026-11-29-chit-terminal-workspace-theme-design.md`.

**Tech Stack:** Tauri 2 (`tauri-plugin-dialog`, native menu), Rust prefs module, React 19 + Vitest + `@xterm/xterm`.

## Global Constraints

- Open Folder sets cwd for **new** tabs only; existing sessions unchanged.
- Default cwd: user home when `workspaceCwd` is null.
- Native **File → Open Folder…**; accelerator **CmdOrCtrl+O**.
- Clear workspace on Terminal status strip → new tabs use home.
- Theme: presets `default` | `solarized-dark` | `monokai` + basics fontFamily, fontSize (10–32), foreground, background, cursor; edit → `preset: "custom"`.
- Prefs path: `~/.personal-os/chit-terminal.json` (not pack `_meta`).
- Theme panel on `#/terminal`; live apply; debounced persist (~300ms).
- No file tree, no cd-active-tab, no ANSI palette editor, no pack/MCP changes.
- Do not edit `AGENTS.md` / `docs/agent-kb/` until asked after the last task.
- Use `CARGO_TARGET_DIR` under `$TMPDIR` on exFAT.

## File structure

| Path | Role |
| --- | --- |
| `apps/desktop/src-tauri/src/terminal_prefs.rs` | Prefs types, defaults, presets, load/save, validate |
| `apps/desktop/src-tauri/src/terminal.rs` | `create` takes cwd path (from prefs) |
| `apps/desktop/src-tauri/src/lib.rs` | Prefs state, commands, dialog, File menu, emit `terminal://prefs` |
| `apps/desktop/src-tauri/Cargo.toml` | `tauri-plugin-dialog` |
| `apps/desktop/src-tauri/capabilities/default.json` | Dialog + menu permissions as required |
| `apps/desktop/src/lib/tauriApi.ts` | Prefs / pick / clear invoke wrappers |
| `apps/desktop/src/lib/terminalEvents.ts` | `listenTerminalPrefs` |
| `apps/desktop/src/lib/terminalTheme.ts` | Preset constants mirrored for UI (or load from prefs only) |
| `apps/desktop/src/components/TerminalThemePanel.tsx` | Theme drawer controls |
| `apps/desktop/src/components/TerminalPage.tsx` | Path strip, Clear, Theme button, prefs state |
| `apps/desktop/src/components/XtermPane.tsx` | Accept `theme` prop; apply options |
| Tests + `README.md` + `CHANGELOG.md` | Coverage and docs |

---

### Task 1: Rust `TerminalPrefs` load/save + validate

**Files:**
- Create: `apps/desktop/src-tauri/src/terminal_prefs.rs`
- Modify: `apps/desktop/src-tauri/src/lib.rs` (`pub mod terminal_prefs;`)

**Interfaces:**
- Produces:
  - `TerminalTheme { preset: String, font_family: String, font_size: u32, foreground: String, background: String, cursor: String }` (serde camelCase: `fontFamily`, `fontSize`)
  - `TerminalPrefs { workspace_cwd: Option<String>, theme: TerminalTheme }` (serde `workspaceCwd`)
  - `default_prefs() -> TerminalPrefs`
  - `preset_theme(id: &str) -> Option<TerminalTheme>` for `default`, `solarized-dark`, `monokai`
  - `prefs_path() -> Result<PathBuf, String>` → `~/.personal-os/chit-terminal.json`
  - `load_prefs() -> TerminalPrefs` (missing/corrupt → defaults)
  - `save_prefs(prefs: &TerminalPrefs) -> Result<(), String>`
  - `validate_theme(theme: &TerminalTheme) -> Result<TerminalTheme, String>` — clamp fontSize 10–32; hex colors `#RGB` or `#RRGGBB`; empty fontFamily → default stack

**Preset color values (exact):**

| preset | foreground | background | cursor | fontSize | fontFamily |
| --- | --- | --- | --- | --- | --- |
| `default` | `#f5f0eb` | `#1e1b19` | `#f5f0eb` | 14 | `ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace` |
| `solarized-dark` | `#839496` | `#002b36` | `#93a1a1` | 14 | same default stack |
| `monokai` | `#f8f8f2` | `#272822` | `#f8f8f0` | 14 | same default stack |

- [ ] **Step 1: Write failing tests** in `terminal_prefs.rs`

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn load_missing_file_returns_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-terminal.json");
        let prefs = load_prefs_from(&path);
        assert!(prefs.workspace_cwd.is_none());
        assert_eq!(prefs.theme.preset, "default");
        assert_eq!(prefs.theme.font_size, 14);
        assert_eq!(prefs.theme.background, "#1e1b19");
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-terminal.json");
        let mut prefs = default_prefs();
        prefs.workspace_cwd = Some("/tmp/ws".into());
        prefs.theme = preset_theme("monokai").unwrap();
        save_prefs_to(&path, &prefs).unwrap();
        let loaded = load_prefs_from(&path);
        assert_eq!(loaded.workspace_cwd.as_deref(), Some("/tmp/ws"));
        assert_eq!(loaded.theme.preset, "monokai");
        assert_eq!(loaded.theme.background, "#272822");
    }

    #[test]
    fn corrupt_json_yields_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-terminal.json");
        fs::write(&path, "{not json").unwrap();
        let prefs = load_prefs_from(&path);
        assert_eq!(prefs.theme.preset, "default");
    }

    #[test]
    fn validate_clamps_font_size_and_rejects_bad_hex() {
        let mut t = preset_theme("default").unwrap();
        t.font_size = 99;
        let ok = validate_theme(&t).unwrap();
        assert_eq!(ok.font_size, 32);
        t.font_size = 14;
        t.foreground = "red".into();
        assert!(validate_theme(&t).is_err());
    }

    #[test]
    fn all_presets_exist() {
        for id in ["default", "solarized-dark", "monokai"] {
            assert!(preset_theme(id).is_some(), "{id}");
        }
    }
}
```

Expose `load_prefs_from` / `save_prefs_to` for tests; production `load_prefs` / `save_prefs` call them with `prefs_path()`.

- [ ] **Step 2: Run tests — expect FAIL**

```bash
CARGO_TARGET_DIR="${TMPDIR:-/tmp}/personal-os-desktop-target" cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml terminal_prefs:: -- --nocapture
```

- [ ] **Step 3: Implement `terminal_prefs.rs` + `pub mod terminal_prefs;`**

Use `serde` with `#[serde(rename_all = "camelCase")]` on structs. Create parent dir on save (`~/.personal-os`).

- [ ] **Step 4: Run tests — expect PASS**

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src-tauri/src/terminal_prefs.rs apps/desktop/src-tauri/src/lib.rs
git commit -m "$(cat <<'EOF'
Add Paiku terminal prefs load/save and presets.

EOF
)"
```

---

### Task 2: Prefs state, create-with-cwd, prefs commands

**Files:**
- Modify: `apps/desktop/src-tauri/src/terminal.rs` (`create` cwd parameter)
- Modify: `apps/desktop/src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `TerminalPrefs`, `TerminalSessions`
- Produces:
  - `TerminalSessions::create(app, cols, rows, cwd: &Path) -> Result<SessionInfo, String>` — `build_command(cwd)` instead of always home
  - Shared state: `Arc<Mutex<TerminalPrefs>>` managed at startup via `load_prefs()`
  - Commands:
    - `get_terminal_prefs() -> TerminalPrefs`
    - `set_terminal_prefs(prefs: TerminalPrefs) -> Result<TerminalPrefs, String>` — validate theme, save, update mutex, return saved
    - `clear_workspace_folder() -> Result<TerminalPrefs, String>`
  - `terminal_create` reads `prefs.lock().workspace_cwd`, resolves to `PathBuf` (must be absolute directory; if missing/invalid fall back to home + stderr/log optional)

- [ ] **Step 1: Extend Rust tests**

In `terminal.rs` tests, add:

```rust
#[test]
fn create_uses_provided_cwd() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = TerminalSessions::new();
    let info = sessions.create(None, 80, 24, dir.path()).unwrap();
    // Smoke: session exists; cwd is used by shell (hard to assert without wait).
    // At minimum: create with non-home path succeeds and lists.
    assert!(sessions.list().iter().any(|s| s.id == info.id));
    sessions.close(&info.id).unwrap();
}
```

Update every existing `create(None, 80, 24)` call to `create(None, 80, 24, &home_dir().unwrap())` (or a tempdir).

Add prefs command-level test in `terminal_prefs` or `lib` if feasible without AppHandle; otherwise unit-test validate + save only (commands covered by compile + later manual).

- [ ] **Step 2: Run tests — expect FAIL** (signature mismatch)

- [ ] **Step 3: Implement**

```rust
// terminal.rs create signature
pub fn create(
    &self,
    app: Option<AppHandle>,
    cols: u16,
    rows: u16,
    cwd: &Path,
) -> Result<SessionInfo, String> { /* build_command(cwd) */ }

// lib.rs
#[tauri::command]
async fn terminal_create(
    app: AppHandle,
    sessions: State<'_, Arc<TerminalSessions>>,
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
    cols: u16,
    rows: u16,
) -> Result<SessionInfo, String> {
    let cwd = resolve_create_cwd(&prefs.lock());
    sessions.create(Some(app), cols, rows, &cwd)
}

fn resolve_create_cwd(prefs: &TerminalPrefs) -> PathBuf {
    if let Some(ref p) = prefs.workspace_cwd {
        let path = PathBuf::from(p);
        if path.is_absolute() && path.is_dir() {
            return path;
        }
    }
    home_dir().unwrap_or_else(|_| PathBuf::from("."))
}
```

Manage `Arc::new(Mutex::new(load_prefs()))` in setup. Register `get_terminal_prefs`, `set_terminal_prefs`, `clear_workspace_folder`.

- [ ] **Step 4: Run full cargo test — PASS**

- [ ] **Step 5: Commit**

```bash
git commit -m "$(cat <<'EOF'
Wire terminal create to workspace cwd prefs.

EOF
)"
```

---

### Task 3: Dialog plugin, pick folder, File menu + shortcut

**Files:**
- Modify: `apps/desktop/src-tauri/Cargo.toml`
- Modify: `apps/desktop/src-tauri/src/lib.rs`
- Modify: `apps/desktop/src-tauri/capabilities/default.json`
- Modify: `apps/desktop/src-tauri/tauri.conf.json` if plugins must be listed

**Interfaces:**
- Produces:
  - `pick_workspace_folder(app: AppHandle, prefs, window?) -> Result<Option<String>, String>`
    - Open directory dialog via `tauri_plugin_dialog`
    - Cancel → `Ok(None)` (no prefs change)
    - Confirm → set `workspace_cwd`, `save_prefs`, emit `terminal://prefs` with prefs payload, `Ok(Some(path))`
  - Native menu: Submenu **File** with item **Open Folder…**, accelerator `CmdOrCtrl+O`, on click run same pick logic
  - Plugin init: `.plugin(tauri_plugin_dialog::init())`

- [ ] **Step 1: Add dependency + permissions**

```toml
tauri-plugin-dialog = "2"
```

Capabilities: add dialog open permissions per Tauri 2 docs (e.g. `dialog:default` or `dialog:allow-open`). Also ensure menu events work with `core:default`.

- [ ] **Step 2: Implement pick + menu in `run()`**

Sketch:

```rust
use tauri::menu::{MenuBuilder, SubmenuBuilder, MenuItemBuilder};
use tauri::Emitter;
use tauri_plugin_dialog::DialogExt;

async fn pick_workspace_folder_impl(app: &AppHandle, prefs: &Arc<Mutex<TerminalPrefs>>) -> Result<Option<String>, String> {
    let path = app.dialog().file().blocking_pick_folder(); // or async API for plugin 2
    let Some(path) = path else { return Ok(None); };
    let s = path.to_string_lossy().to_string();
    {
        let mut p = prefs.lock();
        p.workspace_cwd = Some(s.clone());
        save_prefs(&p)?;
    }
    let snapshot = prefs.lock().clone();
    let _ = app.emit("terminal://prefs", snapshot);
    Ok(Some(s))
}
```

Build File menu in `setup` or after `Builder`, listen for menu event id `open-folder`.

**Note:** Match the exact `tauri-plugin-dialog` 2.x API in the crate docs (blocking vs async). Prefer non-blocking UI: use dialog callback or async command from menu via `app.run_on_main_thread` / spawn.

- [ ] **Step 3: `cargo test` + `cargo build` (release optional) — PASS**

Manual note in report if menu cannot be unit-tested.

- [ ] **Step 4: Commit**

```bash
git commit -m "$(cat <<'EOF'
Add File Open Folder dialog and shortcut for terminal cwd.

EOF
)"
```

---

### Task 4: Frontend prefs API, path strip, Clear, prefs event

**Files:**
- Modify: `apps/desktop/src/lib/tauriApi.ts`
- Modify: `apps/desktop/src/lib/terminalEvents.ts`
- Modify: `apps/desktop/src/components/TerminalPage.tsx`
- Modify: `apps/desktop/src/components/TerminalPage.test.tsx`
- Modify: `apps/desktop/src/App.test.tsx` (mock prefs commands)
- Modify: `apps/desktop/src/App.css`

**Interfaces:**
- Produces:
  - Types `TerminalTheme`, `TerminalPrefs`
  - `getTerminalPrefs`, `setTerminalPrefs`, `pickWorkspaceFolder`, `clearWorkspaceFolder`
  - `listenTerminalPrefs(cb)`
  - Terminal status strip: shows `workspaceCwd` or “Home”; **Clear workspace** button when set
  - On first visible: also `getTerminalPrefs()`; listen for `terminal://prefs`

- [ ] **Step 1: Failing tests**

```ts
it("shows Home then workspace path after prefs load", async () => { /* mock get_terminal_prefs */ });
it("Clear workspace calls clear_workspace_folder and shows Home", async () => { /* ... */ });
```

Extend invoke mock:

```ts
case "get_terminal_prefs":
  return { workspaceCwd: null, theme: { preset: "default", fontFamily: "...", fontSize: 14, foreground: "#f5f0eb", background: "#1e1b19", cursor: "#f5f0eb" } };
case "clear_workspace_folder":
  return { workspaceCwd: null, theme: /* same */ };
case "set_terminal_prefs":
  return args.prefs;
case "pick_workspace_folder":
  return "/tmp/ws";
```

- [ ] **Step 2: Run frontend tests — FAIL**

- [ ] **Step 3: Implement API + TerminalPage strip** (Theme button can be stub opening empty panel; full panel in Task 5)

- [ ] **Step 4: Tests PASS**

- [ ] **Step 5: Commit**

```bash
git commit -m "$(cat <<'EOF'
Show terminal workspace path and clear control.

EOF
)"
```

---

### Task 5: Theme panel + live xterm options

**Files:**
- Create: `apps/desktop/src/components/TerminalThemePanel.tsx` (+ test)
- Create: `apps/desktop/src/lib/terminalTheme.ts` (preset list for select; optional duplicate of Rust values for instant preset switch before save returns)
- Modify: `apps/desktop/src/components/XtermPane.tsx` — `theme: TerminalTheme` prop; `term.options.fontFamily/fontSize`; `term.options.theme = { foreground, background, cursor }`
- Modify: `apps/desktop/src/components/TerminalPage.tsx` — Theme button toggles panel; pass theme to panes; debounce `setTerminalPrefs`
- Modify: `apps/desktop/src/App.css`

**Interfaces:**
- Panel: preset select, fontFamily, fontSize, three color inputs; on preset change apply `preset_theme` fields and `preset` id; on manual edit set `preset: "custom"`
- Debounce save 300ms via `setTerminalPrefs`
- All open `XtermPane`s receive same theme prop

- [ ] **Step 1: Failing tests** for panel preset → custom, and XtermPane receiving theme (mock Terminal options assignment if needed)

- [ ] **Step 2: Implement panel + XtermPane updates**

When `theme` prop changes after mount:

```ts
useEffect(() => {
  const term = termRef.current;
  if (!term) return;
  term.options.fontFamily = theme.fontFamily;
  term.options.fontSize = theme.fontSize;
  term.options.theme = {
    foreground: theme.foreground,
    background: theme.background,
    cursor: theme.cursor,
  };
}, [theme]);
```

- [ ] **Step 3: `npm test -w @personal-os/desktop` PASS**

- [ ] **Step 4: Manual smoke** (if port free): Open Folder, new tab cwd, Theme presets, relaunch persistence

- [ ] **Step 5: Commit**

```bash
git commit -m "$(cat <<'EOF'
Add terminal theme panel with live xterm styling.

EOF
)"
```

---

### Task 6: README + CHANGELOG

**Files:**
- Modify: `apps/desktop/README.md`
- Modify: `CHANGELOG.md`

- [ ] **Step 1:** Document File → Open Folder / shortcut, Clear workspace, Theme panel, prefs path under Desk/Terminal.

- [ ] **Step 2:** CHANGELOG Unreleased Added bullet for workspace cwd + terminal theme.

- [ ] **Step 3: Commit**

```bash
git commit -m "$(cat <<'EOF'
Document terminal workspace folder and theme.

EOF
)"
```

- [ ] **Step 4:** Propose AGENTS/agent-kb updates; wait for yes/no.

---

## Spec coverage checklist

| Spec item | Task |
| --- | --- |
| Prefs JSON + defaults/presets | 1 |
| create uses workspaceCwd | 2 |
| File menu + ⌘O/Ctrl+O + dialog | 3 |
| Clear workspace + path strip | 4 |
| Theme panel + live apply + debounce | 5 |
| Docs | 6 |
| No pack/MCP changes | (none) |
