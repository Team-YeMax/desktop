#!/usr/bin/env bash
# Builds YeMax.app (macOS application bundle).
# Output: $DIST_DIR/YeMax.app (plus packaging/.cache/yemax-macos-arch with arch label)
#
# Single-arch:   YEMAX_BIN=/path/to/yemax (default: target/release/yemax)
# Universal:     YEMAX_BIN_ARM64=/path/arm64/yemax YEMAX_BIN_X64=/path/x86_64/yemax
#                (uses lipo to merge both architectures)
#
# Requires: macOS with lipo (Xcode command line tools); codesign optional.
# Without a Developer ID certificate the bundle is signed ad-hoc, not notarized.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=../lib/common.sh
. "$SCRIPT_DIR/../lib/common.sh"

yemax_init_paths "$SCRIPT_DIR"

if [ "$(uname -s)" != "Darwin" ]; then
    yemax_die "build-app.sh must be run on macOS (build .app/.dmg on a Mac or macos GitHub runner)."
fi

yemax_require_file "$ASSETS_DIR/icon128.png"
yemax_require_file "$ASSETS_DIR/Info.plist.in"

APP="$DIST_DIR/YeMax.app"
CACHE_DIR="$PKG_DIR/.cache"
mkdir -p "$CACHE_DIR"
ARCH_MARKER="$CACHE_DIR/yemax-macos-arch"

BIN_ARM64="${YEMAX_BIN_ARM64:-}"
BIN_X64="${YEMAX_BIN_X64:-}"
BUNDLE_ID="${YEMAX_BUNDLE_ID:-ru.yemax.desktop}"

case "$BUNDLE_ID" in
    ''|*[!0-9A-Za-z.-]*) yemax_die "invalid YEMAX_BUNDLE_ID: $BUNDLE_ID" ;;
esac

if [ -n "$BIN_ARM64" ] && [ -n "$BIN_X64" ]; then
    yemax_require_file "$BIN_ARM64" "arm64 binary not found"
    yemax_require_file "$BIN_X64" "x86_64 binary not found"
    if ! command -v lipo >/dev/null 2>&1; then
        yemax_die "lipo not found (install Xcode command line tools) - required for universal build"
    fi
elif [ -n "$BIN_ARM64" ] || [ -n "$BIN_X64" ]; then
    yemax_die "set both YEMAX_BIN_ARM64 and YEMAX_BIN_X64 for a universal build, or neither for a single-arch build"
else
    yemax_require_file "$BIN" "Build the Rust binary first: (cd \"$DESKTOP_DIR\" && cargo build --release)"
fi

WORK="$(mktemp -d)"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

EXE="$APP/Contents/MacOS/yemax"
if [ -n "$BIN_ARM64" ] && [ -n "$BIN_X64" ]; then
    lipo -create "$BIN_ARM64" "$BIN_X64" -output "$EXE"
else
    cp "$BIN" "$EXE"
fi
chmod 0755 "$EXE"

ARCH_LABEL=""
if command -v lipo >/dev/null 2>&1; then
    ARCHS="$(lipo -archs "$EXE" 2>/dev/null || true)"
    case "$ARCHS" in
        *arm64*x86_64*|*x86_64*arm64*) ARCH_LABEL="universal" ;;
        *arm64*) ARCH_LABEL="arm64" ;;
        *x86_64*) ARCH_LABEL="x64" ;;
    esac
fi
if [ -z "$ARCH_LABEL" ]; then
    FILE_INFO="$(file -b "$EXE" 2>/dev/null || true)"
    case "$FILE_INFO" in
        *universal*|*x86_64*arm64*) ARCH_LABEL="universal" ;;
        *arm64*) ARCH_LABEL="arm64" ;;
        *x86_64*) ARCH_LABEL="x64" ;;
        *) ARCH_LABEL="unknown" ;;
    esac
fi
if [ "$ARCH_LABEL" = "unknown" ]; then
    yemax_die "unable to detect architecture of $EXE"
fi

# Icons: prefer AppIcon.icns, fall back to icon128.png (macOS can use PNG bundle icon).
install -m 0644 "$ASSETS_DIR/icon128.png" "$APP/Contents/Resources/icon128.png"
install -m 0644 "$ASSETS_DIR/icon48.png" "$APP/Contents/Resources/icon48.png" 2>/dev/null || true
install -m 0644 "$ASSETS_DIR/icon16.png" "$APP/Contents/Resources/icon16.png" 2>/dev/null || true

ICON_NAME="icon128"
if [ -f "$ASSETS_DIR/AppIcon.icns" ]; then
    install -m 0644 "$ASSETS_DIR/AppIcon.icns" "$APP/Contents/Resources/AppIcon.icns"
    ICON_NAME="AppIcon"
elif command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
    ICONSET="$WORK/AppIcon.iconset"
    mkdir -p "$ICONSET"
    make_icon() { sips -z "$1" "$1" "$ASSETS_DIR/icon128.png" --out "$2" >/dev/null 2>&1; }
    make_icon 16 "$ICONSET/icon_16x16.png"
    make_icon 32 "$ICONSET/icon_16x16@2x.png"
    make_icon 32 "$ICONSET/icon_32x32.png"
    make_icon 64 "$ICONSET/icon_32x32@2x.png"
    make_icon 128 "$ICONSET/icon_128x128.png"
    make_icon 256 "$ICONSET/icon_128x128@2x.png"
    make_icon 256 "$ICONSET/icon_256x256.png"
    make_icon 512 "$ICONSET/icon_256x256@2x.png"
    make_icon 512 "$ICONSET/icon_512x512.png"
    make_icon 1024 "$ICONSET/icon_512x512@2x.png"
    if iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns" >/dev/null 2>&1; then
        ICON_NAME="AppIcon"
    fi
fi

sed \
    -e "s|__VERSION__|${VERSION}|g" \
    -e "s|__BUNDLE_ID__|${BUNDLE_ID}|g" \
    -e "s|__ICON_FILE__|${ICON_NAME}|g" \
    "$ASSETS_DIR/Info.plist.in" > "$APP/Contents/Info.plist"
chmod 0644 "$APP/Contents/Info.plist"

printf 'APPL????' > "$APP/Contents/PkgInfo"
chmod 0644 "$APP/Contents/PkgInfo"

if command -v codesign >/dev/null 2>&1; then
    IDENTITY="${CODESIGN_IDENTITY:--}"
    codesign --force --deep --sign "$IDENTITY" "$APP"
    if ! codesign --verify --deep --strict "$APP" >/dev/null 2>&1; then
        echo "WARNING: codesign verification reported problems for $APP" >&2
    fi
    if [ "$IDENTITY" = "-" ]; then
        echo "Signed ad-hoc (not notarized). Gatekeeper will warn on other Macs; see packaging/README.md."
    else
        echo "Signed with identity: $IDENTITY"
    fi
else
    echo "WARNING: codesign not found; bundle is unsigned." >&2
fi

printf '%s\n' "$ARCH_LABEL" > "$ARCH_MARKER"
echo "Built app: $APP ($ARCH_LABEL)"
