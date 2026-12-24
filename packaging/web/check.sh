#!/usr/bin/env bash
# Try the web download the way a person would: unzip it, serve it from a sub-path, and open it in Chrome.
#
#   packaging/web/check.sh <folder of downloads> <folder for pictures>
#
# Needs unzip, python3, curl, jq, Chrome and its chromedriver. Chrome draws WebGL in software here.
set -euo pipefail
WORK="$(mktemp -d)"
mkdir -p "$2"
unzip -q "$1"/webcraft-web-*.zip -d "$WORK"
NAME="$(basename "$WORK"/webcraft-web-*)"
(cd "$WORK/$NAME" && sha256sum --quiet -c SHA256SUMS.txt)
python3 -m http.server 8773 --bind 127.0.0.1 --directory "$WORK" >/dev/null 2>&1 &
SERVER=$!
chromedriver --port=8774 >/dev/null &
DRIVER=$!
trap 'kill $DRIVER $SERVER; rm -rf "$WORK"' EXIT
sleep 3

# Drive Chrome through chromedriver (the W3C WebDriver protocol): $1 is the address after the session, $2 the JSON to send.
browser() { curl -fsS -H 'Content-Type: application/json' ${2:+-d "$2"} "http://127.0.0.1:8774/session$1" | jq -r .value; }
SESSION="/$(browser "" '{"capabilities": {"alwaysMatch": {"goog:chromeOptions": {"args":
  ["--headless=new", "--no-sandbox", "--enable-unsafe-swiftshader", "--window-size=1400,900"]}}}}' | jq -r .sessionId)"
browser "$SESSION/url" "{\"url\": \"http://127.0.0.1:8773/$NAME/?webgl\"}" >/dev/null

# The page takes its "Loading" words away once the editor is running, and changes them if it can't start.
loading=""
for _ in {1..60}; do
  loading="$(browser "$SESSION/execute/sync" '{"script": "return document.getElementById(\"webcraft_loading\")?.textContent ?? \"\"", "args": []}')"
  [[ "$loading" = Loading* ]] || break
  sleep 1
done
sleep 5
browser "$SESSION/screenshot" | base64 -d >"$2/web.png"
curl -fsS -X DELETE "http://127.0.0.1:8774/session$SESSION" >/dev/null
[[ -z "$loading" ]] || { echo "error: the web build didn't start: $loading" >&2; exit 1; }
# A picture of an empty page is a few thousand bytes.
size="$(stat -c %s "$2/web.png")"
(( size > 30000 )) || { echo "error: the web build drew an empty page ($size bytes)" >&2; exit 1; }
echo "ok: the web build started in Chrome (a picture of $size bytes)"
