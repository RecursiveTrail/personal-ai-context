# Paiku Terminal — libghostty primary engine

Date: 2026-12-06  
Status: approved  
Scope: `apps/desktop` macOS terminal grid only  
Inspiration: [cmux](https://cmux.com/best-terminal-for-mac) / Ghostty / [Calyx embed lessons](https://dev.to/yuu1ch13/what-it-takes-to-embed-libghostty-in-a-swift-app-six-months-of-lessons-1m64)

Related: [Terminal explorer ergonomics](./2026-12-06-paiku-terminal-explorer-ergonomics-design.md), [Terminal workspace UX](./2026-12-06-paiku-terminal-workspace-ux-design.md), [Embedded terminal](./2026-11-29-chit-embedded-terminal-design.md)

## Goal

Make Paiku’s macOS terminal **Ghostty-quality** for AI coding agents: fast GPU rendering, excellent fonts/colors, modern VT (truecolor, italic/dim, selection, mouse, alt-screen), while Paiku keeps owning **organization** — tabs, workspace folder, file tree, preview, themes prefs UI, MCP, skills.

Success looks like: Cursor / Claude Code / Codex agent TUIs fill the pane, stay sharp under heavy thought/diff streams, and feel as readable as Ghostty or cmux — without Paiku becoming a general-purpose terminal product.

## Decisions

| Choice | Decision |
|--------|----------|
| Engine | **Full libghostty / GhosttyKit** (Metal GPU + VT), not `libghostty-vt` alone |
| Platform v1 | **macOS Apple Silicon first** (native xcframework). Intel / universal later if needed |
| Non-macOS | Keep existing web `@xterm` path (`SurfaceHub::apply_bounds` → false) |
| Homemade `TermView` painter | Compile-time fallback when kit missing or `PAIKU_GHOSTTY=0` |
| PTY ownership | **Ghostty owns the child shell** per tab (libghostty C API has no “feed PTY bytes into surface”). `TerminalSessions` tracks id/cwd/title only when `ghostty_kit`; no dual `portable-pty`. Writes/paste/`cd` → `ghostty_surface_text` |
| TermView / portable-pty | Fallback / opt-out path; Linux/Windows use `@xterm` + PTY |
| Theme bridge | Map Paiku `TerminalTheme` (font, size, fg/bg/cursor, ANSI) into `ghostty_config` / surface config on apply |
| Clipboard | Reuse Paiku ask / allow / deny via Ghostty clipboard callbacks |
| Overlay contract | Unchanged: hide surface when `chromeObscured` / `.modalBackdrop` / `visible=false` |
| Binary | Prebuild **ReleaseFast** GhosttyKit xcframework; vendor via git-LFS **or** download script in `build.rs` / CI — never Debug-optimized “slow Ghostty” |
| Zig | Pin Zig to Ghostty’s `minimum_zig_version`; treat `vendor/ghostty` (or release artifact) as read-only |

## Non-goals

- Replacing Paiku desk / skills / MCP with cmux-style notification rings or iOS companion
- Split panes / vertical workspaces (future; organization layer stays React)
- Shipping Ghostty as a separate app or requiring users to install Ghostty.app
- Windows / Linux Ghostty embed in this project
- Semantic / AI features inside the terminal chrome
- Perfect parity with every Ghostty keybind (Paiku keybinds for app chrome stay in React/Tauri)

## Architecture

```text
 React TerminalPage
   ├─ tabs / file tree / preview / prefs   (unchanged)
   └─ measure host → setTerminalSurface(bounds+theme+cwd)
            │
            ▼
 SurfaceHub (Rust)  [cfg(ghostty_kit) when kit present]
   ├─ GhosttyOverlay (one surface per session_id)
   │     ├─ ghostty_app + ghostty_surface (Metal NSView over WKWebView)
   │     ├─ Ghostty-owned shell (cwd/TERM/COLORTERM on create)
   │     ├─ NSEvent local monitor → ghostty_surface_key (not JS)
   │     ├─ terminal_write / paste / cd → ghostty_surface_text
   │     └─ bounds dedupe; hide on chromeObscured / modal
   └─ apply failure → false → XtermPane fallback (do not sticky-own dead surface)

 PAIKU_GHOSTTY=0 or missing kit: TermView paints portable-pty.
```

### Why not `libghostty-vt` only?

`libghostty-vt` is the documented embeddable **VT state** library. It does **not** include Ghostty’s Metal renderer. Using it would leave Paiku painting (or using xterm) and miss the cmux/Ghostty readability win. Approach B requires the **full** embedder surface (GhosttyKit / internal `ghostty.h` surface API), accepting that the API is macOS-oriented and version-coupled (Calyx model).

### Overlay + focus

Same hard rules as today’s native grid:

1. Surface is a sibling NSView above the WKWebView, framed from CSS `getBoundingClientRect` + titlebar inset.
2. App modals must hide it (`chromeObscured` / `.modalBackdrop`).
3. Leaving `#/terminal` hides it; sticky “native owns grid” so we do not remount xterm underlay.

### Session model

| Concern | Owner |
|---------|--------|
| Tab list, active id, create/close | React + `TerminalSessions` (id/cwd metadata; no portable-pty when Ghostty) |
| Workspace cwd / `terminal_cd` | `set_cwd` + inject `cd` into Ghostty surface |
| Scrollback, selection, GPU paint, shell process | Ghostty surface |
| Font / colors | Paiku prefs → scheme / font_size on apply |
| Agent `COLUMNS` / `LINES` | Ghostty resize from framed view (backing pixels; must match pane) |
| Keys | AppKit monitor → `ghostty_surface_key` (WKWebView must not own typing) |

## Agent-host requirements (acceptance)

Must pass with Cursor agent / similar Ink TUIs:

1. **Full-width layout** — `stdout.columns` matches visible pane (no half-width chat column).
2. **Truecolor + italic/dim/bold** — thought vs output hierarchy readable.
3. **Alt-screen + mouse** — agent menus / scroll regions behave.
4. **Selection copy** — drag-select code from streams; Cmd+C respects selection vs SIGINT policy from ergonomics spec.
5. **Heavy stream** — long tool logs / diffs stay smooth (ReleaseFast lib).
6. **Focus** — click pane focuses Ghostty surface; keys reach the PTY.

## Risks

| Risk | Mitigation |
|------|------------|
| Ghostty embed API churn / undocumented | Pin Ghostty tag; single `ghostty_ffi` module; Calyx-style thin wrappers |
| ~100MB+ static lib | LFS or CI artifact; Apple Silicon-only v1 |
| Zig / metallib toolchain | Document pins; `xcrun metal` shim if needed |
| Dual IO (our PTY + Ghostty) mismatch | Spike early: write/read path; if blocked, switch to Ghostty-owned PTY in same milestone |
| Theme mapping incomplete | Start with font/size/fg/bg/cursor; ANSI + advanced cursor later |

## Resolved (spike → plan)

1. PTY inject into Ghostty surface: **not available** in C API → Ghostty-owned shell; no dual portable-pty.
2. One process-global `ghostty_app`, **N surfaces** keyed by `session_id`.
3. GhosttyKit links from Tauri `build.rs` (static `libghostty-fat.a` + frameworks including **IOSurface**).
4. Default shipping path is **GhosttyKit** when the xcframework is vendored; `PAIKU_GHOSTTY=0` forces TermView.

## Implementation status

- Pins: Ghostty `v1.3.1`, Zig `0.15.2`, ReleaseFast, native arm64.
- Vendored `GhosttyKit.xcframework` (gitignored); `build.rs` links by default when present; opt out with `PAIKU_GHOSTTY=0`.
- Modules: `ghostty_sys`, `ghostty_ffi`, `ghostty_surface` (deduped bounds, key monitor, clipboard write/read, multi-tab).
- `TerminalSessions` Ghostty backend: id/cwd only; write/cd/paste via `inject_text`.
