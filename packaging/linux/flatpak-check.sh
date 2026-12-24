#!/usr/bin/env bash
# Checks the installed WebCraft Flatpak the way a person would meet it: the window opens on a site
# in Documents, a file outside it stays out of reach, and a link goes to the desktop portal. Run it
# after flatpak-bundle.sh. It leaves a picture of the window and the app's output in
# target/flatpak-check. Needs xvfb, xdotool, imagemagick and dbus. For CI: it writes a test site to
# ~/Documents and to the home folder.
set -euo pipefail
APP="${APP:-art.n3xu5.webcraft}" # or art.n3xu5.webcraft.nightly
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

if [[ "${1:-}" != inside ]]; then
  # A display and a session bus of our own; neither has a portal, a keyring or a GPU.
  exec env -u WAYLAND_DISPLAY xvfb-run -a -s "-screen 0 1280x800x24" dbus-run-session -- "$0" inside
fi

OUT="$ROOT/target/flatpak-check"
mkdir -p "$OUT" "$HOME/Documents" "$HOME/.config"
grep -qs XDG_DOCUMENTS_DIR "$HOME/.config/user-dirs.dirs" || echo "XDG_DOCUMENTS_DIR=\"\$HOME/Documents\"" >>"$HOME/.config/user-dirs.dirs"
site="$(find "$ROOT/docs/examples" -name '*.webcraft' | sort | head -1)"
cp "$site" "$HOME/Documents/flatpak-check.webcraft"
cp "$site" "$HOME/flatpak-check-outside.webcraft"

echo "==> the command line reads Documents, and not the rest of the home folder"
flatpak run --command=webcraft-cli "$APP" check "$HOME/Documents/flatpak-check.webcraft"
if flatpak run --command=cat "$APP" "$HOME/flatpak-check-outside.webcraft" >/dev/null 2>&1; then
  echo "error: the sandbox let a file outside Documents be read" >&2
  exit 1
fi

echo "==> a link is handed to the portal"
dbus-monitor --session "interface='org.freedesktop.portal.OpenURI'" >"$OUT/portal.txt" &
monitor=$!
sleep 1
flatpak run --command=xdg-open "$APP" https://example.org >/dev/null 2>&1 || true # no portal answers here
sleep 1
kill "$monitor"
grep -q 'https://example.org' "$OUT/portal.txt"

echo "==> the window opens and stays open"
flatpak run "$APP" "$HOME/Documents/flatpak-check.webcraft" >"$OUT/webcraft.log" 2>&1 &
app=$!
if ! window="$(timeout 60 xdotool search --sync --onlyvisible --class "$APP" | head -1)" || [[ -z "$window" ]]; then
  cat "$OUT/webcraft.log" >&2
  echo "error: no window of class $APP within a minute" >&2
  exit 1
fi
sleep 10
import -window root "$OUT/window.png"
cat "$OUT/webcraft.log"
kill -0 "$app" # still running
# A window that never painted is one flat colour.
[[ "$(identify -format %k "$OUT/window.png")" -gt 50 ]]
flatpak kill "$APP"
echo "==> done"
