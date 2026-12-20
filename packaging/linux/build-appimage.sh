#!/usr/bin/env bash
# Builds an AppImage for YeMax Desktop.
# Output: $DIST_DIR/YeMax-<version>-linux-<arch>.AppImage (default arch: x86_64)
#
# WebKitGTK 4.1 / GTK3 are NOT bundled into the AppImage: they must be provided
# by the host system (see packaging/README.md). Only YeMax itself is packaged.
#
# Requires: appimagetool (found via APPIMAGETOOL, PATH, or downloaded to
# packaging/.cache/), optionally curl/wget for the download.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=../lib/common.sh
. "$SCRIPT_DIR/../lib/common.sh"

yemax_init_paths "$SCRIPT_DIR"

yemax_require_file "$BIN" "Build the Rust binary first: (cd \"$DESKTOP_DIR\" && cargo build --release)"
yemax_require_file "$ASSETS_DIR/yemax.desktop"
yemax_require_file "$ASSETS_DIR/icon128.png"
yemax_require_file "$SCRIPT_DIR/yemax-launcher.sh"

case "$(uname -m)" in
    x86_64|amd64) APPIMAGE_ARCH="x86_64" ;;
    aarch64|arm64) APPIMAGE_ARCH="aarch64" ;;
    *) yemax_die "unsupported architecture for AppImage: $(uname -m)" ;;
esac
APPIMAGE_ARCH="${APPIMAGE_ARCH_OVERRIDE:-$APPIMAGE_ARCH}"

OUT="$DIST_DIR/YeMax-${VERSION}-linux-${APPIMAGE_ARCH}.AppImage"

WORK="$(mktemp -d)"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT

APPDIR="$WORK/YeMax.AppDir"
install -d -m 0755 \
    "$APPDIR/usr/bin" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/16x16/apps" \
    "$APPDIR/usr/share/icons/hicolor/48x48/apps" \
    "$APPDIR/usr/share/icons/hicolor/128x128/apps"

install -m 0755 "$BIN" "$APPDIR/usr/bin/yemax"
install -m 0755 "$SCRIPT_DIR/yemax-launcher.sh" "$APPDIR/usr/bin/yemax-launcher"
install -m 0644 "$ASSETS_DIR/yemax.desktop" "$APPDIR/yemax.desktop"
install -m 0644 "$ASSETS_DIR/yemax.desktop" "$APPDIR/usr/share/applications/yemax.desktop"
install -m 0644 "$ASSETS_DIR/icon128.png" "$APPDIR/yemax.png"
install -m 0644 "$ASSETS_DIR/icon128.png" "$APPDIR/usr/share/icons/hicolor/128x128/apps/yemax.png"
install -m 0644 "$ASSETS_DIR/icon48.png" "$APPDIR/usr/share/icons/hicolor/48x48/apps/yemax.png"
install -m 0644 "$ASSETS_DIR/icon16.png" "$APPDIR/usr/share/icons/hicolor/16x16/apps/yemax.png"
ln -sf yemax.png "$APPDIR/.DirIcon"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
# YeMax AppRun: auto-installs missing WebKitGTK 4.1 / GTK3 via yemax-launcher, then runs yemax.
set -e
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="$HERE/usr/bin:$PATH"
exec "$HERE/usr/bin/yemax-launcher" "$HERE/usr/bin/yemax" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

TOOL="${APPIMAGETOOL:-}"
if [ -z "$TOOL" ] && command -v appimagetool >/dev/null 2>&1; then
    TOOL="$(command -v appimagetool)"
fi
if [ -z "$TOOL" ]; then
    CACHE_DIR="$PKG_DIR/.cache"
    mkdir -p "$CACHE_DIR"
    TOOL="$CACHE_DIR/appimagetool-${APPIMAGE_ARCH}.AppImage"
    if [ ! -f "$TOOL" ]; then
        URL="https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${APPIMAGE_ARCH}.AppImage"
        echo "Downloading appimagetool from $URL ..."
        if command -v curl >/dev/null 2>&1; then
            curl -fsSL -o "$TOOL" "$URL" || { rm -f "$TOOL"; yemax_die "failed to download appimagetool; set APPIMAGETOOL=/path/to/appimagetool"; }
        elif command -v wget >/dev/null 2>&1; then
            wget -q -O "$TOOL" "$URL" || { rm -f "$TOOL"; yemax_die "failed to download appimagetool; set APPIMAGETOOL=/path/to/appimagetool"; }
        else
            yemax_die "appimagetool not found and neither curl nor wget available. Install appimagetool or set APPIMAGETOOL."
        fi
    fi
    chmod +x "$TOOL" 2>/dev/null || true
fi

if [ ! -f "$TOOL" ]; then
    yemax_die "appimagetool not found at: $TOOL"
fi

# APPIMAGE_EXTRACT_AND_RUN=1 avoids FUSE requirements in containers/CI.
export ARCH="$APPIMAGE_ARCH"
export APPIMAGE_EXTRACT_AND_RUN="${APPIMAGE_EXTRACT_AND_RUN:-1}"
mkdir -p "$DIST_DIR"
rm -f "$OUT"

EXTRA_ARGS=()
if [ -n "${APPIMAGE_RUNTIME_FILE:-}" ]; then
    yemax_require_file "$APPIMAGE_RUNTIME_FILE"
    EXTRA_ARGS+=(--runtime-file "$APPIMAGE_RUNTIME_FILE")
fi

if [ -x "$TOOL" ] || [[ "$TOOL" == *.AppImage ]]; then
    "$TOOL" "${EXTRA_ARGS[@]}" "$APPDIR" "$OUT"
else
    yemax_die "appimagetool is not executable: $TOOL (chmod +x it)"
fi

yemax_require_file "$OUT"
echo "Built: $OUT"
