# Alpaca

Winamp's skins as a music player: classic skins (`.wsz`) and modern ones (`.wal`) drawn by the
[walkit](https://github.com/mattijsf/walkit) engine, with an equalizer and an effect rack.
Formerly Andamp. The desktop and Android use walkit 1.3.1
([PLAN.md](PLAN.md#known-about-the-engine) says what the app uses from it).

[Alpaca Signal](design/signal) puts album art, a visualizer, audio meters,
the queue and the effects rack above the playback controls on Android.

[Folio](design/folio) is a light record player for desktop and Android.
Tap the jacket to enlarge the cover or the exposed vinyl to pause and resume.

| Folder | What |
| --- | --- |
| [`core/`](core) | The shared core, in Rust, as crates with one role each: the app, the player, the effects, the sources, the skin engine's host and the windows the app draws. `core/resources/` is what every app brings: the built-in skins, fonts and effect plug-ins. |
| [`apps/desktop/`](apps/desktop) | The desktop app for macOS, Windows and Linux: one shell in Rust over the core. |
| [`apps/mac/`](apps/mac) | What the Mac's app bundle needs besides the shell: `Info.plist` and the icon. |
| [`apps/android/`](apps/android) | The Android app, in Kotlin, on Google Play's internal testing. Of the core it uses the Media Library's index. |
| [`apps/web/`](apps/web) | The web app, on the core built for WebAssembly. Not started. |
| [`tools/`](tools) | The gate and the scripts around it. |

[ENGINEERING.md](ENGINEERING.md) has the commands, the architecture and its rules;
[PLAN.md](PLAN.md) the order of work and where it stands; [PORTING.md](PORTING.md) what a new
app on the core has to do.

## License

GNU General Public License, version 3 or later; see [LICENSE](LICENSE). The fonts in
`core/resources/fonts` have their own licenses beside them.
