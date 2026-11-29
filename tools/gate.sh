#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The push gate: formatting, lints with warnings as errors, the docs' links, every test, that
# the C header and the Rust behind it name the same functions, the shells' format and lints,
# that each crate keeps to its place (tools/layers.txt), what we depend on, spelling, and
# what the app costs (tools/budgets.txt).
# The pre-push hook runs it (lefthook.yml); CI runs it only when started by hand. A check
# whose tool is not installed is skipped and named; tools/setup.sh installs them.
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
    cargo clippy --release -p alpaca-app --features portable-output -- -D warnings
fi
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --quiet
# in release: with debug assertions the engine's own check stops two window tests (PLAN.md)
if cargo nextest --version >/dev/null 2>&1; then
    cargo nextest run --workspace --release --no-tests=pass
    # the examples in the docs, which nextest leaves to cargo
    cargo test --workspace --release --doc --quiet
else
    echo "gate: cargo-nextest is not installed: the tests run with cargo test"
    cargo test --workspace --release
fi

# each crate depends only on what tools/layers.txt lets it, and the crates meant for every
# system build for the browser and for Android
tools/check-crates.py
tools/sizes.sh

# what the workspace depends on: nothing unused, no known vulnerability, licenses that go
# with ours, crates from where we expect them
missing=""
if command -v cargo-machete >/dev/null 2>&1; then cargo machete; else missing="$missing cargo-machete"; fi
if command -v cargo-deny >/dev/null 2>&1; then cargo deny check; else missing="$missing cargo-deny"; fi
if command -v typos >/dev/null 2>&1; then typos; else missing="$missing typos"; fi
if command -v shellcheck >/dev/null 2>&1; then
    shellcheck tools/*.sh core/ffi/build.sh
else
    missing="$missing shellcheck"
fi
# one layout for the scripts, the TOML files and the workflow
if command -v shfmt >/dev/null 2>&1; then
    shfmt -d tools/*.sh core/ffi/build.sh
else
    missing="$missing shfmt"
fi
if command -v taplo >/dev/null 2>&1; then
    taplo fmt --check 2>/dev/null
else
    missing="$missing taplo"
fi
if command -v actionlint >/dev/null 2>&1; then
    actionlint .github/workflows/desktop-ci.yml
else
    missing="$missing actionlint"
fi
if [ -n "$missing" ]; then
    echo "gate: not installed, so not checked:$missing (tools/setup.sh)"
fi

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
# what the app costs, against tools/budgets.txt; an overloaded machine is not judged
tools/budget.py

echo "gate: passed"
