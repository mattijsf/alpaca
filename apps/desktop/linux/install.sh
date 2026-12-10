#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Per-user Linux installer for the packaged Alpaca tarball: installs the binary, resources,
# optional libprojectM shared library, desktop entry, icon, and XDG MIME types for classic/modern
# Winamp skins (.wsz/.wal) and Milkdrop presets (.milk).
#
#   ./install.sh                    installs under ~/.local
#   ./install.sh --prefix /opt/dir  installs under a custom prefix
set -eu

prefix="${XDG_DATA_HOME:-$HOME/.local/share}"
prefix="$(dirname "$prefix")"
if [ "${1:-}" = "--prefix" ] && [ -n "${2:-}" ]; then
    prefix="$2"
fi

src="$(cd "$(dirname "$0")" && pwd)"
app_dir="$prefix/lib/alpaca"
bin_dir="$prefix/bin"
apps_dir="$prefix/share/applications"
icons_dir="$prefix/share/icons/hicolor/256x256/apps"
mime_dir="$prefix/share/mime/packages"

rm -rf "$app_dir"
mkdir -p "$app_dir" "$bin_dir" "$apps_dir" "$icons_dir" "$mime_dir"

cp "$src/alpaca" "$app_dir/alpaca"
chmod +x "$app_dir/alpaca"
cp -R "$src/resources" "$app_dir/resources"
if [ -d "$src/lib" ]; then
    cp -R "$src/lib" "$app_dir/lib"
fi
cp "$src/uninstall.sh" "$app_dir/uninstall.sh"
chmod +x "$app_dir/uninstall.sh"

cat >"$bin_dir/alpaca" <<WRAPPER
#!/bin/sh
if [ -d "$app_dir/lib" ]; then
    export LD_LIBRARY_PATH="$app_dir/lib\${LD_LIBRARY_PATH:+:\$LD_LIBRARY_PATH}"
fi
exec "$app_dir/alpaca" "\$@"
WRAPPER
chmod +x "$bin_dir/alpaca"

cp "$src/alpaca.png" "$icons_dir/alpaca.png"
sed "s|^Exec=.*|Exec=$bin_dir/alpaca %F|" "$src/alpaca.desktop" >"$apps_dir/alpaca.desktop"

cat >"$mime_dir/alpaca.xml" <<'MIME'
<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="application/x-alpaca-skin-classic">
    <comment>Winamp Classic Skin</comment>
    <sub-class-of type="application/zip"/>
    <glob pattern="*.wsz"/>
  </mime-type>
  <mime-type type="application/x-alpaca-skin-modern">
    <comment>Winamp Modern Skin</comment>
    <sub-class-of type="application/zip"/>
    <glob pattern="*.wal"/>
  </mime-type>
  <mime-type type="application/x-alpaca-milkdrop">
    <comment>Milkdrop Visualizer Preset</comment>
    <sub-class-of type="text/plain"/>
    <glob pattern="*.milk"/>
  </mime-type>
</mime-info>
MIME

if command -v update-mime-database >/dev/null 2>&1; then
    update-mime-database "$prefix/share/mime" >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$apps_dir" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$prefix/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Installed Alpaca to $app_dir (launcher: $bin_dir/alpaca)"
