#!/usr/bin/env bash
# Builds a portable zip for Linux.
# Output: $DIST_DIR/YeMax-<version>-linux-<arch>-portable.zip
# Contents (inside folder YeMax-<version>-linux-<arch>/):
#   yemax, yemax.desktop, icon.png, README.txt
#
# Requires: bash, install, zip (or python3 as fallback).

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
    x86_64|amd64) LINUX_ARCH="x86_64" ;;
    aarch64|arm64) LINUX_ARCH="aarch64" ;;
    *) LINUX_ARCH="$(uname -m)" ;;
esac

NAME="YeMax-${VERSION}-linux-${LINUX_ARCH}"
OUT="$DIST_DIR/${NAME}-portable.zip"

WORK="$(mktemp -d)"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT

STAGE_ROOT="$WORK/$NAME"
install -d -m 0755 "$STAGE_ROOT"
install -m 0755 "$BIN" "$STAGE_ROOT/yemax"
install -m 0755 "$SCRIPT_DIR/yemax-launcher.sh" "$STAGE_ROOT/yemax-launcher"
install -m 0644 "$ASSETS_DIR/yemax.desktop" "$STAGE_ROOT/yemax.desktop"
install -m 0644 "$ASSETS_DIR/icon128.png" "$STAGE_ROOT/icon.png"

cat > "$STAGE_ROOT/README.txt" <<EOF
YeMax Desktop ${VERSION} (Linux portable, ${LINUX_ARCH})
======================================================

Запуск:
  chmod +x yemax yemax-launcher
  ./yemax-launcher

Автозагрузка зависимостей:
  yemax-launcher проверяет GTK 3 и WebKitGTK 4.1 и при отсутствии пытается
  установить пакеты через apt-get / dnf / pacman / zypper (pkexec или sudo).

Требования (устанавливаются автоматически при наличии сети и прав):
  - GTK 3
  - WebKitGTK 4.1
  Например (Debian/Ubuntu):
    sudo apt install libgtk-3-0 libwebkit2gtk-4.1-0

Необязательно: установка в меню приложений текущего пользователя
  mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/128x128/apps
  cp yemax ~/.local/bin/
  cp yemax.desktop ~/.local/share/applications/
  cp icon.png ~/.local/share/icons/hicolor/128x128/apps/yemax.png
  (убедитесь, что ~/.local/bin есть в PATH)

WebKitGTK 4.1 не входит в архив: используется системный WebView.
EOF
chmod 0644 "$STAGE_ROOT/README.txt"

yemax_create_zip "$WORK" "$NAME" "$OUT"
yemax_require_file "$OUT"
echo "Built: $OUT"
