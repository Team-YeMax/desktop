#!/usr/bin/env bash

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$SCRIPT_DIR/../lib/common.sh"

yemax_init_paths "$SCRIPT_DIR"

if [ "$(uname -s)" != "Darwin" ]; then
    yemax_die "build-dmg.sh must be run on macOS."
fi
if ! command -v hdiutil >/dev/null 2>&1; then
    yemax_die "hdiutil not found (macOS required)."
fi

bash "$SCRIPT_DIR/build-app.sh"

ARCH_MARKER="$PKG_DIR/.cache/yemax-macos-arch"
[ -f "$ARCH_MARKER" ] || yemax_die "arch marker missing: $ARCH_MARKER"
ARCH_LABEL="$(cat "$ARCH_MARKER")"

APP="$DIST_DIR/YeMax.app"
[ -d "$APP" ] || yemax_die "app bundle not found: $APP"

OUT="$DIST_DIR/YeMax-${VERSION}-macos-${ARCH_LABEL}.dmg"

WORK="$(mktemp -d)"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT

STAGE="$WORK/dmg"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/YeMax.app"
ln -s /Applications "$STAGE/Applications"

rm -f "$OUT"
hdiutil create -volname "YeMax ${VERSION}" -srcfolder "$STAGE" -ov -format UDZO "$OUT" >/dev/null

yemax_require_file "$OUT"
echo "Built: $OUT"
