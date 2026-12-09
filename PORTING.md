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

The core and desktop shell have been verified live on macOS, Windows 11 (100%, 150%, and 200%
DPI, plus Milkdrop on `x86_64`), and Linux (GNOME Wayland/XWayland, KDE Plasma 5 & 6, XFCE,
Openbox, and `i3`, including HiDPI, fractional scaling, multi-monitor, and Milkdrop).

## What a shell does

A shell is the part written for a system. There is one, `apps/desktop/`, in Rust, for
macOS, Windows and Linux, on `alpaca_app::App` as a crate. winit gives the windows and the
events on all three; `src/present/` is the part written for each system: layered windows on
Windows, a layer with an `IOSurface` and the system's menus on the Mac, softbuffer elsewhere.
`tools/build-windows.sh` builds it for Windows on ARM from a Mac with zig, and
`tools/bundle-mac.sh` puts it in the Mac's app bundle; the program looks for `resources`
beside it or in the bundle. `tools/package.sh` makes an archive of the Windows or the Linux
build with what goes beside the program.

The shell makes the app from its command line, the folder of what comes with it and the size
of the main screen, says where all its screens are, and starts it. From then on it does three
things: it steps the app and shows the windows, it hands over the mouse, the keys and the
picks from the menu, and it answers what the app asks of it. It decides nothing.

| A shell's job | In `apps/desktop` |
| --- | --- |
| One window for each docked skin cluster (and standalone app window), with no frame, placed where the app says | `Shell::apply` (`shell/windows.rs`) and `shell/groups.rs`, from `App::windows`; touching skin windows composite into one OS window so they move together with no gaps, while detached windows are owned by main on Windows and grouped on macOS/X11 |
| The screens | `present::screens`: the monitors' work areas on Windows, the screens less the menu bar and the Dock on the Mac, winit's monitors clipped to `_NET_WORKAREA` (falling back to root geometry) on Linux/X11 |
| Showing a window's pixels, scaled by whole numbers | `present::Surface`; `present::scale` where the system does not scale them itself |
| The windows the app draws (Preferences, Effects) | shown as the skin's are, from `App::windows`; the shell says how sharp the screen is (`App::set_panel_scale`, from winit's scale factor and `present::density`), whether the system is dark (`App::set_dark`) and the mouse's point (`App::set_pointer_point`), and gives such a window the system's shadow where there is one (`View::shadow`) and the opacity the app names (`View::opacity`) |
| The tooltip of what the mouse is on | one more window from `App::windows`, drawn by the core beside the mouse; it only shows (`View::passive`): the shell shows it in front without giving it the keys (`present::show_passive`) and lets the mouse through it |
| The cursor | `shell/cursors.rs`: the system's for what `App::cursor_at` names, a skin's (`App::skin_cursor`) made into the system's kind once, a moving one stepped through its pictures |
| The mouse, hover, the wheel, double clicks | `Shell::window_event`, through `App::layout_point`; a double click by the system's time and distance. Input another program sends a window counts from that window (`Shell::mouse_at`) |
| The keys | `keys::name` into `App::key_in`, Tab included: the app's own windows are worked by it. In a window with a field to type in (`App::takes_text`) what a key types goes to `App::type_text` first (`keys::typed`), and cut, copy, paste and select all go by the system's keys for them (`keys::edits`, `Shell::edit`) to `present::clipboard` and `present::set_clipboard` |
| The song in the system's media controls, and their keys | `present::tell_now_playing` with what `App::now_playing_change` gives after a step, and `present::take_media_keys` into `App::media_key`: `present/media/` has a module for each system. The Mac: Control Center, the lock screen and the keyboard's keys (`MPNowPlayingInfoCenter`, `MPRemoteCommandCenter`). Windows: the System Media Transport Controls of the main window, through souvlaki. Linux: MPRIS on the session bus, written on zbus |
| Going through the app's windows by a key | `Shell::cycle` gives the keys to the window `App::window_after` names: Ctrl+Tab as in Winamp (`keys::cycles`), and on the Mac Command and backtick, which `present::take_keys` takes before the system's own cycling, since that leaves out the windows of a group. The same watch takes Command with X, C, V and A while a field is typed in: the menu bar has those letters for the player |
| Focus, and the app losing it | `WindowEvent::Focused` into `App::focus` and `App::set_active` |
| Menus | `present::popup` and `present::menu_bar` from `App::menu_items`: `TrackPopupMenu` on Windows, `NSMenu` and the menu bar on the Mac. Linux has no menus of its own: the app draws them (`alpaca_app::MenuPainter`, in the look of its own windows) and the shell shows each as an X window and follows the mouse and the keys (`present/other/menu.rs`) |
| Letting the listener pick files and folders | `present::ask` from `Ask::picker`: the system's panels on the Mac and on Windows, `org.freedesktop.portal.FileChooser` over D-Bus on Linux (falling back to `zenity` or `kdialog`). A line of text is asked for by the app itself, in a window it draws (`core/app/src/dialogs.rs`): a shell only shows that window and hands it what is typed |
| What the system opens | the command line and, on the Mac, the system's "open documents" event (`present::accept_files`), into `App::open` |
| What is dropped on a window | every `WindowEvent::DroppedFile` of one drop gathered, then `App::drop_at` with where the mouse is (`present::drop_point`): the app adds over the playlist and plays elsewhere |
| The app's icon | on a Mac the bundle's; elsewhere `alpaca_app::icon` reads `core/resources/icon.png` and the shell sets it as each window's icon, which the taskbar and a desktop's list of windows show |
| Requests | `Shell::answer`: quit, hide, about, skin, look, menu, popup, error, ask, info, open, reveal, vis, visarea, preset |
| Milkdrop | `shell/vis.rs` and `milkdrop/`: libprojectM, loaded when the visualizer first shows, drawing in a window with an OpenGL context from glutin. The app says where (`Request::Vis` for the Milkdrop window, `App::vis_area` for the skin's place), which preset and how long it stays; the shell feeds each frame `Player::take_wave` and calls `App::vis_tick` when a stay is over. In the skin it is a window with no frame over that part of the skin's window |
| Sleeping until the next step | `ControlFlow::WaitUntil` from `App::next_due_ms`; while minimized only a playing song is polled |
| A panic in the engine | every call goes through `App::guarded` |
| Saving when the app goes to the background or ends | `App::save` when the focus leaves the app, and at quit |

`tools/linux-run.sh` builds the shell for Linux in a container and runs it there on an X
server with no screen, to look at a change from a Mac.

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
  window's (`Shell::skin_window_for`), and sets the skin's cursor for the place on it
  while the mouse is in it. It fades with the skin: while the opacity is under 100 it is
  a layered window with one opacity for the whole (`SetLayeredWindowAttributes`), which
  the system does compose OpenGL into. That such a window shows OpenGL may make the
  rerouting needless (a layered window can also let the mouse through); not tried.
- **Media keys**: the System Media Transport Controls belong to a window, the skin's main
  one; a skin that is put on makes a new window, and the shell makes the controls again
  for it (`present::media_window`). Windows names the player by its program,
  `alpaca.exe`, while the app has no identity of its own there.
- **Build**: `cargo build --release` in `core/` needs a C compiler for the Lua interpreter and
  for the TLS library under internet radio; MSVC's or MinGW's both do.

## Linux

- **Windows with holes**: on X11 a window gets the shape of what the skin draws (the Shape
  extension, as boxes worked out from the pixels' alpha, `present::solid_boxes`): where the
  skin is clear, what is behind shows and takes the mouse, with or without a compositor.
  The windows have a 32-bit visual (`present::clear`) and softbuffer hands the pixels
  over as they are, premultiplied: a compositor blends a pixel that is partly clear with
  what is behind it, and without one it shows over black. View > Opacity is
  `_NET_WM_WINDOW_OPACITY` on each of the skin's windows, which a compositor reads; with
  none every window shows whole. The shell asks the X server for
  shapes over a second connection (`present/other/x11.rs`, on x11rb), since winit keeps
  its own to itself. On Wayland a client cannot say where its windows go, so several
  windows that dock to each other are not possible there: either X11 (through XWayland),
  or one surface that holds all of the skin's windows, which the core can also lay out
  (`Presentation::free_windows` off).
- **Menus**: X has none. Each menu is a window the window manager leaves alone
  (override-redirect), with the mouse and the keys grabbed while it is open, as a menu
  holds them on every system. A menu that opens under a held button waits for the button:
  until it is let go the X server keeps the mouse with the window pressed.
- **Screen-edge crossing and compositor polish**: on X11/`XWayland`, `Surface` writes
  `_GTK_FRAME_EXTENTS` atomically with `ConfigureWindow` over `x11::Server`'s single connection
  so window managers like Mutter and KWin 6 let windows cross outer/staggered screen edges
  without clamping (and `reconcile_clamped` keeps hit-testing aligned if a WM like KWin 5.27
  clamps `x >= 0`). Newly mapped detached windows stage at opacity 0 until their first
  `RedrawRequested` and absorbed overlays stay click-through until the merged host finishes its
  async resize, eliminating attach/detach flicker.
- **The windows together**: docked skin windows composite into one OS window (`shell/groups.rs`);
  detached secondary skin windows use `WindowType::Utility` and name the main one as the window
  they go with (`WM_TRANSIENT_FOR`), so a window manager keeps them above it without open/close
  animations and lists the player once; their order is set by raising them in turn, and focus
  sends `_NET_ACTIVE_WINDOW` directly (`x11::Server::focus`) so composited WMs like `xfwm4` do
  not drop it.
- **Windows a window manager must leave alone**: a tooltip is made override-redirect, or
  the window manager hands it the keys when it shows and the skin, no longer in front,
  takes the tooltip away again. Milkdrop over the skin is a window inside the skin's
  window (an X child window): it moves with it, has its shape, fades with the skin via
  `_NET_WM_WINDOW_OPACITY` (`present::fade`), and its mouse goes to the skin through an empty
  input shape.
- **The clipboard**: pasting asks whichever program has the text for it, over the second
  connection (`Server::clipboard`). On X text that is copied stays with the app, which
  answers every program that asks for it: a thread waits for those on a connection of
  its own (`other/copy.rs`), started with the first text copied and asleep otherwise.
  The text is gone when the app ends, unless the desktop keeps a clipboard history.
- **Picking files, revealing files, messages**: file picking prefers
  `org.freedesktop.portal.FileChooser` over the session bus (via `zbus`, `other/ask.rs`),
  falling back to `zenity` or `kdialog`. Showing a file in its folder (`other/reveal.rs`) uses
  `org.freedesktop.FileManager1.ShowItems`, falling back to `xdg-open` on the file's folder.
  Messages use `zenity`/`kdialog` when present, or fall back to the terminal.
- **Audio**: ALSA through `cpal`, which PipeWire and PulseAudio both answer. Building needs
  ALSA's headers (`libasound2-dev`).
- **Build**: beside ALSA's headers, those of Xlib and its XCB side (`libx11-dev`,
  `libx11-xcb-dev`, `libxcb1-dev`), which softbuffer links.
- **Media keys**: MPRIS on the session bus, as `org.mpris.MediaPlayer2.alpaca`, from the
  first song played; a second Alpaca adds `.instance` and its process number. The
  connection's thread sleeps until the bus has something: an idle app is not woken.
  souvlaki's MPRIS wakes a hundred times a second, which is why the shell has its own.
- **Milkdrop**: glutin makes the context through GLX or EGL; libprojectM is looked for beside
  the program, in `lib/` there, and among the system's libraries (`libprojectM-4.so`).
  `vis/build-projectm.sh` builds it on Linux too.
- **Fonts**: the core reads Arial and Tahoma where Microsoft's core fonts are installed
  (`fonts.rs` lists the folders; Linux has no Tahoma of its own) and draws the stand-ins that
  come with the app, as on the Mac, for what it does not find; `host.rs` lists where a system
  keeps Liberation Sans and DejaVu Sans for when even those are missing.

## Android

`apps/android/` is the Android app, in Kotlin, older than the core: it has its own player,
effect rack and skin host, on the walkit engine's Android library. Of `core/` it uses the
Media Library's index for the phone's music: `core/android` is the JNI library over it,
built by the app's `:core:shared` module with `cargo ndk` and asked through the Kotlin class
`MusicIndex`. The phone's media index is a catalog to it, as a music source is on the
desktop. The effect plug-ins are the same files and keep the same ids
(`nl.mattix.andamp.*`) on both, so a rack saved on one names the same plug-ins on the
other. The player, the effects and the sources move onto the core's crates the same way,
later (PLAN.md).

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
