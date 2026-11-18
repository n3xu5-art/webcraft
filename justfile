# The gate is `cargo xtask ci` (the Craft apps' convention); `just check` runs the same thing.

default: check

check:
    cargo xtask ci
