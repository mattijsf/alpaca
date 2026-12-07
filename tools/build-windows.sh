#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds the desktop shell for Windows from a Mac or Linux: zig is the C compiler (Lua, the
# TLS library) and the linker. It builds for Windows on ARM, or with ARCH=x86_64 for Intel
# and AMD. The program lands in target/<arch>-pc-windows-gnullvm/release/alpaca.exe; it
# looks for the `resources` folder beside it, so copy core/resources there with it, and
# for Milkdrop the two libraries vis/build-projectm-windows.sh builds.
#
# Two things zig's MinGW does not match: it links the UCRT, where Rust names msvcrt, and
# it lacks a few functions of the C library's arithmetic that the link asks for: sincos and
# sincosf, which Rust's standard library calls, and for x86-64 truncl and roundl. A small
# file gives them. `ZIG` names another zig than the one on the PATH.
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
zig="${ZIG:-zig}"
if ! $zig version >/dev/null 2>&1; then
    echo "build-windows.sh: zig is not installed" >&2
    exit 1
fi
arch="${ARCH:-aarch64}"
case "$arch" in
    aarch64 | x86_64) ;;
    *)
        echo "build-windows.sh: ARCH is aarch64 or x86_64" >&2
        exit 1
        ;;
esac
target="$arch-pc-windows-gnullvm"
rustup target add "$target" >/dev/null

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cat >"$work/missing.c" <<'C'
#include <math.h>
void sincos(double x, double *s, double *c) { *s = sin(x); *c = cos(x); }
void sincosf(float x, float *s, float *c) { *s = sinf(x); *c = cosf(x); }
#ifdef __x86_64__
/* a long double past 2^63 has no fraction left */
static int whole(long double x) { return x != x || x > 9.2e18L || x < -9.2e18L; }
long double truncl(long double x) { return whole(x) ? x : (long double)(long long)x; }
long double roundl(long double x)
{
    if (whole(x)) return x;
    long double t = (long double)(long long)x;
    if (x - t >= 0.5L) return t + 1;
    if (x - t <= -0.5L) return t - 1;
    return t;
}
#endif
C
$zig cc -target "$arch-windows-gnu" -O2 -c "$work/missing.c" -o "$work/missing.o"

# what Windows shows of the program's file: its icon, and its name and version in the
# file's properties and the Task Manager. zig compiles the resources too.
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
cat >"$work/alpaca.rc" <<RC
1 ICON "$PWD/apps/desktop/windows/alpaca.ico"
1 VERSIONINFO
FILEVERSION ${version//./,},0
PRODUCTVERSION ${version//./,},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "Alpaca"
      VALUE "ProductName", "Alpaca"
      VALUE "FileVersion", "$version"
      VALUE "ProductVersion", "$version"
      VALUE "OriginalFilename", "alpaca.exe"
      VALUE "LegalCopyright", "GPL-3.0-or-later"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
RC
$zig rc "$work/alpaca.rc" "$work/alpaca.res" >/dev/null

# the compiler and the linker in one: the flags zig does not take are left out, and a link
# (no -c, -E or -S) gets missing.o and the resources
cat >"$work/cc" <<SCRIPT
#!/bin/bash
args=(); compile=0
for a in "\$@"; do
    case "\$a" in
        --target=*|-Wl,-Bdynamic|-Wl,-Bstatic|-Wl,-O1|--unwindlib=none|-lmsvcrt) ;;
        -c|-E|-S) compile=1; args+=("\$a") ;;
        *) args+=("\$a") ;;
    esac
done
[ \$compile = 0 ] && args+=("$work/missing.o" "$work/alpaca.res")
exec $zig cc -target $arch-windows-gnu "\${args[@]}"
SCRIPT
printf '#!/bin/sh\nexec %s ar "$@"\n' "$zig" >"$work/ar"
chmod +x "$work/cc" "$work/ar"

# cargo and the cc crate read the compiler for a target from variables named after it
upper="$(echo "$arch" | tr '[:lower:]' '[:upper:]')"
export "CC_${arch}_pc_windows_gnullvm=$work/cc" "AR_${arch}_pc_windows_gnullvm=$work/ar"
export "CARGO_TARGET_${upper}_PC_WINDOWS_GNULLVM_LINKER=$work/cc"
extra_flags=()
if [ "${PROD:-0}" = "1" ]; then
    extra_flags=(--no-default-features)
fi
cargo build --release -p alpaca-desktop --target "$target" ${extra_flags[@]+"${extra_flags[@]}"}
echo "$(pwd)/target/$target/release/alpaca.exe"
