#!/usr/bin/env bash
# Builds a Debian package for YeMax Desktop.
# Output: $DIST_DIR/YeMax-<version>-linux-<arch>.deb (default arch: amd64)
# Requires: bash, dpkg-deb, install, du, find, md5sum (coreutils/dpkg).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=../lib/common.sh
. "$SCRIPT_DIR/../lib/common.sh"

yemax_init_paths "$SCRIPT_DIR"

yemax_require_file "$BIN" "Build the Rust binary first: (cd \"$DESKTOP_DIR\" && cargo build --release)"
yemax_require_file "$ASSETS_DIR/yemax.desktop"
yemax_require_file "$ASSETS_DIR/icon128.png"

if ! command -v dpkg-deb >/dev/null 2>&1; then
    yemax_die "dpkg-deb not found. Install dpkg-dev (Debian/Ubuntu) and run on Linux."
fi

DEB_ARCH="${DEB_ARCH:-$(dpkg --print-architecture)}"
OUT="$DIST_DIR/YeMax-${VERSION}-linux-${DEB_ARCH}.deb"
PKG_NAME="yemax-desktop"
MAINTAINER="${DEB_MAINTAINER:-YeMax Team <yemax@localhost>}"

WORK="$(mktemp -d)"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT

ROOT="$WORK/root"
install -d -m 0755 \
    "$ROOT/DEBIAN" \
    "$ROOT/usr/bin" \
    "$ROOT/usr/share/applications" \
    "$ROOT/usr/share/icons/hicolor/16x16/apps" \
    "$ROOT/usr/share/icons/hicolor/48x48/apps" \
    "$ROOT/usr/share/icons/hicolor/128x128/apps"

install -m 0755 "$BIN" "$ROOT/usr/bin/yemax"
install -m 0644 "$ASSETS_DIR/yemax.desktop" "$ROOT/usr/share/applications/yemax.desktop"
install -m 0644 "$ASSETS_DIR/icon16.png" "$ROOT/usr/share/icons/hicolor/16x16/apps/yemax.png"
install -m 0644 "$ASSETS_DIR/icon48.png" "$ROOT/usr/share/icons/hicolor/48x48/apps/yemax.png"
install -m 0644 "$ASSETS_DIR/icon128.png" "$ROOT/usr/share/icons/hicolor/128x128/apps/yemax.png"

INSTALLED_SIZE="$(du -sk "$ROOT/usr" | cut -f1)"

cat > "$ROOT/DEBIAN/control" <<EOF
Package: $PKG_NAME
Version: $VERSION
Section: net
Priority: optional
Architecture: $DEB_ARCH
Installed-Size: $INSTALLED_SIZE
Depends: libwebkit2gtk-4.1-0, libgtk-3-0, libc6
Maintainer: $MAINTAINER
Description: YeMax Desktop - MAX in a dedicated window
 YeMax Desktop opens https://web.max.ru in a dedicated desktop window
 using the system WebView (WebKitGTK 4.1 on Linux).
EOF
chmod 0644 "$ROOT/DEBIAN/control"

cat > "$ROOT/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true
fi
exit 0
EOF
chmod 0755 "$ROOT/DEBIAN/postinst"

cat > "$ROOT/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true
fi
exit 0
EOF
chmod 0755 "$ROOT/DEBIAN/postrm"

# md5sums lists files relative to the package root.
(
    cd "$ROOT"
    find usr -type f -print0 | sort -z | xargs -0 md5sum > "$ROOT/DEBIAN/md5sums"
)
chmod 0644 "$ROOT/DEBIAN/md5sums"

mkdir -p "$DIST_DIR"
if dpkg-deb --help 2>&1 | grep -q -- '--root-owner-group'; then
    dpkg-deb --root-owner-group --build "$ROOT" "$OUT"
else
    dpkg-deb --build "$ROOT" "$OUT"
fi

yemax_require_file "$OUT"
dpkg-deb --info "$OUT" >/dev/null
echo "Built: $OUT"
