#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds libprojectM for Windows from a Mac or Linux, with zig as the C++ compiler:
# vis/lib/windows-arm64/libprojectM-4.dll and glew32.dll. Both go beside alpaca.exe; the app
# runs without them, and shows Milkdrop presets with them.
#
#   git submodule update --init --recursive third_party/projectm
#   vis/build-projectm-windows.sh           for Windows on ARM
#   ARCH=x86_64 vis/build-projectm-windows.sh
#
# Windows' own OpenGL library has the calls of OpenGL 1.1 only. projectM reaches the rest
# through GLEW, which is built here as well, from its release: fetched once into
# vis/build-windows and checked against the checksum below. The app starts GLEW in the
# context it made before it starts projectM (apps/desktop/src/milkdrop/engine.rs).
#
# It needs zig, CMake and curl (and takes Ninja when it is there). `ZIG` names another zig
# than the one on the PATH; PROJECTM_SRC another checkout than third_party/projectm.
set -eu
cd "$(dirname "$0")"

glew_version=2.3.1
glew_sha256=b64790f94b926acd7e8f84c5d6000a86cb43967bd1e688b03089079799c9e889
glew_url="https://github.com/nigels-com/glew/releases/download/glew-$glew_version/glew-$glew_version.tgz"

arch="${ARCH:-aarch64}"
case "$arch" in
    aarch64) processor=ARM64 folder=windows-arm64 ;;
    x86_64) processor=AMD64 folder=windows-x64 ;;
    *)
        echo "build-projectm-windows.sh: ARCH is aarch64 or x86_64" >&2
        exit 1
        ;;
esac
zig="${ZIG:-zig}"
src="${PROJECTM_SRC:-$PWD/../third_party/projectm}"
if [ ! -f "$src/CMakeLists.txt" ]; then
    echo "build-projectm-windows.sh: no projectM sources at $src;" \
        "run git submodule update --init --recursive third_party/projectm" >&2
    exit 1
fi
for tool in "$zig" cmake curl; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "build-projectm-windows.sh: $tool is not installed" >&2
        exit 1
    fi
done

work="$PWD/build-windows/$arch"
out="$PWD/lib/$folder"
mkdir -p "$work" "$out"

# GLEW's sources, as released
archive="$PWD/build-windows/glew-$glew_version.tgz"
if [ ! -f "$archive" ]; then
    curl -sSL -o "$archive" "$glew_url"
fi
if ! echo "$glew_sha256  $archive" | shasum -a 256 -c - >/dev/null 2>&1; then
    echo "build-projectm-windows.sh: $archive is not GLEW $glew_version as released" >&2
    exit 1
fi
rm -rf "$work/glew"
mkdir -p "$work/glew"
tar -xzf "$archive" -C "$work/glew" --strip-components 1

# zig as the compilers, by a name CMake can call
for tool in cc c++; do
    printf '#!/bin/sh\nexec %s %s -target %s-windows-gnu "$@"\n' "$zig" "$tool" "$arch" >"$work/$tool"
done
for tool in ar ranlib rc; do
    printf '#!/bin/sh\nexec %s %s "$@"\n' "$zig" "$tool" >"$work/$tool"
done
chmod +x "$work/cc" "$work/c++" "$work/ar" "$work/ranlib" "$work/rc"

# GLEW as a library of its own. Its source brings an entry point for a build without the
# C library; this one has the C library's, so GLEW's goes by another name.
"$work/cc" -O2 -DGLEW_BUILD -DGLEW_NO_GLU -DDllMainCRTStartup=glew_entry_unused \
    -I"$work/glew/include" -shared "$work/glew/src/glew.c" \
    -lopengl32 -lgdi32 -luser32 -lkernel32 -o "$work/glew32.dll"

# what projectM's build asks for when it looks for GLEW
mkdir -p "$work/glew-config"
cat >"$work/glew-config/GLEWConfig.cmake" <<CMAKE
foreach(name GLEW::glew GLEW::GLEW)
    add_library(\${name} SHARED IMPORTED)
    set_target_properties(\${name} PROPERTIES
        IMPORTED_LOCATION "$work/glew32.dll"
        IMPORTED_IMPLIB "$work/glew.lib"
        IMPORTED_IMPLIB_RELEASE "$work/glew.lib"
        INTERFACE_INCLUDE_DIRECTORIES "$work/glew/include")
endforeach()
set(GLEW_FOUND TRUE)
CMAKE
cat >"$work/toolchain.cmake" <<CMAKE
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR $processor)
set(CMAKE_C_COMPILER "$work/cc")
set(CMAKE_CXX_COMPILER "$work/c++")
set(CMAKE_AR "$work/ar")
set(CMAKE_RANLIB "$work/ranlib")
set(CMAKE_RC_COMPILER "$work/rc")
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
CMAKE

generator=""
if command -v ninja >/dev/null 2>&1; then generator="-G Ninja"; fi
# shellcheck disable=SC2086 # the generator is two words, or none
cmake -S "$src" -B "$work/projectm" $generator \
    -DCMAKE_TOOLCHAIN_FILE="$work/toolchain.cmake" \
    -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_SHARED_LIBS=ON \
    -DENABLE_SDL_UI=OFF \
    -DBUILD_TESTING=OFF \
    -DENABLE_PLAYLIST=OFF \
    -DENABLE_SYSTEM_PROJECTM_EVAL=OFF \
    -DGLEW_DIR="$work/glew-config" >/dev/null
cmake --build "$work/projectm"

# one file, by the name the app looks for
cp -f "$(find "$work/projectm/src/libprojectM" -name '*projectM-4.dll' | head -1)" "$out/libprojectM-4.dll"
cp -f "$work/glew32.dll" "$out/glew32.dll"
echo "built vis/lib/$folder/libprojectM-4.dll and glew32.dll"
