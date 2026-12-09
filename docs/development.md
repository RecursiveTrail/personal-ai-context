# Development

## Prerequisites and setup

Use Node.js 20 or newer. From the repository root:

```sh
npm install
npm test
npm run build
```

`npm install` runs pack-core's `prepare` script and creates its `dist/` output.
If dependencies are already installed but `packages/pack-core/dist` is absent,
run `npm run build -w @personal-os/pack-core` before root tests or dependent
workspace commands.

The root scripts run each workspace's matching script:

- `npm test` — all workspace Vitest suites.
- `npm run build` — TypeScript/package build for pack-core and context-mcp, plus the capture production build.

Capture's `build` and `test` scripts run `bundle-plugin` first, which generates the plugin bundle under `apps/capture/src/generated/`. That directory is gitignored.

Run one workspace at a time:

```sh
npm test -w @personal-os/pack-core
npm test -w @personal-os/capture
npm test -w @personal-os/context-mcp

npm run build -w @personal-os/pack-core
npm run build -w @personal-os/capture
npm run build -w @personal-os/context-mcp
```

Pass a Vitest file pattern after `--` for a narrower run:

```sh
npm test -w @personal-os/pack-core -- src/search.test.ts
npm test -w @personal-os/context-mcp -- src/httpApi.test.ts
```

Start development processes with:

```sh
npm run dev -w @personal-os/capture
npm run dev -w @personal-os/context-mcp -- --pack ./fixtures/personal-os
```

## Desktop companion

`apps/desktop` needs a stable Rust toolchain as well as Node.js 20+. Install the system libraries listed in the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm run tauri:dev -w @personal-os/desktop
curl -s http://127.0.0.1:8787/health
```

The window opens on `~/Paiku` and serves HTTP at `127.0.0.1:8787`. Root `npm test` and `npm run build` cover the Node and browser workspaces. The desktop package has no npm test script, and the root build does not bundle the Tauri app. Use Cargo for the Rust crate and `tauri:build` for an installable bundle:

```sh
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml
cargo build --bin personal-os-mcp --manifest-path apps/desktop/src-tauri/Cargo.toml
npm run tauri:build -w @personal-os/desktop
```

Write tools and sync routes live in `apps/desktop/src-tauri/src/mcp.rs`, `http.rs`, and `sync.rs`. Run behavior, the default pack path, and the Cursor `personal-os-mcp` snippet are in [apps/desktop/README.md](../apps/desktop/README.md). Contract details are in [mcp-and-api.md](mcp-and-api.md#desktop-companion).

## Change the pack contract with TDD

`pack-core` is consumed by both browser and Node code, so contract changes start with a failing focused test. Add or update representative tests for types, parsing/serialization, manifest generation, search, or loading; verify the failure; make the smallest implementation change; then run pack-core and all workspace tests.

Keep `src/index.ts` browser-safe. Markdown parsing through `gray-matter` belongs behind `@personal-os/pack-core/parse`, while files that import `node:*` belong behind `src/node.ts` and the `@personal-os/pack-core/node` export. For a format change, update fixtures and [pack-format.md](pack-format.md), and state backward-compatibility impact in the changelog.

## Add a default shelf

Custom disk shelves need no code change. A person can also create a custom shelf in the capture desk; that metadata stays in the browser. A shelf offered on every new browser, with no extra step, is a product default:

1. Add its slug to `DEFAULT_SHELVES` in `packages/pack-core/src/types.ts`.
2. Update the constants test and the default shelf records in `apps/capture/src/store/shelvesStore.ts`, including the hub description and color.
3. Add an atomic example note under the matching `fixtures/personal-os/<shelf>/` directory.
4. Add the matching fixture entry to `_meta/manifest.json` and extend loader/service tests where useful.
5. Update [pack-format.md](pack-format.md), root/user-facing documentation, and the changelog.
6. Run `npm test` and `npm run build`.

Shelf slugs should be lowercase and filesystem-safe. The frontmatter `shelf`, parent directory, note path, and manifest entry must agree.

## Add an MCP operation

Keep transports thin and put shared behavior in the service:

1. Add the operation to `apps/context-mcp/src/packService.ts`, with a service-level test.
2. Register its MCP name, Zod input schema, read-only annotations, and JSON text result in `mcpTools.ts`; extend `mcpTools.test.ts`.
3. If HTTP parity is intended, add the route and JSON/status behavior in `httpApi.ts`; extend `httpApi.test.ts`.
4. Update [mcp-and-api.md](mcp-and-api.md) and `apps/context-mcp/README.md`, including missing-data and validation behavior.
5. Run the context-mcp focused tests, then `npm test` and `npm run build`.

Avoid transport-specific business logic. If an operation changes pack semantics, update and test pack-core first.

## Release checklist

- All workspace tests pass with `npm test`.
- All workspaces build with `npm run build`.
- Desktop changes also pass `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml` (and `npm test -w @personal-os/desktop` when the frontend changed).
- `[Unreleased]` in `CHANGELOG.md` describes user-visible and contract changes.
- Pack-format compatibility is explicitly recorded: no change, backward-compatible version 1 addition, or breaking version bump/migration.
- Fixture packs and examples match the shipped parser, serializer, and manifest.
- MCP names, arguments, HTTP routes, environment variables, and Cursor configuration are verified against source.
- Manual capture → export → unpack → MCP search succeeds when behavior changed across that boundary.
- When shipping a Paiku desktop build for the in-app updater: tag semver matching `apps/desktop` (`0.2.1` or `v0.2.1`). Attach macOS DMGs (`Paiku_<ver>_aarch64.dmg`, etc.). Pushing the tag runs CI for `Paiku_<ver>_amd64.AppImage` and `Paiku_<ver>_x64-setup.exe` when the desktop release workflow is enabled.
- Paste this install block **verbatim** into the GitHub Release body. Do not add a `PAIKU_VERSION=…` prefix and do not change the repo owner. Pinned or wrong-owner snippets 404, and the scripts already install `/releases/latest`. Version pins stay in the script header comments for advanced users only.
- Before publishing, verify that the script URL returns HTTP 200: `curl -sI https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.sh | head -1`. `python3 scripts/test_paiku_release_asset.py` guards the block below.

<!-- release-install-block:start -->
````markdown
### Install

**macOS**
```sh
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.sh | bash
```

**Linux (x86_64)**
```sh
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku-linux.sh | bash
```

**Windows (x64, PowerShell)**
```powershell
irm https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.ps1 | iex
```
````
<!-- release-install-block:end -->


## Design history

The approved [design specification](superpowers/specs/2026-09-04-personal-context-os-design.md) explains product boundaries and decisions. The [implementation plan](superpowers/plans/2026-09-04-personal-context-os.md) records the task-by-task build. Treat shipped code and current contract documentation as authoritative when historical plan snippets differ.
