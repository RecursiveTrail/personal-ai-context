# Paiku Linux & Windows one-command installers

Date: 2026-12-06  
Status: approved for planning (decisions locked for implementation)  
Scope: `scripts/`, GitHub Actions, README / release notes, optional `docs/development.md` checklist

## Goal

Linux and Windows users install Paiku with a single pasteable command, matching the macOS experience (`curl …/install-paiku.sh | bash` → app on disk and launched).

## Locked decisions

| Topic | Decision |
|--------|----------|
| Parity | One-command install + launch; optional `PAIKU_VERSION` / repo overrides like macOS |
| Linux package | **AppImage** only in v1 (`amd64`; `aarch64` later) |
| Windows package | **NSIS** setup `.exe` only in v1 (`x64`) |
| Linux command | `curl -fsSL …/scripts/install-paiku-linux.sh \| bash` |
| Windows command | `irm …/scripts/install-paiku.ps1 \| iex` (PowerShell; not `curl \| bash`) |
| Asset naming | `Paiku_<ver>_amd64.AppImage`, `Paiku_<ver>_x64-setup.exe` (plus existing `Paiku_<ver>_<arch>.dmg`) |
| Install locations | Linux: `~/.local/bin/Paiku.AppImage` + `~/.local/share/applications/paiku.desktop`; Windows: `%LOCALAPPDATA%\Programs\Paiku\` via NSIS |
| CI | GitHub Actions: build/publish Linux AppImage + Windows NSIS on tag (or `workflow_dispatch`); macOS DMG may stay manual or join CI later |
| Signing | **Not** in v1 — unsigned/ad-hoc OK; scripts document any OS warnings (Gatekeeper-style / SmartScreen) |
| In-app updater | Unchanged: non-macOS still “open release page”; no Linux/Windows in-app replace in this work |
| Out of scope v1 | deb, rpm, MSI, arm64 Linux AppImage, Windows arm64, code signing, Store distribution |

## Why AppImage + NSIS

- AppImage is a single file: curl download, `chmod +x`, copy — no root/`apt` required for the common case.
- NSIS is Tauri’s common Windows target and supports a quiet-ish install into LocalAppData without admin for per-user installs.
- deb/rpm/MSI add distro matrix and SmartScreen/signing pressure without improving the one-liner much.

## Installer behavior

### Linux (`install-paiku-linux.sh`)

1. Require Linux (`uname -s`).
2. Detect arch (`x86_64` → `amd64`; refuse others in v1 with a clear error).
3. Fetch GitHub Releases latest (or `PAIKU_VERSION` tag), same API pattern as macOS script.
4. Pick asset matching `Paiku_*_amd64.AppImage` (case-insensitive).
5. Download to a temp file; install to `${PAIKU_BIN_DIR:-$HOME/.local/bin}/Paiku.AppImage` (overrideable).
6. `chmod +x`.
7. Write a minimal `.desktop` file pointing at the AppImage (Name=Paiku, Exec=path, Icon if bundled later optional).
8. Launch the AppImage (background).
9. On missing asset: exit non-zero with message that this release has no Linux build yet.

### Windows (`install-paiku.ps1`)

1. Require 64-bit Windows; refuse with a clear message otherwise.
2. Fetch Releases API (optional `$env:PAIKU_VERSION`).
3. Pick `Paiku_*_x64-setup.exe`.
4. Download to `%TEMP%`.
5. Run installer with per-user / silent flags compatible with Tauri NSIS defaults (document exact flags in plan after checking Tauri NSIS CLI).
6. Launch `Paiku.exe` from the install dir.
7. On missing asset: throw with “no Windows build in this release”.

### macOS

Unchanged: `scripts/install-paiku.sh`.

## CI / release pipeline

1. Workflow (e.g. `.github/workflows/paiku-desktop-release.yml`) triggered by version tags matching desktop semver (`0.2.1`, optional `v` prefix) and/or `workflow_dispatch` with a version input.
2. Jobs:
   - **linux:** `ubuntu-latest` → `npm ci` → `npm run tauri:build -w @personal-os/desktop` with AppImage bundle target → upload `Paiku_<ver>_amd64.AppImage`.
   - **windows:** `windows-latest` → same with NSIS → upload `Paiku_<ver>_x64-setup.exe`.
3. Prefer attaching assets to the GitHub Release for that tag (create release if missing, or upload to existing).
4. macOS DMG may remain operator-built on Apple Silicon until a `macos-latest` job is added; release notes still list the mac curl line.

Exact Tauri `bundle.targets` / conf changes for AppImage + NSIS are an implementation detail for the plan (enable those targets without breaking local mac DMG builds).

## Docs & release notes

Root README **Install** section gains three subsections (macOS / Linux / Windows) with the one-liners and a one-line note that Linux/Windows builds appear on releases that include those assets.

Release notes template (every desktop release):

```markdown
### Install

**macOS**
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.sh | bash

**Linux (x86_64)**
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku-linux.sh | bash

**Windows (x64, PowerShell)**
irm https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.ps1 | iex

Optional: `PAIKU_VERSION=x.y.z` (Unix) / `$env:PAIKU_VERSION='x.y.z'` (Windows).
```

`docs/development.md`: checklist — tag version, ensure CI green / assets attached, paste install block into release body.

`apps/desktop/README.md`: short pointer to root install section.

## Non-goals (v1)

- Auto-update replace on Linux/Windows  
- Signed binaries / SmartScreen mitigation beyond documenting “Windows protected your PC → More info → Run anyway”  
- Guaranteeing every historical release has Linux/Windows assets (only releases built after this lands)  
- Changing pack format, MCP, or default pack path semantics beyond existing `~/Paiku` / `%USERPROFILE%\Paiku` behavior  

## Testing

- Scripts: dry-run / unit-style checks where practical (asset picker against fixture JSON); manual run on Ubuntu VM and Windows VM once CI produces artifacts.
- CI: workflow produces correctly named assets on a test tag or `workflow_dispatch`.
- Docs: README one-liners match script paths on `main`.

## Follow-ups (explicitly later)

- `aarch64` AppImage + Windows ARM  
- deb/rpm and MSI  
- macOS build in CI  
- Code signing + in-app updater install on non-macOS  
