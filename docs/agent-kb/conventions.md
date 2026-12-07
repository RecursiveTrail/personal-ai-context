# Conventions

## Workspaces and commands

- Monorepo via npm workspaces: `packages/*`, `apps/*`
- Prefer scoped runs: `npm test -w @personal-os/pack-core`, etc.
- Narrow Vitest with `--`: `npm test -w @personal-os/pack-core -- src/search.test.ts`
- If `packages/pack-core/dist` is missing after install, build pack-core before dependent workspaces

## pack-core entry points

| Import | Use for |
|--------|---------|
| `@personal-os/pack-core` | Browser-safe types, serialize, search, manifest helpers — no `gray-matter` |
| `@personal-os/pack-core/parse` | Markdown parse (gray-matter) |
| `@personal-os/pack-core/node` | Filesystem load, shelf discovery, Node-only APIs |

Do not pull Node or gray-matter into the browser entry.

## Tests and fixtures

- Contract changes: failing test first, then implementation
- Keep `fixtures/personal-os` representative of the shipped format; shelf directory, frontmatter `shelf`, note path, and manifest entry must agree
- Service tests for shared MCP/HTTP behavior; transport tests stay thin

## Documentation

- Product contracts: edit `docs/architecture.md`, `docs/pack-format.md`, `docs/mcp-and-api.md`, `docs/development.md` — do not duplicate them wholesale into agent-kb
- User-visible or contract changes: update `[Unreleased]` in `CHANGELOG.md`
- Release bar: [`docs/development.md` release checklist](../development.md#release-checklist)

## Paiku UI

- **macOS default:** implement in `apps/paiku-native` + `apps/paiku-host`. Read [`paiku-terminal.md`](paiku-terminal.md). Use `paiku-pm` for parity; do not invent chrome.
- **Native CARGO_TARGET_DIR:** `$TMPDIR/paiku-native-target`; `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`. Commands: `npm run dev:paiku-native`, `npm run build:paiku-native`.
- After native fixes the user will actually launch, copy the binary into `/Applications/Paiku.app/Contents/MacOS/Paiku` (and/or `dist/Paiku.app`) and quit other Paiku processes.
- **Tauri reference (`apps/desktop`):** still used for parity/React tests and non-macOS. Overlay invariants (hide WKWebView, `chromeObscured`, panes box) apply on that path only — do not revive hide-webview for the rewrite.
- Tauri `CARGO_TARGET_DIR`: `$TMPDIR/personal-os-desktop-target`. Focused checks: `npm test -w @personal-os/desktop -- src/components/TerminalPage.test.tsx` and `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib`.

## Code style

Match surrounding packages: existing TypeScript patterns, Vitest, and README tone. Prefer small, focused diffs over drive-by refactors.
