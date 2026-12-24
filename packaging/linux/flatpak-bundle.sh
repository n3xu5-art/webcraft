#!/usr/bin/env bash
# Repackage a WebCraft Linux tarball as a single-file Flatpak bundle, and check it in the sandbox:
#
#   $DIST/webcraft-<version>-linux-<arch>.flatpak
#
# Adapted from storytold/figcraft 1d334bb (packaging/linux/flatpak-bundle.sh). It keeps that script's
# name and arguments, so the suite's shared release workflow can call it.
#
# Usage: packaging/linux/flatpak-bundle.sh [--no-test] [TARBALL]
#
# TARBALL defaults to $DIST/webcraft-<version>-linux-<arch>.tar.gz from package.sh, and has to be for
# this machine's architecture. A nightly's version makes "WebCraft Nightly", an app of its own
# (art.n3xu5.webcraft.nightly): it installs beside a release and keeps its own settings. Needs flatpak,
# flatpak-builder, elfutils and librsvg2-common; the runtime and SDK the manifest names are installed
# for this user from Flathub.
set -euo pipefail
# shellcheck source=../env.sh
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
HERE="$ROOT/packaging/linux"
APP_ID=art.n3xu5.webcraft
BRANCH=stable
FLATHUB=https://dl.flathub.org/repo/flathub.flatpakrepo

TEST=1
TARBALL=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-test) TEST=0; shift ;;
    -h | --help) sed -n '2,17p' "$0"; exit 0 ;;
    -*) echo "unknown argument: $1" >&2; exit 2 ;;
    *) TARBALL="$1"; shift ;;
  esac
done

BASENAME="webcraft-$VERSION-linux-$(uname -m)"
TARBALL="${TARBALL:-$DIST/$BASENAME.tar.gz}"
[[ -f "$TARBALL" ]] || { echo "error: $TARBALL not found (run packaging/linux/package.sh --formats tar first)" >&2; exit 1; }

BASE_ID="$APP_ID"
NAME=WebCraft
if [[ "$VERSION" == *-nightly.* ]]; then
  APP_ID="$BASE_ID.nightly"
  NAME="WebCraft Nightly"
fi

echo "==> $NAME $VERSION Flatpak bundle from $(basename "$TARBALL")"
WORK="$CARGO_TARGET_DIR/flatpak-bundle"
rm -rf "$WORK"
mkdir -p "$WORK/stage/share/metainfo"
tar -xzf "$TARBALL" -C "$WORK/stage" --strip-components=1
sed -i "s/^Name=WebCraft$/Name=$NAME/" "$WORK/stage/share/applications/webcraft.desktop"
sed -e "s/@VERSION@/$VERSION/" -e "s/@DATE@/$WEBCRAFT_BUILD_DATE/" \
  -e "s/${BASE_ID//./\\.}/$APP_ID/g" -e "s|<name>WebCraft</name>|<name>$NAME</name>|" \
  "$HERE/$BASE_ID.metainfo.xml.in" >"$WORK/stage/share/metainfo/$APP_ID.metainfo.xml"
sed "s/${BASE_ID//./\\.}/$APP_ID/g" "$HERE/flatpak/$BASE_ID.bundle.yml" >"$WORK/$APP_ID.yml"

flatpak remote-add --user --if-not-exists flathub "$FLATHUB"
# --disable-rofiles-fuse: no FUSE in containers and CI runners.
flatpak-builder --user --install-deps-from=flathub --disable-rofiles-fuse --force-clean \
  --default-branch="$BRANCH" --repo="$WORK/repo" --state-dir="$WORK/state" "$WORK/build" "$WORK/$APP_ID.yml"
OUT="$DIST/$BASENAME.flatpak"
# --runtime-repo lets `flatpak install` fetch the runtime from Flathub if it is missing.
flatpak build-bundle --runtime-repo="$FLATHUB" "$WORK/repo" "$OUT" "$APP_ID" "$BRANCH"
echo "wrote $OUT"

if [[ "$TEST" = 1 ]]; then
  flatpak install --user -y --noninteractive --reinstall "$OUT"
  flatpak info --user --show-permissions "$APP_ID"
  for bin in "${BINS[@]}"; do flatpak run --command="$bin" "$APP_ID" --version; done
  # What a desktop shows: the launcher, its icon and the software centre's entry, under the app's id.
  exports="$(flatpak info --user --show-location "$APP_ID")/export/share"
  test -s "$exports/applications/$APP_ID.desktop"
  test -s "$exports/icons/hicolor/256x256/apps/$APP_ID.png"
  test -s "$exports/metainfo/$APP_ID.metainfo.xml"
  grep -qx "Icon=$APP_ID" "$exports/applications/$APP_ID.desktop"
  grep -qx "Name=$NAME" "$exports/applications/$APP_ID.desktop"
fi
echo "==> done"
ls -lh "$OUT"
