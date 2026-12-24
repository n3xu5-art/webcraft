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
# Ask the Mac about the app's window, through the accessibility interface a screen reader uses.
ask() { osascript -e "tell application \"System Events\" to tell process \"WebCraft\" to $1"; }
windows=0
for _ in {1..60}; do
  windows="$(ask 'count windows' 2>/dev/null || echo 0)"
  (( windows > 0 )) && break
  sleep 1
done
sleep 10
if (( windows == 0 )); then
  screencapture -x "$2/screen.png"
  echo "error: WebCraft showed no window in a minute" >&2
  exit 1
fi
frame="$(ask 'get {position, size} of window 1' | tr -d ' ')"
screencapture -x -R "$frame" "$2/app.png"
# The window's own words: the status line says the site is open. The app describes its window only once something
# has asked, so the first answers can be empty.
words() {
  osascript <<'APPLESCRIPT'
tell application "System Events" to tell process "WebCraft"
  set said to ""
  repeat with part in (get entire contents of window 1)
    -- Not every part has a name, and one can go while it is asked.
    try
      set said to said & (class of part as text) & "=" & (name of part as text) & "/" & (description of part as text) & " | "
    end try
  end repeat
  return said
end tell
APPLESCRIPT
}
said=""
for _ in {1..6}; do
  said="$(words || true)"
  [[ "$said" = *"Opened: Test site"* ]] && break
  sleep 5
done
echo "The window says: $said"
[[ "$said" = *"Opened: Test site"* ]] || { echo "error: the window doesn't say that the site is open" >&2; exit 1; }
# An editor that draws nothing is one or two flat colours.
sips -s format bmp "$2/app.png" --out "$WORK/app.bmp" >/dev/null
colours="$(python3 -c 'import sys; d = open(sys.argv[1], "rb").read()[138:]; print(len({d[i:i + 4] for i in range(0, len(d) - 4, 4)}))' "$WORK/app.bmp")"
(( colours > 50 )) || { echo "error: WebCraft drew an empty window ($colours colours)" >&2; exit 1; }
pgrep -f "$WORK/WebCraft.app" >/dev/null || { echo "error: WebCraft stopped after it showed its window" >&2; exit 1; }
pkill -f "$WORK/WebCraft.app"
echo "ok: the app opened a site ($colours colours) on $(uname -m), macOS $(sw_vers -productVersion)"
