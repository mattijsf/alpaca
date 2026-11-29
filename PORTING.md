# Other systems

The player is built to be the same on macOS, Windows and Linux, with as little as possible
written again for each. This page says what is shared, what a system's shell has to do, and
what is known about Windows and Linux before anyone has run it there.

## What is shared

`core/` is everything that does not touch a window: the skin engine's host, the renderer, the
player, decoding, internet radio, the equalizer, the effects and their Lua plug-ins, the
settings file, and the app itself (`app.rs`): the command line, the menu and what each of its
items does, what the skin's buttons ask for, the Visualizer's presets, what a start puts back
and what a quit keeps. It has no line that knows its system outside two places:

- `core/audio/`: the audio device. `coreaudio.rs` is the Mac's output unit;
  `portable.rs` is the `cpal` crate (WASAPI on Windows, ALSA on Linux) with a converter for a
  song at another sample rate than the device's. Both are the same four lines to the rest:
  open for a rate with something to fill blocks, start, stop.
- `core/skin/src/host.rs` and `core/app/src/ui_fonts.rs`: the lists of system fonts.
  And `core/app/src/settings.rs` names the app's folder on each system.

`cargo test --release` runs the same tests everywhere; none opens the audio device or a window.
`tools/cross-check.sh` lints every crate for Windows and Linux from a Mac, and
`.github/workflows/desktop-ci.yml` builds and tests it on all three, when started by hand.
The portable audio device also builds on a Mac, with `--features portable-output`: there it
was run and measured, with the right speed through its converter and no underruns.

The core has been linked and run on Windows 11 on ARM (in a VM), inside the desktop shell
below; the portable audio device ran there through WASAPI (the analyzer moves, and it reads
the blocks the device takes), at volume 0, so nobody listened. It has not been run on Linux.

## What a shell does

A shell is the part written for a system. There is one, `apps/desktop/`, in Rust, for
macOS, Windows and Linux, on `alpaca_app::App` as a crate. winit gives the windows and the
events on all three; `src/present/` is the part written for each system: layered windows on
Windows, a layer with an `IOSurface` and the system's menus on the Mac, softbuffer elsewhere.
`tools/build-windows.sh` builds it for Windows on ARM from a Mac with zig, and
`tools/bundle-mac.sh` puts it in the Mac's app bundle; the program looks for `resources`
beside it or in the bundle.

The shell makes the app from its command line, the folder of what comes with it and the size
of the main screen, says where all its screens are, and starts it. From then on it does three
things: it steps the app and shows the windows, it hands over the mouse, the keys and the
picks from the menu, and it answers what the app asks of it. It decides nothing.

| A shell's job | In `apps/desktop` |
| --- | --- |
| One window for each of the skin's, with no frame, placed where the app says | `Shell::apply`, from `App::windows`; on Windows the others are owned by the main window, as Winamp's are; on the Mac they are one group |
| The screens | `present::screens`: the monitors' work areas on Windows, the screens less the menu bar and the Dock on the Mac, winit's monitors elsewhere |
| Showing a window's pixels, scaled by whole numbers | `present::Surface`; `present::scale` where the system does not scale them itself |
| The windows the app draws (Preferences, Effects) | shown as the skin's are, from `App::windows`; the shell says how sharp the screen is (`App::set_panel_scale`, from winit's scale factor and `present::density`), whether the system is dark (`App::set_dark`) and the mouse's point (`App::set_pointer_point`), and gives such a window the system's shadow where there is one (`View::shadow`) and the opacity the app names (`View::opacity`) |
| The tooltip of what the mouse is on | one more window from `App::windows`, drawn by the core beside the mouse; it only shows (`View::passive`): the shell shows it in front without giving it the keys (`present::show_passive`) and lets the mouse through it |
| The cursor | `shell/cursors.rs`: the system's for what `App::cursor_at` names, a skin's (`App::skin_cursor`) made into the system's kind once, a moving one stepped through its pictures |
| The mouse, hover, the wheel, double clicks | `Shell::window_event`, through `App::layout_point`; a double click by the system's time and distance. Input another program sends a window counts from that window (`Shell::mouse_at`) |
| The keys | `keys::name` into `App::key_in` |
| The song in the system's media controls, and their keys | `present::tell_now_playing` with what `App::now_playing_change` gives after a step, and `present::take_media_keys` into `App::media_key`: `present/media/` has a module for each system. The Mac: Control Center, the lock screen and the keyboard's keys (`MPNowPlayingInfoCenter`, `MPRemoteCommandCenter`). Windows: the System Media Transport Controls of the main window, through souvlaki. Linux: MPRIS on the session bus, written on zbus |
| Going through the app's windows by a key | `Shell::cycle` gives the keys to the window `App::window_after` names: Ctrl+Tab as in Winamp (`keys::cycles`), and on the Mac Command and backtick, which `present::take_cycle_key` takes before the system's own cycling, since that leaves out the windows of a group |
| Focus, and the app losing it | `WindowEvent::Focused` into `App::focus` and `App::set_active` |
| Menus | `present::popup` and `present::menu_bar` from `App::menu_items`: `TrackPopupMenu` on Windows, `NSMenu` and the menu bar on the Mac, none on Linux yet |
| Letting the listener pick files, folders, a stream's address | `present::ask` from `Ask::picker`: the system's panels on the Mac and on Windows |
| What the system opens, and what is dropped on a window | the command line, `WindowEvent::DroppedFile` and, on the Mac, the system's "open documents" event (`present::accept_files`), into `App::open` |
| Requests | `Shell::answer`: quit, hide, about, skin, look, menu, popup, error, ask, info, open, reveal, vis, visarea, preset |
| Milkdrop | `shell/vis.rs` and `milkdrop/`: libprojectM, loaded when the visualizer first shows, drawing in a window with an OpenGL context from glutin. The app says where (`Request::Vis` for the Milkdrop window, `App::vis_area` for the skin's place), which preset and how long it stays; the shell feeds each frame `Player::take_wave` and calls `App::vis_tick` when a stay is over. In the skin it is a window with no frame over that part of the skin's window |
| Sleeping until the next step | `ControlFlow::WaitUntil` from `App::next_due_ms`; while minimized only a playing song is polled |
| A panic in the engine | every call goes through `App::guarded` |
| Saving when the app goes to the background or ends | `App::save` when the focus leaves the app, and at quit |

On Linux the shell lacks what PLAN.md lists under its Status: menus, the panels that pick
files, windows with holes.

## Windows

- **Windows with holes**: a layered window (`WS_EX_LAYERED` with `UpdateLayeredWindow`) takes
  exactly what the core draws: 32-bit BGRA with the color multiplied by the alpha. A click on
  a clear pixel of such a window goes to what is under it, by the system's own rule.
- **Scaling**: the core draws one pixel for each layout pixel; the shell stretches by whole
  numbers with nearest pixels (`StretchBlt` in `COLORONCOLOR` mode into the layered window's
  bitmap, or a swap chain with point sampling). On a screen at 150% the choice is between 1x
  and 2x, as on the Mac.
- **winit and layered windows**: winit writes a window's extended style anew whenever one of
  its own flags changes (shown, on top, minimized), which drops `WS_EX_LAYERED`; the shell
  sets it again before each update. A layered window grown by `UpdateLayeredWindow` alone kept
  showing only the size it was made at, so the shell sizes it with `SetWindowPos` first.
- **Audio**: `portable.rs` asks WASAPI for its shared-mode format. It ran in the VM, at
  volume 0.
- **Milkdrop**: `vis/build-projectm-windows.sh` builds libprojectM and GLEW for Windows with
  zig; both go beside `alpaca.exe`. Windows' own OpenGL library has the calls of OpenGL 1.1
  only, so the shell starts GLEW in its context before it starts projectM. Where the
  graphics card has no OpenGL driver for the program's processor, Windows gives its
  software OpenGL 1.1: the shell reads the version and says Milkdrop needs 3.3. That is
  the case for an ARM64 program in the VMware VM, whose driver is for x86-64 only; the
  x86-64 build runs there, emulated, on that driver.
- **Milkdrop in the skin**: the window over the skin cannot let the mouse through, which
  takes a layered window, and a layered window shows nothing OpenGL draws. It is a plain
  window owned by the skin's, and the shell treats its mouse, keys and focus as the skin's
  window's (`Shell::skin_window_for`). For the same reason it does not fade with the skin.
- **Media keys**: the System Media Transport Controls belong to a window, the skin's main
  one; a skin that is put on makes a new window, and the shell makes the controls again
  for it (`present::media_window`). Windows names the player by its program,
  `alpaca.exe`, while the app has no identity of its own there.
- **Build**: `cargo build --release` in `core/` needs a C compiler for the Lua interpreter and
  for the TLS library under internet radio; MSVC's or MinGW's both do.

## Linux

- **Windows with holes**: on X11, a 32-bit visual and a compositor. On Wayland a client cannot
  say where its windows go, so several windows that dock to each other are not possible
  there: either X11 (through XWayland), or one surface that holds all of the skin's windows,
  which the core can also lay out (`Presentation::free_windows` off).
- **Audio**: ALSA through `cpal`, which PipeWire and PulseAudio both answer. Building needs
  ALSA's headers (`libasound2-dev`).
- **Build**: beside ALSA's headers, those of Xlib and its XCB side (`libx11-dev`,
  `libx11-xcb-dev`, `libxcb1-dev`), which softbuffer links.
- **Media keys**: MPRIS on the session bus, as `org.mpris.MediaPlayer2.alpaca`, from the
  first song played; a second Alpaca adds `.instance` and its process number. The
  connection's thread sleeps until the bus has something: an idle app is not woken.
  souvlaki's MPRIS wakes a hundred times a second, which is why the shell has its own.
- **Milkdrop**: glutin makes the context through GLX or EGL; libprojectM is looked for beside
  the program, in `lib/` there, and among the system's libraries (`libprojectM-4.so`). Not
  run yet.
- **Fonts**: the core reads Arial and Tahoma where Microsoft's core fonts are installed
  (`fonts.rs` lists the folders; Linux has no Tahoma of its own) and draws the stand-ins that
  come with the app, as on the Mac, for what it does not find; `host.rs` lists where a system
  keeps Liberation Sans and DejaVu Sans for when even those are missing.

## Android

`apps/android/` is the Android app, in Kotlin, older than the core: it has its own player,
effect rack and skin host, on the walkit engine's Android library. It does not use `core/` yet.
The effect plug-ins are the same files and keep the same ids (`nl.mattix.andamp.*`) on both,
so a rack saved on one names the same plug-ins on the other. Moving it onto the core's crates, through a JNI layer over the player, the effects, the
sources and the library, is a later step (PLAN.md).

## The web

`apps/web/` is kept for a shell in the browser, on the core built for WebAssembly. Nothing is
built there yet. What is known:

- **It does not compile yet.** `cargo check --lib --target wasm32-unknown-unknown` stops at the
  first crate that needs the system: `getrandom` under `ring`, under `rustls`, under `ureq`,
  which is internet radio. The browser fetches streams itself, so the radio's HTTP belongs
  behind a feature the web build leaves out. What fails after that is not known; the Lua
  interpreter is C (`mlua`, vendored), which wants a C compiler for WebAssembly or the
  `wasm32-unknown-emscripten` target.
- **Windows**: one canvas for all of the skin's windows, as on Wayland
  (`Presentation::free_windows` off); the core's BGRA with the alpha multiplied in goes to
  `putImageData` after a swap of red and blue, or to a WebGL texture.
- **Audio**: Web Audio, through `cpal`'s `wasm-bindgen` backend or an `AudioWorklet` the core
  fills, the same four lines as the other devices.
- **Files and settings**: dropped and picked files instead of paths; the settings file in
  `localStorage` or the origin's private file system.
