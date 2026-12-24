#!/usr/bin/env bash
# Build and package WebCraft for Linux (x86_64 or aarch64, from the machine's own architecture):
#
#   $DIST/webcraft-<version>-linux-<arch>.tar.gz    plain FHS-style tree (bin/, share/)
#   $DIST/webcraft-<version>-linux-<arch>.AppImage  any distro with glibc >= the build host's
#   $DIST/webcraft-<version>-linux-<arch>.AppImage.zsync  delta updates (when zsyncmake is installed)
#   (a nightly's end in -nightly.AppImage and -nightly.AppImage.zsync)
#
# webcraft-cli is built and shipped next to webcraft.
#
# Adapted from storytold/figcraft e01da4b (packaging/linux/package.sh). The shared release workflow
# runs it with no arguments. Debian, RPM and riscv64 packages are not part of the alpha;
# flatpak-bundle.sh makes the Flatpak from the tarball.
#
# Usage: packaging/linux/package.sh [--skip-build] [--formats "tar appimage"]
#
# Needs: cargo; for the AppImage, curl and appimagetool (downloaded into $CARGO_TARGET_DIR and checked
# against a pinned SHA-256 if missing). Build on an old distro (CI: Ubuntu 22.04, glibc 2.35) so the
# binaries run on newer ones. Optional: desktop-file-validate, zsyncmake (the zsync package).
set -euo pipefail
# shellcheck source=../env.sh
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
HERE="$ROOT/packaging/linux"
APP_ID=webcraft

verify_sha256() {
  local expected="$1"
  local file="$2"
  printf '%s  %s\n' "$expected" "$file" | sha256sum -c -
}

SKIP_BUILD=0
FORMATS="appimage tar"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --skip-build) SKIP_BUILD=1; shift ;;
    --formats) FORMATS="${2:?--formats needs a list}"; shift 2 ;;
    -h | --help) sed -n '2,17p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

ARCH="$(uname -m)"
case "$ARCH" in
  x86_64) ;;
  aarch64 | arm64) ARCH=aarch64 ;;
  *) echo "unsupported architecture $ARCH" >&2; exit 2 ;;
esac
BASENAME="webcraft-$VERSION-linux-$ARCH"
# An AppImage updates itself to the newest pre-release that has a file of its own name's shape, so a nightly's
# has another shape: nobody's alpha turns into a nightly.
KIND=
case "$VERSION" in *-nightly.*) KIND=-nightly ;; esac

echo "==> WebCraft $VERSION for Linux $ARCH ($FORMATS; ${BINS[*]})"

if [[ "$SKIP_BUILD" = 0 ]]; then
  (cd "$ROOT" && cargo build --release --locked "${CARGO_PKGS[@]}")
fi
BIN="$CARGO_TARGET_DIR/release"
WORK="$CARGO_TARGET_DIR/linux-package"
STAGE="$WORK/root"
rm -rf "$WORK"

# ---- stage an FHS tree (shared by every format) -------------------------------------------------
for bin in "${BINS[@]}"; do
  install -Dm755 "$BIN/$bin" "$STAGE/usr/bin/$bin"
  strip "$STAGE/usr/bin/$bin" 2>/dev/null || true
done
install -Dm644 "$HERE/$APP_ID.desktop" "$STAGE/usr/share/applications/$APP_ID.desktop"
for size in 512 256 128 64 48 32 16; do
  install -Dm644 "$ROOT/assets/icon/webcraft-$size.png" "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
done
mkdir -p "$STAGE/usr/share/doc/webcraft"
copy_docs "$STAGE/usr/share/doc/webcraft"

if command -v desktop-file-validate >/dev/null; then
  desktop-file-validate "$STAGE/usr/share/applications/$APP_ID.desktop"
fi

has() { local format="$1"; case " $FORMATS " in *" $format "*) return 0 ;; *) return 1 ;; esac; }

# ---- .tar.gz ------------------------------------------------------------------------------------
if has tar; then
  mkdir -p "$WORK/tar"
  cp -R "$STAGE/usr" "$WORK/tar/$BASENAME"
  tar -C "$WORK/tar" -czf "$DIST/$BASENAME.tar.gz" "$BASENAME"
  echo "wrote $DIST/$BASENAME.tar.gz"
fi

# ---- AppImage -----------------------------------------------------------------------------------
if has appimage; then
  APPIMAGETOOL_VERSION=1.9.1
  case "$ARCH" in
    x86_64) APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 ;;
    aarch64) APPIMAGETOOL_SHA256=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158 ;;
  esac
  # appimagetool otherwise fetches the unpinned type2-runtime `continuous` build and embeds it.
  APPIMAGE_RUNTIME_VERSION=20251108
  case "$ARCH" in
    x86_64) APPIMAGE_RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
    aarch64) APPIMAGE_RUNTIME_SHA256=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
  esac
  APPDIR="$WORK/WebCraft.AppDir"
  cp -R "$STAGE" "$APPDIR"
  # AppRun is a script, not a symlink: it installs the .desktop entry and icons into $XDG_DATA_HOME
  # before launching, so Wayland compositors can resolve the window's app_id to our icon.
  install -Dm755 "$HERE/AppRun" "$APPDIR/AppRun"
  cp "$HERE/$APP_ID.desktop" "$APPDIR/$APP_ID.desktop"
  cp "$ROOT/assets/icon/webcraft-512.png" "$APPDIR/$APP_ID.png"
  ln -s "$APP_ID.png" "$APPDIR/.DirIcon"

  TOOL="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
  if [[ -z "$TOOL" ]]; then
    TOOL="$CARGO_TARGET_DIR/appimagetool-$APPIMAGETOOL_VERSION-$ARCH.AppImage"
    if [[ ! -x "$TOOL" ]]; then
      download="$TOOL.download"
      curl --proto '=https' -fsSL -o "$download" \
        "https://github.com/AppImage/appimagetool/releases/download/$APPIMAGETOOL_VERSION/appimagetool-$ARCH.AppImage"
      verify_sha256 "$APPIMAGETOOL_SHA256" "$download"
      chmod 755 "$download"
      mv "$download" "$TOOL"
    fi
    verify_sha256 "$APPIMAGETOOL_SHA256" "$TOOL"
  fi
  RUNTIME="$CARGO_TARGET_DIR/appimage-runtime-$APPIMAGE_RUNTIME_VERSION-$ARCH"
  if [[ ! -f "$RUNTIME" ]]; then
    download="$RUNTIME.download"
    curl --proto '=https' -fsSL -o "$download" \
      "https://github.com/AppImage/type2-runtime/releases/download/$APPIMAGE_RUNTIME_VERSION/runtime-$ARCH"
    verify_sha256 "$APPIMAGE_RUNTIME_SHA256" "$download"
    mv "$download" "$RUNTIME"
  fi
  verify_sha256 "$APPIMAGE_RUNTIME_SHA256" "$RUNTIME"
  # Absolute, because appimagetool runs in $DIST below.
  OUT="$(cd "$DIST" && pwd)/$BASENAME$KIND.AppImage"
  APPDIR="$(cd "$APPDIR" && pwd)"
  TOOL="$(cd "$(dirname "$TOOL")" && pwd)/$(basename "$TOOL")"
  RUNTIME="$(cd "$(dirname "$RUNTIME")" && pwd)/$(basename "$RUNTIME")"
  # A .zsync left by an earlier run would hide a missing zsyncmake and describe another file.
  rm -f "$OUT.zsync"
  # Update information: AppImageUpdate and the like read it from the file and fetch only the blocks
  # that changed in a newer release, through the .zsync published next to each AppImage. `latest`
  # is the newest release that is not a pre-release, `latest-pre` the newest pre-release: every
  # alpha is one.
  REPO="${GITHUB_REPOSITORY:-n3xu5-art/webcraft}"
  CHANNEL=latest
  case "$VERSION" in *-*) CHANNEL=latest-pre ;; esac
  UPDATE_INFO="gh-releases-zsync|${REPO%%/*}|${REPO#*/}|$CHANNEL|webcraft-*-linux-$ARCH$KIND.AppImage.zsync"
  # Extract-and-run: works without FUSE (containers, CI). The output embeds the static runtime, so
  # users don't need libfuse2 either. With zsyncmake on the host appimagetool also writes the
  # .zsync, into its working directory, hence the cd.
  (cd "$DIST" && ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL" --no-appstream --runtime-file "$RUNTIME" -u "$UPDATE_INFO" "$APPDIR" "$OUT")
  echo "wrote $OUT"
  if [[ -s "$OUT.zsync" ]]; then
    echo "wrote $OUT.zsync"
  else
    warn "zsyncmake not found, so $OUT.zsync was not written; AppImage delta updates need it"
  fi
fi

# Smoke test: each shipped binary says its version (the editor answers before it opens a window).
for bin in "${BINS[@]}"; do
  "$STAGE/usr/bin/$bin" --version
done
echo "==> done"
ls -lh "$DIST"
