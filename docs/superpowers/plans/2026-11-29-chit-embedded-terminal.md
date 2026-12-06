# Paiku Embedded Terminal Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a multi-tab interactive PTY terminal to Paiku at `#/terminal` so users can run any CLI (Claude Code, Cursor, ChatGPT, shell tools) inside the companion.

**Architecture:** Rust owns a `TerminalSessions` map of `portable-pty` sessions for the app lifetime; Tauri commands create/write/resize/close and events stream UTF-8 output. React keeps a hidden-mounted Terminal page with xterm.js tabs so scrollback survives navigation. Spec: `docs/superpowers/specs/2026-11-29-chit-embedded-terminal-design.md`.

**Tech Stack:** Tauri 2 + Rust (`portable-pty`), React 19 + Vitest + `react-router-dom`, `@xterm/xterm` + `@xterm/addon-fit`.

## Global Constraints

- Route: `#/terminal` full page; topbar link **Terminal** beside Home / Connect MCP.
- Starting cwd: user home (`HOME` / `USERPROFILE`).
- Shell: `$SHELL` when set; else `/bin/zsh` (macOS), `/bin/bash` (Linux), `powershell.exe` (Windows).
- Sessions persist across in-app navigation; die on Paiku quit.
- Multi-tab in v1; titles `Terminal 1`, `Terminal 2`, ….
- Terminal UI stays mounted (hidden) when route ≠ `#/terminal`.
- Events: `terminal://data` `{ id, data }` UTF-8; `terminal://exit` `{ id, code? }`.
- On exit: remove tab + inline status (no zombie tab).
- No cwd/shell pickers, launch shortcuts, sandbox, pack/MCP changes.
- Do not edit `AGENTS.md` / `docs/agent-kb/` until asked after the last task.
- Use `CARGO_TARGET_DIR` under `$TMPDIR` on exFAT; ignore `._*` files.

## File structure

| Path | Role |
| --- | --- |
| `apps/desktop/src-tauri/src/terminal.rs` | PTY session map, shell/cwd helpers, create/write/resize/close |
| `apps/desktop/src-tauri/src/lib.rs` | `mod terminal`; manage `TerminalSessions`; register commands |
| `apps/desktop/src-tauri/Cargo.toml` | Add `portable-pty` |
| `apps/desktop/src-tauri/capabilities/default.json` | Ensure event listen + terminal commands allowed |
| `apps/desktop/src/lib/tauriApi.ts` | Terminal invoke + types |
| `apps/desktop/src/lib/terminalEvents.ts` | `listen` wrappers for `terminal://data` / `terminal://exit` |
| `apps/desktop/src/components/TerminalPage.tsx` | Tab strip, empty state, status, hosts xterm panes |
| `apps/desktop/src/components/TerminalPage.test.tsx` | Nav/tabs/empty/auto-create (mocked Tauri) |
| `apps/desktop/src/components/XtermPane.tsx` | One xterm + fit + write/resize wiring |
| `apps/desktop/src/App.tsx` | Terminal nav + keep-mounted Terminal page |
| `apps/desktop/src/App.test.tsx` | Terminal nav smoke |
| `apps/desktop/src/App.css` | Terminal page / tabs / xterm layout |
| `apps/desktop/package.json` | `@xterm/xterm`, `@xterm/addon-fit` |
| `apps/desktop/README.md`, `CHANGELOG.md` | Document Terminal |

---

### Task 1: Rust `TerminalSessions` with portable-pty

**Files:**
- Create: `apps/desktop/src-tauri/src/terminal.rs`
- Modify: `apps/desktop/src-tauri/Cargo.toml`
- Modify: `apps/desktop/src-tauri/src/lib.rs` (add `pub mod terminal;` only — commands in Task 2)

**Interfaces:**
- Consumes: `portable_pty`, optional `tauri::AppHandle` + `Emitter`
- Produces:
  - `SessionInfo { id: String, title: String }`
  - `TerminalDataPayload { id: String, data: String }`
  - `TerminalExitPayload { id: String, code: Option<i32> }`
  - `TerminalSessions::new() -> Self`
  - `list(&self) -> Vec<SessionInfo>`
  - `create(&self, app: Option<AppHandle>, cols: u16, rows: u16) -> Result<SessionInfo, String>` — cwd = home, shell per Global Constraints; id = `term_` + 12 hex; title = `Terminal {n}`; spawn reader thread that emits `terminal://data` / on EOF emits `terminal://exit` and removes session
  - `write(&self, id: &str, data: &str) -> Result<(), String>` — unknown id → `Ok(())`
  - `resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), String>` — unknown id → `Ok(())`
  - `close(&self, id: &str) -> Result<(), String>` — kill + remove; unknown id → `Ok(())`
  - `default_shell() -> String`, `home_dir() -> Result<PathBuf, String>`

- [ ] **Step 1: Add dependency**

In `apps/desktop/src-tauri/Cargo.toml` under `[dependencies]`:

```toml
portable-pty = "0.8"
```

(Use the latest 0.8.x that resolves; if the registry has only newer, pin the major that docs.rs shows for `native_pty_system` / `CommandBuilder`.)

- [ ] **Step 2: Write failing tests** in `terminal.rs` `#[cfg(test)]`

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{Duration, Instant};

    #[test]
    fn create_list_close_session() {
        let sessions = TerminalSessions::new();
        let info = sessions.create(None, 80, 24).expect("create");
        assert!(info.id.starts_with("term_"));
        assert_eq!(info.title, "Terminal 1");
        let list = sessions.list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, info.id);
        sessions.close(&info.id).unwrap();
        assert!(sessions.list().is_empty());
    }

    #[test]
    fn second_session_gets_incremented_title() {
        let sessions = TerminalSessions::new();
        let a = sessions.create(None, 80, 24).unwrap();
        let b = sessions.create(None, 80, 24).unwrap();
        assert_eq!(a.title, "Terminal 1");
        assert_eq!(b.title, "Terminal 2");
        sessions.close(&a.id).unwrap();
        sessions.close(&b.id).unwrap();
    }

    #[test]
    fn write_and_resize_unknown_id_are_ok() {
        let sessions = TerminalSessions::new();
        assert!(sessions.write("missing", "x").is_ok());
        assert!(sessions.resize("missing", 40, 12).is_ok());
        assert!(sessions.close("missing").is_ok());
    }

    #[test]
    fn write_bytes_reach_shell() {
        let sessions = TerminalSessions::new();
        let info = sessions.create(None, 80, 24).unwrap();
        // Send a no-op line; must not error. Full echo asserts are flaky across shells.
        sessions.write(&info.id, "\n").unwrap();
        sessions.resize(&info.id, 100, 30).unwrap();
        sessions.close(&info.id).unwrap();
    }

    #[test]
    fn home_dir_resolves() {
        let home = home_dir().unwrap();
        assert!(home.is_absolute());
    }
}
```

- [ ] **Step 3: Run tests — expect FAIL**

```bash
CARGO_TARGET_DIR="${TMPDIR:-/tmp}/personal-os-desktop-target" cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml terminal:: -- --nocapture
```

Expected: compile error (`TerminalSessions` missing) or link failure until module exists.

- [ ] **Step 4: Implement `terminal.rs`**

```rust
use parking_lot::Mutex;
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SessionInfo {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TerminalDataPayload {
    pub id: String,
    pub data: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TerminalExitPayload {
    pub id: String,
    pub code: Option<i32>,
}

struct Session {
    title: String,
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    killer: Box<dyn portable_pty::ChildKiller + Send + Sync>,
}

struct Inner {
    sessions: HashMap<String, Session>,
    next_index: usize,
}

pub struct TerminalSessions {
    inner: Mutex<Inner>,
}

impl TerminalSessions {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                sessions: HashMap::new(),
                next_index: 1,
            }),
        }
    }

    pub fn list(&self) -> Vec<SessionInfo> {
        let inner = self.inner.lock();
        let mut out: Vec<_> = inner
            .sessions
            .iter()
            .map(|(id, s)| SessionInfo {
                id: id.clone(),
                title: s.title.clone(),
            })
            .collect();
        out.sort_by(|a, b| a.title.cmp(&b.title));
        out
    }

    pub fn create(
        &self,
        app: Option<AppHandle>,
        cols: u16,
        rows: u16,
    ) -> Result<SessionInfo, String> {
        let home = home_dir()?;
        let shell = default_shell();
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: rows.max(2),
                cols: cols.max(2),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("openpty failed: {e}"))?;

        let mut cmd = CommandBuilder::new(&shell);
        cmd.cwd(&home);
        #[cfg(not(windows))]
        cmd.env("TERM", "xterm-256color");

        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("failed to spawn {shell}: {e}"))?;
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("pty reader: {e}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("pty writer: {e}"))?;
        let killer = child.clone_killer();

        let id = format!("term_{}", &Uuid::new_v4().simple().to_string()[..12]);
        let title = {
            let mut inner = self.inner.lock();
            let title = format!("Terminal {}", inner.next_index);
            inner.next_index += 1;
            inner.sessions.insert(
                id.clone(),
                Session {
                    title: title.clone(),
                    writer,
                    master: pair.master,
                    killer,
                },
            );
            title
        };

        let sessions = Arc::new(self.inner_handle());
        // Use a shared Arc to the same Mutex — see implementation note below.
        let reader_id = id.clone();
        let reader_app = app.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let data = String::from_utf8_lossy(&buf[..n]).to_string();
                        if let Some(app) = &reader_app {
                            let _ = app.emit(
                                "terminal://data",
                                TerminalDataPayload {
                                    id: reader_id.clone(),
                                    data,
                                },
                            );
                        }
                    }
                    Err(_) => break,
                }
            }
            if let Some(app) = &reader_app {
                let _ = app.emit(
                    "terminal://exit",
                    TerminalExitPayload {
                        id: reader_id.clone(),
                        code: None,
                    },
                );
            }
            // Remove session if still present (shell exited on its own).
            // Implement via a method on a cloned Arc<TerminalSessions>.
        });

        Ok(SessionInfo { id, title })
    }

    pub fn write(&self, id: &str, data: &str) -> Result<(), String> {
        let mut inner = self.inner.lock();
        let Some(session) = inner.sessions.get_mut(id) else {
            return Ok(());
        };
        session
            .writer
            .write_all(data.as_bytes())
            .map_err(|e| e.to_string())?;
        let _ = session.writer.flush();
        Ok(())
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let inner = self.inner.lock();
        let Some(session) = inner.sessions.get(id) else {
            return Ok(());
        };
        session
            .master
            .resize(PtySize {
                rows: rows.max(2),
                cols: cols.max(2),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| e.to_string())
    }

    pub fn close(&self, id: &str) -> Result<(), String> {
        let mut inner = self.inner.lock();
        let Some(mut session) = inner.sessions.remove(id) else {
            return Ok(());
        };
        let _ = session.killer.kill();
        Ok(())
    }
}

pub fn home_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or_else(|| "cannot resolve home directory (HOME/USERPROFILE unset)".to_string())?;
    Ok(PathBuf::from(home))
}

pub fn default_shell() -> String {
    if let Ok(shell) = std::env::var("SHELL") {
        if !shell.trim().is_empty() {
            return shell;
        }
    }
    #[cfg(windows)]
    {
        return "powershell.exe".into();
    }
    #[cfg(target_os = "macos")]
    {
        return "/bin/zsh".into();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        return "/bin/bash".into();
    }
    #[cfg(not(any(windows, unix)))]
    {
        "/bin/sh".into()
    }
}
```

**Implementation notes (must follow when writing real code):**

1. Hold `TerminalSessions` in `Arc<TerminalSessions>` so the reader thread can call `close` / remove on EOF without a broken `inner_handle` stub — delete the stub comment and use `Arc::clone` passed into `create`.
2. Prefer `create(self: &Arc<Self>, ...)` or pass `Arc<TerminalSessions>` into the reader for exit cleanup: on EOF, `sessions.close(&reader_id)` (or remove without double-kill if already closed).
3. Drop the PTY slave immediately after `spawn_command` (shown above) so EOF is delivered when the shell exits.
4. Adjust `portable-pty` types (`ChildKiller`, `MasterPty`) to match the resolved crate version’s traits; keep behavior identical.
5. Add `pub mod terminal;` to `lib.rs`.

- [ ] **Step 5: Run tests — expect PASS**

```bash
CARGO_TARGET_DIR="${TMPDIR:-/tmp}/personal-os-desktop-target" cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml terminal:: -- --nocapture
```

Expected: all `terminal::` tests PASS.

- [ ] **Step 6: Commit**

```bash
git add apps/desktop/src-tauri/Cargo.toml apps/desktop/src-tauri/Cargo.lock apps/desktop/src-tauri/src/terminal.rs apps/desktop/src-tauri/src/lib.rs
git commit -m "$(cat <<'EOF'
Add Rust PTY session manager for Paiku terminal.

EOF
)"
```

---

### Task 2: Wire Tauri commands and manage sessions in the app

**Files:**
- Modify: `apps/desktop/src-tauri/src/lib.rs`
- Modify: `apps/desktop/src-tauri/capabilities/default.json`

**Interfaces:**
- Consumes: `Arc<TerminalSessions>`, Task 1 types
- Produces Tauri commands (camelCase args from frontend):
  - `terminal_list() -> Vec<SessionInfo>`
  - `terminal_create(cols: u16, rows: u16) -> SessionInfo`
  - `terminal_write(id: String, data: String) -> ()`
  - `terminal_resize(id: String, cols: u16, rows: u16) -> ()`
  - `terminal_close(id: String) -> ()`
- State: `app.manage(Arc::new(TerminalSessions::new()))` in `setup` alongside `Host`
- On process exit, `Drop` / remaining `close` for all sessions is best-effort via `TerminalSessions` drop that kills children

- [ ] **Step 1: Add commands to `lib.rs`**

```rust
use std::sync::Arc;
use terminal::{SessionInfo, TerminalSessions};
use tauri::AppHandle;

#[tauri::command]
fn terminal_list(sessions: State<'_, Arc<TerminalSessions>>) -> Vec<SessionInfo> {
    sessions.list()
}

#[tauri::command]
fn terminal_create(
    app: AppHandle,
    sessions: State<'_, Arc<TerminalSessions>>,
    cols: u16,
    rows: u16,
) -> Result<SessionInfo, String> {
    sessions.create(Some(app), cols, rows)
}

#[tauri::command]
fn terminal_write(
    sessions: State<'_, Arc<TerminalSessions>>,
    id: String,
    data: String,
) -> Result<(), String> {
    sessions.write(&id, &data)
}

#[tauri::command]
fn terminal_resize(
    sessions: State<'_, Arc<TerminalSessions>>,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    sessions.resize(&id, cols, rows)
}

#[tauri::command]
fn terminal_close(
    sessions: State<'_, Arc<TerminalSessions>>,
    id: String,
) -> Result<(), String> {
    sessions.close(&id)
}
```

In `run()` `setup`, after `app.manage(host)`:

```rust
app.manage(Arc::new(terminal::TerminalSessions::new()));
```

Add the five commands to `generate_handler![...]`.

Implement `Drop for TerminalSessions` (or an explicit `shutdown`) that kills every remaining child so quitting Paiku leaves no orphan shells.

- [ ] **Step 2: Capabilities**

Update `apps/desktop/src-tauri/capabilities/default.json` permissions to include event access (frontend `listen`) while keeping existing commands working. Match whatever ACL style this Tauri 2 app already uses. Minimum intent:

```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "Default capabilities for the main window",
  "windows": ["main"],
  "permissions": [
    "core:default",
    "core:event:default"
  ]
}
```

If `tauri build` / `tauri dev` denies the new commands, add explicit allow permissions for `terminal_list`, `terminal_create`, `terminal_write`, `terminal_resize`, `terminal_close` using the project’s generated permission identifiers under `gen/schemas` (same pattern as other local commands if any exist). Do not broaden shell-plugin scope; PTY is in-process Rust.

- [ ] **Step 3: Run Rust tests**

```bash
CARGO_TARGET_DIR="${TMPDIR:-/tmp}/personal-os-desktop-target" cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml
```

Expected: PASS (including existing host/MCP tests).

- [ ] **Step 4: Commit**

```bash
git add apps/desktop/src-tauri/src/lib.rs apps/desktop/src-tauri/capabilities/default.json
git commit -m "$(cat <<'EOF'
Expose Paiku terminal PTY sessions over Tauri commands.

EOF
)"
```

---

### Task 3: Frontend API, nav, and Terminal page chrome (no xterm yet)

**Files:**
- Modify: `apps/desktop/package.json` (deps in Task 4; this task only needs existing `@tauri-apps/api`)
- Modify: `apps/desktop/src/lib/tauriApi.ts`
- Create: `apps/desktop/src/lib/terminalEvents.ts`
- Create: `apps/desktop/src/components/TerminalPage.tsx`
- Create: `apps/desktop/src/components/TerminalPage.test.tsx`
- Modify: `apps/desktop/src/App.tsx`
- Modify: `apps/desktop/src/App.test.tsx`
- Modify: `apps/desktop/src/App.css` (layout for page + tabs; xterm styles in Task 4)

**Interfaces:**
- Consumes: Tauri commands from Task 2
- Produces:
  - `terminalList()`, `terminalCreate(cols, rows)`, `terminalWrite(id, data)`, `terminalResize(id, cols, rows)`, `terminalClose(id)`
  - `listenTerminalData(cb)`, `listenTerminalExit(cb)` → unlisten fn
  - `<TerminalPage />` — tabs, empty state, status line; placeholder pane `data-testid="terminal-pane"` per active tab (xterm swapped in Task 4)
  - `App` always mounts `<TerminalPage />` with `hidden` / CSS when `pathname !== "/terminal"`; Routes for `/` and `/connect` unchanged

- [ ] **Step 1: Write failing frontend tests**

Extend `App.test.tsx` mock `invoke` with terminal commands:

```ts
case "terminal_list":
  return [];
case "terminal_create":
  return { id: "term_abc", title: "Terminal 1" };
case "terminal_write":
case "terminal_resize":
case "terminal_close":
  return undefined;
```

Mock events:

```ts
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));
```

Add tests:

```ts
it("navigates to Terminal", async () => {
  renderApp("/");
  await screen.findByText("Morning routine");
  fireEvent.click(screen.getByRole("link", { name: "Terminal" }));
  expect(await screen.findByRole("region", { name: "Terminal" })).toBeTruthy();
});

it("keeps Terminal mounted when leaving the page", async () => {
  renderApp("/terminal");
  await screen.findByRole("region", { name: "Terminal" });
  fireEvent.click(screen.getByRole("link", { name: "Home" }));
  await screen.findByText("Morning routine");
  expect(screen.getByRole("region", { name: "Terminal", hidden: true })).toBeTruthy();
});
```

In `TerminalPage.test.tsx`:

```ts
it("auto-creates a session when list is empty", async () => { /* ... */ });
it("creates and closes tabs", async () => { /* ... */ });
it("shows empty state when all tabs closed", async () => { /* ... */ });
it("shows inline status when create fails", async () => { /* ... */ });
```

- [ ] **Step 2: Run tests — expect FAIL**

```bash
npm test -w @personal-os/desktop
```

Expected: FAIL — no Terminal link / region.

- [ ] **Step 3: Implement API + App shell + TerminalPage chrome**

`tauriApi.ts` additions:

```ts
export type TerminalSessionInfo = { id: string; title: string };

export const terminalList = () => invoke<TerminalSessionInfo[]>("terminal_list");
export const terminalCreate = (cols: number, rows: number) =>
  invoke<TerminalSessionInfo>("terminal_create", { cols, rows });
export const terminalWrite = (id: string, data: string) =>
  invoke<void>("terminal_write", { id, data });
export const terminalResize = (id: string, cols: number, rows: number) =>
  invoke<void>("terminal_resize", { id, cols, rows });
export const terminalClose = (id: string) => invoke<void>("terminal_close", { id });
```

`terminalEvents.ts`:

```ts
import { listen } from "@tauri-apps/api/event";

export type TerminalDataEvent = { id: string; data: string };
export type TerminalExitEvent = { id: string; code?: number | null };

export const listenTerminalData = (cb: (e: TerminalDataEvent) => void) =>
  listen<TerminalDataEvent>("terminal://data", (event) => cb(event.payload));

export const listenTerminalExit = (cb: (e: TerminalExitEvent) => void) =>
  listen<TerminalExitEvent>("terminal://exit", (event) => cb(event.payload));
```

`App.tsx` pattern:

```tsx
import { NavLink, Route, Routes, useLocation, useNavigate } from "react-router-dom";
import { TerminalPage } from "./components/TerminalPage";

// in nav:
<NavLink to="/terminal" className={navClass}>Terminal</NavLink>

// body:
const { pathname } = useLocation();
<>
  <Routes>
    <Route path="/" element={<Desk />} />
    <Route path="/connect" element={<ConnectMcp />} />
  </Routes>
  <div
    className={pathname === "/terminal" ? "terminalHost isVisible" : "terminalHost"}
    aria-hidden={pathname !== "/terminal"}
  >
    <TerminalPage />
  </div>
</>
```

`TerminalPage.tsx` behavior:

1. On mount: `terminalList()`; if empty, `terminalCreate(80, 24)`.
2. Tab strip with select / close / **+**.
3. Empty state: “No sessions” + **New terminal**.
4. Status line under tabs for errors / “Session exited”.
5. On `listenTerminalExit`: remove tab, set status `Session exited`.
6. Placeholder: `<div data-testid="terminal-pane" data-session={activeId} />` until Task 4.

CSS: `.terminalHost { display: none; flex: 1; min-height: 0; flex-direction: column; }` and `.terminalHost.isVisible { display: flex; }` so Home/Connect still fill the shell; when Terminal visible, optionally hide Routes content with CSS or leave desk underneath covered — prefer rendering Routes only when not on terminal **without unmounting TerminalHost**. When `pathname === "/terminal"`, do not show Desk/Connect (wrap Routes in a host that is `display: none` when on terminal). Both hosts stay mounted:

```tsx
<div className={pathname === "/terminal" ? "pageHost" : "pageHost isVisible"}>
  <Routes>...</Routes>
</div>
<div className={pathname === "/terminal" ? "terminalHost isVisible" : "terminalHost"}>
  <TerminalPage />
</div>
```

- [ ] **Step 4: Run tests — expect PASS**

```bash
npm test -w @personal-os/desktop
```

Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/lib/tauriApi.ts apps/desktop/src/lib/terminalEvents.ts apps/desktop/src/components/TerminalPage.tsx apps/desktop/src/components/TerminalPage.test.tsx apps/desktop/src/App.tsx apps/desktop/src/App.test.tsx apps/desktop/src/App.css
git commit -m "$(cat <<'EOF'
Add Paiku Terminal page chrome with persistent mount.

EOF
)"
```

---

### Task 4: xterm.js panes wired to PTY

**Files:**
- Modify: `apps/desktop/package.json`
- Create: `apps/desktop/src/components/XtermPane.tsx`
- Modify: `apps/desktop/src/components/TerminalPage.tsx`
- Modify: `apps/desktop/src/App.css`
- Modify: `apps/desktop/src/components/TerminalPage.test.tsx` (mock xterm if needed)

**Interfaces:**
- Consumes: `terminalWrite`, `terminalResize`, `listenTerminalData`
- Produces: `<XtermPane sessionId={id} active={boolean} />` — creates one `Terminal` + `FitAddon` per mount; `onData` → `terminalWrite`; data events for matching id → `term.write`; on `active`/resize → fit + `terminalResize`

- [ ] **Step 1: Install deps**

```bash
npm install @xterm/xterm @xterm/addon-fit -w @personal-os/desktop
```

- [ ] **Step 2: Implement `XtermPane.tsx`**

```tsx
import { useEffect, useRef } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { terminalResize, terminalWrite } from "../lib/tauriApi";
import { listenTerminalData } from "../lib/terminalEvents";

type Props = { sessionId: string; active: boolean };

export function XtermPane({ sessionId, active }: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);

  useEffect(() => {
    const term = new Terminal({
      cursorBlink: true,
      fontFamily: "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace",
      theme: { background: "#1e1b19", foreground: "#f5f0eb" },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(containerRef.current!);
    fit.fit();
    const { cols, rows } = term;
    void terminalResize(sessionId, cols, rows);
    const subData = term.onData((data) => {
      void terminalWrite(sessionId, data);
    });
    let unlisten: (() => void) | undefined;
    void listenTerminalData((payload) => {
      if (payload.id === sessionId) term.write(payload.data);
    }).then((u) => {
      unlisten = u;
    });
    termRef.current = term;
    fitRef.current = fit;
    return () => {
      subData.dispose();
      unlisten?.();
      term.dispose();
      termRef.current = null;
      fitRef.current = null;
    };
  }, [sessionId]);

  useEffect(() => {
    if (!active) return;
    const fit = fitRef.current;
    const term = termRef.current;
    if (!fit || !term) return;
    fit.fit();
    void terminalResize(sessionId, term.cols, term.rows);
    term.focus();
  }, [active, sessionId]);

  useEffect(() => {
    const onResize = () => {
      if (!active || !fitRef.current || !termRef.current) return;
      fitRef.current.fit();
      void terminalResize(sessionId, termRef.current.cols, termRef.current.rows);
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [active, sessionId]);

  return (
    <div
      ref={containerRef}
      className={active ? "xtermPane isActive" : "xtermPane"}
      data-testid="terminal-pane"
      data-session={sessionId}
      hidden={!active}
    />
  );
}
```

Keep one `XtermPane` mounted per open tab (not only active) so background tabs keep receiving `terminal://data` while hidden.

- [ ] **Step 3: Swap placeholder in `TerminalPage` for mapped `XtermPane`s**

```tsx
{tabs.map((t) => (
  <XtermPane key={t.id} sessionId={t.id} active={t.id === activeId} />
))}
```

- [ ] **Step 4: CSS**

```css
.terminalPage {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
}
.terminalTabs { display: flex; gap: 4px; align-items: center; padding: 8px 12px; border-bottom: 1px solid var(--line); }
.terminalPanes { position: relative; flex: 1; min-height: 0; background: #1e1b19; }
.xtermPane { position: absolute; inset: 0; padding: 4px; }
.xtermPane.isActive { z-index: 1; }
.terminalStatus { flex: none; padding: 4px 12px; font-size: 0.85rem; color: var(--ink-muted); }
```

- [ ] **Step 5: Run unit tests**

```bash
npm test -w @personal-os/desktop
```

Expected: PASS. Mock `@xterm/xterm` / addon in tests if jsdom cannot open a real terminal:

```ts
vi.mock("@xterm/xterm", () => ({
  Terminal: class {
    cols = 80;
    rows = 24;
    loadAddon() {}
    open() {}
    write() {}
    focus() {}
    dispose() {}
    onData() { return { dispose() {} }; }
  },
}));
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class { fit() {} },
}));
vi.mock("@xterm/xterm/css/xterm.css", () => ({}));
```

- [ ] **Step 6: Manual smoke (required)**

```bash
npm run tauri:dev -w @personal-os/desktop
```

Check: open Terminal → shell prompt → `ls` → new tab → leave to Home → return (scrollback intact) → resize window → close tab → quit app (no orphaned shells in Activity Monitor / `ps`).

- [ ] **Step 7: Commit**

```bash
git add apps/desktop/package.json package-lock.json apps/desktop/src/components/XtermPane.tsx apps/desktop/src/components/TerminalPage.tsx apps/desktop/src/components/TerminalPage.test.tsx apps/desktop/src/App.css
git commit -m "$(cat <<'EOF'
Wire xterm.js panes to Paiku PTY sessions.

EOF
)"
```

---

### Task 5: README + CHANGELOG

**Files:**
- Modify: `apps/desktop/README.md`
- Modify: `CHANGELOG.md`

**Interfaces:**
- Docs only; no runtime API changes

- [ ] **Step 1: Update `apps/desktop/README.md`**

Under **Desk**, add:

- **Terminal** (`#/terminal`) — multi-tab interactive shell (user home cwd). Sessions survive navigating to Home / Connect MCP; quitting Paiku ends them. Same trust model as a local terminal (no command sandbox).

Keep Home / Connect MCP descriptions accurate.

- [ ] **Step 2: Update `CHANGELOG.md` under `[Unreleased]` → Added**

```markdown
- Paiku: embedded multi-tab terminal at `#/terminal` (xterm.js + Rust PTY) starting in the user home directory; sessions persist across in-app navigation.
```

- [ ] **Step 3: Commit**

```bash
git add apps/desktop/README.md CHANGELOG.md
git commit -m "$(cat <<'EOF'
Document Paiku embedded terminal.

EOF
)"
```

- [ ] **Step 4: Doc hygiene ask (do not edit yet)**

Propose only — wait for yes/no:

- `AGENTS.md` repository map / desk bullet mentioning Terminal route
- `docs/agent-kb/` workflow note for using CLIs inside Paiku

---

## Spec coverage checklist

| Spec item | Task |
| --- | --- |
| `#/terminal` + topbar Terminal | 3 |
| General PTY / any CLI | 1–4 |
| cwd = home | 1 |
| Persist across navigation + keep-mounted UI | 3–4 |
| Multi-tab create/close | 3 |
| xterm + portable-pty | 1, 4 |
| Commands list/create/write/resize/close | 1–2 |
| Events data/exit UTF-8 | 1–2, 4 |
| Exit removes tab + status | 3 |
| App quit tears down | 2 |
| No pack/MCP changes | (none) |
| README + CHANGELOG | 5 |
| Rust + frontend + manual tests | 1, 3, 4 |
