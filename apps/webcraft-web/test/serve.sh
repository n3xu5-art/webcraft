#!/usr/bin/env bash
# Serve the built web app (dist/web, from `trunk build`) with the test host beside it:
#   http://127.0.0.1:8772/test/?sample    opens sample.webcraft in the app, as a page host would
# Needs python3 for the static file server only.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
site="$here/../../../dist/web"
[[ -f "$site/index.html" ]] || { echo "error: $site/index.html missing; run trunk build --release in apps/webcraft-web first" >&2; exit 1; }
mkdir -p "$site/test"
cp "$here/index.html" "$here/sample.webcraft" "$site/test/"
cd "$site" && exec python3 -m http.server 8772 --bind 127.0.0.1
