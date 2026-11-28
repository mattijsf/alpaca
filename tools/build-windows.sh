#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds the desktop shell for Windows on ARM from a Mac or Linux: zig is the C compiler (Lua,
# the TLS library) and the linker. The program lands in
# apps/desktop/target/aarch64-pc-windows-gnullvm/release/alpaca.exe; it looks for the
# `resources` folder beside it, so copy core/resources there with it.
#
# Two things zig's MinGW for ARM64 does not match: it links the UCRT, where Rust names
# msvcrt, and it has no sincos or sincosf, which Rust's standard library calls; a small file
# gives those two. `ZIG` names another zig than the one on the PATH.
set -eu
cd "$(dirname "$0")/../apps/desktop"
export PATH="$HOME/.cargo/bin:$PATH"
zig="${ZIG:-zig}"
if ! $zig version >/dev/null 2>&1; then
    echo "build-windows.sh: zig is not installed" >&2
    exit 1
fi
target=aarch64-pc-windows-gnullvm
rustup target add "$target" >/dev/null

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cat > "$work/sincos.c" <<'C'
#include <math.h>
void sincos(double x, double *s, double *c) { *s = sin(x); *c = cos(x); }
void sincosf(float x, float *s, float *c) { *s = sinf(x); *c = cosf(x); }
C
$zig cc -target aarch64-windows-gnu -O2 -c "$work/sincos.c" -o "$work/sincos.o"

# the compiler and the linker in one: the flags zig does not take are left out, and a link
# (no -c, -E or -S) gets sincos.o
cat > "$work/cc" <<SCRIPT
#!/bin/bash
args=(); compile=0
for a in "\$@"; do
    case "\$a" in
        --target=*|-Wl,-Bdynamic|-Wl,-Bstatic|-Wl,-O1|--unwindlib=none|-lmsvcrt) ;;
        -c|-E|-S) compile=1; args+=("\$a") ;;
        *) args+=("\$a") ;;
    esac
done
[ \$compile = 0 ] && args+=("$work/sincos.o")
exec $zig cc -target aarch64-windows-gnu "\${args[@]}"
SCRIPT
printf '#!/bin/sh\nexec %s ar "$@"\n' "$zig" > "$work/ar"
chmod +x "$work/cc" "$work/ar"

CC_aarch64_pc_windows_gnullvm="$work/cc" AR_aarch64_pc_windows_gnullvm="$work/ar" \
    CARGO_TARGET_AARCH64_PC_WINDOWS_GNULLVM_LINKER="$work/cc" \
    cargo build --release --target "$target"
echo "$(pwd)/target/$target/release/alpaca.exe"
