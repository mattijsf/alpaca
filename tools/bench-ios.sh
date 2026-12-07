#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Records a repeatable Instruments trace (Animation Hitches or Time Profiler) against
# Alpaca on a connected iOS device via `xcrun xctrace`.
#
#   tools/bench-ios.sh --device <name-or-udid>
#   tools/bench-ios.sh --device "Mattijs's iPhone" --template "Time Profiler" --seconds 20
#   tools/bench-ios.sh --list-devices
set -euo pipefail
cd "$(dirname "$0")/.."

device=""
template="Animation Hitches"
seconds="15"
bundle_id="nl.mattix.alpaca.ios"
out=""
list_only=0

usage() {
    sed -n '3,10p' "$0" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --device)
            device="${2:-}"
            shift 2
            ;;
        --template)
            template="${2:-}"
            shift 2
            ;;
        --seconds)
            seconds="${2:-}"
            shift 2
            ;;
        --bundle-id)
            bundle_id="${2:-}"
            shift 2
            ;;
        --out)
            out="${2:-}"
            shift 2
            ;;
        --list-devices)
            list_only=1
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            echo "bench-ios.sh: unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

if ! command -v xcrun >/dev/null 2>&1; then
    echo "bench-ios.sh: xcrun not found (Xcode command line tools required)" >&2
    exit 1
fi

if [[ "$list_only" -eq 1 ]]; then
    xcrun xctrace list devices
    exit 0
fi

if [[ -z "$device" ]]; then
    echo "bench-ios.sh: --device <name-or-udid> is required (run --list-devices to inspect)" >&2
    exit 1
fi

if [[ -z "$out" ]]; then
    stamp="$(date +%Y%m%d-%H%M%S)"
    slug="$(printf '%s' "$template" | tr '[:upper:] ' '[:lower:]-')"
    mkdir -p target/bench-ios
    out="target/bench-ios/${slug}-${stamp}.trace"
fi

echo "bench-ios: recording '$template' on '$device' for ${seconds}s ($bundle_id) -> $out"
xcrun xctrace record \
    --template "$template" \
    --device "$device" \
    --time-limit "${seconds}s" \
    --output "$out" \
    --attach "$bundle_id"

echo "bench-ios: saved trace to $out"
echo "bench-ios: open in Instruments with: open \"$out\""
