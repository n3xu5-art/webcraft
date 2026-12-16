# shellcheck shell=bash
# Shared setup for the packaging scripts. Source it: `. "$(dirname "$0")/../env.sh"`.
#
# Adapted from storytold/figcraft e01da4b (packaging/env.sh). The suite's shared release workflow
# (storytold/craft-common-actions release.yml) reads the `VERSION="${WEBCRAFT_VERSION:-` line below to
# learn this app's variable prefix, and exports WEBCRAFT_VERSION, WEBCRAFT_BUILD_DATE and
# WEBCRAFT_BUILD_SHA before it calls the packaging scripts: keep that line's shape.
#
# Exports:
#   ROOT                  workspace root
#   VERSION               [workspace.package] version from Cargo.toml (override: WEBCRAFT_VERSION)
#   DIST                  output directory for release artifacts (default: $ROOT/dist/release)
#   WEBCRAFT_BUILD_SHA    git commit the build is from
#   WEBCRAFT_GIT_REV      the same commit, under the name crates/export/build.rs reads
#   WEBCRAFT_BUILD_DATE   UTC build date, YYYY-MM-DD
#   CARGO_TARGET_DIR      cargo's target dir (default: $ROOT/target)
# Sets (not exported):
#   BINS                  the binaries to build and ship: webcraft and webcraft-cli
#   CARGO_PKGS            `-p <bin>` arguments for cargo build

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export ROOT

# The version lives in exactly one place: `[workspace.package] version` in the root Cargo.toml.
# (`cargo xtask version` prints the same thing; awk avoids compiling xtask here.)
workspace_version() {
  awk '
    /^\[/ { in_pkg = ($0 == "[workspace.package]") ; next }
    in_pkg && $1 == "version" { gsub(/[" ]/, "", $3); print $3; exit }
  ' "$ROOT/Cargo.toml"
  return $?
}

VERSION="${WEBCRAFT_VERSION:-$(workspace_version)}"
if [[ -z "$VERSION" ]]; then
  echo "error: could not read [workspace.package] version from $ROOT/Cargo.toml" >&2
  exit 1
fi
export VERSION

DIST="${DIST:-$ROOT/dist/release}"
mkdir -p "$DIST"
export DIST

if [[ -z "${WEBCRAFT_BUILD_SHA:-}" ]]; then
  WEBCRAFT_BUILD_SHA="$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || true)"
fi
export WEBCRAFT_BUILD_SHA
# One variable carries the commit: crates/export/build.rs reads WEBCRAFT_GIT_REV (and WEBCRAFT_BUILD_SHA).
if [[ -n "$WEBCRAFT_BUILD_SHA" ]]; then export WEBCRAFT_GIT_REV="$WEBCRAFT_BUILD_SHA"; fi
export WEBCRAFT_BUILD_DATE="${WEBCRAFT_BUILD_DATE:-$(date -u +%Y-%m-%d)}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"

# The editor, and the command line next to it.
BINS=(webcraft webcraft-cli)
CARGO_PKGS=()
for _bin in "${BINS[@]}"; do CARGO_PKGS+=(-p "$_bin"); done
unset _bin

# Emit a GitHub Actions warning (plain stderr outside Actions).
warn() {
  if [[ -n "${GITHUB_ACTIONS:-}" ]]; then echo "::warning::$*"; else echo "warning: $*" >&2; fi
  return 0
}

# Run a command up to five times, 15 s apart: for steps that fail now and then for reasons outside
# the build (hdiutil on a busy runner).
retry() {
  local attempt
  for attempt in 1 2 3 4 5; do
    "$@" && return 0
    [[ "$attempt" = 5 ]] || { echo "retrying ($attempt/5): $*" >&2; sleep 15; }
  done
  return 1
}

# Copy the licence and readme files that exist into a package directory.
copy_docs() {
  local dest="$1" f
  for f in README.md LICENSE LICENSE-MIT LICENSE-APACHE NOTICE ATTRIBUTION.md; do
    if [[ -f "$ROOT/$f" ]]; then cp "$ROOT/$f" "$dest/"; fi
  done
  return $?
}

# Portable SHA-256 of a file (prints just the hash).
sha256() {
  local file="$1"
  if command -v sha256sum >/dev/null; then sha256sum "$file" | cut -d' ' -f1; else shasum -a 256 "$file" | cut -d' ' -f1; fi
  return $?
}
