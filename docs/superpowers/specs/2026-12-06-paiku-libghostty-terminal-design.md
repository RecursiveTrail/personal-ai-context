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
| Homemade `TermView` painter | **Retire** on macOS once Ghostty surface is sticky-owned (same probe pattern as today) |
| PTY ownership (v1) | Keep **`portable-pty` + `TerminalSessions`**; feed bytes into Ghostty surface and route keyed input back to the PTY. Avoid rewriting session lifecycle / restart snapshots in the first cut |
| PTY ownership (follow-up) | Optionally let Ghostty own the child process once multi-surface + cwd/restart are proven |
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
   └─ measure host → setTerminalSurface(bounds+theme)
            │
            ▼
 SurfaceHub (Rust)
   ├─ macOS: GhosttySurfaceHost
   │     ├─ ghostty_app + ghostty_surface (Metal NSView over WKWebView)
   │     ├─ wakeup / action / clipboard callbacks
   │     ├─ bounds + theme → config / resize
   │     └─ PTY bytes in  ←→  key/paste bytes out  (TerminalSessions)
   └─ else: return false → XtermPane fallback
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
| Tab list, active id, create/close | React + `TerminalSessions` |
| Workspace cwd / `terminal_cd` | `TerminalSessions` |
| Scrollback, selection, GPU paint | Ghostty surface |
| Font / colors | Paiku prefs → Ghostty config on each theme apply |
| Agent `COLUMNS` / `LINES` | Ghostty resize from framed view (must match pane) |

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

## Open questions (resolve in spike)

1. Exact C entry points to inject PTY stdout into a surface vs letting Ghostty spawn the shell. → **Spike uses Ghostty-owned shell** (`ghostty_surface_new` with null command = default shell). PTY inject deferred.
2. One shared `ghostty_app` with N surfaces vs recreate surface per tab. → **One process-global `ghostty_app`**, one surface in spike; multi-tab TBD.
3. Whether GhosttyKit links cleanly from Tauri `build.rs` without a Swift helper target. → **Yes** (static `libghostty-fat.a` + frameworks including **IOSurface**).

## Spike progress (2026-12-06 / 2026-12-07)

- Pins: Ghostty `v1.3.1`, Zig `0.15.2`, ReleaseFast, native arm64.
- Host: Xcode.app + MetalToolchain component.
- Vendored `GhosttyKit.xcframework` (gitignored); `build.rs` links + `cargo:rustc-cfg=ghostty_kit`.
- Modules: `ghostty_sys` (bindgen), `ghostty_ffi`, `ghostty_surface` overlay host.
- When `ghostty_kit` is set, `SurfaceHub` uses Ghostty overlay instead of TermView paint.
- Manual: run Paiku → Terminal route; expect Ghostty shell in the pane (sessions/tabs not fully wired yet).

## Doc / product impact

After ship: update `AGENTS.md` / `docs/agent-kb` native-grid wording from “TermView paints cells” to “GhosttyKit surface”; note Apple Silicon + ReleaseFast artifact requirement. Ask before editing those files per doc hygiene.
