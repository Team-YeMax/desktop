#!/bin/sh
# YeMax Desktop launcher for Linux AppImage / portable builds.
# Checks for the system WebKitGTK 4.1 + GTK3 libraries used by the Rust webview and,
# if they are missing, tries to install the distribution packages automatically
# (via pkexec/sudo/root). Then starts the real yemax binary.
set -eu

APP_BIN="${1:-}"
if [ -n "$APP_BIN" ]; then
    shift
fi
if [ -z "$APP_BIN" ]; then
    HERE="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
    APP_BIN="$HERE/yemax"
fi

has_lib() {
    lib="$1"
    if command -v ldconfig >/dev/null 2>&1; then
        if ldconfig -p 2>/dev/null | grep -Fq "$lib"; then
            return 0
        fi
    fi
    for dir in /usr/lib /usr/lib64 /lib /lib64 /usr/lib/x86_64-linux-gnu /usr/lib/aarch64-linux-gnu; do
        if [ -d "$dir" ] && find "$dir" -maxdepth 3 -name "$lib" -print -quit 2>/dev/null | grep -q .; then
            return 0
        fi
    done
    return 1
}

missing_deps() {
    ! has_lib "libwebkit2gtk-4.1.so.0" || ! has_lib "libgtk-3.so.0"
}

install_deps() {
    if command -v apt-get >/dev/null 2>&1; then
        echo "apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y libgtk-3-0 libwebkit2gtk-4.1-0"
    elif command -v dnf >/dev/null 2>&1; then
        echo "dnf install -y gtk3 webkit2gtk4.1"
    elif command -v pacman >/dev/null 2>&1; then
        echo "pacman -Sy --noconfirm gtk3 webkit2gtk-4.1"
    elif command -v zypper >/dev/null 2>&1; then
        echo "zypper --non-interactive install libgtk-3-0 libwebkit2gtk-4_1-0"
    else
        echo ""
    fi
}

if missing_deps; then
    CMD="$(install_deps)"
    if [ -z "$CMD" ]; then
        echo "YeMax: не найдены WebKitGTK 4.1 / GTK3, и автоматический установщик пакетов не определён." >&2
        echo "Установите libwebkit2gtk-4.1-0 и libgtk-3-0 вручную и запустите снова." >&2
        exit 1
    fi
    echo "YeMax: не найдены WebKitGTK 4.1 / GTK3. Устанавливаю зависимости: $CMD" >&2
    if [ "$(id -u)" -eq 0 ]; then
        sh -c "$CMD"
    elif command -v pkexec >/dev/null 2>&1; then
        pkexec sh -c "$CMD"
    elif command -v sudo >/dev/null 2>&1; then
        sudo sh -c "$CMD"
    else
        echo "YeMax: для установки зависимостей нужны права root (pkexec или sudo)." >&2
        exit 1
    fi
    if missing_deps; then
        echo "YeMax: зависимости всё ещё не найдены после установки. Установите libwebkit2gtk-4.1-0 и libgtk-3-0 вручную." >&2
        exit 1
    fi
fi

exec "$APP_BIN" "$@"
