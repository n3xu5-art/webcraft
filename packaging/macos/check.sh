#!/usr/bin/env bash
# Try the macOS downloads the way a person would, on a Mac that didn't build them: copy the app off the
# disk image, export a site with the command line, and open that site in the editor.
#
#   packaging/macos/check.sh <folder of downloads> <folder for pictures>
#
# It doesn't try Gatekeeper's warning about an app nobody has signed: a file made by CI carries no
# "downloaded from the internet" mark, and only a person can press Open Anyway.
set -euo pipefail
SAMPLE="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/apps/webcraft-web/test/sample.webcraft"
WORK="$(mktemp -d)"
mkdir -p "$2"

hdiutil attach -readonly -nobrowse -noautoopen -mountpoint "$WORK/mounted" "$1"/webcraft-*-macos-*.dmg
ditto "$WORK/mounted/WebCraft.app" "$WORK/WebCraft.app"
hdiutil detach "$WORK/mounted"

ditto -x -k "$1"/webcraft-cli-*-macos-*.zip "$WORK"
CLI="$(echo "$WORK"/webcraft-cli-*/webcraft-cli)"
"$CLI" --version
"$CLI" export "$SAMPLE" "$WORK/site"
[[ -s "$WORK/site/index.html" ]]

open -n "$WORK/WebCraft.app" --args "$SAMPLE"
windows=0
for _ in {1..60}; do
  windows="$(osascript -e 'tell application "System Events" to count windows of process "WebCraft"' 2>/dev/null || echo 0)"
  (( windows > 0 )) && break
  sleep 1
done
sleep 10
screencapture -x "$2/app.png"
(( windows > 0 )) || { echo "error: WebCraft showed no window in a minute" >&2; exit 1; }
pgrep -f "$WORK/WebCraft.app" >/dev/null || { echo "error: WebCraft stopped after it showed its window" >&2; exit 1; }
pkill -f "$WORK/WebCraft.app"
echo "ok: the app opened a site on $(uname -m), macOS $(sw_vers -productVersion)"
