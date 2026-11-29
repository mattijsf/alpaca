#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The push gate: formatting, lints with warnings as errors, the docs' links, every test, that
# the C header and the Rust behind it name the same functions, and the shells' format and lints.
# The pre-push hook runs it (lefthook.yml); CI runs it only when started by hand.
set -eu
cd "$(dirname "$0")/.."
# rustup's toolchain, not another cargo on the PATH
export PATH="$HOME/.cargo/bin:$PATH"

# every crate of the workspace: the core's and the desktop shell, as they build here;
# tools/cross-check.sh lints them for the other systems
cargo fmt --all -- --check
cargo clippy --workspace --release --all-targets -- -D warnings
# the audio device every other system uses also builds on a Mac
if [ "$(uname)" = Darwin ]; then
    cargo clippy --release -p alpaca-core --features portable-output -- -D warnings
fi
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --quiet
# in release: with debug assertions the engine's own check stops two window tests (PLAN.md)
cargo test --workspace --release

# every function behind the C interface is in the header, and the other way round
tools/check-header.sh

# the Mac's shell: Apple's swift-format, which comes with Xcode
if command -v xcrun >/dev/null 2>&1 && xcrun --find swift-format >/dev/null 2>&1; then
    xcrun swift-format lint --strict -r apps/mac/Sources
fi

# the core and the desktop shell still compile for Windows and Linux, where zig is there to be
# their C compiler
if [ -n "${ZIG:-}" ] || command -v zig >/dev/null 2>&1; then
    tools/cross-check.sh
fi
echo "gate: passed"
