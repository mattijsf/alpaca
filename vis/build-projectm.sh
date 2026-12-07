#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds libprojectM, the Milkdrop visualizer's engine, as a library the app loads when the
# visualizer first shows: vis/lib/libprojectM-4.dylib on a Mac, libprojectM-4.so on Linux.
# The app builds and runs without it; with it, the visualizer shows Milkdrop presets.
# vis/build-projectm-windows.sh builds it for Windows.
#
#   git submodule update --init --recursive third_party/projectm
#   vis/build-projectm.sh
#
# third_party/projectm is projectM as a submodule, the one checkout every app builds.
# PROJECTM_SRC names another checkout instead. It needs CMake (and takes Ninja when it is
# there), and on Linux OpenGL's headers (libgl-dev). projectM is under the LGPL; it stays a
# library of its own beside the app, so it can be replaced with another build. BUILD_DIR and
# OUT_DIR name other folders than vis/build and vis/lib to build in and to leave it in.
#
# Its sources are built as they are. On a Mac, OpenGL calls are redirected through
# vis/metal/gl_metal.mm and vis/metal/macos_canvas.mm onto Apple Metal so the library links
# Metal.framework instead of deprecated OpenGL.framework.
set -eu
cd "$(dirname "$0")"

src="${PROJECTM_SRC:-$PWD/../third_party/projectm}"
if [ ! -f "$src/CMakeLists.txt" ]; then
    echo "build-projectm.sh: no projectM sources at $src;" \
        "run git submodule update --init --recursive third_party/projectm" >&2
    exit 1
fi
if ! command -v cmake >/dev/null 2>&1; then
    echo "build-projectm.sh: cmake is not installed" >&2
    exit 1
fi
generator=""
if command -v ninja >/dev/null 2>&1; then generator="-G Ninja"; fi

build="${BUILD_DIR:-$PWD/build}"
out="${OUT_DIR:-$PWD/lib}"
mkdir -p "$out"
if [ "$(uname -s)" = Darwin ]; then
    metal_dir="$PWD/metal"
    arch="${ARCHS:-$(uname -m)}"
    sdk_path="$(xcrun --sdk macosx --show-sdk-path)"
    mkdir -p "$build/metal-obj"
    arch_flags=""
    for a in $arch; do
        arch_flags="$arch_flags -arch $a"
    done
    # shellcheck disable=SC2086
    xcrun --sdk macosx clang++ $arch_flags -isysroot "$sdk_path" \
        -mmacosx-version-min=14.0 -O2 -fobjc-arc -std=c++17 \
        -I"$metal_dir" -I"$metal_dir/include" \
        -c "$metal_dir/gl_metal.mm" -o "$build/metal-obj/gl_metal.o"
    # shellcheck disable=SC2086
    xcrun --sdk macosx clang++ $arch_flags -isysroot "$sdk_path" \
        -mmacosx-version-min=14.0 -O2 -fobjc-arc -std=c++17 \
        -I"$metal_dir" -I"$metal_dir/include" \
        -c "$metal_dir/macos_canvas.mm" -o "$build/metal-obj/macos_canvas.o"

    # shellcheck disable=SC2086 # the generator is two words, or none
    cmake -S "$src" -B "$build" $generator \
        -DCMAKE_BUILD_TYPE=Release \
        -DBUILD_SHARED_LIBS=ON \
        -DENABLE_SDL_UI=OFF \
        -DBUILD_TESTING=OFF \
        -DENABLE_PLAYLIST=OFF \
        -DENABLE_SYSTEM_PROJECTM_EVAL=OFF \
        -DCMAKE_DISABLE_FIND_PACKAGE_FLEX=TRUE \
        -DCMAKE_DISABLE_FIND_PACKAGE_BISON=TRUE \
        -DCMAKE_MODULE_PATH="$metal_dir/cmake" \
        -DCMAKE_OSX_ARCHITECTURES="$arch" \
        -DCMAKE_OSX_DEPLOYMENT_TARGET=14.0 \
        -DCMAKE_CXX_FLAGS="-I$metal_dir/include" \
        -DCMAKE_C_FLAGS="-I$metal_dir/include" \
        -DCMAKE_SHARED_LINKER_FLAGS="$build/metal-obj/gl_metal.o $build/metal-obj/macos_canvas.o -framework Metal -framework QuartzCore -framework AppKit -framework Foundation" >/dev/null
    cmake --build "$build" --parallel
    cp -f "$(find "$build/src/libprojectM" -name 'libprojectM-4.*.*.*.dylib' | head -1)" "$out/libprojectM-4.dylib"
    install_name_tool -id @rpath/libprojectM-4.dylib "$out/libprojectM-4.dylib"
    echo "built $out/libprojectM-4.dylib (Metal)"
else
    # shellcheck disable=SC2086 # the generator is two words, or none
    cmake -S "$src" -B "$build" $generator \
        -DCMAKE_BUILD_TYPE=Release \
        -DBUILD_SHARED_LIBS=ON \
        -DENABLE_SDL_UI=OFF \
        -DBUILD_TESTING=OFF \
        -DENABLE_PLAYLIST=OFF \
        -DENABLE_SYSTEM_PROJECTM_EVAL=OFF >/dev/null
    cmake --build "$build"
    cp -f "$(find "$build/src/libprojectM" -name 'libprojectM-4.so.*.*.*' | head -1)" "$out/libprojectM-4.so"
    echo "built $out/libprojectM-4.so"
fi
