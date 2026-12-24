#!/usr/bin/env bash
# Give this checkout a nightly's version, so that the files' names, `--version` and Help › About all say so:
#
#   packaging/nightly-version.sh 0.1.0-nightly.20261225
#
# For a CI checkout: it edits Cargo.toml and Cargo.lock and commits nothing. (`cargo xtask version set` does the
# same, but would compile xtask on every machine first.)
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
new="${1:?usage: packaging/nightly-version.sh <version>}"
[[ "$new" =~ ^[0-9]+\.[0-9]+\.[0-9]+-nightly\.[0-9]{8}(\.[0-9]+)?$ ]] || { echo "error: $new isn't a nightly's version" >&2; exit 1; }
# shellcheck source=env.sh
old="$(. packaging/env.sh && echo "$VERSION")"
# In Cargo.lock only this workspace's own crates have this version. On Windows git checks lines out with a \r.
OLD="$old" NEW="$new" perl -pi -e 's/^version = "\Q$ENV{OLD}\E"(\r?)$/version = "$ENV{NEW}"$1/' Cargo.toml Cargo.lock
grep -qF "version = \"$new\"" Cargo.toml || { echo "error: the version in Cargo.toml wasn't set" >&2; exit 1; }
echo "$old is now $new"
