# Paiku Native App Rewrite Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. **Product gate:** invoke `paiku-pm` after every task.

**Goal:** Replace Tauri/React Paiku with a greenfield Rust+AppKit app that keeps full feature/UX parity, Ghostty terminal, and cmux-style agent restore.

**Architecture:** `apps/paiku-host` library (pack, HTTP, skills, workspace) + `apps/paiku-native` AppKit binary (shell, Terminal/Ghostty, Shelves, Skills, Connect, session restore). No WKWebView.

**Tech Stack:** Rust 2021, objc2 AppKit, GhosttyKit when vendored, axum, portable-pty, tokio.

**Spec:** [`docs/superpowers/specs/2026-12-07-paiku-native-app-rewrite-design.md`](../specs/2026-12-07-paiku-native-app-rewrite-design.md)

## Global Constraints

- macOS first; no Tauri/WKWebView/React as UI host
- Full parity — no permanent stubs for Shelves/Skills/MCP
- Ghostty primary when Kit present; measure real panes box
- Capture sync on `127.0.0.1:8787` must keep working
- Invoke paiku-pm parity gate after each slice
- Do not silently edit AGENTS.md / agent-kb — ask first

## File map

| Path | Role |
|------|------|
| `.cursor/skills/paiku-pm/` | Product manager skill + checklist |
| `apps/paiku-host/` | Shared host library (no UI) |
| `apps/paiku-native/` | AppKit app + Ghostty terminal |
| `scripts/run-paiku-native.sh` | Dev run helper |
| Install scripts | Point at new `.app` when packaging ready |

---

### Task 1: paiku-host library

- [ ] Create `apps/paiku-host` with store/http/skills/workspace/config modules (ported from desktop src-tauri, no Tauri)
- [ ] `Host::start` boots pack + `:8787` + watcher
- [ ] Unit tests for config path + health router smoke

### Task 2: Native shell

- [ ] `apps/paiku-native` AppKit window, cream chrome, nav Terminal|Shelves|Skills|MCP
- [ ] Menus: Change Pack Folder, Open Terminal Folder, Open Pack Folder, Preferences stub, Check for Updates stub
- [ ] Boot tokio runtime + Host on launch

### Task 3: Terminal Ghostty + tabs

- [ ] Tab bar, Open/Clear, panes host
- [ ] Ghostty surface per tab when Kit linked; else TermView+PTY fallback
- [ ] Full-bleed panes layout (no half-pane)

### Task 4: Terminal explorer

- [ ] File tree, preview, splitters, path copy/reveal, Add ref, themes, clipboard prefs

### Task 5: Agent restore

- [ ] `session.json` + hook session files
- [ ] Auto-resume Claude/Codex/Cursor CLI; ⌘⇧O; pref

### Task 6: Shelves / Skills / Connect

- [ ] Native parity UIs wired to paiku-host

### Task 7: Packaging

- [ ] Bundle script / Info.plist; updater port; wire `build:desktop` / installers toward native macOS app
- [ ] Final paiku-pm sign-off
