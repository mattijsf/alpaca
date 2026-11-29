#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds the desktop shell for Linux in a container and runs it there with nobody at the
# screen: the way to look at a change on Linux from a Mac. It needs Docker.
#
#   tools/linux-run.sh build               the image, then the program, from this checkout
#   tools/linux-run.sh test                the shell's own tests, which need Linux
#   tools/linux-run.sh projectm            libprojectM, for Milkdrop, from third_party/projectm
#   tools/linux-run.sh run [args...]       starts alpaca with these arguments, in the
#                                          background; what it says is in target/linux/alpaca.err
#   tools/linux-run.sh shot <name>         the X screen as target/linux/<name>.png
#   tools/linux-run.sh sh '<commands>'     commands in the container: xdotool, playerctl,
#                                          xwininfo and the like
#   tools/linux-run.sh stop                the container goes
#
# target/linux of the checkout is /out in the container: give `--dump /out/<folder>` to
# get the pictures of a run, and put songs and skins there to open them. The first build
# takes some minutes; the next ones use what the container kept. WM=0 starts the container
# with no window manager. `sh 'picom --backend xrender -b'` starts a compositor, to see
# clear pixels and the opacity as a desktop that composes shows them. The program is built with less optimizing than a release, so a
# figure measured here says nothing.
set -eu
cd "$(dirname "$0")/.."
name=alpaca-linux
mkdir -p target/linux

up() {
    if [ -z "$(docker ps -q -f "name=^$name\$")" ]; then
        docker rm -f "$name" >/dev/null 2>&1 || true
        docker build -q -t "$name" tools/linux >/dev/null
        docker run -d --name "$name" -e WM="${WM:-1}" \
            -v "$PWD":/src:ro -v "$PWD/target/linux":/out \
            -v "$name-target":/target -v "$name-cargo":/usr/local/cargo/registry \
            "$name" >/dev/null
        sleep 3
    fi
}

# a command in the container, with the session bus the container started
inside() {
    docker exec "$name" bash -c "export DBUS_SESSION_BUS_ADDRESS=\$(cat /home/bus); $1"
}

lighter="CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_DEBUG=false"
case "${1:-}" in
    build)
        up
        inside "$lighter cargo build --release --locked -p alpaca-desktop"
        ;;
    test)
        up
        inside "$lighter cargo test --release --locked -p alpaca-desktop"
        ;;
    projectm)
        up
        # projectM's build writes into its sources: it builds a copy
        inside "rm -rf /target/projectm-src && cp -r /src/third_party/projectm /target/projectm-src \\
            && PROJECTM_SRC=/target/projectm-src BUILD_DIR=/target/projectm OUT_DIR=/target/release/lib \\
            /src/vis/build-projectm.sh"
        ;;
    run)
        shift
        up
        args=""
        for arg in "$@"; do args="$args $(printf '%q' "$arg")"; done
        inside "pkill -x alpaca; cd /out && (LIBGL_ALWAYS_SOFTWARE=1 /target/release/alpaca$args >/out/alpaca.out 2>/out/alpaca.err &)"
        ;;
    shot)
        up
        inside "import -window root /out/${2:-screen}.png"
        echo "target/linux/${2:-screen}.png"
        ;;
    sh)
        up
        inside "$2"
        ;;
    stop)
        docker rm -f "$name" >/dev/null 2>&1 || true
        ;;
    *)
        sed -n '3,23p' "$0" | sed 's/^# \{0,1\}//'
        exit 1
        ;;
esac
