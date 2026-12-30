#!/usr/bin/env bash
# Get the public web page ready: unpack the newest release's browser version into a folder, for a host of static files.
#
#   packaging/web/page.sh <folder>
#
# Prints `ready=true` when the folder can be published, and `pages=on` when GitHub Pages is on for this repository and takes its pages from a
# workflow. It publishes nothing (.github/workflows/web-page.yml does, docs in HOSTING.md). Needs gh, with GH_TOKEN and GH_REPO.
set -euo pipefail
OUT="${1:?usage: packaging/web/page.sh <folder>}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
# Shown on the run's own page.
say() { echo "::notice::$*" >&2; }

# "workflow", "legacy" (from a branch), or not there: 404 says that Pages is off. Any other error is one.
if type="$(gh api "repos/$GH_REPO/pages" --jq .build_type 2>"$WORK/error")"; then
  if [ "$type" = workflow ]; then
    echo "pages=on"
  else
    echo "pages=off"
    say "GitHub Pages is on, but its source is a branch. Choose GitHub Actions: Settings, Pages, Source."
  fi
elif grep -q "HTTP 404" "$WORK/error"; then
  echo "pages=off"
  say "GitHub Pages is off, so nothing is published. Nova turns it on: Settings, Pages, Source, GitHub Actions."
else
  cat "$WORK/error" >&2
  exit 1
fi

# The published releases that have a browser version, newest first.
list="$(gh api "repos/$GH_REPO/releases?per_page=30" --jq '[.[] | select(.draft | not) | select(any(.assets[]; .name | test("^webcraft-web-.*[.]zip$")))]
  | sort_by(.published_at) | reverse | .[].tag_name')"
[ -n "$list" ] || { echo "error: no release has a browser version" >&2; exit 1; }
mapfile -t tags <<<"$list"

# Unpacks a release's browser version into $WORK/<tag>, once this repository's own Release workflow is known to have built it on main.
unpack() {
  gh release download "$1" --pattern 'webcraft-web-*.zip' --dir "$WORK/$1.zips"
  gh attestation verify "$WORK/$1.zips"/webcraft-web-*.zip --repo "$GH_REPO" --signer-workflow "$GH_REPO/.github/workflows/release.yml" \
    --source-ref refs/heads/main >&2
  unzip -q "$WORK/$1.zips"/webcraft-web-*.zip -d "$WORK/$1.files"
  mv "$WORK/$1.files"/webcraft-web-* "$WORK/$1"
  (cd "$WORK/$1" && sha256sum --quiet -c SHA256SUMS.txt >&2)
}

unpack "${tags[0]}"
new="$WORK/${tags[0]}"
# The page says what the browser version can't do. A build from before it did is never made public.
if ! grep -q 'id="webcraft_limits"' "$new/index.html"; then
  echo "ready=false"
  say "The newest release, ${tags[0]}, is from before the page said what it can't do. So nothing is published. The next nightly has the words."
  exit 0
fi
# What a visitor needs, with the licences. The rest is for people who host the zip, and GitHub Pages doesn't read the header rules.
rm -f "$new"/{_headers,.htaccess,HOSTING.md,README.md,SHA256SUMS.txt}

# A browser can keep the last index.html for ten minutes (GitHub Pages sets that), and it names the last build's files: they stay for one more build.
if [ "${#tags[@]}" -gt 1 ]; then
  unpack "${tags[1]}"
  old="$WORK/${tags[1]}"
  cp --update=none "$old"/webcraft-web-*.js "$old"/webcraft-web-*_bg.wasm "$new/"
  if [ -d "$old/snippets" ]; then mkdir -p "$new/snippets" && cp -R --update=none "$old/snippets/." "$new/snippets/"; fi
fi

mkdir -p "$OUT"
cp -R "$new/." "$OUT/"
echo "ready=true"
say "ready: the browser version of ${tags[0]} ($(du -sh "$OUT" | cut -f1))"
