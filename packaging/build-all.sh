#!/usr/bin/env bash
# Builds packaging artifacts for the current OS into desktop/dist.
#
# Linux: deb appimage portable   (all by default)
# macOS: app dmg portable        (all by default)
#
# Environment overrides:
#   YEMAX_VERSION  - version (default: from desktop/Cargo.toml, fallback 0.1.0)
#   YEMAX_BIN      - path to release binary (default: desktop/target/release/yemax)
#   DIST_DIR       - output dir (default: desktop/dist)
#   On macOS universal builds also set YEMAX_BIN_ARM64 and YEMAX_BIN_X64.
#
# Usage:
#   bash packaging/build-all.sh
#   bash packaging/build-all.sh deb portable     # Linux subset
#   bash packaging/build-all.sh dmg              # macOS subset

set -euo pipefail

PKG_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib/common.sh
. "$PKG_DIR/lib/common.sh"

DESKTOP_DIR="$(cd "$PKG_DIR/.." && pwd)"
ASSETS_DIR="$PKG_DIR/assets"
DIST_DIR="${DIST_DIR:-$DESKTOP_DIR/dist}"
mkdir -p "$DIST_DIR"
export DIST_DIR

VERSION="$(yemax_detect_version)"
yemax_validate_version "$VERSION"
export VERSION

OS_NAME="$(uname -s)"
REQUESTED=("$@")

case "$OS_NAME" in
    Linux)
        if [ "${#REQUESTED[@]}" -eq 0 ]; then
            REQUESTED=(deb appimage portable)
        fi
        for item in "${REQUESTED[@]}"; do
            case "$item" in
                deb|appimage|portable)
                    echo "==> linux/$item"
                    bash "$PKG_DIR/linux/build-${item}.sh"
                    ;;
                *)
                    yemax_die "unknown Linux format '$item' (supported: deb, appimage, portable)"
                    ;;
            esac
        done
        ;;
    Darwin)
        if [ "${#REQUESTED[@]}" -eq 0 ]; then
            REQUESTED=(app dmg portable)
        fi
        for item in "${REQUESTED[@]}"; do
            case "$item" in
                app|dmg|portable)
                    echo "==> macos/$item"
                    bash "$PKG_DIR/macos/build-${item}.sh"
                    ;;
                *)
                    yemax_die "unknown macOS format '$item' (supported: app, dmg, portable)"
                    ;;
            esac
        done
        ;;
    *)
        yemax_die "unsupported OS: $OS_NAME (use packaging/build-all.ps1 on Windows)"
        ;;
esac

echo
echo "Done. Artifacts in: $DIST_DIR"
ls -l "$DIST_DIR" 2>/dev/null | grep -E 'YeMax-|YeMax\.app' || true
