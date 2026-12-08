#!/usr/bin/env bash
# Install the latest Paiku macOS build from GitHub Releases into /Applications,
# then clear Gatekeeper quarantine (unsigned/ad-hoc builds otherwise show as "damaged").
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.sh | bash
#
# Optional:
#   PAIKU_VERSION=0.2.2  # install a specific release tag (with or without leading v)
#   PAIKU_REPO=owner/repo
#   PAIKU_APP_DIR=...    # default /Applications

# Prefers native rewrite DMGs (`Paiku_native_*.dmg`) when present on the release;
# otherwise falls back to the legacy Tauri DMG asset names.
# Local builds: scripts/bundle-paiku-native.sh / npm run build:paiku-native
#
set -euo pipefail

REPO="${PAIKU_REPO:-RecursiveTrail/personal-ai-context}"
APP_DIR="${PAIKU_APP_DIR:-/Applications}"
APP_NAME="Paiku.app"
DEST="${APP_DIR}/${APP_NAME}"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "error: this installer only supports macOS" >&2
  exit 1
fi

arch="$(uname -m)"
case "$arch" in
  arm64) want_arch="aarch64" ;;
  x86_64) want_arch="x86_64" ;;
  *)
    echo "error: unsupported architecture: $arch" >&2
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
need hdiutil
need ditto
need python3
need mktemp

# Release tags are `vX.Y.Z`. Prefer that form first so PAIKU_VERSION=0.4.9
# does not 404 on /tags/0.4.9 before retrying.
api_url="https://api.github.com/repos/${REPO}/releases/latest"
version_tag=""
if [[ -n "${PAIKU_VERSION:-}" ]]; then
  version_tag="v${PAIKU_VERSION#v}"
  api_url="https://api.github.com/repos/${REPO}/releases/tags/${version_tag}"
fi

tmpdir="$(mktemp -d "${TMPDIR:-/tmp}/paiku-install.XXXXXX")"
cleanup() {
  if [[ -n "${mountpoint:-}" && -d "$mountpoint" ]]; then
    hdiutil detach "$mountpoint" >/dev/null 2>&1 || true
  fi
  rm -rf "$tmpdir"
}
trap cleanup EXIT

echo "Fetching release metadata for ${REPO}…"
meta_json="${tmpdir}/release.json"
fetch_meta() {
  # Quiet body errors; still capture HTTP status via -w.
  curl -sS -L -o "$meta_json" -w '%{http_code}' \
    -H 'Accept: application/vnd.github+json' \
    -H 'User-Agent: paiku-install-script' \
    "$1" 2>/dev/null || echo "000"
}

http_code="$(fetch_meta "$api_url")"

# Rare: some repos tag without the leading v — try bare version once.
if [[ "$http_code" != "200" && -n "$version_tag" ]]; then
  bare="${version_tag#v}"
  http_code="$(fetch_meta "https://api.github.com/repos/${REPO}/releases/tags/${bare}")"
fi

if [[ "$http_code" != "200" ]]; then
  echo "error: could not fetch release metadata (HTTP ${http_code:-000})" >&2
  echo "hint: check https://github.com/${REPO}/releases for tag ${version_tag:-latest}" >&2
  exit 1
fi

asset_line="$(
  WANT_ARCH="$want_arch" python3 - "$meta_json" <<'PY'
import json, os, sys
path = sys.argv[1]
want = os.environ["WANT_ARCH"]
with open(path, encoding="utf-8") as f:
    data = json.load(f)
tag = data.get("tag_name") or ""
assets = data.get("assets") or []
candidates = []
for a in assets:
    name = a.get("name") or ""
    url = a.get("browser_download_url") or ""
    if not name.lower().endswith(".dmg") or not url:
        continue
    lower = name.lower()
    # Prefer native rewrite DMGs, then arch-matched, then universal.
    if "native" in lower and want in lower:
        candidates.append((0, name, url, tag))
    elif "native" in lower and "universal" in lower:
        candidates.append((1, name, url, tag))
    elif want in lower:
        candidates.append((2, name, url, tag))
    elif "universal" in lower:
        candidates.append((3, name, url, tag))
candidates.sort(key=lambda t: t[0])
if not candidates:
    print("MISSING", file=sys.stderr)
    sys.exit(2)
_, name, url, tag = candidates[0]
print(f"{tag}\t{name}\t{url}")
PY
)" || {
  echo "error: no macOS .dmg found for arch ${want_arch} (or universal) in that release" >&2
  exit 1
}

IFS=$'\t' read -r tag asset_name asset_url <<<"$asset_line"
echo "Installing Paiku ${tag} (${asset_name}) → ${DEST}"

dmg_path="${tmpdir}/${asset_name}"
curl -fsSL -o "$dmg_path" \
  -H 'User-Agent: paiku-install-script' \
  "$asset_url"

attach_out="$(hdiutil attach -nobrowse -readonly "$dmg_path")"
mountpoint="$(
  printf '%s\n' "$attach_out" | python3 -c '
import sys
for line in sys.stdin:
    line=line.rstrip("\n")
    if "/Volumes/" in line:
        idx=line.find("/Volumes/")
        print(line[idx:])
        break
else:
    sys.exit(1)
'
)"

# -P: never follow the DMG's Applications → /Applications symlink.
app_src="$(find -P "$mountpoint" -maxdepth 2 -name 'Paiku.app' -type d -print -quit || true)"
if [[ -z "$app_src" ]]; then
  echo "error: Paiku.app not found inside the DMG" >&2
  exit 1
fi

mkdir -p "$APP_DIR"
rm -rf "$DEST"
ditto "$app_src" "$DEST"
xattr -cr "$DEST"
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$DEST" 2>/dev/null || true
fi

# Drop the pre-rename app so Dock / updater don't keep launching Chit.
if [[ -d "${APP_DIR}/Chit.app" ]]; then
  rm -rf "${APP_DIR}/Chit.app"
  echo "Removed legacy ${APP_DIR}/Chit.app"
fi

hdiutil detach "$mountpoint" >/dev/null
mountpoint=""

echo "Installed ${DEST}"
echo "Launching…"
open -a Paiku || open "$DEST"
echo "Done. If macOS still blocks the app, run: xattr -cr ${DEST}"
