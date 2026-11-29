# Alpaca for the desktop: engineering notes

Alpaca for the desktop is Winamp's player on macOS, and later Windows and Linux: classic and
modern skins run by the walkit engine, each of a skin's windows a window of its own on the
desktop, with a real player behind them. It is built in two parts. `core/` is a Rust crate
that is the app, the same on every system. A shell is the part written for one system;
`apps/mac/` is the Mac's, in Swift; `apps/desktop/` is the one for Windows and Linux, in
Rust, started, which also runs on the Mac and is to take the Swift shell's place. `apps/android/` is the Android app, which has its own
build and notes and does not use the core yet; `apps/web/` is kept for a shell on the core
built for WebAssembly.

Two things decide most questions here. Speed is the first measure: an idle player costs
nothing, and a playing one a few percent of a core. And whatever a second shell would have to
write again belongs in the core.

[PLAN.md](PLAN.md) has the order of work and where it stands. [PORTING.md](PORTING.md) has
what a shell for another system has to do.

## Commands

```bash
tools/gate.sh                         # the push gate: format, lints, docs, tests, header, Swift
cargo test --workspace --release      # the tests alone
cargo fmt --all                       # format the Rust
xcrun swift-format format -i -r apps/mac/Sources  # format the Swift
tools/cross-check.sh                  # the core and apps/desktop checked for Windows and Linux (needs zig)
tools/build-windows.sh                # apps/desktop built for Windows on ARM (needs zig)
(cd apps/mac && xcodegen generate)    # the Xcode project, after project.yml changes
xcodebuild -project apps/mac/Alpaca.xcodeproj -scheme Alpaca -configuration Release \
  -derivedDataPath build build        # the Mac's app; it builds the core itself (core/ffi/build.sh)
build/Build/Products/Release/Alpaca.app/Contents/MacOS/Alpaca [skin] [songs...]
```

`--dump <folder>` writes every window as a PNG after two seconds and quits: the way to look at
a change with nobody at the screen. `--bench <seconds>` prints what that stretch cost. Both
start from no settings and leave none. Add `--volume 0` to every run that is not for
listening.

### Setup

It needs Xcode, rustup's Rust (`rust-toolchain.toml` names the toolchain and its components)
and [XcodeGen](https://github.com/yonaskolb/XcodeGen). Run `lefthook install` once
(`brew install lefthook`). It wires three hooks:

- pre-commit: rustfmt, swift-format (`.swift-format`), the C header check, spelling, and the
  layout of TOML files and scripts, only for what a commit touches. Checks only; nothing is
  rewritten.
- commit-msg: Conventional Commits (`tools/check-commit-message.sh`).
- pre-push: the gate.

If a hook fails, fix the problem; do not commit or push with `--no-verify`.

`tools/setup.sh` installs the tools the gate calls beyond Rust's own.

Two things are optional. zig is the C compiler `tools/cross-check.sh` uses for the other
systems; the gate runs the cross-check where zig is there. CMake builds libprojectM for the
Visualizer from the `third_party/projectm` submodule, which the Android app builds too (`git
submodule update --init --recursive third_party/projectm`, then `vis/build-projectm.sh`); the app builds and runs without it.

### The gate

`tools/gate.sh` runs, in order:

- `cargo fmt --check`, for every crate of the workspace
- `cargo clippy --all-targets` with warnings as errors, and once more on a Mac with the
  `portable-output` feature, so the audio device every other system uses is linted too
- `cargo doc` with warnings as errors, which finds a doc link that leads nowhere
- the tests in release, with cargo-nextest (each test in its own process), and the examples
  in the docs
- `tools/check-crates.py`: each crate depends only on what `tools/layers.txt` lets it, and
  the crates meant for every system build for the browser and for Android
- `tools/sizes.sh`, which lists the files over 800 lines and fails nothing
- cargo-machete (a dependency no source uses), cargo-deny (known vulnerabilities, licenses,
  where crates come from; `deny.toml`), typos (spelling; `_typos.toml`), shellcheck and
  shfmt on the scripts, taplo on the TOML files (`.taplo.toml`), actionlint on the workflow
- a check that `core/ffi/include/alpaca_core.h` and `core/ffi/src` name the same functions
- `swift-format lint --strict` on the Mac's shell
- `tools/cross-check.sh`, where zig is installed: clippy with warnings as errors for
  Windows and Linux, over every crate with its tests, since what is only compiled there
  is linted nowhere else
- `tools/budget.py`: what the app costs, against `tools/budgets.txt`

`tools/setup.sh` installs the tools these call. A check whose tool is missing is skipped
and named, so the gate runs on a machine that has only Rust.

It is one script so the hook, CI and this file cannot disagree about what it contains. CI
(`.github/workflows/desktop-ci.yml`) runs only when started by hand: the gate on a Mac, the core's
tests on Windows and Linux, and a build of the Mac's app. The gate does not build the app.

The tests run in release: with debug assertions on, a check inside the engine can stop a
window test (PLAN.md, Known about the engine).

## Architecture

### Crates and dependency direction

The Rust is one cargo workspace (the root `Cargo.toml`): the shared crates under `core/` and
the desktop shell. One lock file, one `target/`. A crate has one role, and
`tools/layers.txt` says which crates it may depend on; the gate holds every crate to it.

```
desktop shell ─┐              ┌─ player ─┬─ dsp
(apps/desktop) ├─ app ────────┼─ audio   └─ sources
Swift shell ─ ffi             ├─ skin ── walkit (the engine, another repository)
(apps/mac)                    └─ ui
```

| Crate | Role | May depend on |
| --- | --- | --- |
| `alpaca-dsp` (`core/dsp`) | The effects: the engine that runs a graph of primitives, the rack, Lua plug-ins | none of ours |
| `alpaca-sources` (`core/sources`) | What a music source is; the desktop's sources that are programs | none of ours |
| `alpaca-player` (`core/player`) | The playlist, the transport, decoding, radio, the way from a file to samples, the spectrum | `alpaca-dsp`, `alpaca-sources` |
| `alpaca-audio` (`core/audio`) | The system's audio device: the Mac's output unit, cpal elsewhere | `alpaca-player`, for the device trait |
| `alpaca-ui` (`core/ui`) | What the app draws its own windows with: a painter of smooth shapes and text, and panels of controls | none of ours |
| `alpaca-skin` (`core/skin`) | The skin engine's host: skin files, the fonts under every skin, the renderer, a skin's windows as pixels | none of ours |
| `alpaca-app` (`core/app`) | The app: commands, menus, preferences, requests, screens, settings. It ties the others together | all above |
| `alpaca-ffi` (`core/ffi`) | The app as a C interface, for the Swift shell; it goes when that shell goes | `alpaca-app` and the crates whose types it hands over |
| `alpaca-desktop` (`apps/desktop`) | The shell in Rust | `alpaca-app`, and `alpaca-player` for the status it reads |

- **`player`, `skin` and `ui` do not know each other.** Only `app` knows all three: it hands
  the skin the player as the engine's `Player` (`skin_player.rs`), and the player a way to
  open the audio device.
- **A shell depends on `app` and on nothing behind it**, but for the types of the player it
  reads. A shell in Rust uses `alpaca_app::App` and makes every call through `App::guarded`;
  the Swift shell uses `ffi`, the same thing in C. A shell does not open a skin, read a
  setting or build a playlist itself: it asks the app.
- **`app` decides, the shell does.** The app knows the command line, the menu, what each
  command does, what a skin's buttons ask for, what a start puts back and what a quit keeps.
  What only the system can do it asks of the shell as a `Request`: quit, hide, let the
  listener pick a file, show a menu at a place, show a window. A shell draws, opens panels
  and keeps timers. The test for where a line goes: would a shell for Windows have to write
  it again? Then it is a crate's under `core/`.
- **Only `app` reads and writes the settings.** The other crates are handed values.
- **`ffi` holds no logic**, and nothing new is added to it. Every function turns its
  pointers into Rust values, calls one method and turns the answer back.
- **A crate below the app is for every system.** It starts no thread and no process, opens
  no file by a path it made up, asks no clock, and has no audio device and no network in
  it, unless a feature that says so is on (`lua`, `program`, `http`). The crates under
  `[portable]` in `tools/layers.txt` are built for the browser (`wasm32-unknown-unknown`)
  and for Android by the gate, with their default features off. Not there yet, and named
  in PLAN.md: the player decodes on threads it starts and its rack needs Lua; the skin
  host asks the clock and looks for the system's Arial and Tahoma by path.
- **A heavy outside crate is used in one place** (`[only]` in `tools/layers.txt`): the Lua
  interpreter in `alpaca-dsp`, the decoders in `alpaca-player`, the audio device's crates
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
| `core/app/src/` | The app, one `impl App` over several files: `lib.rs` the start, the look and saving; `options.rs` the command line; `request.rs` the commands' numbers, the menus' numbers and what the app asks of a shell; `pointer.rs` the mouse: presses, short taps, hover, tooltips and cursors; `menu.rs` every menu as text; `commands.rs` what each command and each pick does; `playlist.rs` the selection, file info and the list as a web page; `prefs.rs` the preferences as pages of rows and what setting one does; `worn.rs` the skin worn, its windows' places, the step and what the skin's buttons ask; `skin_player.rs` the player as the skin's engine sees it; `screens.rs` the screens and the rules that keep a window where one shows it; `visualizer.rs` where the visualizer shows, its presets and keys; `effects.rs` the Effects window as the app sees it; `sources.rs` the sources found and played; `panels.rs` the windows the app draws itself and the mouse on them; `ui_fonts.rs` the fonts those are written in; `checks.rs` every window written as a picture; `settings.rs` the one file kept between runs; `vis.rs` the Visualizer's presets. |
| `core/ui/src/` | `panel/`: a window of controls, pages of rows, laid out, drawn and answered; the same under every skin, light or dark as the system is, in units that a screen's sharpness turns into pixels (`mod.rs` the panel, its layout and the mouse; `rows.rs` pages and rows; `palette.rs` the colors; `draw.rs` the shapes). `paint.rs`: boxes with round corners, rings, lines and shadows, smooth, at the screen's own pixels, and which part of a window two lists of shapes differ in. `text.rs`: the fonts and the letters. |
| `core/skin/src/` | `lib.rs`: the engine running one skin, its windows set out apart, each drawn into its own pixels. `host.rs`: what the engine asks of an app: pictures decoded, text measured, actions and switches. `fonts.rs`: Arial and Tahoma under every skin, the system's real fonts where it has them, else the stand-ins in `core/resources/fonts`. `render.rs`: a window's draw list into pixels, only what changed. |
| `core/player/src/` | `lib.rs` the player and its making, `entry.rs` what the playlist holds, `playlist.rs` the list and its files, `transport.rs` loading, playing and moving on, `heard.rs` volume, equalizer, spectrum and wave, `decode.rs` decoding and radio, `output.rs` what the audio thread runs, `device.rs` the audio device as the player needs it. |
| `core/audio/src/` | The devices behind that: `coreaudio.rs`, `portable.rs` (cpal), and `resample.rs` for a song at another rate than the device's. |
| `core/dsp/src/` | `graph/` is the engine that runs a graph of primitives (`mod.rs` the graph, `compile.rs` the checks and the lowering, `program.rs` the compiled program, `prims.rs` the arithmetic, `engine.rs` the run); with the feature `lua`, Lua plug-ins (`lua.rs`) describe such a graph, `rack.rs` is the chain the audio passes through and `describe.rs` spells the rack out for an Effects window. |
| `core/sources/src/` | `lib.rs` the contract: questions, answers, tracks, what the player needs of a source. With the feature `program`, `program.rs` is the desktop's transport: a source that is a program, asked in lines of text and read as plain samples. |
| `core/ffi/` | The C interface, by what it takes: `app.rs`, `player.rs`, `skin.rs`. `include/alpaca_core.h` is written by hand, in step with it. `build.sh` builds the library the Xcode project links. |
| `core/*/tests/`, `core/*/examples/` | Each crate's tests, a file to an area, and the programs that measure it (`effectcost`, `drawcost`, `budget`). The app's are `start`, `menus`, `skin_windows`, `playlist`, `visualizer`, `panel`, `screens`, `settings`, `sources` and `skin_player`, with what they share in `tests/common`. |
| `core/resources/` | What comes with the app on every system: the built-in skins, the fonts, the wasabi element set and the effect plug-ins. Each shell bundles this folder and hands its path to the app; the tests read it in place. |
| `apps/mac/Sources/` | The Mac's shell: `main.swift` answers the app's requests and draws its menus; `SkinController.swift` steps the app and places the windows; `SkinWindow.swift` shows pixels; `SkinCursors.swift` shows the cursor the app names; `Tooltip.swift` shows the tooltip the app gives; `WindowCycle.swift` is Command-` through the app's windows; `Preferences.swift`, `Effects.swift`, `Visualizer.swift` and `NowPlaying.swift` are the Mac's own windows and media keys; `Checks.swift` is `--dump` and `--bench`. |
| `apps/desktop/src/` | The shell in Rust: `shell.rs` makes the app, steps it, places the windows and hands over the mouse and the keys; `keys.rs` names the keys as the app knows them; `present/` is the part written for each system: `windows.rs` layered windows, the screens, popup menus and messages, `mac.rs` a layer with an `IOSurface`, the menu bar and the window group, `other.rs` the same through softbuffer for Linux; `mod.rs` scales pixels by whole numbers. |
| `vis/` | Builds libprojectM from `third_party/projectm` as a library beside the app; `fresh-buffers.h`, included ahead of projectM's sources, gives a vertex buffer new storage before projectM writes it again. |
| `tools/` | The gate and what it calls (`check-crates.py` with `layers.txt`, `budget.py` with `budgets.txt`, `sizes.sh`, `check-header.sh`, `cross-check.sh`), `coverage.py`, `setup.sh`, `build-windows.sh`, and `icon.sh`, which makes the Mac's icon from Alpaca's own (`apps/mac/icon/alpaca.svg`). |
| `spikes/` | Experiments kept for their findings; outside the gate. |

**The split rule.** A file that holds two concerns is split by concern, not by length; the
gate lists the files over 800 lines as the ones to look at. A second shell gets a folder
beside `apps/mac/`.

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
- **A window of controls is described, not built, by the app.** The preferences are pages of
  rows of a few kinds (a switch, a choice, a slider, a button, text), and the effect rack is
  JSON of the same sort. The core draws the rows itself (`panel.rs`, with `paint.rs`) for a
  shell that shows the app's own windows (`App::set_draws_panels`, `App::windows`), which is
  the way on from here. Such a window is not the skin's: it keeps its size when the skin is
  shown larger, and has the screen's pixels (`App::set_panel_scale`), so its place is kept
  in points; the Swift shell still draws the kinds itself and knows nothing of what a row means. A
  new preference is a row and a line in `set_preference`, with a test, and no shell changes.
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
  The skins are the ones that come with the app.
- **What only a shell can show is checked through the app**: `--dump` for pictures,
  `--bench` for cost, `--click`, `--press-pref`, `--key-window` and `--quit-after` for what
  a click, a switch of the Preferences window, the keys going to another window or a restart
  does.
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
- **Unsafe code is in `alpaca-ffi` and in a shell's part for its system only**; every other
  crate has `#![forbid(unsafe_code)]`. Every unsafe function says what its caller promises under
  `# Safety`.
- **A panic stops at the C boundary**: the call gives its fallback answer, and a skin whose
  engine panicked does nothing more. Library code does not `unwrap` what can fail at run
  time; what can go wrong for the listener is a `Result` with a message they can read.
- **Swift formatting** is Apple's swift-format (`.swift-format`: 4 spaces, 120 columns), which
  comes with Xcode. The shell's code opens, draws and forwards; an `if` that decides what the
  app does is in the wrong language.
- **The C header is written by hand.** A function added to `ffi` is added to the header with
  the same words; the gate checks the names.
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
