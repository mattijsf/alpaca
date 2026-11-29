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

- `core/app/src/player/device/`: the audio device. `coreaudio.rs` is the Mac's output unit;
  `portable.rs` is the `cpal` crate (WASAPI on Windows, ALSA on Linux) with a converter for a
  song at another sample rate than the device's. Both are the same four lines to the rest:
  open for a rate with something to fill blocks, start, stop.
- `core/app/src/host.rs`: the list of system fonts to fall back to when the app brought none.
  And `core/app/src/settings.rs` names the app's folder on each system.

`cargo test --release` runs the same tests everywhere; none opens the audio device or a window.
`tools/cross-check.sh` type-checks the core for Windows and Linux from a Mac, and
`.github/workflows/desktop-ci.yml` builds and tests it on all three, when started by hand.
The portable audio device also builds on a Mac, with `--features portable-output`: there it
was run and measured, with the right speed through its converter and no underruns.

The core has been linked and run on Windows 11 on ARM (in a VM), inside the desktop shell
below; the portable audio device ran there through WASAPI (the analyzer moves, and it reads
the blocks the device takes), at volume 0, so nobody listened. It has not been run on Linux.

## What a shell does

A shell is the part written for one system: `apps/mac/` is the Mac's, in Swift. One written in
Rust can use the core as a crate (`alpaca_core::app::App`); one in another language uses the
C interface (`core/include/alpaca_core.h`, the `alpaca_app_` calls), which is what the Mac's
does.

The shell makes the app from its command line, the folder of what comes with it and the size
of the main screen, says where all its screens are, and starts it. From then on it does three things: it steps the app and shows
the windows, it hands over the mouse, the keys and the picks from the menu, and it answers
what the app asks of it.

| A shell's job | On the Mac | What the core gives it |
| --- | --- | --- |
| One window for each of the skin's, with no frame, placed where the core says | `SkinWindow.swift`, `SkinController.apply` | each window's place, size and stacking order after every step, in layout pixels from `alpaca_app_origin` |
| The screens: where each is, and when one comes, goes or changes | `SkinController.tellScreens`, on `didChangeScreenParametersNotification` | `alpaca_app_set_screens` takes the part of each screen the windows move on as rectangles on one desktop, y down, the main screen first; the core keeps which screen the windows are on, between runs too, and brings back into view what no screen shows |
| Showing a window's pixels, scaled by whole numbers | `SurfaceView` | BGRA with the color multiplied by the alpha, and the part that changed |
| The mouse, in places on the screen | `SkinController`'s mouse calls | `alpaca_app_pointer_down`, `_move`, `_up`, `_double_click`, `_right_click`, and `alpaca_app_wheel` for the wheel and the trackpad; a release after a press too short to see is held back by the core |
| Hover | `SkinController.mouseMoved`, from `SurfaceView`'s tracking area | `alpaca_app_hover` for the mouse moving with no button down, `alpaca_app_pointer_leave` when it leaves the skin's windows |
| Tooltips | `Tooltip.swift`, `SkinController.showTooltip` | `alpaca_app_tooltip` after each step: the text to show beside the mouse, or none; the core keeps Winamp's timing (350 ms before, 3 s shown) |
| The cursor over the skin | `SkinCursors.swift`, `SurfaceView`'s tracking area | `alpaca_app_cursor` for the mouse's place, asked when it moves: the arrow, one of four for what is dragged to size, or a cursor a classic skin brings, whose pictures and steps `alpaca_app_cursor_picture` gives; the shell makes its system's cursors from them and steps one that moves |
| Waking up when there is next something to do | `SkinController.schedule` | `alpaca_app_next_due_ms`; nothing to do while no window is in sight |
| The keys | `SkinController.keyDown`, `Visualizer.key` | `alpaca_app_key` with the window the key was pressed in and the key's name (`shift+` before a key that moves the playlist's selection while Shift is held), and `alpaca_app_vis_key` |
| The keys held with a click | `SkinController.mouseDown` | `alpaca_app_modifiers` before `alpaca_app_pointer_down`: the system's key for picking rows one by one (Command on a Mac, Control elsewhere) and Shift |
| Going through the app's windows by the system's key for it | `WindowCycle.swift` | nothing: where a system leaves grouped windows out of its own cycling, as the Mac does, the shell gives the keys to the next window itself |
| Saying which of the skin's windows the keys go to | `SkinWindow.becomeKey` | `alpaca_app_focus` with the window, whenever the system makes one the key window; the skin then draws it as the one in front |
| The app losing and getting back the focus | `SkinController.appActive`, on `didBecomeActiveNotification` and `didResignActiveNotification` | `alpaca_app_set_active`: while it is off, every window is drawn inactive |
| Drawing menus: the bar, the popups, a skin's own | `NSMenu.from(lines:)` | every menu as lines of text (`alpaca_app_menu`), by number: the bar, the main popup, and the popups a skin's buttons ask for (options, visualization, the playlist's five buttons, a row's menu, sorting), with the checks, the grayed items and the keys; the pick goes back as a number (`alpaca_app_command`) |
| Doing what the app asks | `AppDelegate.answer` | `alpaca_app_take_requests`: quit, hide, about, show a menu at a place, show the Effects or Visualizer window, load a preset, say what went wrong |
| Letting the listener pick files, folders, a stream's address | `AppDelegate.ask` | the request `ask` with what to pick; the answer goes to `alpaca_app_picked` |
| What the system opens, and what is dropped on a window | `application(_:open:)`, `SurfaceView` | `alpaca_app_open` |
| The look: size, on top, opacity | `SkinController.answer` | the request `look`, then `alpaca_app_zoom`, `_on_top`, `_opacity` |
| The system's media keys and "now playing" | `NowPlaying.swift` | the player's status, position and the current entry |
| The Preferences window | `Preferences.swift` | the pages and their rows as JSON (`alpaca_app_preferences`), by kind: a switch, a choice, a slider, a button, text; a change goes back as an id and a value (`alpaca_app_set_preference`) |
| File info, opening a file, showing one in its folder | `AppDelegate.answer` | the requests `info` (with `alpaca_app_file_info` for the text), `open` and `reveal` |
| The Effects window | `Effects.swift` | the rack as JSON; setters for switches, controls and presets; the listener's own plug-ins kept by `alpaca_app_add_plugin` |
| The visualizer | `Visualizer.swift` | the samples heard since the last frame, which preset to show (`preset` requests), and where: the part of a skin window (`alpaca_app_vis_area`, after a `visarea` request) or the Milkdrop window (`vis` requests); libprojectM draws |
| Saving when the app goes to the background or ends | `AppDelegate` | `alpaca_app_save` |

What is left in the Mac's shell opens windows, panels and timers, and draws; it decides
nothing. The Effects window's controls are built in Swift from the rack's description, and a
second shell builds its own.

## The desktop shell for Windows and Linux

`apps/desktop/` is one shell in Rust for both, on `alpaca_core::app::App` as a crate. winit
gives the windows and the events on both; `src/present/` is the part written for each system:
layered windows on Windows, softbuffer elsewhere. It runs on the Mac too (`present/mac.rs`: a
layer with an `IOSurface`, the system's menus, the windows as one group), where it is to take
the Swift shell's place once it does all that one does (PLAN.md). `tools/build-windows.sh` builds it for
Windows on ARM from a Mac with zig; the program looks for `resources` beside it.

| A shell's job | In `apps/desktop` |
| --- | --- |
| One window for each of the skin's, placed where the core says | `Shell::apply`, from `App::frames`; on Windows the others are owned by the main window, as Winamp's are |
| The screens | `present::screens`: the monitors' work areas on Windows, the screens less the menu bar and the Dock on the Mac, winit's monitors elsewhere |
| Showing a window's pixels, scaled by whole numbers | `present::Surface`; `present::scale` where the system does not scale them itself |
| The app's own windows (Preferences, Effects) | shown as the skin's are, from `App::windows`; the shell says how sharp the screen is (`App::set_panel_scale`, from winit's scale factor and `present::density`), whether the system is dark (`App::set_dark`) and the mouse's point (`App::set_pointer_point`), and gives such a window the system's shadow where there is one (`View::shadow`) |
| The mouse, hover, the wheel, double clicks | `Shell::window_event`, through `App::layout_point`; a double click by the system's time and distance |
| The keys | `keys::name` into `App::key_in` |
| Focus, and the app losing it | `WindowEvent::Focused` into `App::focus` and `App::set_active` |
| Menus | `present::popup` and `present::menu_bar` from `App::menu_items`: `TrackPopupMenu` on Windows, `NSMenu` and the menu bar on the Mac, none on Linux yet |
| Requests | `Shell::answer`: quit, hide, about, skin, look, menu, popup, error; the rest are not done yet |
| Sleeping until the next step | `ControlFlow::WaitUntil` from `App::next_due_ms`; while minimized only a playing song is polled |
| A panic in the engine | every call goes through `App::guarded` |

## Windows

- **Windows with holes**: a layered window (`WS_EX_LAYERED` with `UpdateLayeredWindow`) takes
  exactly what the core draws: 32-bit BGRA with the color multiplied by the alpha. A click on
  a clear pixel of such a window goes to what is under it, by the system's own rule.
- **Scaling**: the core draws one pixel for each layout pixel; the shell stretches by whole
  numbers with nearest pixels (`StretchBlt` in `COLORONCOLOR` mode into the layered window's
  bitmap, or a swap chain with point sampling). On a screen at 150% the choice is between 1x
  and 2x, as on the Mac.
- **A shell in Rust** uses the core as a crate, with no C interface between, and the one
  language builds the whole app with `cargo`: `apps/desktop`.
- **winit and layered windows**: winit writes a window's extended style anew whenever one of
  its own flags changes (shown, on top, minimized), which drops `WS_EX_LAYERED`; the shell
  sets it again before each update. A layered window grown by `UpdateLayeredWindow` alone kept
  showing only the size it was made at, so the shell sizes it with `SetWindowPos` first.
- **Audio**: `portable.rs` asks WASAPI for its shared-mode format. It ran in the VM, at
  volume 0.
- **Milkdrop**: libprojectM builds on Windows with CMake and wants an OpenGL 3.3 context, which
  WGL gives. The Visualizer's logic is the same.
- **Media keys**: the System Media Transport Controls.
- **Build**: `cargo build --release` in `core/` needs a C compiler for the Lua interpreter and
  for the TLS library under internet radio; MSVC's or MinGW's both do.

## Linux

- **Windows with holes**: on X11, a 32-bit visual and a compositor. On Wayland a client cannot
  say where its windows go, so several windows that dock to each other are not possible
  there: either X11 (through XWayland), or one surface that holds all of the skin's windows,
  which the core can also lay out (`Presentation::free_windows` off).
- **Audio**: ALSA through `cpal`, which PipeWire and PulseAudio both answer. Building needs
  ALSA's headers (`libasound2-dev`).
- **Media keys**: MPRIS over D-Bus.
- **Milkdrop**: libprojectM with GLX or EGL.
- **Fonts**: the core reads Arial and Tahoma where Microsoft's core fonts are installed
  (`fonts.rs` lists the folders; Linux has no Tahoma of its own) and draws the stand-ins that
  come with the app, as on the Mac, for what it does not find; `host.rs` lists where a system
  keeps Liberation Sans and DejaVu Sans for when even those are missing.

## Android

`apps/android/` is the Android app, in Kotlin, older than the core: it has its own player,
effect rack and skin host, on the walkit engine's Android library. It does not use `core/` yet.
The effect plug-ins are the same files and keep the same ids (`nl.mattix.andamp.*`) on both,
so a rack saved on one names the same plug-ins on the other. Moving it onto the core, as a
shell over the C interface or a JNI layer of its own, is a later step (PLAN.md).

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
