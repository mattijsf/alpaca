#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Makes the Mac's app icon, apps/mac/Resources/AppIcon.icns, from Alpaca's icon
# (apps/mac/icon/alpaca.svg), core/resources/icon.png, which the app shows on its windows
# on Windows and Linux, and apps/desktop/windows/alpaca.ico, which tools/build-windows.sh
# puts in the program's file. Run it after the drawing changes; what it makes is committed.
# It needs Xcode's tools and python3.
set -eu
cd "$(dirname "$0")/.."
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
swift tools/icon.swift apps/mac/icon/alpaca.svg "$work/icon.png"
set="$work/AppIcon.iconset"
mkdir "$set"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$work/icon.png" --out "$set/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "$work/icon.png" --out "$set/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$set" -o apps/mac/Resources/AppIcon.icns
sips -z 128 128 "$work/icon.png" --out core/resources/icon.png >/dev/null

# the icon of the program's file on Windows: an .ico is a list of sizes, then each as a PNG
for size in 16 24 32 48 64 256; do
    sips -z "$size" "$size" "$work/icon.png" --out "$work/ico-$size.png" >/dev/null
done
python3 - "$work" apps/desktop/windows/alpaca.ico <<'PY'
import struct
import sys

sizes = [16, 24, 32, 48, 64, 256]
pngs = [open(f"{sys.argv[1]}/ico-{size}.png", "rb").read() for size in sizes]
head = struct.pack("<HHH", 0, 1, len(sizes))
at = len(head) + 16 * len(sizes)
for size, png in zip(sizes, pngs):
    head += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(png), at)
    at += len(png)
open(sys.argv[2], "wb").write(head + b"".join(pngs))
PY
echo "apps/mac/Resources/AppIcon.icns, core/resources/icon.png and apps/desktop/windows/alpaca.ico"
