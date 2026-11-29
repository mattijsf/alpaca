# SPDX-License-Identifier: GPL-3.0-or-later
#
# A Linux to build the desktop shell on and to run it with nobody at the screen
# (tools/linux-run.sh): an X server that shows on no screen, Mesa's software OpenGL, a sound
# server that plays into nothing, a session bus, a window manager, zenity for the boxes
# that pick files, and picom to start by hand when a compositor is wanted.
FROM rust:1-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends \
    libasound2-dev pkg-config cmake ninja-build \
    libx11-dev libx11-xcb-dev libxcb1-dev libgl-dev libglx-dev libopengl-dev libegl-dev \
    libgl1-mesa-dri libglx-mesa0 libgl1 libegl1 \
    libxcursor1 libxi6 libxrandr2 libxfixes3 libxkbcommon0 libxkbcommon-x11-0 \
    xvfb xauth x11-utils x11-xserver-utils imagemagick xdotool xclip wmctrl openbox zenity \
    picom \
    dbus dbus-x11 playerctl \
    pulseaudio pulseaudio-utils libasound2-plugins alsa-utils \
    fonts-liberation fonts-dejavu-core \
    && rm -rf /var/lib/apt/lists/* \
    && printf 'pcm.!default { type pulse }\nctl.!default { type pulse }\n' > /etc/asound.conf
ENV CARGO_TARGET_DIR=/target HOME=/home DISPLAY=:99
COPY session.sh /usr/local/bin/alpaca-session
RUN chmod +x /usr/local/bin/alpaca-session && mkdir -p /home
WORKDIR /src
CMD ["alpaca-session"]
