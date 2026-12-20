# shellcheck shell=bash
# Shared helpers for YeMax packaging scripts (Linux and macOS).

# Sets: PKG_DIR, DESKTOP_DIR, ASSETS_DIR, DIST_DIR, BIN, VERSION.
# Argument: directory that contains the calling script (e.g. packaging/linux).
yemax_init_paths() {
    local script_dir="$1"
    PKG_DIR="$(cd "$script_dir/.." && pwd)"
    DESKTOP_DIR="$(cd "$PKG_DIR/.." && pwd)"
    ASSETS_DIR="$PKG_DIR/assets"
    DIST_DIR="${DIST_DIR:-$DESKTOP_DIR/dist}"
    BIN="${YEMAX_BIN:-$DESKTOP_DIR/target/release/yemax}"
    export PKG_DIR DESKTOP_DIR ASSETS_DIR DIST_DIR BIN
    mkdir -p "$DIST_DIR"
    VERSION="$(yemax_detect_version)"
    yemax_validate_version "$VERSION"
}

yemax_detect_version() {
    if [ -n "${YEMAX_VERSION:-}" ]; then
        printf '%s\n' "$YEMAX_VERSION"
        return 0
    fi
    local cargo="$DESKTOP_DIR/Cargo.toml"
    if [ -f "$cargo" ]; then
        local v
        v="$(sed -n 's/^[[:space:]]*version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$cargo" | head -n 1)"
        if [ -n "$v" ]; then
            printf '%s\n' "$v"
            return 0
        fi
    fi
    printf '%s\n' "0.1.0"
}

yemax_validate_version() {
    local v="$1"
    case "$v" in
        ''|*[!0-9A-Za-z.+~-]*)
            echo "ERROR: invalid version '$v' (allowed: digits, letters, '.', '+', '~', '-'; must start with a digit)" >&2
            return 1
            ;;
        [0-9]*) ;;
        *)
            echo "ERROR: invalid version '$v' (must start with a digit)" >&2
            return 1
            ;;
    esac
    return 0
}

yemax_require_file() {
    local path="$1"
    local hint="${2:-}"
    if [ ! -f "$path" ]; then
        echo "ERROR: file not found: $path" >&2
        if [ -n "$hint" ]; then
            echo "       $hint" >&2
        fi
        return 1
    fi
    return 0
}

yemax_die() {
    echo "ERROR: $*" >&2
    exit 1
}

# Creates a zip from a working directory. Usage: yemax_create_zip <workdir> <entry-name> <dest-zip>
# Uses `zip` when available, otherwise python3 preserving executable permissions.
yemax_create_zip() {
    local workdir="$1"
    local entry="$2"
    local dest="$3"
    rm -f "$dest"
    mkdir -p "$(dirname "$dest")"
    if command -v zip >/dev/null 2>&1; then
        (cd "$workdir" && zip -r -X -q "$dest" "$entry")
    elif command -v python3 >/dev/null 2>&1; then
        python3 - "$workdir" "$entry" "$dest" <<'PY'
import os
import sys
import zipfile

workdir, entry, dest = sys.argv[1], sys.argv[2], sys.argv[3]
base = os.path.join(workdir, entry)
with zipfile.ZipFile(dest, 'w', zipfile.ZIP_DEFLATED) as zf:
    for root, dirs, files in os.walk(base):
        dirs.sort()
        files.sort()
        rel_root = os.path.relpath(root, workdir).replace(os.sep, '/')
        if not files and not dirs:
            info = zipfile.ZipInfo(rel_root + '/')
            info.external_attr = (0o40755 << 16) | 0x10
            zf.writestr(info, b'')
        for name in files:
            full = os.path.join(root, name)
            rel = os.path.relpath(full, workdir).replace(os.sep, '/')
            st = os.stat(full)
            info = zipfile.ZipInfo.from_file(full, rel)
            info.compress_type = zipfile.ZIP_DEFLATED
            mode = 0o755 if (st.st_mode & 0o111) else 0o644
            info.external_attr = (0o100000 | mode) << 16
            with open(full, 'rb') as fh:
                zf.writestr(info, fh.read())
PY
    else
        echo "ERROR: neither 'zip' nor 'python3' found; install zip or python3" >&2
        return 1
    fi
    if [ ! -s "$dest" ]; then
        echo "ERROR: failed to create zip: $dest" >&2
        return 1
    fi
}
