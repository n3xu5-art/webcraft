#!/usr/bin/env bash
# Try the Linux downloads the way a person would, on a machine that didn't build them: unpack the tarball,
# export a site with the command line, and open that site in the editor, from the tarball and the AppImage.
#
#   packaging/linux/check.sh <folder of downloads> <folder for pictures>
#
# Needs xvfb, xdotool, imagemagick and a Vulkan or OpenGL driver (mesa-vulkan-drivers draws in software).
set -euo pipefail
SAMPLE="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/apps/webcraft-web/test/sample.webcraft"
DOWNLOADS="$(cd "$1" && pwd)"
mkdir -p "$2"
PICTURES="$(cd "$2" && pwd)"
if [[ -z "${WEBCRAFT_CHECK_DISPLAY:-}" ]]; then
  WEBCRAFT_CHECK_DISPLAY=1 exec xvfb-run -a -s "-screen 0 1400x900x24" "${BASH_SOURCE[0]}" "$DOWNLOADS" "$PICTURES"
fi
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
export HOME="$WORK/home"
mkdir -p "$HOME"
unset WAYLAND_DISPLAY

# Open the editor with the command in $2…, wait for its window, and keep a picture of it as $1.png.
opens() {
  local name="$1" window="" pid colours
  shift
  "$@" "$SAMPLE" &
  pid=$!
  for _ in {1..60}; do
    kill -0 "$pid" 2>/dev/null || { echo "error: $name stopped before it showed a window" >&2; return 1; }
    window="$(xdotool search --onlyvisible --name WebCraft | head -1 || true)"
    [[ -n "$window" ]] && break
    sleep 1
  done
  [[ -n "$window" ]] || { echo "error: $name showed no window in a minute" >&2; return 1; }
  sleep 10
  kill -0 "$pid" 2>/dev/null || { echo "error: $name stopped after it showed its window" >&2; return 1; }
  import -window root "$PICTURES/$name.png"
  colours="$(identify -format %k "$PICTURES/$name.png")"
  kill "$pid"
  wait "$pid" 2>/dev/null || true
  # An editor that draws nothing is one or two flat colours.
  (( colours > 50 )) || { echo "error: $name drew an empty window ($colours colours)" >&2; return 1; }
  echo "ok: $name opened a site ($colours colours)"
}

tar -xzf "$DOWNLOADS"/webcraft-*-linux-*.tar.gz -C "$WORK"
BIN="$(echo "$WORK"/webcraft-*-linux-*/bin)"
"$BIN/webcraft" --version
"$BIN/webcraft-cli" --version
"$BIN/webcraft-cli" export "$SAMPLE" "$WORK/site"
[[ -s "$WORK/site/index.html" ]]
opens tarball "$BIN/webcraft"

APPIMAGE="$(echo "$DOWNLOADS"/webcraft-*-linux-*.AppImage)"
# A download has lost its permission to run; release notes say to give it back.
chmod +x "$APPIMAGE"
# Without FUSE (a container, some runners) the AppImage unpacks itself first.
[[ -e /dev/fuse ]] || export APPIMAGE_EXTRACT_AND_RUN=1
"$APPIMAGE" cli --version
opens appimage "$APPIMAGE"
