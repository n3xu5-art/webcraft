#!/usr/bin/env bash
# What the release workflow should build, as lines for $GITHUB_OUTPUT:
#
#   go=true|false    whether to build at all
#   version=...      a nightly's version; empty for any other build
#
# With NIGHTLY=true, go is true only when no nightly was made of this commit yet. With NIGHTLY=try, for a pull
# request, it is always true, with a nightly's version. Otherwise it is always true. Needs gh, with GH_TOKEN and
# GH_REPO, and GITHUB_SHA.
set -euo pipefail
# shellcheck source=env.sh
. "$(dirname "${BASH_SOURCE[0]}")/env.sh"

skip() { echo "::notice::No nightly: $*" >&2; printf 'go=false\nversion=\n'; exit 0; }

version="${VERSION%%-*}-nightly.${WEBCRAFT_BUILD_DATE//-/}"
case "${NIGHTLY:-false}" in
  true) ;;
  try) printf 'go=true\nversion=%s\n' "$version"; exit 0 ;;
  *) printf 'go=true\nversion=\n'; exit 0 ;;
esac

nightlies="$(gh api "repos/$GH_REPO/releases?per_page=100" --jq '.[] | select(.tag_name | test("-nightly\\.")) | "\(.tag_name) \(.target_commitish)"')"
if grep -q " $GITHUB_SHA\$" <<<"$nightlies"; then skip "nothing has changed on main since the last one."; fi

# A second one on the same day is .2.
first="$version"
again=1
while grep -qF "v$version " <<<"$nightlies"; do
  again=$((again + 1))
  version="$first.$again"
done
printf 'go=true\nversion=%s\n' "$version"
