# The gate is `cargo xtask ci` (the Craft apps' convention); `just check` runs the same thing, wasm32 check included.

default: check

check:
    cargo xtask ci

# The core crates built for the browser (WC-18a1). `just check` runs it too, as a step of `cargo xtask ci`.
check-wasm:
    cargo xtask check-wasm

# The Blueprint preset's demo fonts (OFL-1.1, from google/fonts at a pinned commit, each checked
# against its git blob hash) into presets/blueprint/demo/fonts/, which is gitignored: font files
# don't live in this repository (house rule 3).
preset-fonts:
    #!/usr/bin/env bash
    set -euo pipefail
    commit=5026800714d07231937d92eb4cceabf06e05d74e
    out=presets/blueprint/demo/fonts
    mkdir -p "$out"
    while read -r path blob; do
        name="${path#ofl/}"; name="${name//\//-}"
        case "$name" in *-OFL.txt) ;; *) name="${path##*/}" ;; esac
        curl -fsSL --proto '=https' "https://raw.githubusercontent.com/google/fonts/$commit/$path" -o "$out/$name.part"
        got=$(git hash-object "$out/$name.part")
        if [ "$got" != "$blob" ]; then rm -f "$out/$name.part"; echo "$path: hash $got, expected $blob" >&2; exit 1; fi
        mv "$out/$name.part" "$out/$name"
    done <<'LIST'
    ofl/barlow/Barlow-Regular.ttf bb3faec4e243e812b288fbfb9235b12ea781eee4
    ofl/barlow/Barlow-Medium.ttf d546e7a376da63b119bfbf67bc3e8bdee0172316
    ofl/barlow/Barlow-SemiBold.ttf 7c974a4aa67c689a4b2a844b48f624cb4eeaa6bd
    ofl/barlowcondensed/BarlowCondensed-SemiBold.ttf 9df66576492bee4bd0559066825472808fa98adc
    ofl/barlowcondensed/BarlowCondensed-Bold.ttf 9e480f467d703009e3abfce290b2ec2b7d24e188
    ofl/ibmplexmono/IBMPlexMono-Medium.ttf 33c546f68b6007a45a3f10e845523abb2db25399
    ofl/sairastencilone/SairaStencilOne-Regular.ttf f8382fea0af9e5ae18224286bdae123433c4f41d
    ofl/barlow/OFL.txt 2f22ba6ca4dbc12145ae40b14c3368f387cba0e2
    ofl/barlowcondensed/OFL.txt 2f22ba6ca4dbc12145ae40b14c3368f387cba0e2
    ofl/ibmplexmono/OFL.txt c35c4c618fab33da8695177b3a6cefe0810b7b28
    ofl/sairastencilone/OFL.txt 073d4bd248574b6bda346d30aa77d5637ba9e6e0
    LIST
    echo "fonts in $out"
