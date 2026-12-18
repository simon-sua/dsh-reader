#!/usr/bin/env bash
# Packages the Linux x86_64 desktop reader as a portable tar.gz and a Debian .deb.
# Usage: bash scripts/package-linux.sh [path-to-release-binary]
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${VERSION:-2.0.0}"
OUT="${OUT_DIR:-$ROOT/dist}"
BIN="${1:-$ROOT/desktop/target/release/dsh-reader}"
if [[ ! -f "$BIN" ]]; then echo "Desktop binary not found: $BIN" >&2; exit 1; fi
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
BIN="$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
NAME="Reader-${VERSION}-linux-x86_64"
PORTABLE="$STAGE/$NAME"

install -d "$PORTABLE/share/applications" "$PORTABLE/share/icons/hicolor/512x512/apps" "$PORTABLE/share/doc/dsh-reader"
install -m 0755 "$BIN" "$PORTABLE/dsh-reader"
install -m 0644 "$ROOT/assets/icon-512.png" "$PORTABLE/share/icons/hicolor/512x512/apps/dsh-reader.png"
install -m 0644 "$ROOT/desktop/linux/dsh-reader.desktop" "$PORTABLE/share/applications/dsh-reader.desktop"
for doc in README.md CHANGELOG.md LICENSE THIRD_PARTY_NOTICES.md; do install -m 0644 "$ROOT/$doc" "$PORTABLE/$doc"; done

echo "Binary dynamic dependencies:"
ldd "$BIN" || true

tar -C "$STAGE" -czf "$OUT/$NAME.tar.gz" "$NAME"
echo "Packaged $OUT/$NAME.tar.gz"

# Debian package (amd64). /opt layout keeps the bundled executable and notices together.
PKG="$STAGE/deb"
install -d "$PKG/DEBIAN" "$PKG/opt/reader" "$PKG/usr/bin" "$PKG/usr/share/applications" \
  "$PKG/usr/share/icons/hicolor/512x512/apps" "$PKG/usr/share/doc/dsh-reader"
install -m 0755 "$BIN" "$PKG/opt/reader/dsh-reader"
ln -s /opt/reader/dsh-reader "$PKG/usr/bin/dsh-reader"
install -m 0644 "$ROOT/assets/icon-512.png" "$PKG/usr/share/icons/hicolor/512x512/apps/dsh-reader.png"
install -m 0644 "$ROOT/desktop/linux/dsh-reader.desktop" "$PKG/usr/share/applications/dsh-reader.desktop"
for doc in README.md CHANGELOG.md LICENSE THIRD_PARTY_NOTICES.md; do install -m 0644 "$ROOT/$doc" "$PKG/usr/share/doc/dsh-reader/$doc"; done
install -m 0644 "$ROOT/desktop/assets/fonts/NotoSansCJK-LICENSE.txt" "$PKG/usr/share/doc/dsh-reader/NotoSansCJK-LICENSE.txt"
INSTALLED_SIZE="$(du -sk "$PKG/opt" "$PKG/usr" | awk '{sum+=$1} END {print sum}')"
cat > "$PKG/DEBIAN/control" <<EOF
Package: dsh-reader
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: amd64
Installed-Size: ${INSTALLED_SIZE}
Depends: libc6 (>= 2.38), libgcc-s1, libgl1, libegl1, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libfontconfig1
Recommends: xdg-desktop-portal
Maintainer: simon-sua <simon-sua@users.noreply.github.com>
Homepage: https://github.com/simon-sua/dsh-reader
Description: Offline EPUB, PDF and document reader for the desktop
 Reader opens EPUB, TXT, Markdown, Word (.docx/.doc) and PDF files in a
 focused reading window with themes, local fonts, bookmarks, table of
 contents filtering, focus mode and resumable per-book progress.
EOF
dpkg-deb --root-owner-group --build "$PKG" "$OUT/Reader-${VERSION}-linux-amd64.deb"
echo "Packaged $OUT/Reader-${VERSION}-linux-amd64.deb"
