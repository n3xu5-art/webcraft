#!/usr/bin/env bash
# Build the browser version and zip it:  dist/release/webcraft-web-<version>.zip
#
# Usage: packaging/web/package.sh [--skip-build]
#
# Needs: trunk (cargo install trunk --locked), the wasm32-unknown-unknown target, and zip. The zip holds a
# self-contained static site in webcraft-web-<version>/ that works from any URL path and inside an <iframe>.
# Hosting notes: packaging/web/HOSTING.md.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
HERE="$ROOT/packaging/web"
# The version lives in one place: [workspace.package] version in the root Cargo.toml.
VERSION="$(awk '/^\[/ { in_pkg = ($0 == "[workspace.package]"); next } in_pkg && $1 == "version" { gsub(/"/, "", $3); print $3; exit }' "$ROOT/Cargo.toml")"
[[ -n "$VERSION" ]] || { echo "error: no [workspace.package] version in $ROOT/Cargo.toml" >&2; exit 1; }
DIST="${DIST:-$ROOT/dist/release}"
SITE="$ROOT/dist/web"
mkdir -p "$DIST"

if [[ "${1:-}" != "--skip-build" ]]; then
  command -v trunk >/dev/null || { echo "error: trunk not found (cargo install trunk --locked)" >&2; exit 1; }
  command -v zip >/dev/null || { echo "error: zip not found" >&2; exit 1; }
  rm -rf "$SITE"
  # --dist/--public-url here, so the output doesn't depend on Trunk.toml (which agrees: public_url = "./").
  (cd "$ROOT/apps/webcraft-web" && trunk build --release --locked --dist "$SITE" --public-url ./)
fi

[[ -f "$SITE/index.html" ]] || { echo "error: $SITE/index.html missing; run without --skip-build" >&2; exit 1; }
# Paths must be relative so the site works under any prefix.
if grep -Eq '(src|href)="/[^/]' "$SITE/index.html"; then
  echo "error: $SITE/index.html has root-absolute URLs; it would break when served from a sub-path" >&2
  exit 1
fi
# Hosts that refuse files over 25 MiB (Cloudflare Pages, Workers static assets) can't take a bigger one.
for wasm in "$SITE"/*.wasm; do
  size=$(stat -c %s "$wasm")
  if (( size > 24 * 1024 * 1024 )); then
    echo "error: $wasm is $size bytes, over the 24 MiB limit hosts with a 25 MiB file limit need" >&2
    exit 1
  fi
done

NAME="webcraft-web-$VERSION"
WORK="$ROOT/dist/web-package"
rm -rf "$WORK"
mkdir -p "$WORK/$NAME"
cp -R "$SITE/." "$WORK/$NAME/"
rm -f "$WORK/$NAME/.trunk-lock"
# Sample server configs (MIME type, caching, compression); harmless where unused.
cp "$HERE/_headers" "$HERE/.htaccess" "$WORK/$NAME/"
cp "$HERE/HOSTING.md" "$WORK/$NAME/HOSTING.md"
for f in README.md LICENSE-MIT LICENSE-APACHE ATTRIBUTION.md; do
  if [[ -f "$ROOT/$f" ]]; then cp "$ROOT/$f" "$WORK/$NAME/"; fi
done
# Checksums of every file in the package.
(cd "$WORK/$NAME" && find . -type f ! -name SHA256SUMS.txt -printf '%P\n' | LC_ALL=C sort | xargs sha256sum > SHA256SUMS.txt)
rm -f "$DIST/$NAME.zip"
(cd "$WORK" && zip -qr9 "$DIST/$NAME.zip" "$NAME")
echo "wrote $DIST/$NAME.zip"
ls -lh "$DIST/$NAME.zip"
