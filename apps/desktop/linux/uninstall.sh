#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Removes a per-user Linux installation created by install.sh while keeping ~/.config/alpaca
# settings and playlists intact.
set -eu

prefix="${XDG_DATA_HOME:-$HOME/.local/share}"
prefix="$(dirname "$prefix")"
if [ "${1:-}" = "--prefix" ] && [ -n "${2:-}" ]; then
    prefix="$2"
fi

rm -rf "$prefix/lib/alpaca"
rm -f "$prefix/bin/alpaca" \
    "$prefix/share/applications/alpaca.desktop" \
    "$prefix/share/icons/hicolor/256x256/apps/alpaca.png" \
    "$prefix/share/mime/packages/alpaca.xml"

if command -v update-mime-database >/dev/null 2>&1; then
    update-mime-database "$prefix/share/mime" >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$prefix/share/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$prefix/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Uninstalled Alpaca from $prefix"
