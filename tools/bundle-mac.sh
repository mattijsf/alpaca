#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Makes the Mac's app, target/Alpaca.app, from the desktop shell: the program, what comes
# with it (core/resources), the Milkdrop engine when it was built (vis/build-projectm.sh),
# the icon and apps/mac/Info.plist, signed for this Mac only. The program is built for
# this Mac's processor.
#
#   tools/bundle-mac.sh         target/Alpaca.app
#   tools/bundle-mac.sh --prod  target/Alpaca.app without the dev-music synthesizer
#   tools/bundle-mac.sh --dev   target/Alpaca Dev.app, with an id of its own, to run beside
#                               the app in use; give it its own HOME as well, or it reads
#                               and writes the same settings
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

name="Alpaca"
id="nl.mattix.alpaca.mac"
prod="${PROD:-0}"
for arg in "$@"; do
    case "$arg" in
        --dev)
            name="Alpaca Dev"
            id="nl.mattix.alpaca.desktop.dev"
            ;;
        --prod)
            prod=1
            ;;
        *)
            echo "bundle-mac.sh: unknown option: $arg" >&2
            exit 1
            ;;
    esac
done

if [ "$prod" = "1" ]; then
    cargo build --release --no-default-features -p alpaca-desktop
else
    cargo build --release -p alpaca-desktop
fi
app="target/$name.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/alpaca "$app/Contents/MacOS/alpaca"
cp apps/mac/Resources/AppIcon.icns "$app/Contents/Resources/"
cp -R core/resources/skins core/resources/fonts core/resources/wasabi core/resources/plugins \
    "$app/Contents/Resources/"
cp apps/mac/Info.plist "$app/Contents/Info.plist"
# the Milkdrop engine, when vis/build-projectm.sh has built it
if [ -f vis/lib/libprojectM-4.dylib ]; then
    mkdir -p "$app/Contents/Frameworks"
    cp vis/lib/libprojectM-4.dylib "$app/Contents/Frameworks/"
fi
# the version is the workspace's
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
plist="$app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $version" "$plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $id" "$plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleName $name" "$plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleDisplayName $name" "$plist"
if [ -n "${SIGN_IDENTITY:-}" ]; then
    if [ -f "$app/Contents/Frameworks/libprojectM-4.dylib" ]; then
        codesign --force --options runtime --timestamp \
            --sign "$SIGN_IDENTITY" "$app/Contents/Frameworks/libprojectM-4.dylib"
    fi
    codesign --force --options runtime --timestamp \
        --entitlements apps/mac/Entitlements.plist \
        --sign "$SIGN_IDENTITY" "$app"
else
    codesign --force --sign - "$app" >/dev/null 2>&1
fi
echo "$(pwd)/$app"
