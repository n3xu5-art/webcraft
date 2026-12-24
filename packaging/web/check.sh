#!/usr/bin/env bash
# Try the web download the way a person would: unzip it, serve it from a sub-path, and open it in Chrome.
#
#   packaging/web/check.sh <folder of downloads> <folder for pictures>
#
# Needs unzip, python3 and Chrome (CHROME, else google-chrome), which draws WebGL in software here.
set -euo pipefail
WORK="$(mktemp -d)"
mkdir -p "$2"
unzip -q "$1"/webcraft-web-*.zip -d "$WORK"
NAME="$(basename "$WORK"/webcraft-web-*)"
(cd "$WORK/$NAME" && sha256sum --quiet -c SHA256SUMS.txt)
python3 -m http.server 8773 --bind 127.0.0.1 --directory "$WORK" >/dev/null 2>&1 &
trap 'kill $!; rm -rf "$WORK"' EXIT
sleep 2

chrome() {
  timeout 120 "${CHROME:-google-chrome}" --headless=new --no-sandbox --enable-unsafe-swiftshader --user-data-dir="$WORK/profile" \
    --window-size=1400,900 --timeout=30000 "$@" "http://127.0.0.1:8773/$NAME/?webgl"
}
chrome --screenshot="$2/web.png"
# The page takes its "Loading" words away once the editor is running, and changes them if it can't start.
if chrome --dump-dom | grep -q 'id="webcraft_loading"'; then
  echo "error: the web build didn't start" >&2
  exit 1
fi
echo "ok: the web build started in Chrome"
