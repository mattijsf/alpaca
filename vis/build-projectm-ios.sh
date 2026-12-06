#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Cross-compiles unmodified third_party/projectm + Alpaca's Metal GL-67 backend
# (vis/metal/*.mm) for iOS into apps/ios/Frameworks/AlpacaMilkdropMetal.xcframework.
#
# Usage:
#   vis/build-projectm-ios.sh [--sim-only]
set -euo pipefail

export PATH="/opt/homebrew/bin:$PATH"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
SRC_DIR="${PROJECTM_SRC:-$ROOT_DIR/third_party/projectm}"
METAL_DIR="$SCRIPT_DIR/metal"
BUILD_ROOT="$SCRIPT_DIR/build-ios"
OUT_FW="$ROOT_DIR/apps/ios/Frameworks/AlpacaMilkdropMetal.xcframework"
DEPLOYMENT_TARGET="17.0"

SIM_ONLY=0
if [[ "${1:-}" == "--sim-only" ]]; then
    SIM_ONLY=1
fi

if [[ ! -f "$SRC_DIR/CMakeLists.txt" ]]; then
    echo "build-projectm-ios.sh: no projectM sources at $SRC_DIR;" \
        "run git submodule update --init --recursive third_party/projectm" >&2
    exit 1
fi
if ! command -v cmake >/dev/null 2>&1; then
    echo "build-projectm-ios.sh: cmake is not installed" >&2
    exit 1
fi

GENERATOR_ARGS=()
if command -v ninja >/dev/null 2>&1; then
    GENERATOR_ARGS=(-G Ninja)
fi

build_slice() {
    local slice_name="$1"
    local sdk="$2"
    local min_flag="$3"

    local bdir="$BUILD_ROOT/$slice_name"
    local sdk_path
    sdk_path="$(xcrun --sdk "$sdk" --show-sdk-path)"

    echo "=== Building projectM Metal slice: $slice_name ($sdk) ==="
    cmake -S "$SRC_DIR" -B "$bdir/projectm" "${GENERATOR_ARGS[@]}" \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_SYSTEM_NAME=iOS \
        -DCMAKE_OSX_SYSROOT="$sdk" \
        -DCMAKE_OSX_ARCHITECTURES=arm64 \
        -DCMAKE_OSX_DEPLOYMENT_TARGET="$DEPLOYMENT_TARGET" \
        -DCMAKE_MODULE_PATH="$METAL_DIR/cmake" \
        -DBUILD_SHARED_LIBS=OFF \
        -DENABLE_SDL_UI=OFF \
        -DBUILD_TESTING=OFF \
        -DENABLE_PLAYLIST=OFF \
        -DENABLE_SYSTEM_PROJECTM_EVAL=OFF \
        -DCMAKE_DISABLE_FIND_PACKAGE_FLEX=TRUE \
        -DCMAKE_DISABLE_FIND_PACKAGE_BISON=TRUE \
        -DCMAKE_CXX_FLAGS="-I$METAL_DIR/include" \
        -DCMAKE_C_FLAGS="-I$METAL_DIR/include"

    cmake --build "$bdir/projectm" --parallel

    local pm_lib
    pm_lib="$(find "$bdir/projectm" -name 'libprojectM-4*.a' | head -n 1)"
    if [[ -z "$pm_lib" ]]; then
        echo "build-projectm-ios.sh: could not find libprojectM-4*.a in $bdir/projectm" >&2
        exit 1
    fi

    # Collect any bundled static sub-libraries (e.g. libprojectM_eval.a, libSOIL2.a, etc.)
    local extra_libs=()
    while IFS= read -r lib; do
        if [[ "$lib" != "$pm_lib" ]]; then
            extra_libs+=("$lib")
        fi
    done < <(find "$bdir/projectm" -name '*.a' | sort)

    mkdir -p "$bdir/obj"
    local common_flags=(
        -arch arm64
        -isysroot "$sdk_path"
        "$min_flag"
        -O2
        -fobjc-arc
        -std=c++17
        -I"$METAL_DIR"
        -I"$METAL_DIR/include"
        -I"$bdir/projectm/src/api/include"
        -I"$SRC_DIR/src/api/include"
    )

    xcrun --sdk "$sdk" clang++ "${common_flags[@]}" \
        -c "$METAL_DIR/gl_metal.mm" -o "$bdir/obj/gl_metal.o"
    xcrun --sdk "$sdk" clang++ "${common_flags[@]}" \
        -c "$METAL_DIR/alpaca_milkdrop_bridge.mm" -o "$bdir/obj/alpaca_milkdrop_bridge.o"

    libtool -static -o "$bdir/libAlpacaMilkdropMetal.a" \
        "$pm_lib" "${extra_libs[@]}" \
        "$bdir/obj/gl_metal.o" \
        "$bdir/obj/alpaca_milkdrop_bridge.o"
}

build_slice "iphonesimulator-arm64" "iphonesimulator" "-mios-simulator-version-min=$DEPLOYMENT_TARGET"

HEADERS_DIR="$BUILD_ROOT/headers"
rm -rf "$HEADERS_DIR"
mkdir -p "$HEADERS_DIR/AlpacaMilkdropMetal"
cp "$METAL_DIR/alpaca_milkdrop_metal.h" "$HEADERS_DIR/AlpacaMilkdropMetal/alpaca_milkdrop_metal.h"
cat >"$HEADERS_DIR/AlpacaMilkdropMetal/module.modulemap" <<'EOF'
module AlpacaMilkdropMetal {
    header "alpaca_milkdrop_metal.h"
    export *
}
EOF

mkdir -p "$(dirname "$OUT_FW")"
rm -rf "$OUT_FW"

if [[ "$SIM_ONLY" -eq 1 ]]; then
    xcodebuild -create-xcframework \
        -library "$BUILD_ROOT/iphonesimulator-arm64/libAlpacaMilkdropMetal.a" \
        -headers "$HEADERS_DIR" \
        -output "$OUT_FW"
else
    build_slice "iphoneos-arm64" "iphoneos" "-miphoneos-version-min=$DEPLOYMENT_TARGET"
    xcodebuild -create-xcframework \
        -library "$BUILD_ROOT/iphonesimulator-arm64/libAlpacaMilkdropMetal.a" \
        -headers "$HEADERS_DIR" \
        -library "$BUILD_ROOT/iphoneos-arm64/libAlpacaMilkdropMetal.a" \
        -headers "$HEADERS_DIR" \
        -output "$OUT_FW"
fi

echo "Built $OUT_FW"
