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
