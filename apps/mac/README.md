# Alpaca for macOS

The Mac's app is the desktop shell ([`apps/desktop`](../desktop)), the same program as on
Windows and Linux, put in an app bundle. This folder holds what only the bundle needs:
`Info.plist` (the app's name and id, and the songs and skins Finder offers it for) and the
icon (`icon/alpaca.svg`, made into `Resources/AppIcon.icns` by `tools/icon.sh`).

```sh
# from the repository's root
tools/bundle-mac.sh            # makes target/Alpaca.app
open target/Alpaca.app
```

From a terminal the program takes a skin and songs to start with:

```sh
APP=target/Alpaca.app/Contents/MacOS/alpaca
$APP ~/Music/album                 # a folder, a playlist file or songs: played at once
$APP skin.wal --wasabi base.zip    # a modern skin over a wasabi base of your own
$APP --dump out                    # writes every window as a PNG, and quits
```

`tools/bundle-mac.sh --dev` makes `Alpaca Dev.app` with a separate id, to run beside the
app in use. It reads and writes the same settings unless it is given another `HOME`.

[PLAN.md](../../PLAN.md) says what the app does and what it does not do yet;
[ENGINEERING.md](../../ENGINEERING.md) has the architecture, its rules and the commands.

## License

GNU General Public License, version 3 or later; see [LICENSE](../../LICENSE). The fonts in
`core/resources/fonts` are under the licenses beside them.
