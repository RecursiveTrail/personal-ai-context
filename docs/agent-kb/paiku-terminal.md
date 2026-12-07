# Paiku Terminal — agent invariants

Read this before changing `#/terminal`, `terminal_surface*`, Ghostty/NSView overlay, or xterm fallback. Recent releases broke agent readability, modal visibility, and grid sizing by ignoring these rules.

## Architecture (0.3.0+)

| Layer | Owns |
|-------|------|
| React (`TerminalPage`) | Tabs, workspace tree/preview, themes, prefs, measuring the pane, calling `terminal_surface_set_bounds` |
| `SurfaceHub` | macOS overlay lifecycle; returns `true` when native owns painting |
| GhosttyKit path (`cfg(ghostty_kit)`, **default** when kit present) | Metal grid + **one Ghostty-owned shell per tab** (no dual portable-pty). Keys via AppKit local monitor → `ghostty_surface_key`. Writes/paste/`cd` → `ghostty_surface_text`. |
| NSView path (`TermView`) | Compile-time fallback when kit missing or `PAIKU_GHOSTTY=0`; paints Paiku `portable-pty` bytes |
| `@xterm` | **Lazy fallback only** when `apply_bounds` returns false (non-macOS or Ghostty init miss) |

GhosttyKit links when `apps/desktop/src-tauri/vendor/GhosttyKit.xcframework` exists (gitignored). Build it per [`apps/desktop/src-tauri/vendor/README-ghostty.md`](../../apps/desktop/src-tauri/vendor/README-ghostty.md) (Ghostty `v1.3.1`, Zig `0.15.2`, **ReleaseFast**, full Xcode + Metal toolchain). Force TermView with `PAIKU_GHOSTTY=0`.

## Hard invariants (do not regress)

1. **No hidden web xterm underlay on macOS when native owns.** Once `setTerminalSurface` resolves `true`, keep `nativeGrid` sticky and do not remount `@xterm` behind the overlay. A second grid causes ghosting, wrong focus, and “floating” terminal bugs.
1b. **Keyboard must not go through JS/WKWebView when Ghostty owns the pane.** Native AppKit path → **`ghostty_surface_key` for all typing** (Ghostty `keyAction` / `ghosttyKeyEvent`: printable `text` on the key event; Enter/Tab/Backspace/arrows leave `.text` null so the encoder owns them; ⌘ chords also leave `.text` null so `select_all`/`copy` bind; `consumed_mods` strips ctrl/cmd). **`ghostty_surface_text` is paste-only** (agent write / clipboard / Edit ▸ Paste) — using it per keystroke breaks Enter/Backspace under bracketed paste. Local monitor **always handles + consumes** while a host is armed (one path; no pass-through double-fire). Do **not** call `interpretKeyEvents` from the monitor, and do **not** `makeFirstResponder` on every keystroke. Honor `GHOSTTY_ACTION_RENDER` with `surface_draw`. Wakeups use a **drain loop** (`TICK_PENDING` + at most one main-queue job that reticks if another wakeup arrived) — never flood `async` per wakeup and never drop mid-tick work. Do **not** sync `app_tick`/`surface_draw` on every keystroke (lag); ⌘A/C/V/X force one paint after the binding. The empty `.isNativeHost` measure div has `pointer-events: none` + `user-select: none` + transparent background.
1c. **Mouse / links / stacking.** AppKit view Y is bottom-left; Ghostty wants top-left (`height - y`). Send `mouse_pos` **before** `mouse_button`. Ghostty must stay the **topmost sibling** of WKWebView — `CALayer.zPosition` only affects painting; if WKWebView climbs above, the empty React host paints **white over Metal** (classic Cmd+A flash). `attach_above_webview` is a no-op when already last subview; identical-bounds IPC still runs that cheap check. When the native grid owns the pane, WKWebView `hitTest` passes through host frames (chrome outside the pane still works). Honor `GHOSTTY_ACTION_OPEN_URL` (OSC 8 Cmd+click) via system `open`.
2. **Overlay must hide for any UI that must appear above the grid.** Use `TerminalPage`’s `chromeObscured` for App-owned dialogs (e.g. Update), and keep `.modalBackdrop` on in-page modals (Preferences, paste ask). Leaving `#/terminal` (`visible={false}`) also hides. If a new dialog paints under a blank/black region on Terminal, you forgot this.
3. **Measure the panes box for width/height**, not an empty absolute host. Prefer `.terminalPanes` / panes ref `getBoundingClientRect()`; empty abspos hosts under-report width in WKWebView and shrink cols so Cursor/Grok agent UIs sit in a **half-width** scroll column.
4. **Pass `viewportHeight: window.innerHeight`** with bounds so windowed titlebar / safe-area underlap can be corrected in `view_frame` / `css_top_inset`.
5. **Ghostty sizes are backing pixels.** `surface_set_size` uses `frame * backingScaleFactor`, plus `surface_set_content_scale`. Points-only sizes break retina layout.
5b. **Never call `set_size` / `makeFirstResponder` / `surface_refresh` on every bounds IPC.** Dedupe identical frames (React MutationObserver spam). Resizing or stealing first responder every rAF causes severe lag and makes typing impossible. On identical bounds, only re-assert topmost if the host slipped under WKWebView — do not re-arm focus.
6. **Agent I/O lands on the visible shell.** With GhosttyKit there is **no** portable-pty for that tab — `terminal_write` / paste / `cd` must go through `SurfaceHub::inject_text` → `ghostty_surface_text`. Never spawn a second shell “for session APIs.”
7. **One Ghostty surface per tab `session_id`.** Hide inactive hosts; free on `terminal_close` / `drop_session`. Do not share one surface across tabs without an explicit redesign.
8. **Keep non-grid Terminal features working:** workspace Open/Clear folder, active-tab `cd`, file tree + preview, theme/prefs (including clipboard ask/allow/deny), pane splitters, restart snapshot tabs, header slot tabs.
9. **`TERM=xterm-256color` and `COLORTERM=truecolor`** on shells (Paiku PTY `build_command` and Ghostty surface env). Dropping these breaks modern agent TUIs.
10. **Linux/Windows stay on `@xterm`.** `SurfaceHub::apply_bounds` returns false there — do not force macOS-only APIs into the shared UI without a fallback.

## Overlay hide checklist (when adding UI)

- [ ] App-level dialog? Wire `chromeObscured={…}` into `TerminalPage` (see Update dialog).
- [ ] In-page modal? Root has class `modalBackdrop` (MutationObserver already watches it).
- [ ] Add/adjust a `TerminalPage` test that asserts `terminal_surface_set_bounds` gets `visible: false` when obscured.
- [ ] Manually open `#/terminal`, then the new UI — dialog must be fully visible, not under a black Metal/NSView slab.

## Layout / agent-readability checklist

- [ ] Full pane width after resize and after opening tree/preview splitters.
- [ ] Grid tracks scroll/resize (listeners already on window + ResizeObserver + visualViewport).
- [ ] Dark/light theme still maps (Ghostty `set_color_scheme` from background luminance; TermView uses theme hex/ANSI).
- [ ] New tab / switch tab shows the correct session; close tab removes overlay host.

## Build / test

```sh
# Prefer local disk target dir (exFAT AppleDouble breaks Cargo/Tauri)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${TMPDIR:-/tmp}/personal-os-desktop-target}"
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer   # when linking GhosttyKit

npm test -w @personal-os/desktop -- src/components/TerminalPage.test.tsx
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib
# Ghostty smoke (default when kit present): cargo test --lib ghostty_ffi
# TermView-only: PAIKU_GHOSTTY=0 cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib
npm run tauri:dev -w @personal-os/desktop
```

Release macOS DMGs must be built on a machine that has the vendored GhosttyKit xcframework; CI Linux/Windows builds correctly without it (xterm path).

## Related

- Design: [`docs/superpowers/specs/2026-12-06-paiku-libghostty-terminal-design.md`](../superpowers/specs/2026-12-06-paiku-libghostty-terminal-design.md)
- Vendor build: [`apps/desktop/src-tauri/vendor/README-ghostty.md`](../../apps/desktop/src-tauri/vendor/README-ghostty.md)
- Product README: [`apps/desktop/README.md`](../../apps/desktop/README.md)
