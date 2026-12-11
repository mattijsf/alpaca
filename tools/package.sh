#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Puts the desktop app for macOS, Windows or Linux together as one archive in target/dist.
#
#   tools/package.sh macos              target/dist/alpaca-macos-<arch>.dmg
#   tools/package.sh --prod macos       same, without the dev-music synthesizer (set
#                                       SIGN_IDENTITY and NOTARY_PROFILE to sign & notarize)
#   tools/package.sh windows            target/dist/alpaca-windows-arm64.zip
#   tools/package.sh --prod windows     same, without the dev-music synthesizer
#   ARCH=x86_64 tools/package.sh windows    target/dist/alpaca-windows-x64.zip
#   tools/package.sh linux              target/dist/alpaca-linux-<this Mac's processor>.tar.gz
#   tools/package.sh --prod linux       same, without the dev-music synthesizer
#
# The Windows one is built here with zig (tools/build-windows.sh); Milkdrop's two libraries
# go in when vis/build-projectm-windows.sh has built them for that processor. The Linux one
# is built in the container of tools/linux-run.sh, as a release this time, against the C
# library of Debian 12: it runs on a Linux at least that new. libprojectM goes in when
# `tools/linux-run.sh projectm` has built it.
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
dist="$PWD/target/dist"
mkdir -p "$dist"

prod="${PROD:-0}"
target=""
for arg in "$@"; do
    case "$arg" in
        --prod) prod=1 ;;
        macos | windows | linux) target="$arg" ;;
        *)
            echo "package.sh: unknown argument: $arg" >&2
            exit 1
            ;;
    esac
done

case "$target" in
    macos)
        if [ "$(uname -s)" != "Darwin" ]; then
            echo "package.sh: macos packaging requires macOS (hdiutil)" >&2
            exit 1
        fi
        arch="$(uname -m)"
        PROD="$prod" SIGN_IDENTITY="${SIGN_IDENTITY:-}" tools/bundle-mac.sh >/dev/null
        stage="$dist/alpaca-macos-$arch"
        dmg="$dist/alpaca-macos-$arch.dmg"
        rm -rf "$stage" "$dmg"
        mkdir -p "$stage"
        cp -R target/Alpaca.app "$stage/Alpaca.app"
        ln -s /Applications "$stage/Applications"
        hdiutil create -volname "Alpaca" -srcfolder "$stage" -ov -format UDZO "$dmg" >/dev/null
        rm -rf "$stage"
        if [ -n "${SIGN_IDENTITY:-}" ]; then
            codesign --force --timestamp --sign "$SIGN_IDENTITY" "$dmg"
            if [ -n "${NOTARY_PROFILE:-}" ]; then
                xcrun notarytool submit "$dmg" --keychain-profile "$NOTARY_PROFILE" --wait
                xcrun stapler staple "$dmg"
            fi
        fi
        echo "$dmg"
        ;;
    windows)
        arch="${ARCH:-aarch64}"
        case "$arch" in
            aarch64) name=arm64 ;;
            x86_64) name=x64 ;;
            *)
                echo "package.sh: ARCH is aarch64 or x86_64" >&2
                exit 1
                ;;
        esac
        PROD="$prod" ARCH="$arch" tools/build-windows.sh >/dev/null
        stage="$dist/alpaca-windows-$name"
        rm -rf "$stage" "$stage.zip"
        mkdir -p "$stage"
        cp "target/$arch-pc-windows-gnullvm/release/alpaca.exe" "$stage/"
        # the program without what a debugger reads: a quarter of its size. The toolchain's
        # own objcopy knows Windows' format.
        host="$(rustc -vV | sed -n 's/^host: //p')"
        "$(rustc --print sysroot)/lib/rustlib/$host/bin/rust-objcopy" --strip-debug "$stage/alpaca.exe"
        cp -R core/resources "$stage/resources"
        cp apps/desktop/windows/install.ps1 apps/desktop/windows/uninstall.ps1 "$stage/"
        if [ -d "vis/lib/windows-$name" ]; then
            cp "vis/lib/windows-$name"/*.dll "$stage/"
        fi
        (cd "$dist" && zip -q -r "alpaca-windows-$name.zip" "alpaca-windows-$name")
        rm -rf "$stage"
        echo "$stage.zip"
        ;;
    linux)
        name="$(uname -m)"
        feature_flag=""
        rm -rf target/linux/tones
        if [ "$prod" = "1" ]; then
            feature_flag="--no-default-features"
        elif [ -d "../alpaca-sources/contract/examples/tones" ]; then
            mkdir -p target/linux
            cp -R ../alpaca-sources/contract/examples/tones target/linux/tones
        fi
        tools/linux-run.sh sh "CARGO_TARGET_DIR=/target/whole cargo build --release --locked -p alpaca-desktop $feature_flag \
            && rm -rf /out/alpaca-linux && mkdir -p /out/alpaca-linux/lib \
            && cp /target/whole/release/alpaca /src/apps/desktop/linux/alpaca.desktop /src/apps/desktop/linux/install.sh /src/apps/desktop/linux/uninstall.sh /out/alpaca-linux/ \
            && chmod +x /out/alpaca-linux/install.sh /out/alpaca-linux/uninstall.sh \
            && strip --strip-debug /out/alpaca-linux/alpaca \
            && cp -R /src/core/resources /out/alpaca-linux/resources \
            && (if [ -d /out/tones ]; then mkdir -p /out/alpaca-linux/resources/sources && cp -R /out/tones /out/alpaca-linux/resources/sources/tones && rm -rf /out/tones; fi) \
            && cp /src/core/resources/icon.png /out/alpaca-linux/alpaca.png \
            && (cp /target/release/lib/libprojectM-4.so /out/alpaca-linux/lib/ 2>/dev/null || rmdir /out/alpaca-linux/lib) \
            && tar -C /out -czf /out/alpaca-linux.tar.gz alpaca-linux && rm -rf /out/alpaca-linux"
        mv target/linux/alpaca-linux.tar.gz "$dist/alpaca-linux-$name.tar.gz"
        echo "$dist/alpaca-linux-$name.tar.gz"
        ;;
    *)
        sed -n '3,19p' "$0" | sed 's/^# \{0,1\}//'
        exit 1
        ;;
esac
