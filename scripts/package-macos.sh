#!/usr/bin/env bash
# Builds a universal (arm64 + x86_64) Reader.app from a lipo-merged binary,
# ad-hoc signs it, then archives both a zip and a drag-to-Applications DMG.
# Usage: bash scripts/package-macos.sh /path/to/dsh-reader-universal
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${VERSION:-2.1.0}"
OUT="${OUT_DIR:-$ROOT/dist}"
BIN="${1:-}"
if [[ -z "$BIN" || ! -f "$BIN" ]]; then echo "Usage: package-macos.sh <universal-binary>" >&2; exit 1; fi
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
BIN="$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"
echo "Architectures in input binary:"
lipo -archs "$BIN"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
APP="$STAGE/Reader.app"
install -d "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 0755 "$BIN" "$APP/Contents/MacOS/Reader"
install -m 0644 "$ROOT/assets/icon.icns" "$APP/Contents/Resources/Reader.icns"
install -m 0644 "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE.txt"
install -m 0644 "$ROOT/THIRD_PARTY_NOTICES.md" "$APP/Contents/Resources/THIRD_PARTY_NOTICES.md"
install -m 0644 "$ROOT/desktop/assets/fonts/NotoSansCJK-LICENSE.txt" "$APP/Contents/Resources/NotoSansCJK-LICENSE.txt"
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>zh_CN</string>
  <key>CFBundleDisplayName</key><string>Reader</string>
  <key>CFBundleExecutable</key><string>Reader</string>
  <key>CFBundleIconFile</key><string>Reader.icns</string>
  <key>CFBundleIdentifier</key><string>io.github.simon-sua.dsh-reader</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Reader</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.books</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>NSHumanReadableCopyright</key><string>Copyright 2026 simon-sua. MIT License.</string>
</dict>
</plist>
EOF
plutil -lint "$APP/Contents/Info.plist"
# Ad-hoc signature: lets Apple Silicon run the bundle locally. Notarization needs the user's Apple Developer ID.
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

ZIP="$OUT/Reader-${VERSION}-macos-universal.zip"
DMG="$OUT/Reader-${VERSION}-macos-universal.dmg"
rm -f "$ZIP" "$DMG"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP"
DMGROOT="$STAGE/dmg"
install -d "$DMGROOT"
cp -R "$APP" "$DMGROOT/Reader.app"
ln -s /Applications "$DMGROOT/Applications"
hdiutil create -quiet -volname "Reader" -srcfolder "$DMGROOT" -ov -format UDZO "$DMG"
echo "Packaged $ZIP"
echo "Packaged $DMG"
