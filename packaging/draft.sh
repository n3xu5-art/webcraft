#!/usr/bin/env bash
# Put the downloads in a folder into a DRAFT GitHub release at v<version>, with SHA256SUMS.txt beside them:
#
#   packaging/draft.sh <folder>
#
# The words come from docs/releases/<version>.md. Run again for the same version, it replaces the
# draft's files and leaves its words alone, since someone may have edited them on GitHub. It never
# publishes, and refuses to touch a version that is published. Needs gh, with GH_TOKEN and GH_REPO.
set -euo pipefail
# shellcheck source=env.sh
. "$(dirname "${BASH_SOURCE[0]}")/env.sh"
cd "${1:?usage: packaging/draft.sh <folder>}"

TAG="v$VERSION"
NOTES="$ROOT/docs/releases/$VERSION.md"
[[ -f "$NOTES" ]] || { echo "error: no release notes at $NOTES" >&2; exit 1; }

rm -f SHA256SUMS.txt
sha256sum -- * >SHA256SUMS.txt
cat SHA256SUMS.txt

if draft="$(gh release view "$TAG" --json isDraft --jq .isDraft 2>/dev/null)"; then
  [[ "$draft" = true ]] || { echo "error: $TAG is already published; set a new version (cargo xtask version set)" >&2; exit 1; }
  gh release edit "$TAG" --draft --target "$WEBCRAFT_BUILD_SHA"
  gh release upload "$TAG" --clobber -- *
else
  prerelease=()
  case "$VERSION" in *-*) prerelease=(--prerelease) ;; esac
  gh release create "$TAG" --draft "${prerelease[@]}" --target "$WEBCRAFT_BUILD_SHA" --title "WebCraft $VERSION" --notes-file "$NOTES" -- *
fi
