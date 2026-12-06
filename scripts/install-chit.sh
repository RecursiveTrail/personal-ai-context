#!/usr/bin/env bash
# Install the latest Chit macOS build from GitHub Releases into /Applications,
# then clear Gatekeeper quarantine (unsigned/ad-hoc builds otherwise show as "damaged").
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-chit.sh | bash
#
# Optional:
#   CHIT_VERSION=0.1.9   # install a specific release tag (with or without leading v)
#   CHIT_REPO=owner/repo # override repository (default RecursiveTrail/personal-ai-context)
#   CHIT_APP_DIR=...     # install destination (default /Applications)

set -euo pipefail

REPO="${CHIT_REPO:-RecursiveTrail/personal-ai-context}"
APP_DIR="${CHIT_APP_DIR:-/Applications}"
APP_NAME="Chit.app"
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

api_url="https://api.github.com/repos/${REPO}/releases/latest"
if [[ -n "${CHIT_VERSION:-}" ]]; then
  tag="${CHIT_VERSION#v}"
  api_url="https://api.github.com/repos/${REPO}/releases/tags/${tag}"
  # Also try with v-prefix if plain tag 404s later — resolved in Python below.
fi

tmpdir="$(mktemp -d "${TMPDIR:-/tmp}/chit-install.XXXXXX")"
cleanup() {
  if [[ -n "${mountpoint:-}" && -d "$mountpoint" ]]; then
    hdiutil detach "$mountpoint" >/dev/null 2>&1 || true
  fi
  rm -rf "$tmpdir"
}
trap cleanup EXIT

echo "Fetching release metadata for ${REPO}…"
meta_json="${tmpdir}/release.json"
http_code="$(curl -fsSL -o "$meta_json" -w '%{http_code}' \
  -H 'Accept: application/vnd.github+json' \
  -H 'User-Agent: chit-install-script' \
  "$api_url" || true)"

if [[ "$http_code" != "200" && -n "${CHIT_VERSION:-}" ]]; then
  alt="https://api.github.com/repos/${REPO}/releases/tags/v${CHIT_VERSION#v}"
  http_code="$(curl -fsSL -o "$meta_json" -w '%{http_code}' \
    -H 'Accept: application/vnd.github+json' \
    -H 'User-Agent: chit-install-script' \
    "$alt" || true)"
fi

if [[ "$http_code" != "200" ]]; then
  echo "error: could not fetch release metadata (HTTP ${http_code:-000})" >&2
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
    if want in lower:
        candidates.append((0, name, url, tag))
    elif "universal" in lower:
        candidates.append((1, name, url, tag))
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
echo "Installing Chit ${tag} (${asset_name}) → ${DEST}"

dmg_path="${tmpdir}/${asset_name}"
curl -fsSL -o "$dmg_path" \
  -H 'User-Agent: chit-install-script' \
  "$asset_url"

# Attach read-only; parse mount point from hdiutil output.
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

app_src="$(find "$mountpoint" -maxdepth 2 -name 'Chit.app' -type d | head -n 1 || true)"
if [[ -z "$app_src" ]]; then
  echo "error: Chit.app not found inside the DMG" >&2
  exit 1
fi

mkdir -p "$APP_DIR"
# Replace any previous install atomically-ish via ditto into place.
rm -rf "$DEST"
ditto "$app_src" "$DEST"
xattr -cr "$DEST"

hdiutil detach "$mountpoint" >/dev/null
mountpoint=""

echo "Installed ${DEST}"
echo "Launching…"
open -a Chit || open "$DEST"
echo "Done. If macOS still blocks the app, run: xattr -cr ${DEST}"
