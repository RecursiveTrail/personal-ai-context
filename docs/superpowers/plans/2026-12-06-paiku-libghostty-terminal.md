# Paiku libghostty Terminal Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace Paiku’s homemade macOS `TermView` painter with a GhosttyKit (libghostty) Metal surface so AI agent TUIs get Ghostty-quality speed, fonts, and VT compatibility while Paiku keeps tabs, workspace, file tree, and themes.

**Architecture:** React still measures the pane and calls `terminal_surface_set_bounds`. On macOS, `SurfaceHub` hosts `ghostty_app` + `ghostty_surface` over the WKWebView (same hide/overlay rules). `TerminalSessions` / `portable-pty` stay the process owners in v1; PTY bytes feed the surface and keyed input returns to the PTY. Non-macOS keeps `@xterm`.

**Tech Stack:** Tauri 2 + Rust; GhosttyKit xcframework (ReleaseFast, pinned Ghostty tag); Zig toolchain for rebuilds; existing React `TerminalPage` / prefs.

**Spec:** [`docs/superpowers/specs/2026-12-06-paiku-libghostty-terminal-design.md`](../specs/2026-12-06-paiku-libghostty-terminal-design.md)

## Global Constraints

- macOS Apple Silicon first; do not block Linux/Windows xterm path
- Build GhosttyKit with `-Doptimize=ReleaseFast` only
- Pin Ghostty git tag + Zig `minimum_zig_version`; vendor dir is read-only
- Keep `chromeObscured` / `.modalBackdrop` / `visible=false` hiding the overlay
- No silent `AGENTS.md` / `docs/agent-kb` edits — ask after substantive ship
- Prefer TDD for Rust theme/bounds helpers and React ownership probe
- Do not remount a hidden web xterm underlay when Ghostty owns the grid

## File map

| Path | Role |
|------|------|
| `apps/desktop/src-tauri/vendor/README-ghostty.md` | How to fetch/build GhosttyKit; pin versions |
| `apps/desktop/src-tauri/vendor/GhosttyKit.xcframework/` (or CI cache) | Prebuilt ReleaseFast framework |
| `apps/desktop/src-tauri/build.rs` | Link framework + search paths on macOS |
| `apps/desktop/src-tauri/src/ghostty_ffi.rs` | Thin `ghostty_*` bindgen / safe wrappers only |
| `apps/desktop/src-tauri/src/ghostty_surface.rs` | App/surface lifecycle, callbacks, bounds, theme apply |
| `apps/desktop/src-tauri/src/terminal_surface.rs` | Delegate macOS paint to Ghostty; retire TermView painter |
| `apps/desktop/src-tauri/src/terminal.rs` | Unchanged session API; ensure env (`COLORTERM`) for agents |
| `apps/desktop/src/components/TerminalPage.tsx` | Keep measure host + sticky ownership |
| `docs/development.md` / agent-kb | After ship, if approved |

---

### Task 1: Spike — link GhosttyKit and show one Metal surface

**Files:**
- Create: `apps/desktop/src-tauri/vendor/README-ghostty.md`
- Create: `apps/desktop/src-tauri/src/ghostty_ffi.rs` (minimal)
- Create: `apps/desktop/src-tauri/src/ghostty_surface.rs` (spike behind `cfg`)
- Modify: `apps/desktop/src-tauri/build.rs`
- Modify: `apps/desktop/src-tauri/Cargo.toml` / `src/lib.rs` as needed

**Interfaces:**
- Consumes: GhosttyKit headers (`ghostty_init`, `ghostty_config_new`, `ghostty_app_new`, `ghostty_surface_new`)
- Produces: Decision note in README — PTY inject API available? one app / N surfaces?

- [ ] **Step 1: Document the pin**

Write `vendor/README-ghostty.md` with: Ghostty tag, Zig version, exact `zig build` flags (`-Demit-xcframework=true -Dxcframework-target=native -Demit-macos-app=false -Doptimize=ReleaseFast`), artifact path, Apple Silicon note.

- [ ] **Step 2: Produce or download GhosttyKit.xcframework**

**Prerequisite:** full Xcode.app selected (`xcode-select -p` → `…/Xcode.app/…`; `xcrun metal -h` works). CLT-only fails on Metal shaders.

Place under `apps/desktop/src-tauri/vendor/` (git-lfs) or scripted download. Confirm ReleaseFast (binary much smaller than Debug). For Ghostty `v1.3.1` + CLT/no-iOS-SDK, use the macOS-only `GhosttyXCFramework.zig` patch documented in `vendor/README-ghostty.md`.

- [ ] **Step 3: Wire `build.rs` linker flags on macOS**

Emit `cargo:rustc-link-search`, framework / archive flags, and `cargo:rerun-if-changed` for the vendor path. Non-macOS: no-op.

- [x] **Step 4: Minimal FFI + surface attach**

`ghostty_sys` (bindgen) + `ghostty_ffi` + `ghostty_surface::GhosttyOverlay`. `SurfaceHub` switches to Ghostty when `ghostty_kit` cfg is set. Ghostty-owned default shell for the spike.

- [ ] **Step 5: Manual check**

`npm run tauri:dev -w @personal-os/desktop` → Terminal route shows Ghostty surface over the pane; hide when Preferences opens. Confirm full-width agent later in Task 6.

- [x] **Step 6: Record spike outcomes**

Design spec open questions updated. Framework stays gitignored; README documents rebuild.

---

### Task 2: Theme + bounds bridge (no agent yet)

**Files:**
- Modify: `apps/desktop/src-tauri/src/ghostty_surface.rs`
- Modify: `apps/desktop/src-tauri/src/terminal_surface.rs` (`SurfaceBounds` apply path)
- Test: unit tests for hex → Ghostty color / font mapping helpers

**Interfaces:**
- Consumes: `SurfaceBounds` (`x,y,width,height,viewportHeight,font*,colors,ansi,sessionId,visible`)
- Produces: `GhosttySurfaceHost::apply(&SurfaceBounds)` resizing the surface and applying config

- [ ] **Step 1: Failing tests for color/font mapping helpers**

Pure Rust functions: CSS hex → RGB; font family stack → Ghostty font name; size clamp.

- [ ] **Step 2: Implement helpers + apply config on bounds**

On each `terminal_surface_set_bounds`, update frame (reuse existing `view_frame` / inset math) and push font/fg/bg/cursor into Ghostty config.

- [ ] **Step 3: Manual check**

Switch Soft / Dark presets in Preferences; surface colors and font size update without recreating the whole app if possible.

- [ ] **Step 4: Commit**

---

### Task 3: PTY IO loop (v1 dual ownership)

**Files:**
- Modify: `apps/desktop/src-tauri/src/ghostty_surface.rs`
- Modify: `apps/desktop/src-tauri/src/terminal.rs` (env only if needed)
- Modify: `apps/desktop/src-tauri/src/terminal_surface.rs` (replace `push`/ingest path)

**Interfaces:**
- Consumes: `TerminalSessions` read/write/resize; Ghostty key/paste callbacks
- Produces: Active session IO fully via Ghostty surface (no TermView vt100 ingest)

- [ ] **Step 1: Choose IO strategy from Task 1 notes**

If spike found a write-to-surface API: feed `portable-pty` stdout there. If not: switch this task to Ghostty-owned spawn while keeping `TerminalSessions` IDs as wrappers — document the pivot in the spec.

- [ ] **Step 2: Wire stdout → surface and input → PTY**

Implement wakeup tick; map keyboard/paste into `terminal_write` / paste policy.

- [ ] **Step 3: Resize**

On bounds apply, set Ghostty surface size **and** `sessions.resize` so `COLUMNS`/`LINES` match the pane.

- [ ] **Step 4: Set agent-friendly env on spawn**

In `build_command`: keep `TERM=xterm-256color`; add `COLORTERM=truecolor` (and tests).

- [ ] **Step 5: Manual check**

Shell prompt, `ls`, colors, resize window, Preferences hide/show.

- [ ] **Step 6: Commit**

---

### Task 4: Multi-tab + sticky ownership

**Files:**
- Modify: `ghostty_surface.rs`, `terminal_surface.rs`
- Modify: `TerminalPage.tsx` only if ownership probe needs a Ghostty-specific flag
- Test: `TerminalPage.test.tsx` ownership / obscure behavior still passes

**Interfaces:**
- Consumes: `sessionId` on bounds; tab create/close events
- Produces: Correct surface (or focus) per active tab; no xterm remount when Ghostty owns

- [ ] **Step 1: Implement one-surface-per-session or swap-active strategy**

Prefer N surfaces under one `ghostty_app` if API allows; else recreate/bind on `activeId` change without dropping PTY.

- [ ] **Step 2: Drop macOS TermView painter path**

Remove or `cfg`-gate vt100 NSView paint once Ghostty path returns `owns=true` reliably.

- [ ] **Step 3: Run desktop Vitest + focused Rust tests**

`npm test -w @personal-os/desktop -- --run`

- [ ] **Step 4: Manual multi-tab**

Two tabs, different cwds; switch tabs; scrollback preserved per Ghostty surface strategy.

- [ ] **Step 5: Commit**

---

### Task 5: Clipboard, selection, ergonomics parity

**Files:**
- Modify: `ghostty_surface.rs` (clipboard callbacks)
- Align with: ergonomics design (Cmd+C selection vs interrupt)

**Interfaces:**
- Consumes: Paiku `clipboardAccess` ask/allow/deny
- Produces: Ghostty selection copy + paste through existing ask modal / allow / deny

- [ ] **Step 1: Implement read/write/confirm clipboard callbacks**

Map confirm → existing `terminal://clipboard-ask` / `askPaste` UX.

- [ ] **Step 2: Manual check**

Select agent output, Cmd+C, paste into prompt; deny path still blocks.

- [ ] **Step 3: Commit**

---

### Task 6: Agent acceptance + release cut

**Files:**
- Modify: `CHANGELOG.md`
- Optionally bump desktop version
- Ask before: `AGENTS.md`, `docs/agent-kb/workflows.md`, `docs/development.md`

- [ ] **Step 1: Agent matrix (manual)**

In Paiku Terminal, run Cursor agent (and one other if available): full-width UI, italic/dim thinking, long diff scroll, menu navigation, resize mid-session.

- [ ] **Step 2: ReleaseFast regression check**

Confirm linked lib is ReleaseFast (size / build flags); rebuild if Debug slipped in.

- [ ] **Step 3: `npm run build:desktop` + install smoke**

- [ ] **Step 4: Changelog + propose agent-kb wording**

Ask user before updating AGENTS / agent-kb.

- [ ] **Step 5: Commit + tag as agreed**

---

## Execution notes

- Do **Task 1** before any large TermView deletion — spike may force Ghostty-owned PTY and reshape Tasks 3–4.
- Prefer subagent-driven-development with review after each task.
- If GhosttyKit cannot link from pure Rust, add a tiny ObjC++/Swift static helper still called from `ghostty_ffi.rs` — do not move the whole app to SwiftUI.
