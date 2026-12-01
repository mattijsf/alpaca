#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Installs the tools the gate and the deeper checks call, once after cloning. On a Mac they
# come from Homebrew, ready built; elsewhere cargo builds them. Without them the gate still
# runs: it skips the check a missing tool would make and says so.
#
# For the gate:
#   cargo-nextest      runs the tests, each in its own process
#   cargo-deny         known vulnerabilities, licenses and sources of what we depend on
#   cargo-machete      dependencies a Cargo.toml names and no source uses
#   typos              spelling
#   taplo              the layout of TOML files
#   shfmt, with shellcheck, for the scripts in tools/
#   actionlint         the workflow file
# For tools/deep.sh and tools/coverage.py:
#   cargo-llvm-cov     says which lines the tests reach
#   cargo-mutants      changes the code and says which changes no test noticed
#   cargo-public-api   a crate's public surface as text (needs the nightly toolchain)
#   cargo-udeps        unused dependencies, exactly (needs the nightly toolchain)
set -eu
export PATH="$HOME/.cargo/bin:$PATH"
if command -v brew >/dev/null 2>&1; then
    brew install cargo-nextest cargo-llvm-cov cargo-deny typos-cli taplo shellcheck shfmt actionlint \
        cargo-mutants cargo-public-api cargo-udeps
else
    cargo install --locked cargo-nextest cargo-llvm-cov cargo-deny typos-cli taplo-cli \
        cargo-mutants cargo-public-api cargo-udeps
    echo "setup.sh: install shellcheck, shfmt and actionlint with the system's package manager"
fi
cargo install --locked cargo-machete
rustup component add llvm-tools-preview
rustup toolchain install nightly --profile minimal
rustup target add wasm32-unknown-unknown aarch64-linux-android x86_64-linux-android
# the Android app builds the core for the phone with it (apps/android/core/shared)
cargo install --locked cargo-ndk
