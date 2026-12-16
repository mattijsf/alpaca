# Alpaca for the desktop: engineering notes

Alpaca for the desktop is Winamp's player on macOS, Windows and Linux: classic and modern
skins run by the walkit engine, each of a skin's windows a window of its own on the
desktop, with a real player behind them. It is built in two parts. `core/` holds the Rust
crates that are the app, the same on every system. A shell is the part written for a
system; `apps/desktop/` is the one shell for all three, in Rust, and `apps/mac/` holds what
the Mac's app bundle needs besides. `apps/android/` is the Android app, which has its own
build and notes and uses the Media Library's index of the core (`core/android`); `apps/web/` is kept for a shell on the core
built for WebAssembly.

Two things decide most questions here. Speed is the first measure: an idle player costs
nothing, and a playing one a few percent of a core. And whatever a second shell would have to
write again belongs in the core.

[PLAN.md](PLAN.md) has the order of work and where it stands. [PORTING.md](PORTING.md) has
what a shell for another system has to do.

## Commands

```bash
tools/gate.sh                         # the push gate: format, lints, docs, tests, budgets
cargo test --workspace --profile test-release  # the tests alone
cargo fmt --all                       # format the Rust
tools/cross-check.sh                  # the core and apps/desktop checked for Windows and Linux (needs zig)
tools/build-windows.sh                # apps/desktop built for Windows on ARM (needs zig)
tools/bundle-mac.sh                   # the Mac's app: target/Alpaca.app (--dev: Alpaca Dev.app)
tools/package.sh windows|linux        # one archive in target/dist, to try on another machine
cargo run --release -p alpaca-desktop -- [skin] [songs...]
```

`--dump <folder>` writes every window as a PNG after two seconds and quits: the way to look at
a change with nobody at the screen. `--bench <seconds>` prints what that stretch cost. Both
start from no settings and leave none. Any other run reads and writes the listener's
settings: give a run for checking another `HOME`. Add `--volume 0` to every run that is
not for listening.

On Linux from a Mac: `tools/linux-run.sh build`, then `run` with the same arguments, `shot`
for the screen as a picture and `sh` for `xdotool`, `playerctl` and the like; `test` runs
the shell's tests there, a few of which only exist on Linux.

### Setup

It needs rustup's Rust (`rust-toolchain.toml` names the toolchain and its components) and,
on a Mac, Xcode's command line tools. Run `lefthook install` once
(`brew install lefthook`). It wires three hooks:

- pre-commit: rustfmt, spelling, and the layout of TOML files and scripts, only for what a commit touches. Checks only; nothing is
  rewritten.
- commit-msg: Conventional Commits (`tools/check-commit-message.sh`).
- pre-push: the gate.

If a hook fails, fix the problem; do not commit or push with `--no-verify`.

`tools/setup.sh` installs the tools the gate calls beyond Rust's own.

Two things are optional. zig is the C compiler `tools/cross-check.sh` uses for the other
systems; the gate runs the cross-check where zig is there. CMake builds libprojectM for the
Visualizer from the `third_party/projectm` submodule, which the Android app builds too (`git
submodule update --init --recursive third_party/projectm`, then `vis/build-projectm.sh`, or
`vis/build-projectm-windows.sh` for Windows, which wants zig too); the app builds and runs
without it.

### The gate

`tools/gate.sh` runs, in order:

- `cargo fmt --check`, for every crate of the workspace
- `cargo clippy --all-targets` with warnings as errors, and once more on a Mac with the
  `portable-output` feature, so the audio device every other system uses is linted too
- `cargo doc` with warnings as errors, which finds a doc link that leads nowhere
- the tests with cargo-nextest (each test in its own process), and the examples in the
  docs, in the `test-release` profile: release without LTO and debug info
- `tools/check-crates.py`: each crate depends only on what `tools/layers.txt` lets it, and
  the crates meant for every system build for the browser and for Android
- `tools/sizes.sh`, which lists the files over 800 lines and fails nothing
- cargo-machete (a dependency no source uses), cargo-deny (known vulnerabilities, licenses,
  where crates come from; `deny.toml`), typos (spelling; `_typos.toml`), shellcheck and
  shfmt on the scripts, taplo on the TOML files (`.taplo.toml`), actionlint on the workflow
- `tools/cross-check.sh`, where zig is installed: clippy with warnings as errors for
  Windows and Linux, over every crate with its tests, since what is only compiled there
  is linted nowhere else
- `tools/budget.py`: what the app costs, against `tools/budgets.txt`

`tools/setup.sh` installs the tools these call. A check whose tool is missing is skipped
and named, so the gate runs on a machine that has only Rust.

It is one script so the hook, CI and this file cannot disagree about what it contains. CI
(`.github/workflows/desktop-ci.yml`) runs only when started by hand: the gate on a Mac, the core's
tests on Windows and Linux, and the Mac's app bundle. The gate does not make the bundle.

The tests run in release: with debug assertions on, a check inside the engine can stop a
window test (PLAN.md, Known about the engine).

## Architecture

### Crates and dependency direction

The Rust is one cargo workspace (the root `Cargo.toml`): the shared crates under `core/` and
the desktop shell. One lock file, one `target/`. A crate has one role, and
`tools/layers.txt` says which crates it may depend on; the gate holds every crate to it.

```
                              ┌─ player ─┬─ dsp
desktop shell ─── app ────────┼─ audio   └─ sources (another repository)
(apps/desktop)                ├─ skin ── walkit (the engine, another repository)
                              └─ ui
```

| Crate | Role | May depend on |
| --- | --- | --- |
| `rackkit` ([rackkit](https://crates.io/crates/rackkit) crate) | The effects: the engine that runs a graph of primitives, the rack, Lua plug-ins | none of ours |
| `alpaca-sources` ([alpaca-sources](https://github.com/mattijsf/alpaca-sources) repository, by revision) | What a music source is; the desktop's sources that are programs. Shared with the sources, which pass its conformance checks | none of ours |
| `alpaca-library` (`core/library`) | The Media Library's index: an SQLite file, the scan that fills it from folders and from what music sources list, the pages a window asks for | none of ours |
| `alpaca-tags` (`core/tags`) | What a music file says of itself: tags, length, picture, read without decoding | none of ours |
| `alpaca-shelves` (`core/shelves`) | What a Media Library shows beside its index, with no window in it: the places it is looked at from, what it asks the music sources and what they answered | `alpaca-library`, `alpaca-sources` |
| `alpaca-browse` (`core/browse`) | The Media Library as the core draws it: its window over the index and the sources, what a pick in one list does to the others, laid out for the place picked | `alpaca-library`, `alpaca-shelves`, `alpaca-sources`, `alpaca-ui` |
| `alpaca-player` (`core/player`) | The playlist, the transport, decoding, radio, the way from a file to samples, the spectrum | `rackkit`, `alpaca-sources`, `alpaca-tags` |
| `alpaca-audio` (`core/audio`) | The system's audio device: the Mac's output unit, cpal elsewhere | `alpaca-player`, for the device trait |
| `alpaca-ui` (`core/ui`) | What the app draws its own windows with: a painter of smooth shapes and text, and panels of controls | `alpaca-prefs` |
| `alpaca-prefs` (`core/prefs`) | Canonical cross-platform Settings, Effects Rack, and Music Sources schema, view models, and capability filtering | `alpaca-i18n` |
| `alpaca-skin` (`core/skin`) | The skin engine's host: skin files, the fonts under every skin, the renderer, a skin's windows as pixels | none of ours |
| `alpaca-avs` (`core/avs`) | Winamp's Advanced Visualization Studio (`.avs`): binary preset parser and writer, ns-eel scripting (`projectm-eval`), 576-sample audio and beat detector, and CPU framebuffer pipeline | none of ours |
| `alpaca-app` (`core/app`) | The app: commands, menus, preferences, requests, screens, settings. It ties the others together | all above |
| `alpaca-desktop` (`apps/desktop`) | The shell | `alpaca-app`, and `alpaca-player` for the status it reads |
| `alpaca-android` (`core/android`) | The core for the Android app: a JNI library its Kotlin asks, so far for the Media Library's index | `alpaca-library` |
| `alpaca-scratch` (`core/scratch`) | For tests only: the folder a test writes in | none of ours; any crate may name it under its `dev-dependencies` |

- **`player`, `skin` and `ui` do not know each other.** Only `app` knows all three: it hands
  the skin the player as the engine's `Player` (`skin_player.rs`), and the player a way to
  open the audio device.
- **A shell depends on `app` and on nothing behind it**, but for the types of the player it
  reads. It uses `alpaca_app::App` and makes every call through `App::guarded`. A shell
  does not open a skin, read a setting or build a playlist itself: it asks the app.
- **`app` decides, the shell does.** The app knows the command line, the menu, what each
  command does, what a skin's buttons ask for, what a start puts back and what a quit keeps.
  What only the system can do it asks of the shell as a `Request`: quit, hide, let the
  listener pick a file, show a menu at a place, show a window. A shell draws, opens panels
  and keeps timers. The test for where a line goes: would another shell have to write
  it again? Then it is a crate's under `core/`.
- **Only `app` reads and writes the settings.** The other crates are handed values.
- **A crate below the app is for every system.** It starts no thread and no process, opens
  no file by a path it made up, asks no clock, and has no audio device and no network in
  it, unless a feature that says so is on (`lua`, `program`, `http`, `threads`). The crates under
  `[portable]` in `tools/layers.txt` are built for the browser (`wasm32-unknown-unknown`)
  and for Android by the gate, with their default features off. Not there yet, and named
  in PLAN.md: the player decodes on threads it starts and its rack needs Lua; the skin
  host asks the clock and looks for the system's Arial and Tahoma by path; `alpaca-shelves`
  asks the clock for when a source that could not answer is asked again.
- **A heavy outside crate is used in one place** (`[only]` in `tools/layers.txt`): the Lua
  DSP engine (`rackkit`) in `alpaca-player` and `alpaca-app`, the decoders in `alpaca-player`, the audio device's crates
  in `alpaca-audio`, pictures and zip in `alpaca-skin`. The engine, walkit, is used by
  `alpaca-skin`, by `alpaca-app` and, for its font reader alone, by `alpaca-ui`.
- **The engine is walkit from its git repository, by release tag** (the root `Cargo.toml`). It
  changes too often for crates.io to keep up. It is not changed from here. What it lacks is
  noted in PLAN.md and worked around in `alpaca-skin`. When the app needs what walkit's
  main branch has and no release yet, a `rev` of that branch takes the tag's place until the
  release.
- **A `cfg(target_os)` belongs in few places**: `alpaca-audio` (the device), the list of
  system fonts in `core/skin/src/host.rs` and `core/app/src/ui_fonts.rs`, the app's folder
  in `core/app/src/settings.rs`, and a shell.
- **A new area names its crate first.** A new crate gets its line in `tools/layers.txt` and
  its row here before its first source file.
- **A crate's tests need nothing above it.** A test that needs the whole app is the app's.
- **What the app costs has a budget** (`tools/budgets.txt`): the start, a step, the panels,
  each effect, memory. `tools/budget.py` measures them without a window and the gate fails
  when one is over, unless the machine has more to do than it has cores. A budget is raised
  by hand, in a commit that says why.

### Layout

| Path | What it is |
| --- | --- |
| `core/app/src/` | The app, one `impl App` over several files: `lib.rs` the start, the look and saving; `options.rs` the command line; `request.rs` the commands' numbers, the menus' numbers and what the app asks of a shell; `pointer.rs` the mouse: presses, short taps, hover, tooltips and cursors; `menu.rs` every menu as text; `now_playing.rs` the song as the system's media controls show it, and their keys; `commands.rs` what each command and each pick does; `playlist.rs` the selection, file info and the list as a web page; `prefs.rs` the preferences as pages of rows and what setting one does; `worn.rs` the skin worn, its windows' places, the step and what the skin's buttons ask; `skin_player.rs` the player as the skin's engine sees it; `screens.rs` the screens and the rules that keep a window where one shows it; `visualizer.rs` where the visualizer shows, its presets and keys; `effects.rs` the Effects window as the app sees it; `sources.rs` the sources found and played; `accounts.rs` who is signed in at each source, the sign-in the listener started, what each source has to set and the Preferences' page for the sources; `panels.rs` the windows the app draws itself and the mouse on them; `tips.rs` the tooltip beside the mouse; `popup.rs` a menu drawn for a shell on a system with no menus; `dialogs.rs` what the app asks in a window of its own: a stream's address, Jump to file, Jump to time, the Skin Browser and the list of bookmarks; `bookmarks.rs` the bookmarks and their file; `icon.rs` the app's icon as pixels; `ui_fonts.rs` the fonts those are written in; `checks.rs` every window written as a picture and what a stretch of a run cost; `settings.rs` the one file kept between runs; `vis.rs` the Visualizer's presets. `library.rs` is the Media Library in the app: its folders and the music sources as catalogs of the index, the index it asks, the scan on a thread of its own, the Preferences' page; `library/shown.rs` the library's window (`alpaca-browse`) in the app (opening, the step that draws it, its pixels), `library/input.rs` the mouse and the keys on it, `library/art.rs` the album covers that window shows, read on a thread started for them, `library/kept.rs` the folder a source's pictures are kept in between runs. |
| `core/prefs/src/` | Canonical portable Settings, Effects Rack, and Music Sources schema: `lib.rs` capabilities, routes and icons; `model.rs` tree and item kinds; `rack.rs` signal-chain effects rack VM and taper helpers; `sources.rs` source detail VM; `build.rs` unified builder with capability filtering. |
| `core/ui/src/` | `panel/`: a window of controls, pages of rows, laid out, drawn and answered; `settings/`: modern `tokens.json`-driven responsive 2-pane/1-pane settings, signal-chain effects rack, and inline source settings view. `paint.rs`: boxes with round corners, rings, lines and shadows, smooth, at the screen's own pixels, and which part of a window two lists of shapes differ in. `text.rs`: the fonts and the letters. `tip.rs`: a tooltip. `menu.rs`: a popup menu, for a system with none of its own. `field.rs`: a line of text being typed; `dialog.rs` with `dialog/draw.rs`: a small window that asks for such a line, a row of a list, or both. `pen.rs`: what panels and dialogs are drawn with, places in units turned into shapes in pixels. `list.rs` is a list of rows in columns of any length, which asks for the rows it shows, with headings, a picture or an icon at a row's start, columns that share the width, and its rows as tiles side by side where asked (`list/draw.rs` draws it); `icon.rs` the icons, drawn from lines; `browser.rs` with `browser/draw.rs` the window a Media Library is browsed in (four such lists, a search field, a card that says what the tracks are of, buttons, a corner to size it by); `parts.rs` the close button and the text field that more than one window has. |
| `core/skin/src/` | `lib.rs`: the engine running one skin, its windows set out apart, each drawn into its own pixels. `host.rs`: what the engine asks of an app: pictures decoded, text measured, actions and switches. `fonts.rs`: Arial and Tahoma under every skin, the system's real fonts where it has them, else the stand-ins in `core/resources/fonts`. `render.rs`: a window's draw list into pixels, only what changed. |
| `core/player/src/` | `lib.rs` the player and its making, `entry.rs` what the playlist holds, `playlist.rs` the list and its files, `transport.rs` loading, playing and moving on, `heard.rs` volume, equalizer, spectrum and wave, `decode.rs` decoding and radio, `output.rs` what the audio thread runs, `device.rs` the audio device as the player needs it. |
| `core/audio/src/` | The devices behind that: `coreaudio.rs`, `portable.rs` (cpal), and `resample.rs` for a song at another rate than the device's. |
| `core/library/src/` | `schema.rs` the index's file and tables, `catalogs.rs` what a scan writes of the music sources' catalogs, `scan.rs` the walk through the listener's folders (it is handed what lists a folder and what reads a file), `guess.rs` what an untagged file is taken to be from its folders, `order.rs` every track's place worked out after a scan, `gone.rs` what a scan found gone, taken out at its end with the plays carried to a file that only moved, `ask.rs` the questions a window asks about tracks: counts, pages and what a search narrows the lists to, `kept.rs` a view in another order kept as a list of rows, `groups.rs` the lists of artists, albums, genres and folders: counted, paged, ordered as asked and one of them found by name with its row, `names.rs` how names are compared, without capitals and accents. |
| `core/browse/src/` | `window.rs` the window the library is browsed in, over the places and the questions of `alpaca-shelves`; `laid.rs` how it is laid out for what it shows (the rows down its side with their icons, the tracks' columns, the card over them); `again.rs` its lists counted again under what is picked, after a search, another order or a scan; `leads.rs` where a track's artist, album and source lead when pressed; `beyond.rs` the music sources' answers put into its lists, with the window saying what is picked and whether the typing and the picking rest; `screen.rs` what every host does with the window: what a press or a key comes to (`act`), what waited for the sources to play (`ready`), the line at its bottom (`says`), its drawing where it changed (`paint`). |
| `core/shelves/src/` | `places.rs` the places of a library, the rows they make down a window's side and the tracks each has; `asks.rs` questions to the music sources, each asked apart from the thread that draws, and their answers kept; `lists.rs` the playlists the sources have, gathered from their answers and kept while one cannot say; `looks.rs` what is asked of a source for what is picked (a playlist's tracks, what a search finds there, what it has of an artist) and what comes of its answer; `lent.rs` a source's track as a list has it, and how what a source names is told to be what the library has, for those two; `notes.rs` what an empty list of tracks says. |
| `core/tags/src/` | `lib.rs`: `read` for a file's tags, length and format, `picture` for its cover, `collect` for the names tags go by, which the player uses on what it opens. |
| `core/avs/src/` | The AVS visualizer engine: `parser.rs`, `preset.rs`, `components.rs`, `reader.rs` and `fields.rs` for reading `.avs` presets; `eel.rs` with `csrc/` for `projectm-eval` and AVS's five ns-eel functions; `frame.rs`, `buffers.rs`, `blend.rs`, `draw.rs` and `engine.rs` for the framebuffer pipeline and Effect Lists; `audio.rs` and `beat.rs` for the 576-sample window, 512-point FFT and beat detector; `idle.rs` and `author/` for writing presets and the built-in `AlpacaPack`. |
| `core/android/src/` | `index.rs` the native methods of the index, the only file that knows JNI and the only one with unsafe code; `asked.rs` each question as a packed buffer in and one out; `packed.rs` the packing. The Android app builds it (`apps/android/core/shared`) and wraps it in Kotlin there. |
| `core/*/tests/`, `core/*/examples/` | Each crate's tests, a file to an area, and the programs that measure it (`effectcost`, `drawcost`, `budget`). The app's are `start`, `menus`, `skin_windows`, `playlist`, `visualizer`, `panel`, `screens`, `settings`, `sources`, `accounts`, `failed` and `skin_player`, with what they share in `tests/common`. |
| `core/resources/` | What comes with the app on every system: the built-in skins, the fonts, the wasabi element set and the effect plug-ins. The shell finds this folder beside the program or in the Mac's bundle and hands its path to the app; the tests read it in place. |
| `apps/desktop/src/` | The shell: `main.rs` finds what comes with the app and starts the event loop; `shell.rs` makes the app, steps it, answers its requests and runs the event loop, with `shell/windows.rs` for OS-window cluster lifecycle, placement, compositing, retiring and focus/WM reconciliation, `shell/groups.rs` for grouping touching skin windows into merged OS clusters, `shell/checks.rs` for what the command line asks it to do by itself, `shell/shown.rs` for one OS window as made, `shell/mouse.rs` for pointer coordinates, drags and buttons, `shell/typing.rs` for the keys a window gets, what they type and the clipboard, `shell/cursors.rs` for the cursor over the skin and `shell/vis.rs` for where Milkdrop shows and its timers; `milkdrop.rs` is Milkdrop itself, with `milkdrop/engine.rs` libprojectM's C interface as loaded and `milkdrop/canvas.rs` the OpenGL context and its window; `keys.rs` names the keys as the app knows them; `present/` is the part written for each system (`mod.rs` holds shared pixel scaling and cross-platform defaults): `windows.rs` layered windows, the screens, popup menus and messages, `mac.rs` a layer with an `IOSurface`, the menu bar, the window group, the panels that pick files and the files Finder opens, `other.rs` the same through softbuffer for Linux, with `other/x11.rs` for what is asked of the X server itself (shapes, stacking, `_GTK_FRAME_EXTENTS`, `_NET_WM_WINDOW_OPACITY`, focus), `other/menu.rs` for popup menus in windows of their own, `other/ask.rs` for `xdg-desktop-portal` / `zenity` / `kdialog` file pickers, `other/reveal.rs` for `FileManager1.ShowItems`, and `other/copy.rs` for text put on the clipboard; `usage.rs` the processor time and memory `--bench` prints; `media.rs` the system's media controls, with a module for each system under `media/` (`mac.rs`, `smtc.rs` for Windows, `mpris.rs` for Linux). |
| `apps/desktop/windows/` | `alpaca.ico`, the icon of the program's file, made by `tools/icon.sh`; `tools/build-windows.sh` links it in with the file's name and version. |
| `apps/desktop/linux/` | `alpaca.desktop`, the entry a Linux desktop lists the app by; `tools/package.sh` puts it in the archive. |
| `apps/mac/` | The Mac's bundle: `Info.plist` and the icon (`icon/alpaca.svg`, `Resources/AppIcon.icns`). `tools/bundle-mac.sh` puts the shell and `core/resources` in it. |
| `vis/` | Builds libprojectM from `third_party/projectm` as a library beside the app: `build-projectm.sh` for the Mac, `build-projectm-windows.sh` for Windows from a Mac or Linux, with GLEW. `fresh-buffers.h`, included ahead of projectM's sources on the Mac, gives a vertex buffer new storage before projectM writes it again. |
| `tools/` | The gate and what it calls (`check-crates.py` with `layers.txt`, `budget.py` with `budgets.txt`, `sizes.sh`, `cross-check.sh`), `coverage.py`, `setup.sh`, `build-windows.sh`, `bundle-mac.sh`, `package.sh` (the Windows and Linux builds as archives with `resources` and Milkdrop's libraries, debug info stripped), `linux-run.sh` with `linux/` (the shell built and run on Linux in a container, with nobody at the screen), and `icon.sh`, which makes the Mac's icon, `core/resources/icon.png` and the Windows `.ico` from Alpaca's own (`apps/mac/icon/alpaca.svg`). |
| `spikes/` | Experiments kept for their findings; outside the gate. |

**The split rule.** A file that holds two concerns is split by concern, not by length; the
gate lists the files over 800 lines as the ones to look at. Another shell gets a folder
beside `apps/desktop/`.

### Threads

- Everything runs on the one thread the shell made the app on, but the audio. The app, the
  skin and the player are `Rc` and `RefCell` on purpose: they are not shared.
- A song is decoded on its own thread, which fills a ring. The device's callback empties it
  and applies the equalizer, the effects, the balance and the volume.
- **The audio callback takes no lock and allocates nothing.** What the listener changes
  reaches it as atomics (`output::Shared`) or as commands through a ring (`dsp::rack`). A
  chain of effects the rack swaps out is handed back to the main thread to be dropped there.

### State

- **The app owns what lasts**: the player, the settings, the skin worn, the size, staying on
  top, the opacity, the Visualizer's presets, which plug-ins are the listener's own. A shell
  owns only what dies with it: windows, timers, a menu being shown.
- **One place writes the settings**: `App::save`, which the shell calls when the app goes to
  the background and when it ends. A run that only looks or measures (`--dump`, `--bench`,
  `--click`, `--key-window`) reads no settings and leaves none.
- **Places on the screen are in points on one desktop**, with y down from a corner the
  shell picks, the same on every system; a layout pixel is `zoom` points. The shell reports
  its screens as rectangles in that space (`App::set_screens`), and again when they change;
  the app keeps which screen each window is on and keeps every window where a screen shows
  it (`app/screens.rs`). The engine counts from `App::origin`, the top left of the screen the
  main window is on. A shell turns places into its system's own.
- **A window of controls is described by the app and drawn by the core.** The preferences
  and the effect rack are pages of rows of a few kinds (a switch, a choice, a slider, a
  button, text). `alpaca-ui` draws them (`panel/`, with `paint.rs`) and a shell shows them
  with the skin's windows (`App::windows`). Such a window is not the skin's: it keeps its
  size when the skin is shown larger, and has the screen's pixels (`App::set_panel_scale`),
  so its place is kept in points. A new preference is a row and a line in
  `set_preference`, with a test, and no shell changes.
- **The shell learns of a change by a request**, not by asking: `skin` when another is worn,
  `look` when the size, the opacity or staying on top changed, `menu` when the bar did.

### Speed

- **Nothing runs when nothing changes.** The shell sleeps until `next_due_ms`, and does not
  step the app at all while no window is in sight; a playing song is then only asked twice a
  second whether it is over.
- **Only what changed is drawn**, and only the changed part of a window is handed over.
- **The first window comes before everything else.** The songs of a start are read after
  the skin's first drawing; plug-ins load when the Effects window opens, or at the start only
  when one was left on.
- **A change to the step, the renderer or the audio path is measured before and after** with
  `--bench`, playing and idle, and PLAN.md's table is brought up to date.

## Testing

A change is done when the gate passes and, where it shows, the app was looked at with
`--dump`.

- **Every mechanical bug gets a regression test.** Write the failing test first, then fix.
  Mechanical means deterministic: parsing, places, value mapping, what a command does. If a
  bug cannot be caught in a test of the core, the logic is in the wrong place: move it there.
- **A feature ships with its tests in the same change.**
- **No test opens a window or the audio device, and none makes a sound.** A test's player is
  `Player::silent()`, which decodes and keeps time and plays nothing. So the same tests run
  on every system.
- **A test makes its own files** in a scratch folder: songs as WAV bytes, settings, presets.
  The skins are the ones that come with the app. The folder comes from
  `alpaca_scratch::folder(name)`, never from the temporary folder directly: a test gets
  the same folder at every run, emptied first, under `alpaca-tests` in the system's
  temporary folder, so what the tests leave is a fixed number of folders and not one more
  for each run. `tools/budget.py`'s example takes its folders there as well.
- **What only a shell can show is checked through the app**: `--dump` for pictures,
  `--bench` for cost, `--click`, `--hover`, `--cycle`, `--key`, `--type`, `--press-pref`, `--key-window` and `--quit-after` for what
  a click, a switch of the Preferences window, the keys going to another window or a restart
  does. `--then-click` and `--then-hover` come after the keys and the text, with
  `--dump-after` for the picture: a click in a window a key opened, as the library's.
  What nobody has checked is said so in PLAN.md.
- **A tool checks what a tool can.** What the code does is shown by a test or a type, not
  by a comment that can go stale:
  - a format or a menu is kept as a file that fails when it changes: the menus in
    `core/app/tests/snapshots` (insta; `INSTA_UPDATE=always` keeps a wanted change), a
    drawn panel in `core/ui/tests/golden` (`ALPACA_GOLDEN=write`);
  - what reads text from outside is tried with random input (proptest): a source's
    answers, the settings file, the mouse on a panel;
  - a crate's top doc shows its main use in an example that is compiled and run.
- **Slower checks are run by hand and before a release** (`tools/deep.sh`): the share of
  each crate's lines the tests reach, against `tools/coverage.txt`; each crate's public
  surface, written to its `api.txt`, so a commit shows what it added to it; changes to the
  code that no test notices (cargo-mutants); unused dependencies, exactly.

## Code style

- **Rust formatting** is rustfmt with its defaults; there is no `rustfmt.toml`. TOML is laid
  out by taplo (`.taplo.toml`), scripts by shfmt (`.editorconfig`).
- **Rust lints** are clippy's pedantic set, with the list of exceptions in the root `Cargo.toml`
  and the thresholds in `clippy.toml`. For a new finding, fix the code. If the rule does not
  fit, change the list with a comment that says why. In the code a finding is waived with
  `#[expect(..., reason = "...")]`, never a bare `#[allow]`: the reason is read, and the
  line fails once the finding is gone.
- **A function is under 120 lines**, not too deep and with few ways through it (clippy
  checks all three). A table of cases that is longer says why.
- **`pub` means another crate may use it**; what only the crate uses is `pub(crate)`
  (`unreachable_pub`).
- **Every public item has a doc comment** (`#![warn(missing_docs)]`), and a function that
  can fail says when under `# Errors`.
- **Unsafe code is in a shell's part for its system only** (`apps/desktop/src/present/`); every other
  crate has `#![forbid(unsafe_code)]`. Every unsafe function says what its caller promises under
  `# Safety`.
- **A panic stops at `App::guarded`**: the call gives its fallback answer, and a skin whose
  engine panicked does nothing more. Library code does not `unwrap` what can fail at run
  time; what can go wrong for the listener is a `Result` with a message they can read.
- **The shell's code opens, draws and forwards.** An `if` that decides what the app does is
  in the wrong crate.
- **Comments and docs** say what the code does and why, in plain words. Every source file
  starts with the SPDX line.
- **Commits**: a conventional type, then a sentence that says what is now true. No
  attribution lines. Branches are `type/topic`. Nothing is pushed unless asked.

## Rules

- No Winamp material in the repository: no base skin, no skins from the Skin Museum. The
  skins that come with the app are original.
- The player comes first; music sources from other apps come last, as extensions.
- Skins and plug-ins are untrusted input. A skin's script runs inside the engine's limits; a
  plug-in runs in a Lua sandbox that can only describe a graph, and the graph is checked
  before it is built.
- Run `tools/gate.sh` before every push; the pre-push hook does.
- When a step is finished, PLAN.md's Status and log are brought up to date in the same
  change.
