#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Lists the Rust files of the workspace longer than 800 lines, the longest first. A long
# file is most often two things in one; this only says so, it fails nothing.
set -eu
cd "$(dirname "$0")/.."
long="$(find core apps/desktop/src -name '*.rs' -not -path '*/target/*' -exec wc -l {} + |
    awk '$2 != "total" && $1 > 800 { printf "  %5d  %s\n", $1, $2 }' | sort -rn)"
if [ -n "$long" ]; then
    echo "sizes: files over 800 lines, to split when next worked on:"
    echo "$long"
else
    echo "sizes: no file over 800 lines"
fi
