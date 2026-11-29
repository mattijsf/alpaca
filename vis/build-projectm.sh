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
# Its sources are built as they are. On a Mac one header is included ahead of each,
# fresh-buffers.h, which gives a vertex buffer new storage before projectM refills it. On the
# Mac's OpenGL that saves about a fifth of what a frame costs.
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
    # shellcheck disable=SC2086 # the generator is two words, or none
    cmake -S "$src" -B "$build" $generator \
        -DCMAKE_BUILD_TYPE=Release \
        -DBUILD_SHARED_LIBS=ON \
        -DENABLE_SDL_UI=OFF \
        -DBUILD_TESTING=OFF \
        -DENABLE_PLAYLIST=OFF \
        -DENABLE_SYSTEM_PROJECTM_EVAL=OFF \
        -DCMAKE_OSX_ARCHITECTURES="${ARCHS:-$(uname -m)}" \
        -DCMAKE_OSX_DEPLOYMENT_TARGET=14.0 \
        -DCMAKE_CXX_FLAGS="-include $PWD/fresh-buffers.h" >/dev/null
    cmake --build "$build"
    # one file, by the name the app looks for
    cp -f "$(find "$build/src/libprojectM" -name 'libprojectM-4.*.*.*.dylib' | head -1)" "$out/libprojectM-4.dylib"
    install_name_tool -id @rpath/libprojectM-4.dylib "$out/libprojectM-4.dylib"
    echo "built $out/libprojectM-4.dylib"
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
