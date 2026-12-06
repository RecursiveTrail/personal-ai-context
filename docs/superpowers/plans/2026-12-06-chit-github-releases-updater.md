# Paiku GitHub Releases Updater Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let installed Paiku check GitHub Releases for a newer version, download the macOS DMG, install & restart, and restore route + terminal tabs (cwd/title).

**Architecture:** Custom Rust `updater` module calls the public GitHub Releases latest API (no gist). Frontend File menu + launch banner drive a dialog. macOS install mounts the DMG and replaces the running `.app`, after writing `~/.personal-os/chit-restart.json`. Spec: `docs/superpowers/specs/2026-12-06-chit-github-releases-updater-design.md`.

**Tech Stack:** Tauri 2 + Rust (`reqwest` already present), React 19 + Vitest, GitHub Releases REST API.

## Global Constraints

- Version source = GitHub Releases latest for `RecursiveTrail/personal-ai-context` (not gist / not separate version file).
- Never auto-install; user confirms **Install & Restart**.
- macOS in-app replace only in v1; other OS → open release page.
- Terminal restore = recreate tabs (title + cwd) only — no scrollback.
- Refuse self-replace when not running from a `Paiku.app` bundle (e.g. `tauri dev`).
- Do not edit `AGENTS.md` / `docs/agent-kb/` until asked after the last task.
- Use `CARGO_TARGET_DIR` under `$TMPDIR` on exFAT; ignore `._*` files.

## File structure

| Path | Role |
| --- | --- |
| `apps/desktop/src-tauri/src/updater.rs` | Check, download, digest, asset pick, macOS install helpers |
| `apps/desktop/src-tauri/src/restart_state.rs` | Read/write/clear `chit-restart.json` |
| `apps/desktop/src-tauri/src/lib.rs` | Menu item, commands, events, wire modules |
| `apps/desktop/src/lib/tauriApi.ts` | Types + invoke wrappers |
| `apps/desktop/src/lib/updaterEvents.ts` | listen helpers |
| `apps/desktop/src/components/UpdateDialog.tsx` | Check / download / install UI |
| `apps/desktop/src/components/UpdateBanner.tsx` | Launch “update available” banner |
| `apps/desktop/src/App.tsx` / `App.css` | Banner host; route restore |
| `apps/desktop/src/components/TerminalPage.tsx` | Apply restart terminals on boot |
| `apps/desktop/README.md`, `docs/development.md`, `CHANGELOG.md` | Docs |

---

### Task 1: Semver + asset pick + GitHub check (Rust, TDD)

**Files:**
- Create: `apps/desktop/src-tauri/src/updater.rs`
- Modify: `apps/desktop/src-tauri/src/lib.rs` (`mod updater`; command `check_for_updates`)
- Modify: `apps/desktop/src-tauri/Cargo.toml` if a small semver crate is needed (prefer minimal: parse `major.minor.patch` with optional `v` prefix yourself to avoid new deps unless tests get painful)

**Interfaces:**
- Consumes: compile-time / runtime app version string (`env!("CARGO_PKG_VERSION")`); optional injectable HTTP for tests
- Produces:
  - `pub fn normalize_tag(tag: &str) -> &str` — strip leading `v`/`V`
  - `pub fn is_newer(latest: &str, current: &str) -> Result<bool, String>` — semver compare
  - `pub fn pick_dmg_asset(asset_names: &[(String, String)], arch: &str) -> Option<(String, String)>` — `(name, url)` prefer arch match then `universal`
  - `pub enum UpdateCheckResult { UpToDate {..}, Available {..}, Unsupported {..}, Error { message } }` (serde camelCase)
  - `#[tauri::command] async fn check_for_updates() -> UpdateCheckResult`

- [ ] **Step 1: Write failing unit tests** in `updater.rs`

```rust
#[test]
fn normalize_strips_v_prefix() {
    assert_eq!(normalize_tag("v0.1.7"), "0.1.7");
    assert_eq!(normalize_tag("0.1.7"), "0.1.7");
}

#[test]
fn is_newer_compares_semver() {
    assert_eq!(is_newer("0.1.7", "0.1.6").unwrap(), true);
    assert_eq!(is_newer("0.1.6", "0.1.6").unwrap(), false);
    assert_eq!(is_newer("0.1.5", "0.1.6").unwrap(), false);
}

#[test]
fn pick_dmg_prefers_host_arch() {
    let assets = vec![
        ("Paiku_0.1.7_x86_64.dmg".into(), "http://x".into()),
        ("Paiku_0.1.7_aarch64.dmg".into(), "http://a".into()),
    ];
    let (name, url) = pick_dmg_asset(&assets, "aarch64").unwrap();
    assert_eq!(name, "Paiku_0.1.7_aarch64.dmg");
    assert_eq!(url, "http://a");
}
```

- [ ] **Step 2: Run tests — expect FAIL**

```sh
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${TMPDIR:-/tmp}/personal-os-desktop-target}" \
  cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml updater -- --nocapture
```

- [ ] **Step 3: Implement helpers + `check_for_updates`**

- GET `https://api.github.com/repos/RecursiveTrail/personal-ai-context/releases/latest`
- Headers: `Accept: application/vnd.github+json`, `User-Agent: Paiku/<version>`
- On macOS with matching DMG → `Available` or `UpToDate`
- On non-macOS with newer tag → `Unsupported` + `html_url`
- Network/JSON errors → `Error`

- [ ] **Step 4: Run tests — expect PASS**

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src-tauri/src/updater.rs apps/desktop/src-tauri/src/lib.rs apps/desktop/src-tauri/Cargo.toml
git commit -m "$(cat <<'EOF'
Add GitHub Releases update check helpers.

EOF
)"
```

---

### Task 2: Restart state file (Rust, TDD)

**Files:**
- Create: `apps/desktop/src-tauri/src/restart_state.rs`
- Modify: `apps/desktop/src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: path under `~/.personal-os/chit-restart.json` (same dir helper as terminal prefs if one exists)
- Produces:
  - `pub struct RestartState { version: u32, route: String, terminals: Vec<RestartTerminal>, active_index: usize, saved_at: String }`
  - `pub struct RestartTerminal { title: String, cwd: Option<String> }`
  - `load_restart_state(path) -> Result<Option<RestartState>, String>`
  - `save_restart_state(path, &RestartState) -> Result<(), String>`
  - `clear_restart_state(path) -> Result<(), String>`
  - Commands: `take_restart_state` (load + clear), `save_restart_state`

- [ ] **Step 1: Failing tests** — round-trip JSON; missing file → `Ok(None)`; bad version → error or ignore per “only version 1”

- [ ] **Step 2: Run — FAIL**

- [ ] **Step 3: Implement + register commands**

- [ ] **Step 4: Run — PASS**

- [ ] **Step 5: Commit**

```bash
git commit -m "$(cat <<'EOF'
Persist Paiku restart state for post-update relaunch.

EOF
)"
```

---

### Task 3: Download + digest verify (Rust, TDD)

**Files:**
- Modify: `apps/desktop/src-tauri/src/updater.rs`, `lib.rs`

**Interfaces:**
- `verify_sha256(path, digest_field: &str) -> Result<(), String>` where digest is `sha256:hex`
- `download_update(app, asset_url, asset_digest)` streams to temp file, emits `updater://download-progress`, verifies digest if present
- Unit-test `verify_sha256` with a tiny temp file; mock or skip live HTTP in unit tests

- [ ] **Step 1–4:** TDD verify helper; implement download command with progress events

- [ ] **Step 5: Commit**

```bash
git commit -m "$(cat <<'EOF'
Download update DMG with optional sha256 verify.

EOF
)"
```

---

### Task 4: macOS install & relaunch (Rust)

**Files:**
- Modify: `updater.rs`, `lib.rs`

**Interfaces:**
- `running_app_bundle() -> Result<PathBuf, String>` — walk up from `current_exe` to `*.app`
- `install_dmg_over_app(dmg: &Path, app_bundle: &Path) -> Result<(), String>` — hdiutil attach, find Paiku.app, ditto/replace, detach
- Command `install_and_restart(dmg_path, restart: RestartState)`: save restart → install → `open` app → `app.exit(0)`
- If `running_app_bundle` fails → return error string telling UI to open release page instead

- [ ] **Step 1: Unit-test** `running_app_bundle` path logic with synthetic directory trees (tempdir with `Foo.app/Contents/MacOS/bin`)

- [ ] **Step 2–3:** Implement install helpers (gate `#[cfg(target_os = "macos")]`); stub error on other OS

- [ ] **Step 4: `cargo test` updater + restart_state PASS**

- [ ] **Step 5: Commit**

```bash
git commit -m "$(cat <<'EOF'
Install Paiku DMG over running app bundle and relaunch.

EOF
)"
```

---

### Task 5: File menu + Update dialog (React, TDD)

**Files:**
- Modify: `lib.rs` — menu id `MENU_CHECK_UPDATES`, emit `updater://open` (mirror Preferences)
- Create: `updaterEvents.ts`, `UpdateDialog.tsx` (+ test), wire in `App.tsx`
- Modify: `tauriApi.ts`, `App.css`

**Interfaces:**
- Dialog: Checking / Up to date / Available / Error / Downloading / Ready to install
- Buttons: Download → Install & Restart (saves restart state from current route + terminal snapshot callback)
- Listen `updater://open` from menu

- [ ] **Step 1: Failing component tests** for states + button wiring (mock invoke)

- [ ] **Step 2: Implement dialog + menu emit**

- [ ] **Step 3: Desktop vitest PASS for new tests**

- [ ] **Step 4: Commit**

```bash
git commit -m "$(cat <<'EOF'
Add Check for Updates menu and dialog.

EOF
)"
```

---

### Task 6: Launch banner + apply restart state (React, TDD)

**Files:**
- Create: `UpdateBanner.tsx`
- Modify: `App.tsx`, `TerminalPage.tsx` (or a small hook)

**Behavior:**
- On mount: `check_for_updates` once; if `available`/`unsupported`, show banner
- On mount: `take_restart_state`; if present, `navigate(route)` and pass terminals into TerminalPage bootstrap (create N sessions + cd) then done
- TerminalPage: if restart terminals provided before first `terminal_create`, honor that list instead of single default tab

- [ ] **Step 1: Tests** — banner appears on available; restart state creates multiple tabs (mocked)

- [ ] **Step 2: Implement**

- [ ] **Step 3: Full `npm test -w @personal-os/desktop -- --run` PASS**

- [ ] **Step 4: Commit**

```bash
git commit -m "$(cat <<'EOF'
Restore route and terminal tabs after update restart.

EOF
)"
```

---

### Task 7: Docs + changelog

**Files:**
- `apps/desktop/README.md` — File → Check for Updates; restore caveat (no scrollback)
- `docs/development.md` — release checklist: semver tag + arch DMG names for updater
- `CHANGELOG.md` — Unreleased Added bullet

- [ ] **Step 1: Edit docs**

- [ ] **Step 2: `npm test -w @personal-os/desktop -- --run` + focused `cargo test` updater/restart_state**

- [ ] **Step 3: Commit**

```bash
git commit -m "$(cat <<'EOF'
Document Paiku GitHub Releases updater.

EOF
)"
```

- [ ] **Step 4:** Ask whether to update `AGENTS.md` / `docs/agent-kb/`

---

## Spec coverage checklist

| Spec item | Task |
| --- | --- |
| GitHub latest API check | 1 |
| Semver + asset pick | 1 |
| Restart state file | 2 |
| Download + digest | 3 |
| macOS install & relaunch | 4 |
| File → Check for Updates dialog | 5 |
| Launch banner | 6 |
| Terminal/route restore | 6 |
| Docs / changelog | 7 |
| No auto-install / no gist | all |
