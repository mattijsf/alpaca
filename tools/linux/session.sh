#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# What runs in the container for as long as it lives (tools/linux-run.sh): the X server,
# the session bus, whose address goes into /home/bus for the commands that come later, the
# sound server with a sink that plays into nothing, and the window manager.
set -u
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 &
eval "$(dbus-launch --sh-syntax)"
echo "$DBUS_SESSION_BUS_ADDRESS" >/home/bus
pulseaudio --start --exit-idle-time=-1 >/dev/null 2>&1
pactl load-module module-null-sink sink_name=quiet >/dev/null 2>&1
pactl set-default-sink quiet >/dev/null 2>&1
if [ "${WM:-1}" = 1 ]; then openbox >/dev/null 2>&1 & fi
sleep 1
# a desktop of one color, on which a window's clear parts are seen
xsetroot -solid "#a03090"
exec sleep infinity
