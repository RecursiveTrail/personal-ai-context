# Paiku Native (macOS)

Greenfield **Rust + AppKit** Paiku — no Tauri, no WKWebView, no React desktop UI.

Product Terminal is **PtyHub + libghostty-vt + AppKit TermView** (`vendor/ghostty-vt.xcframework`). GhosttyKit Metal surface was removed (never product).

## Surfaces

| Nav | Role |
|-----|------|
| Terminal | libghostty-vt TermView tabs, Open/Clear, tree/preview, preview path refs, session restore |
| Shelves | Pack explorer + read-only MD preview |
| Skills | Pack skills explorer + read-only MD preview |
| MCP | Setup prompt + Cursor JSON |

Host: pack watch + `http://127.0.0.1:8787` (Capture sync). Product gate: `.cursor/skills/paiku-pm/`.

## Develop

```sh
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${TMPDIR:-/tmp}/paiku-native-target}"
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer

cargo test --manifest-path apps/paiku-host/Cargo.toml
cargo run --manifest-path apps/paiku-native/Cargo.toml
# or:
./scripts/run-paiku-native.sh
```

Bundle (ad-hoc):

```sh
./scripts/bundle-paiku-native.sh
```

## Session restore

- Layout: `~/.paiku/session.json`
- Previous: `~/.paiku/previous-session.json` (File → Restore Previous Session / ⌘⇧O)
- Agent hooks: `~/.paiku/{claude,codex,cursor}-hook-sessions.json`
- Resume: `claude --resume`, `codex resume`, `cursor-agent --resume`

## Relation to `apps/desktop`

`apps/desktop` remains the legacy Tauri app until installers fully switch. macOS default build path is moving to this native binary.
