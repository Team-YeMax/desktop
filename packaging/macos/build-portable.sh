#!/usr/bin/env bash
# Builds a portable zip for macOS (contains YeMax.app).
# Output: $DIST_DIR/YeMax-<version>-macos-<arch>-portable.zip
#
# Uses ditto to preserve symlinks/permissions and macOS metadata; zip is a fallback.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=../lib/common.sh
. "$SCRIPT_DIR/../lib/common.sh"

yemax_init_paths "$SCRIPT_DIR"

if [ "$(uname -s)" != "Darwin" ]; then
    yemax_die "build-portable.sh (macOS) must be run on macOS."
fi

bash "$SCRIPT_DIR/build-app.sh"

ARCH_MARKER="$PKG_DIR/.cache/yemax-macos-arch"
[ -f "$ARCH_MARKER" ] || yemax_die "arch marker missing: $ARCH_MARKER"
ARCH_LABEL="$(cat "$ARCH_MARKER")"

APP="$DIST_DIR/YeMax.app"
[ -d "$APP" ] || yemax_die "app bundle not found: $APP"

OUT="$DIST_DIR/YeMax-${VERSION}-macos-${ARCH_LABEL}-portable.zip"
rm -f "$OUT"

if command -v ditto >/dev/null 2>&1; then
    ditto -c -k --sequesterRsrc --keepParent "$APP" "$OUT"
elif command -v zip >/dev/null 2>&1; then
    (cd "$DIST_DIR" && zip -ry -q "$OUT" "YeMax.app")
else
    yemax_die "neither ditto nor zip available"
fi

yemax_require_file "$OUT"
echo "Built: $OUT"
