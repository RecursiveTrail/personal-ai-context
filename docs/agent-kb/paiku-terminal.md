# Paiku Terminal — agent invariants

Read this before changing `#/terminal`, `terminal_workbench`, `terminal_surface*`, Ghostty, or xterm fallback.

## Architecture (0.3.10+)

| Layer | Owns |
|-------|------|
| **macOS native workbench** (`terminal_workbench.rs`) | Full `#/terminal` route: nav, tabs, file tree, preview, Ghostty/TermView pane. **Hides WKWebView** while active. |
| React `App` | Calls `terminal_route_set_active`; listens `paiku://navigate` / open-folder / restart snapshot. Desk / Skills / Connect stay React. |
| React `TerminalPage` | **Linux/Windows** (and macOS if route-active returns false): tabs/tree/xterm overlay path |
| `SurfaceHub` / grid | macOS workbench fills the term pane via **`apply_fill_parent`**. Release builds default **`PAIKU_GHOSTTY=0` (TermView + PTY)** because current GhosttyKit `surface_new` fails in-process; unset `PAIKU_GHOSTTY` to link GhosttyKit for experiments. WKWebView stays hidden on Terminal. |
| `@xterm` | Non-macOS / Ghostty init miss |

Design: [`docs/superpowers/specs/2026-12-07-paiku-native-terminal-route-design.md`](../superpowers/specs/2026-12-07-paiku-native-terminal-route-design.md).

GhosttyKit links when `apps/desktop/src-tauri/vendor/GhosttyKit.xcframework` exists. Force TermView with `PAIKU_GHOSTTY=0`.

## Hard invariants (do not regress)

1. **macOS Terminal route: hide WKWebView, show workbench.** Pane grid is TermView (release default) or Ghostty when Kit links and `surface_new` succeeds. Keep WKWebView hidden — do not revive the Metal↔webview overlay war.
2. **No hidden web xterm underlay on macOS when native owns.** React must not remount `@xterm` while `terminal_route_set_active` is true.
3. **Keyboard → `ghostty_surface_key`** (not `surface_text` per key). ⌘ chords leave `.text` null. Wakeup **drain loop** (no flood / no drop). Honor `ACTION_RENDER`.
4. **Mouse / links:** Y-flip; `mouse_pos` before `mouse_button`; honor `OPEN_URL`.
5. **Update on Terminal:** native Update screen over the workbench (Ghostty stays). Do **not** hide Ghostty / bring WKWebView front for Update. `chromeObscured` is ignored for workbench visibility.
6. **Native nav** emits `paiku://navigate` for Shelves/Skills/MCP; React HashRouter handles the rest.
7. **One Ghostty surface per tab**; hide inactive; free on close. Agent write/paste/cd → `inject_text` / `surface_text`.
8. **`TERM=xterm-256color` + `COLORTERM=truecolor`.**
9. **Linux/Windows stay on React `TerminalPage` + `@xterm`.**
10. Keep workspace Open/Clear, tree/preview, clipboard prefs, restart snapshot working.
11. **macOS prefs / paste-ask are native** (`terminal_workbench::open_preferences`, `allow_clipboard_read`) while the workbench is active — do not rely on React modals under a hidden WKWebView.

## Overlay / workbench hide checklist

- [ ] App-level dialog? Pass `chromeObscured` into `setTerminalRouteActive`.
- [ ] Leaving `#/terminal` deactivates workbench and unhides WKWebView.
- [ ] Manually: Terminal → Shelves → Terminal; Metal must not cover Desk.

## Build / test

```sh
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${TMPDIR:-/tmp}/personal-os-desktop-target}"
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer

npm test -w @personal-os/desktop -- src/App.test.tsx
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib
npm run tauri:dev -w @personal-os/desktop
```

## Related

- Spec: [`2026-12-07-paiku-native-terminal-route-design.md`](../superpowers/specs/2026-12-07-paiku-native-terminal-route-design.md)
- Ghostty embed: [`2026-12-06-paiku-libghostty-terminal-design.md`](../superpowers/specs/2026-12-06-paiku-libghostty-terminal-design.md)
