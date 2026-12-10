#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Verifies that production builds (--no-default-features) compile cleanly across the desktop
# and mobile Rust crates and leave out the development synthesizer (`alpaca-dev-synth`).
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

echo "verify-prod: checking Rust crates without dev-music..."
cargo check --release --no-default-features -p alpaca-app -p alpaca-mobile
cargo build --release --no-default-features -p alpaca-desktop -p alpaca-mobile-ffi

case "$(uname -s)" in
    Darwin)
        desktop_bin="target/release/alpaca"
        mobile_lib="target/release/libalpaca_mobile_ffi.dylib"
        ;;
    Linux)
        desktop_bin="target/release/alpaca"
        mobile_lib="target/release/libalpaca_mobile_ffi.so"
        ;;
    MINGW* | MSYS* | CYGWIN*)
        desktop_bin="target/release/alpaca.exe"
        mobile_lib="target/release/alpaca_mobile_ffi.dll"
        ;;
    *)
        echo "verify-prod: unsupported host OS $(uname -s)" >&2
        exit 1
        ;;
esac

check_no_dev_synth() {
    local artifact="$1"
    if [[ ! -f "$artifact" ]]; then
        echo "verify-prod: missing artifact $artifact" >&2
        exit 1
    fi
    if command -v nm >/dev/null 2>&1; then
        if grep -qi "alpaca_dev_synth" < <(nm -g "$artifact" 2>/dev/null); then
            echo "verify-prod: $artifact exports alpaca_dev_synth symbols" >&2
            exit 1
        fi
    fi
    if command -v strings >/dev/null 2>&1; then
        if grep -q "alpaca_dev_synth" < <(strings "$artifact"); then
            echo "verify-prod: $artifact still embeds alpaca_dev_synth strings" >&2
            exit 1
        fi
    fi
    echo "verify-prod: OK $artifact (no alpaca_dev_synth)"
}

check_no_dev_synth "$desktop_bin"
check_no_dev_synth "$mobile_lib"
echo "verify-prod: passed"
