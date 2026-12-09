#!/usr/bin/env bash
# Ad-hoc Paiku.app bundle for the native rewrite (no Tauri UI).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${TMPDIR:-/tmp}/paiku-native-target}"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
DESKTOP_TARGET="${PERSONAL_OS_DESKTOP_TARGET:-${TMPDIR:-/tmp}/personal-os-desktop-target}"

cargo build --release --manifest-path "$ROOT/apps/paiku-native/Cargo.toml"

BIN="$CARGO_TARGET_DIR/release/paiku-native"
MCP_BIN=""
for candidate in \
  "$DESKTOP_TARGET/release/personal-os-mcp" \
  "$ROOT/apps/desktop/src-tauri/target/release/personal-os-mcp" \
  "$CARGO_TARGET_DIR/release/personal-os-mcp"
do
  if [[ -x "$candidate" ]]; then
    MCP_BIN="$candidate"
    break
  fi
done

if [[ -z "${MCP_BIN}" ]]; then
  echo "Building personal-os-mcp (not found in desktop target)…"
  CARGO_TARGET_DIR="$DESKTOP_TARGET" cargo build --release \
    --manifest-path "$ROOT/apps/desktop/src-tauri/Cargo.toml" \
    --bin personal-os-mcp
  MCP_BIN="$DESKTOP_TARGET/release/personal-os-mcp"
fi

OUT="${1:-$ROOT/dist/Paiku.app}"
rm -rf "$OUT"
mkdir -p "$OUT/Contents/MacOS" "$OUT/Contents/Resources"
cp "$BIN" "$OUT/Contents/MacOS/Paiku"
if [[ -n "${MCP_BIN:-}" && -x "$MCP_BIN" ]]; then
  cp "$MCP_BIN" "$OUT/Contents/MacOS/personal-os-mcp"
fi

# Brand icon: reuse Tauri desktop .icns (apps/desktop/src-tauri/icons/icon.icns).
# Fail loudly if missing — never ship a silent generic executable glyph.
ICON_SRC="$ROOT/apps/desktop/src-tauri/icons/icon.icns"
ICON_NAME="icon"
if [[ ! -f "$ICON_SRC" ]]; then
  echo "error: missing app icon source: $ICON_SRC" >&2
  echo "error: expected Paiku brand .icns (from app-icon-source.png). Bundle aborted." >&2
  exit 1
fi
cp "$ICON_SRC" "$OUT/Contents/Resources/${ICON_NAME}.icns"

# Chrome fonts (IBM Plex Sans) + icon license notes.
if [[ -d "$ROOT/apps/paiku-native/resources/fonts" ]]; then
  mkdir -p "$OUT/Contents/Resources/fonts"
  cp -R "$ROOT/apps/paiku-native/resources/fonts/." "$OUT/Contents/Resources/fonts/"
fi
if [[ -d "$ROOT/apps/paiku-native/resources/icons" ]]; then
  mkdir -p "$OUT/Contents/Resources/icons"
  cp -R "$ROOT/apps/paiku-native/resources/icons/." "$OUT/Contents/Resources/icons/"
fi

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/apps/paiku-native/Cargo.toml" | head -1)"
cat > "$OUT/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key>
  <string>Paiku</string>
  <key>CFBundleIdentifier</key>
  <string>com.recursivetrail.paiku</string>
  <key>CFBundleName</key>
  <string>Paiku</string>
  <key>CFBundleIconFile</key>
  <string>${ICON_NAME}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
PLIST

# Strip AppleDouble (._*) from exFAT/T7 copies and clear xattrs before sign —
# otherwise codesign may leave a linker-signed Mach-O and verify fails.
find "$OUT" -name '._*' -delete 2>/dev/null || true
xattr -cr "$OUT" 2>/dev/null || true

# Ad-hoc sign so Finder/launchd accept the app (unsigned overwrite → "Paiku can't be opened").
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$OUT"
fi

echo "Bundled $OUT"
echo "Install tip: cp -R \"$OUT\" /Applications/ && codesign --force --deep --sign - /Applications/Paiku.app"

if command -v hdiutil >/dev/null 2>&1; then
  ARCH="$(uname -m)"
  case "$ARCH" in
    arm64) ARCH_TAG="aarch64" ;;
    x86_64) ARCH_TAG="x86_64" ;;
    *) ARCH_TAG="$ARCH" ;;
  esac
  DMG_DIR="$(dirname "$OUT")"
  DMG="${DMG_DIR}/Paiku_native_${ARCH_TAG}.dmg"
  STAGE="${DMG_DIR}/.paiku-dmg-stage"
  rm -rf "$STAGE" "$DMG"
  mkdir -p "$STAGE"
  cp -R "$OUT" "$STAGE/Paiku.app"
  hdiutil create -volname "Paiku" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
  rm -rf "$STAGE"
  echo "DMG $DMG"
fi

echo "Run: open \"$OUT\""
