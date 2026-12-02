#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The slower checks, run by hand and before a release; the gate does not run them.
#
#   tools/deep.sh                  coverage against tools/coverage.txt, and each crate's
#                                  public surface written to its api.txt
#   tools/deep.sh mutants <crate>  changes the crate's code a piece at a time and lists the
#                                  changes no test noticed (slow: minutes to hours)
#   tools/deep.sh udeps            dependencies no code uses, checked exactly
#
# The surface and udeps need the nightly toolchain beside the stable one
# (`rustup toolchain install nightly --profile minimal`); tools/setup.sh has the rest.
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

# every crate of the core
crates="alpaca-dsp alpaca-sources alpaca-tags alpaca-library alpaca-shelves alpaca-browse alpaca-player alpaca-audio alpaca-ui alpaca-skin alpaca-app"

surface() {
    for crate in $crates; do
        folder="core/${crate#alpaca-}"
        # only what is ours: no blanket or auto trait lines
        cargo public-api -p "$crate" -sss >"$folder/api.txt"
        echo "deep: $folder/api.txt has $(wc -l <"$folder/api.txt" | tr -d ' ') lines"
    done
    echo "deep: git diff shows what the public surface gained or lost"
}

case "${1:-}" in
    "")
        tools/coverage.py
        surface
        ;;
    surface) surface ;;
    mutants)
        crate="${2:?deep.sh mutants <crate>}"
        cargo mutants -p "$crate" --test-tool nextest -- --release
        ;;
    udeps) cargo +nightly udeps --workspace --all-targets --release ;;
    *)
        sed -n '3,14p' "$0"
        exit 2
        ;;
esac
