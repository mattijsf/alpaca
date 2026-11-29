#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Installs the tools the gate and the deeper checks call, once after cloning. On a Mac they
# come from Homebrew, ready built; elsewhere cargo builds them. Without them the gate still
# runs: it skips the check a missing tool would make and says so.
#
#   cargo-nextest    runs the tests, each in its own process
#   cargo-llvm-cov   says which lines the tests reach (tools/coverage.sh)
#   cargo-deny       known vulnerabilities, licenses and sources of what we depend on
#   cargo-machete    dependencies a Cargo.toml names and no source uses
#   typos            spelling
#   taplo            the layout of TOML files
#   shfmt and shellcheck, for the scripts in tools/
#   actionlint       the workflow files
set -eu
export PATH="$HOME/.cargo/bin:$PATH"
if command -v brew >/dev/null 2>&1; then
    brew install cargo-nextest cargo-llvm-cov cargo-deny typos-cli taplo shellcheck shfmt actionlint
else
    cargo install --locked cargo-nextest cargo-llvm-cov cargo-deny typos-cli taplo-cli
    echo "setup.sh: install shellcheck, shfmt and actionlint with the system's package manager"
fi
cargo install --locked cargo-machete
rustup component add llvm-tools-preview
rustup target add wasm32-unknown-unknown aarch64-linux-android
