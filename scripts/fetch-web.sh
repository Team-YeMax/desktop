set -euo pipefail

revision=$(tr -d '\r\n' < web-revision.txt)
dir="${YEMAX_EXTENSION_DIR:?Missing YEMAX_EXTENSION_DIR}"
git clone --no-checkout https://github.com/Team-YeMax/web.git "$dir"
git -C "$dir" checkout --detach "$revision"
test "$(git -C "$dir" rev-parse HEAD)" = "$revision"

for file in manifest.json icons/icon128.png background.js; do
    if [[ ! -s "$dir/$file" ]]; then
        echo "::error::Missing or empty Web file at $revision: $file"
        exit 1
    fi
done
