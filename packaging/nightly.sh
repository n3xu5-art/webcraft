#!/usr/bin/env bash
# Publish the downloads in a folder as a nightly, a GitHub pre-release at v<version>, with SHA256SUMS.txt beside
# them, and delete the nightlies older than the newest KEEP:
#
#   WEBCRAFT_VERSION=0.1.0-nightly.20261225 packaging/nightly.sh <folder>
#
# The words are docs/nightly.md's. It touches nothing but nightlies. Needs gh, with GH_TOKEN and GH_REPO.
set -euo pipefail
# shellcheck source=env.sh
. "$(dirname "${BASH_SOURCE[0]}")/env.sh"
cd "${1:?usage: packaging/nightly.sh <folder>}"
KEEP=14
[[ "$VERSION" == *-nightly.* ]] || { echo "error: $VERSION isn't a nightly's version" >&2; exit 1; }

# Published releases' tags, newest first: the nightlies, and the others.
releases="$(gh api "repos/$GH_REPO/releases?per_page=100" --jq '.[] | select(.draft | not) | .tag_name')"
nightlies="$(grep -e '-nightly\.' <<<"$releases" || true)"
steady="$(grep -v -e '-nightly\.' <<<"$releases" | head -n 1 || true)"
last="$(head -n 1 <<<"$nightlies")"

rm -f SHA256SUMS.txt
sha256sum -- * >SHA256SUMS.txt
cat SHA256SUMS.txt

{
  echo "**An automatic build of the newest code.** Its checks passed and a machine opened every download, but no person has tried it.${steady:+ For something steadier, take [$steady](https://github.com/$GH_REPO/releases/tag/$steady).}"
  if [ "${APPLE_SILICON-yes}" != yes ]; then
    echo
    echo "GitHub had no Apple silicon Mac free in 3 tries, so the Mac download was opened on an Intel Mac only."
  fi
  echo
  echo "Commit [\`${WEBCRAFT_BUILD_SHA:0:7}\`](https://github.com/$GH_REPO/commit/$WEBCRAFT_BUILD_SHA).${last:+ [What changed since the last nightly](https://github.com/$GH_REPO/compare/$last...v$VERSION).}"
  echo
  sed -n '/<!-- notes -->/,/<!-- \/notes -->/p' "$ROOT/docs/nightly.md" | sed '1d;$d'
} >"$RUNNER_TEMP/nightly-notes.md"

gh release create "v$VERSION" --prerelease --latest=false --target "$WEBCRAFT_BUILD_SHA" \
  --title "WebCraft nightly, $WEBCRAFT_BUILD_DATE" --notes-file "$RUNNER_TEMP/nightly-notes.md" -- *

# This one, and the KEEP - 1 before it, stay.
tail -n "+$KEEP" <<<"$nightlies" | while read -r old; do
  if [[ "$old" == v*-nightly.* ]]; then gh release delete "$old" --cleanup-tag --yes; fi
done
