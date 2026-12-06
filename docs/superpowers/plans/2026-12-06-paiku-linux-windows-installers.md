# Paiku Linux & Windows One-Command Installers Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship curl/irm one-command installers for Linux (AppImage) and Windows (NSIS), CI that publishes those assets on tag, and README/release-note copy matching macOS.

**Architecture:** Reuse the macOS installer’s GitHub Releases API + asset-pick pattern. Add `install-paiku-linux.sh` and `install-paiku.ps1`, a tiny shared Python asset picker used by both Unix scripts (and called from tests), set Tauri NSIS `installMode: currentUser`, and a GitHub Actions workflow that builds AppImage + NSIS and uploads them to the release for that tag. macOS DMG stays operator-built for now.

**Tech Stack:** Bash, PowerShell 5+/7, Python 3 (asset pick), Tauri 2 bundler (AppImage + NSIS), GitHub Actions (`ubuntu-latest`, `windows-latest`), `gh` / `softprops/action-gh-release`.

## Global Constraints

- Asset names: `Paiku_<ver>_amd64.AppImage`, `Paiku_<ver>_x64-setup.exe` (plus existing `Paiku_<ver>_<arch>.dmg`).
- Linux install: `${PAIKU_BIN_DIR:-$HOME/.local/bin}/Paiku.AppImage` + `~/.local/share/applications/paiku.desktop`.
- Windows install: Tauri NSIS default current-user path `%LOCALAPPDATA%\Paiku\` (not Program Files); silent `/S`; launch via `/R` or post-install `Start-Process`.
- Repo default: `RecursiveTrail/personal-ai-context`; overrides `PAIKU_REPO` / `$env:PAIKU_REPO`.
- Version pin: `PAIKU_VERSION` / `$env:PAIKU_VERSION` (with or without leading `v`).
- No code signing in v1; no deb/rpm/MSI; no arm64 Linux/Windows in v1; no in-app updater replace on non-macOS.
- Scripts must fail clearly when the release has no matching asset.

## File map

| Path | Role |
|------|------|
| `scripts/paiku_release_asset.py` | Shared: pick download URL from Releases JSON by suffix/arch token |
| `scripts/install-paiku-linux.sh` | Linux one-liner installer |
| `scripts/install-paiku.ps1` | Windows one-liner installer |
| `scripts/fixtures/github-release-paiku.json` | Fixture release JSON for picker tests |
| `scripts/test_paiku_release_asset.py` | Unit tests for the picker |
| `apps/desktop/src-tauri/tauri.conf.json` | Explicit `bundle.windows.nsis.installMode: currentUser` |
| `.github/workflows/paiku-desktop-release.yml` | Build + upload Linux/Windows assets on tag / dispatch |
| `README.md`, `apps/desktop/README.md`, `docs/development.md`, `CHANGELOG.md` | Install one-liners + checklist |

---

### Task 1: Shared release asset picker + tests

**Files:**
- Create: `scripts/paiku_release_asset.py`
- Create: `scripts/fixtures/github-release-paiku.json`
- Create: `scripts/test_paiku_release_asset.py`
- Test: `scripts/test_paiku_release_asset.py`

**Interfaces:**
- Consumes: GitHub release JSON object (`assets[].name`, `assets[].browser_download_url`, `tag_name`)
- Produces: `pick_asset(release: dict, *, want_substr: str, suffix: str) -> tuple[str, str, str]` returning `(tag, name, url)`; raises `SystemExit` / prints to stderr on miss. CLI: `python3 scripts/paiku_release_asset.py <release.json> --want amd64 --suffix .AppImage` prints `tag\tname\turl`.

- [ ] **Step 1: Write the fixture and failing test**

Create `scripts/fixtures/github-release-paiku.json`:

```json
{
  "tag_name": "0.2.2",
  "assets": [
    {
      "name": "Paiku_0.2.2_aarch64.dmg",
      "browser_download_url": "https://example.com/Paiku_0.2.2_aarch64.dmg"
    },
    {
      "name": "Paiku_0.2.2_amd64.AppImage",
      "browser_download_url": "https://example.com/Paiku_0.2.2_amd64.AppImage"
    },
    {
      "name": "Paiku_0.2.2_x64-setup.exe",
      "browser_download_url": "https://example.com/Paiku_0.2.2_x64-setup.exe"
    }
  ]
}
```

Create `scripts/test_paiku_release_asset.py`:

```python
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
FIX = ROOT / "fixtures" / "github-release-paiku.json"
PICKER = ROOT / "paiku_release_asset.py"


def run_pick(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(PICKER), str(FIX), *args],
        capture_output=True,
        text=True,
    )


def test_picks_appimage():
    r = run_pick("--want", "amd64", "--suffix", ".AppImage")
    assert r.returncode == 0, r.stderr
    tag, name, url = r.stdout.strip().split("\t")
    assert tag == "0.2.2"
    assert name == "Paiku_0.2.2_amd64.AppImage"
    assert url.endswith(".AppImage")


def test_picks_nsis():
    r = run_pick("--want", "x64-setup", "--suffix", ".exe")
    assert r.returncode == 0, r.stderr
    _, name, _ = r.stdout.strip().split("\t")
    assert name == "Paiku_0.2.2_x64-setup.exe"


def test_missing_asset_fails():
    r = run_pick("--want", "arm64", "--suffix", ".AppImage")
    assert r.returncode != 0


if __name__ == "__main__":
    test_picks_appimage()
    test_picks_nsis()
    test_missing_asset_fails()
    print("ok")
```

- [ ] **Step 2: Run test to verify it fails**

Run: `python3 scripts/test_paiku_release_asset.py`  
Expected: FAIL (picker module missing) with `No such file` or import/exec error.

- [ ] **Step 3: Implement the picker**

Create `scripts/paiku_release_asset.py`:

```python
#!/usr/bin/env python3
"""Pick a Paiku GitHub Release asset by substring + suffix."""

from __future__ import annotations

import argparse
import json
import sys
from typing import Any


def pick_asset(
    release: dict[str, Any], *, want_substr: str, suffix: str
) -> tuple[str, str, str]:
    tag = str(release.get("tag_name") or "")
    want = want_substr.lower()
    suf = suffix.lower()
    for a in release.get("assets") or []:
        name = str(a.get("name") or "")
        url = str(a.get("browser_download_url") or "")
        lower = name.lower()
        if not url or not lower.endswith(suf):
            continue
        if want in lower:
            return tag, name, url
    raise LookupError(
        f"no asset matching want={want_substr!r} suffix={suffix!r} in tag={tag!r}"
    )


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser()
    p.add_argument("release_json")
    p.add_argument("--want", required=True)
    p.add_argument("--suffix", required=True)
    args = p.parse_args(argv)
    with open(args.release_json, encoding="utf-8") as f:
        data = json.load(f)
    try:
        tag, name, url = pick_asset(data, want_substr=args.want, suffix=args.suffix)
    except LookupError as e:
        print(str(e), file=sys.stderr)
        return 2
    print(f"{tag}\t{name}\t{url}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
```

- [ ] **Step 4: Run test to verify it passes**

Run: `python3 scripts/test_paiku_release_asset.py`  
Expected: `ok` and exit 0.

- [ ] **Step 5: Commit**

```bash
git add scripts/paiku_release_asset.py scripts/fixtures/github-release-paiku.json scripts/test_paiku_release_asset.py
git commit -m "Add shared Paiku GitHub release asset picker for installers."
```

---

### Task 2: Linux installer script

**Files:**
- Create: `scripts/install-paiku-linux.sh`
- Modify: (none required beyond chmod +x via git)
- Test: manual dry logic — `bash -n scripts/install-paiku-linux.sh`; picker already covered

**Interfaces:**
- Consumes: `paiku_release_asset.py` CLI; env `PAIKU_VERSION`, `PAIKU_REPO`, `PAIKU_BIN_DIR`
- Produces: installed AppImage + desktop entry; launches app

- [ ] **Step 1: Write `scripts/install-paiku-linux.sh`**

```bash
#!/usr/bin/env bash
# Install the latest Paiku Linux AppImage from GitHub Releases.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku-linux.sh | bash
#
# Optional:
#   PAIKU_VERSION=0.2.2
#   PAIKU_REPO=owner/repo
#   PAIKU_BIN_DIR=$HOME/.local/bin

set -euo pipefail

REPO="${PAIKU_REPO:-RecursiveTrail/personal-ai-context}"
BIN_DIR="${PAIKU_BIN_DIR:-${HOME}/.local/bin}"
DEST="${BIN_DIR}/Paiku.AppImage"
DESKTOP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
DESKTOP_FILE="${DESKTOP_DIR}/paiku.desktop"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" 2>/dev/null && pwd || true)"

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "error: this installer only supports Linux" >&2
  exit 1
fi

arch="$(uname -m)"
case "$arch" in
  x86_64) want="amd64" ;;
  *)
    echo "error: unsupported architecture: $arch (v1 supports x86_64 / amd64 only)" >&2
    exit 1
    ;;
esac

need() {
  command -v "$1" >/dev/null 2>&1 || {
    echo "error: required command not found: $1" >&2
    exit 1
  }
}
need curl
need python3
need mktemp
need chmod

api_url="https://api.github.com/repos/${REPO}/releases/latest"
if [[ -n "${PAIKU_VERSION:-}" ]]; then
  tag="${PAIKU_VERSION#v}"
  api_url="https://api.github.com/repos/${REPO}/releases/tags/${tag}"
fi

tmpdir="$(mktemp -d "${TMPDIR:-/tmp}/paiku-install.XXXXXX")"
cleanup() { rm -rf "$tmpdir"; }
trap cleanup EXIT

echo "Fetching release metadata for ${REPO}…"
meta_json="${tmpdir}/release.json"
http_code="$(curl -fsSL -o "$meta_json" -w '%{http_code}' \
  -H 'Accept: application/vnd.github+json' \
  -H 'User-Agent: paiku-install-script' \
  "$api_url" || true)"

if [[ "$http_code" != "200" && -n "${PAIKU_VERSION:-}" ]]; then
  alt="https://api.github.com/repos/${REPO}/releases/tags/v${PAIKU_VERSION#v}"
  http_code="$(curl -fsSL -o "$meta_json" -w '%{http_code}' \
    -H 'Accept: application/vnd.github+json' \
    -H 'User-Agent: paiku-install-script' \
    "$alt" || true)"
fi

if [[ "$http_code" != "200" ]]; then
  echo "error: could not fetch release metadata (HTTP ${http_code:-000})" >&2
  exit 1
fi

# Prefer local picker when running from a repo checkout; else fetch from main.
picker=""
if [[ -n "${SCRIPT_DIR}" && -f "${SCRIPT_DIR}/paiku_release_asset.py" ]]; then
  picker="${SCRIPT_DIR}/paiku_release_asset.py"
else
  picker="${tmpdir}/paiku_release_asset.py"
  curl -fsSL -o "$picker" \
    -H 'User-Agent: paiku-install-script' \
    "https://raw.githubusercontent.com/${REPO}/main/scripts/paiku_release_asset.py"
fi

asset_line="$(python3 "$picker" "$meta_json" --want "$want" --suffix .AppImage)" || {
  echo "error: no Linux AppImage (amd64) in that release yet" >&2
  exit 1
}
IFS=$'\t' read -r tag asset_name asset_url <<<"$asset_line"
echo "Installing Paiku ${tag} (${asset_name}) → ${DEST}"

mkdir -p "$BIN_DIR" "$DESKTOP_DIR"
curl -fsSL -o "${tmpdir}/${asset_name}" \
  -H 'User-Agent: paiku-install-script' \
  "$asset_url"
mv -f "${tmpdir}/${asset_name}" "$DEST"
chmod +x "$DEST"

cat >"$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Name=Paiku
Comment=Local AI workbench and personal context layer
Exec=${DEST}
Terminal=false
Categories=Utility;Development;
EOF

echo "Installed ${DEST}"
echo "Desktop entry: ${DESKTOP_FILE}"
echo "Launching…"
nohup "$DEST" >/dev/null 2>&1 &
echo "Done."
```

- [ ] **Step 2: Syntax-check**

Run: `bash -n scripts/install-paiku-linux.sh`  
Expected: exit 0, no output.

- [ ] **Step 3: Commit**

```bash
git add scripts/install-paiku-linux.sh
git update-index --chmod=+x scripts/install-paiku-linux.sh
git commit -m "Add Linux AppImage one-command installer for Paiku."
```

---

### Task 3: Windows PowerShell installer

**Files:**
- Create: `scripts/install-paiku.ps1`
- Test: syntax via `pwsh -NoProfile -Command "& { $null = [System.Management.Automation.Language.Parser]::ParseFile('scripts/install-paiku.ps1', [ref]$null, [ref]$errs); if ($errs) { $errs; exit 1 } }"` when `pwsh` is available; otherwise review-only on macOS hosts

**Interfaces:**
- Consumes: GitHub Releases API; env `PAIKU_VERSION`, `PAIKU_REPO`
- Produces: runs NSIS `Paiku_*_x64-setup.exe /S /R`; launches `%LOCALAPPDATA%\Paiku\Paiku.exe` if still needed

- [ ] **Step 1: Write `scripts/install-paiku.ps1`**

```powershell
# Install the latest Paiku Windows build from GitHub Releases (NSIS).
#
# Usage (PowerShell):
#   irm https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.ps1 | iex
#
# Optional:
#   $env:PAIKU_VERSION = '0.2.2'
#   $env:PAIKU_REPO = 'owner/repo'

$ErrorActionPreference = 'Stop'

$Repo = if ($env:PAIKU_REPO) { $env:PAIKU_REPO } else { 'RecursiveTrail/personal-ai-context' }
$Ua = 'paiku-install-script'

if (-not [Environment]::Is64BitOperatingSystem) {
  throw 'error: this installer only supports 64-bit Windows'
}

$apiUrl = "https://api.github.com/repos/$Repo/releases/latest"
if ($env:PAIKU_VERSION) {
  $tag = $env:PAIKU_VERSION.TrimStart('v', 'V')
  $apiUrl = "https://api.github.com/repos/$Repo/releases/tags/$tag"
}

$headers = @{
  Accept = 'application/vnd.github+json'
  'User-Agent' = $Ua
}

Write-Host "Fetching release metadata for $Repo…"
try {
  $release = Invoke-RestMethod -Uri $apiUrl -Headers $headers
} catch {
  if ($env:PAIKU_VERSION) {
    $alt = "https://api.github.com/repos/$Repo/releases/tags/v$($env:PAIKU_VERSION.TrimStart('v','V'))"
    $release = Invoke-RestMethod -Uri $alt -Headers $headers
  } else {
    throw
  }
}

$asset = $release.assets |
  Where-Object { $_.name -match '(?i)x64-setup\.exe$' } |
  Select-Object -First 1

if (-not $asset) {
  throw 'error: no Windows x64 NSIS setup.exe in that release yet'
}

$tagName = $release.tag_name
$destDir = Join-Path $env:LOCALAPPDATA 'Paiku'
$setupPath = Join-Path $env:TEMP $asset.name

Write-Host "Installing Paiku $tagName ($($asset.name)) → $destDir"
Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $setupPath -Headers @{ 'User-Agent' = $Ua }

# Tauri NSIS: /S silent, /R relaunch after install (currentUser → %LOCALAPPDATA%\Paiku)
$proc = Start-Process -FilePath $setupPath -ArgumentList '/S','/R' -Wait -PassThru
if ($proc.ExitCode -ne 0 -and $null -ne $proc.ExitCode) {
  throw "error: NSIS installer exited with code $($proc.ExitCode)"
}

$exe = Join-Path $destDir 'Paiku.exe'
if (Test-Path $exe) {
  Start-Process $exe
} else {
  Write-Host "Installed. If Paiku did not open, launch from Start Menu or $destDir"
}

Write-Host "Done. If SmartScreen blocks the app: More info → Run anyway."
```

- [ ] **Step 2: Parse-check when PowerShell exists**

Run (skip with a note if `pwsh`/`powershell` missing on the agent host):

```bash
command -v pwsh >/dev/null && pwsh -NoProfile -Command '& { $e=$null; [void][System.Management.Automation.Language.Parser]::ParseFile(\"scripts/install-paiku.ps1\", [ref]$null, [ref]$e); if ($e) { $e | ForEach-Object { $_.ToString() }; exit 1 } }' || echo "skip: no pwsh on this host"
```

Expected: exit 0 or `skip: no pwsh…`.

- [ ] **Step 3: Commit**

```bash
git add scripts/install-paiku.ps1
git commit -m "Add Windows NSIS one-command installer for Paiku."
```

---

### Task 4: Tauri NSIS current-user config

**Files:**
- Modify: `apps/desktop/src-tauri/tauri.conf.json`

**Interfaces:**
- Produces: `bundle.windows.nsis.installMode = "currentUser"` so silent installs land under `%LOCALAPPDATA%\Paiku` without admin.

- [ ] **Step 1: Patch `tauri.conf.json`**

Replace the `bundle` object so it keeps existing keys and adds Windows NSIS config:

```json
  "bundle": {
    "active": true,
    "targets": "all",
    "icon": [
      "icons/32x32.png",
      "icons/128x128.png",
      "icons/128x128@2x.png",
      "icons/icon.icns",
      "icons/icon.ico",
      "icons/icon.png"
    ],
    "windows": {
      "nsis": {
        "installMode": "currentUser"
      }
    }
  }
```

(`targets: "all"` already includes AppImage on Linux and NSIS on Windows; no need to narrow.)

- [ ] **Step 2: Validate JSON**

Run: `python3 -c "import json; json.load(open('apps/desktop/src-tauri/tauri.conf.json')); print('ok')"`  
Expected: `ok`

- [ ] **Step 3: Commit**

```bash
git add apps/desktop/src-tauri/tauri.conf.json
git commit -m "Set Paiku NSIS installMode to currentUser for silent Windows installs."
```

---

### Task 5: GitHub Actions release workflow

**Files:**
- Create: `.github/workflows/paiku-desktop-release.yml`

**Interfaces:**
- Trigger: `push` tags matching `[0-9]+.[0-9]+.[0-9]+` or `v[0-9]+.[0-9]+.[0-9]+`; `workflow_dispatch` with optional `tag` input
- Produces: uploads `Paiku_<ver>_amd64.AppImage` and `Paiku_<ver>_x64-setup.exe` to the GitHub Release for that tag (creates release if needed)

- [ ] **Step 1: Write the workflow**

```yaml
name: Paiku desktop release (Linux + Windows)

on:
  push:
    tags:
      - "[0-9]+.[0-9]+.[0-9]+"
      - "v[0-9]+.[0-9]+.[0-9]+"
  workflow_dispatch:
    inputs:
      tag:
        description: "Release tag to build/upload (e.g. 0.2.2 or v0.2.2). Empty = current SHA only (no upload)."
        required: false
        default: ""

permissions:
  contents: write

concurrency:
  group: paiku-desktop-release-${{ github.ref }}
  cancel-in-progress: false

jobs:
  version:
    runs-on: ubuntu-latest
    outputs:
      version: ${{ steps.ver.outputs.version }}
      tag: ${{ steps.ver.outputs.tag }}
      upload: ${{ steps.ver.outputs.upload }}
    steps:
      - id: ver
        shell: bash
        run: |
          raw="${{ github.event.inputs.tag || github.ref_name }}"
          if [[ "${{ github.event_name }}" == "workflow_dispatch" && -z "${{ github.event.inputs.tag }}" ]]; then
            echo "upload=false" >> "$GITHUB_OUTPUT"
            echo "version=0.0.0-dev" >> "$GITHUB_OUTPUT"
            echo "tag=" >> "$GITHUB_OUTPUT"
            exit 0
          fi
          tag="${raw}"
          ver="${raw#v}"
          echo "upload=true" >> "$GITHUB_OUTPUT"
          echo "version=${ver}" >> "$GITHUB_OUTPUT"
          echo "tag=${tag}" >> "$GITHUB_OUTPUT"

  linux:
    needs: version
    runs-on: ubuntu-22.04
    steps:
      - uses: actions/checkout@v4

      - uses: actions/setup-node@v4
        with:
          node-version: 20
          cache: npm

      - name: Install Linux Tauri deps
        run: |
          sudo apt-get update
          sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
            libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev patchelf

      - uses: dtolnay/rust-toolchain@stable

      - name: Install npm deps
        run: npm ci

      - name: Sync desktop package version
        if: needs.version.outputs.upload == 'true'
        run: |
          VER="${{ needs.version.outputs.version }}"
          python3 - <<PY
          import json
          from pathlib import Path
          ver = "${VER}"
          pkg = Path("apps/desktop/package.json")
          data = json.loads(pkg.read_text())
          data["version"] = ver
          pkg.write_text(json.dumps(data, indent=2) + "\n")
          conf = Path("apps/desktop/src-tauri/tauri.conf.json")
          c = json.loads(conf.read_text())
          c["version"] = ver
          conf.write_text(json.dumps(c, indent=2) + "\n")
          cargo = Path("apps/desktop/src-tauri/Cargo.toml")
          text = cargo.read_text().splitlines()
          out = []
          in_pkg = False
          for line in text:
              if line.strip() == "[package]":
                  in_pkg = True
              elif line.startswith("["):
                  in_pkg = False
              if in_pkg and line.startswith("version ="):
                  out.append(f'version = "{ver}"')
              else:
                  out.append(line)
          cargo.write_text("\n".join(out) + "\n")
          PY

      - name: Build AppImage
        env:
          CARGO_TARGET_DIR: ${{ runner.temp }}/paiku-target
        run: npm run tauri:build -w @personal-os/desktop -- --bundles appimage

      - name: Rename AppImage asset
        if: needs.version.outputs.upload == 'true'
        run: |
          VER="${{ needs.version.outputs.version }}"
          src="$(find "${{ runner.temp }}/paiku-target/release/bundle/appimage" -name '*.AppImage' | head -n1)"
          test -n "$src"
          cp "$src" "Paiku_${VER}_amd64.AppImage"

      - name: Upload AppImage to release
        if: needs.version.outputs.upload == 'true'
        uses: softprops/action-gh-release@v2
        with:
          tag_name: ${{ needs.version.outputs.tag }}
          files: Paiku_${{ needs.version.outputs.version }}_amd64.AppImage
          fail_on_unmatched_files: true
          generate_release_notes: true

  windows:
    needs: version
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4

      - uses: actions/setup-node@v4
        with:
          node-version: 20
          cache: npm

      - uses: dtolnay/rust-toolchain@stable

      - name: Install npm deps
        run: npm ci

      - name: Sync desktop package version
        if: needs.version.outputs.upload == 'true'
        shell: bash
        run: |
          VER="${{ needs.version.outputs.version }}"
          python3 - <<PY
          import json
          from pathlib import Path
          ver = "${VER}"
          pkg = Path("apps/desktop/package.json")
          data = json.loads(pkg.read_text())
          data["version"] = ver
          pkg.write_text(json.dumps(data, indent=2) + "\n")
          conf = Path("apps/desktop/src-tauri/tauri.conf.json")
          c = json.loads(conf.read_text())
          c["version"] = ver
          conf.write_text(json.dumps(c, indent=2) + "\n")
          cargo = Path("apps/desktop/src-tauri/Cargo.toml")
          text = cargo.read_text().splitlines()
          out = []
          in_pkg = False
          for line in text:
              if line.strip() == "[package]":
                  in_pkg = True
              elif line.startswith("["):
                  in_pkg = False
              if in_pkg and line.startswith("version ="):
                  out.append(f'version = "{ver}"')
              else:
                  out.append(line)
          cargo.write_text("\n".join(out) + "\n")
          PY

      - name: Build NSIS
        env:
          CARGO_TARGET_DIR: ${{ runner.temp }}/paiku-target
        run: npm run tauri:build -w @personal-os/desktop -- --bundles nsis

      - name: Rename NSIS asset
        if: needs.version.outputs.upload == 'true'
        shell: bash
        run: |
          VER="${{ needs.version.outputs.version }}"
          src="$(find "${{ runner.temp }}/paiku-target/release/bundle/nsis" -name '*setup*.exe' | head -n1)"
          test -n "$src"
          cp "$src" "Paiku_${VER}_x64-setup.exe"

      - name: Upload NSIS to release
        if: needs.version.outputs.upload == 'true'
        uses: softprops/action-gh-release@v2
        with:
          tag_name: ${{ needs.version.outputs.tag }}
          files: Paiku_${{ needs.version.outputs.version }}_x64-setup.exe
          fail_on_unmatched_files: true
          generate_release_notes: true
```

- [ ] **Step 2: YAML sanity**

Run: `python3 -c "import pathlib; p=pathlib.Path('.github/workflows/paiku-desktop-release.yml'); assert p.exists() and 'amd64.AppImage' in p.read_text(); print('ok')"`  
Expected: `ok`

- [ ] **Step 3: Commit**

```bash
git add .github/workflows/paiku-desktop-release.yml
git commit -m "Add CI workflow to publish Paiku Linux AppImage and Windows NSIS."
```

---

### Task 6: Docs, README install block, changelog

**Files:**
- Modify: `README.md` (Install section)
- Modify: `apps/desktop/README.md` (Install section)
- Modify: `docs/development.md` (Release checklist)
- Modify: `CHANGELOG.md` under `[Unreleased]`

**Interfaces:**
- Produces: three one-liners (mac / linux / windows) matching the approved spec

- [ ] **Step 1: Update root `README.md` Install section**

Replace the macOS-only Install section with:

```markdown
## Install

Release builds are unsigned/ad-hoc. Prefer the CLI installers so OS warnings are handled consistently.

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

Optional version pin: `PAIKU_VERSION=x.y.z` (Unix) or `$env:PAIKU_VERSION='x.y.z'` (Windows).

Linux/Windows assets ship on releases built after the desktop release workflow lands; older tags may be macOS-only.

Releases: [github.com/RecursiveTrail/personal-ai-context/releases](https://github.com/RecursiveTrail/personal-ai-context/releases)
```

(Keep surrounding README sections intact; only replace the prior Install block.)

- [ ] **Step 2: Update `apps/desktop/README.md`**

In **Install (macOS)**, rename heading to **Install** and add Linux/Windows one-liners + pointer that details live in the root README. Keep the Chit→CLI note.

- [ ] **Step 3: Update `docs/development.md` release checklist**

Replace the last two bullet points under Release checklist with:

```markdown
- When shipping a Paiku desktop build for the in-app updater: tag semver matching `apps/desktop` (`0.2.1` or `v0.2.1`). Attach macOS DMGs (`Paiku_<ver>_aarch64.dmg`, etc.). Pushing the tag runs CI for `Paiku_<ver>_amd64.AppImage` and `Paiku_<ver>_x64-setup.exe` when the desktop release workflow is enabled.
- Paste this install block into the GitHub Release body:

```markdown
### Install

**macOS**
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.sh | bash

**Linux (x86_64)**
curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku-linux.sh | bash

**Windows (x64, PowerShell)**
irm https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.ps1 | iex
```
```

- [ ] **Step 4: Changelog**

Under `## [Unreleased]` add:

```markdown
### Added

- Linux AppImage installer (`scripts/install-paiku-linux.sh`) and Windows NSIS installer (`scripts/install-paiku.ps1`), plus CI to publish those assets on version tags.
```

- [ ] **Step 5: Commit**

```bash
git add README.md apps/desktop/README.md docs/development.md CHANGELOG.md
git commit -m "Document Paiku Linux and Windows one-command installers."
```

---

### Task 7: Smoke the picker end-to-end and note CI verification

**Files:**
- None (verification only)

- [ ] **Step 1: Re-run picker tests**

Run: `python3 scripts/test_paiku_release_asset.py`  
Expected: `ok`

- [ ] **Step 2: Confirm scripts are executable / present**

Run:

```bash
test -x scripts/install-paiku-linux.sh || test -f scripts/install-paiku-linux.sh
test -f scripts/install-paiku.ps1
test -f .github/workflows/paiku-desktop-release.yml
echo ok
```

Expected: `ok`

- [ ] **Step 3: Document manual CI check for the human**

After push to `main`, either:
1. `git tag 0.2.2 && git push origin 0.2.2` (only when ready to cut a real release), or  
2. Actions → **Paiku desktop release** → `workflow_dispatch` with tag `0.2.2` once that tag/release exists.

Confirm the release page lists `Paiku_*_amd64.AppImage` and `Paiku_*_x64-setup.exe`. Full VM install of those artifacts is a follow-up manual QA step outside this plan’s automated gate.

- [ ] **Step 4: Final commit only if Task 7 changed anything** — otherwise skip.

---

## Spec coverage self-review

| Spec item | Task |
|-----------|------|
| Linux curl one-liner + AppImage + desktop entry | Task 2 |
| Windows irm one-liner + NSIS silent current-user | Tasks 3–4 |
| Asset naming | Tasks 1, 5 |
| CI linux + windows upload on tag | Task 5 |
| README / release notes / development checklist | Task 6 |
| Clear error when asset missing | Tasks 1–3 |
| macOS unchanged; no signing / deb / in-app updater | Out of scope; not implemented |
| Optional PAIKU_VERSION / REPO | Tasks 2–3 |

## Placeholder scan

No TBD/TODO left in task steps; NSIS flags locked to `/S` `/R`; install path locked to Tauri `%LOCALAPPDATA%\Paiku`.
