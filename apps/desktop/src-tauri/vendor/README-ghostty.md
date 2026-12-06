# GhosttyKit vendor (Paiku macOS terminal)

Paiku embeds **GhosttyKit** (full libghostty + Metal) as the **default** macOS terminal grid when this xcframework is present.
Force `TermView` (Paiku PTY) with `PAIKU_GHOSTTY=0`. Missing kit → TermView automatically.
See [`docs/superpowers/specs/2026-12-06-paiku-libghostty-terminal-design.md`](../../../../docs/superpowers/specs/2026-12-06-paiku-libghostty-terminal-design.md).

## Pins

| Item | Value |
|------|--------|
| Ghostty tag | `v1.3.1` |
| Zig | `0.15.2` (`build.zig.zon` `minimum_zig_version`; tarball `zig-aarch64-macos-0.15.2`) |
| Target | Apple Silicon (`-Dxcframework-target=native`) |
| Optimize | **ReleaseFast only** |
| Host tools | **Full Xcode.app** (not Command Line Tools alone) — `xcrun metal` must exist for shaders |

Do not use Debug / omit `-Doptimize=ReleaseFast` — that is a silent performance bug (Calyx lesson).

### Host setup (Xcode 26+)

```sh
sudo xcode-select -s /Applications/Xcode.app/Contents/Developer
xcodebuild -downloadComponent MetalToolchain   # one-time; ~700MB
xcrun -f metal                                  # must resolve
```

### Spike notes (2026-12-06)

1. Ghostty `v1.3.1` XCFramework `native` still constructs iOS slices in upstream `init` — use a macOS-only patch of `GhosttyXCFramework.zig` if you lack iOS SDKs.
2. Linked from Paiku via `build.rs` → `libghostty-fat.a`; verified with `cargo test --lib ghostty_ffi`.

## Build GhosttyKit.xcframework

```sh
# Zig 0.15.2 on PATH (example: ~/.local/bin/zig → zig-aarch64-macos-0.15.2)
git clone --depth 1 --branch v1.3.1 https://github.com/ghostty-org/ghostty.git /tmp/ghostty-v1.3.1
cd /tmp/ghostty-v1.3.1

# Xcode 26+ / missing metallib:
#   printf '%s\n' '#!/bin/sh' 'exec xcrun metal "$@"' > /tmp/metallib && chmod +x /tmp/metallib
#   export PATH="/tmp:$PATH"
export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"

# Command Line Tools only (no iOS SDK): Ghostty v1.3.1's XCFramework.init
# always constructs iOS slices even for `-Dxcframework-target=native`.
# Patch `src/build/GhosttyXCFramework.zig` so `.native` only builds macOS
# (see Paiku spike notes), or install full Xcode + iOS platform.

zig build \
  -Demit-xcframework=true \
  -Dxcframework-target=native \
  -Demit-macos-app=false \
  -Doptimize=ReleaseFast

# Artifact (typical):
cp -R zig-out/macos/GhosttyKit.xcframework \
  /path/to/personal-ai-context/apps/desktop/src-tauri/vendor/GhosttyKit.xcframework
```

Treat the Ghostty checkout as **read-only**; only update via a fresh clone/tag fetch.

## What is *not* enough

Tip releases publish `ghostty-vt.xcframework` — VT state only, **no** Metal renderer.
Approach B requires the full **GhosttyKit** xcframework from the flags above.

## Layout expected by `build.rs`

```
vendor/
  README-ghostty.md          (this file)
  GhosttyKit.xcframework/    (ReleaseFast, native arm64)
```

## Local acceptance / smoke

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/personal-os-desktop-target"
npm run tauri:dev -w @personal-os/desktop
# TermView only: PAIKU_GHOSTTY=0 npm run tauri:dev -w @personal-os/desktop
```

Then on `#/terminal`:

1. Prompt visible; type printable + Enter; Ctrl+C interrupts.
2. `tput cols` roughly matches pane width after resize.
3. `terminal_write` / paste / workspace `cd` hit the same shell.
4. Update / Preferences hide the overlay (dialog fully visible).
5. Cursor (or similar) agent TUI fills the pane without a half-width column.
