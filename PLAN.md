# Plan

Alpaca for the desktop: Winamp on macOS, Windows and Linux, from real skin files, on the
[walkit](https://github.com/mattijsf/walkit) engine. The player itself comes first. Music
sources from other apps come last, on top of a player that is whole without them.

Speed is the first measure of every choice here: what the app costs while it plays, while it
sits still, and when it starts.

## Order of work

Each step ends with something that runs and is committed. [Status](#status) says where it stands.

1. **Windows.** Every window of a skin is a window of its own on the desktop: no frame, see
   through where the skin is, dragged by the skin's title bar, snapping and docking as Winamp
   does. Classic (`.wsz`) and modern (`.wal`) skins, the built-in skins, a skin of your own.
2. **Playback.** Files from disk, the playlist, play, pause, stop, next, previous, seek,
   volume and balance. The skin's readouts come from the player: title, time, bitrate.
3. **Equalizer and the skin's visualizer.** Ten bands and a preamp on the audio; the spectrum
   and oscilloscope from what is heard.
4. **The Mac around it.** Media keys and Now Playing, files and skins opened from Finder and
   by drop, the last skin, window places and playlist kept between runs, internet radio.
5. **Effects.** The effect rack and `.lua` plug-ins, as in Alpaca on Android (`core/dsp`,
   `core/plugin` there, in Kotlin: a port).
6. **Milkdrop and AVS.** A visualizer window. projectM is LGPL and draws with OpenGL, which
   macOS has deprecated: how it links and what it draws through is decided here.
7. **The App Store.** Sandbox, signing, review.
8. **Music sources** as extensions other apps bring. [spikes/](spikes) holds what was
   measured for this.

## How it is built

[ENGINEERING.md](ENGINEERING.md) has the layers, the module layout, the rules and the commands;
[PORTING.md](PORTING.md) says what a shell for Windows or Linux has to do and what the core
already does for it.

The engine does the hard parts of the desktop already, and the app uses them as they are:

- `Presentation::free_windows` sets the windows out apart and moves, docks and snaps them by
  Winamp's rules. The app gives the engine the screen the main window is on as its viewport
  and puts one `NSWindow` where the engine has each window. A drag is the engine's: the app passes the pointer in
  screen places and moves its windows to where the engine put them.
- `draw_windows_owned` hands out the same list for a window that did not change, so the app
  draws only the windows that did. `take_placed_only` says when windows only moved.
- `next_due_at` says when the skin next changes by itself. The app sleeps until then.

Drawing: each window is drawn at one device pixel per layout pixel into its own buffer, with
alpha, and shown through an `IOSurface` on a layer that scales by whole numbers with nearest
pixels. The picture is tagged sRGB, so the window server converts colors, not the app.

Audio: a decode thread fills a ring; the output callback empties it and applies the
equalizer, balance and volume, with no lock and no allocation. The visualizer reads a copy of
the last block.

## What "fast" means here

Measured on an M1 Max with the built-in skins, a song playing (`--bench`). The walkit example
app this grew from is the baseline (see [spikes/](spikes/README.md)).

| | Baseline | Aim | Now |
| --- | --- | --- | --- |
| Classic skin playing (walkit-classic) | 47% of a core | under 2% | 4.4% |
| Modern skin playing (walkit's) | 99% | under 3% | 4.3% |
| Bento playing, its one window 1196 by 798 | | | 8% |
| MMD3 playing, with its scripts | | | 10% |
| Playing with every window covered or the app hidden | | | 0.5% |
| Nothing playing | 4% | 0, no wakeups | 0.0%, no steps |
| Drawing one window | 4 to 20 ms a frame | | 16 to 45 microseconds |
| Memory (footprint, as Activity Monitor shows it) | 75 MB | under 50 MB | 22 MB |
| From the process starting to the first window | | under 150 ms | 130 to 180 ms |

The first two rows, the memory and the start are the desktop shell's, measured on
2026-11-30 with a minute of noise playing and the Mac nearly quiet (a load of 2 on ten
cores); the rows between are still the Swift shell's of the week before. The same build in
the Windows VM: classic 3.6 to 3.9% of a core, modern 5.2%, nothing playing 0.0%, 25 MB with
nothing playing and 37 MB with a song (the working set, with the system's media controls
loaded). Milkdrop in the classic skin's window on the Mac: 12.8% of a core at 30 frames a
second, 3.5 ms of the main thread a frame, 68 MB.

An effect adds what `cargo run --release --example effectcost` prints for it, two to three
times over in the app, where the audio thread runs cold: all six that come with the app about
4.5%, where it was 7% a frame at a time. A buffer runs through each instruction up to 32 frames
at a time, fewer when a delay line is read sooner than that (Headphone Crossfeed's 0.3 ms is
13 frames), and a frame at a time with a feedback pair or a delay time worked out as it
plays, as in Vinyl.

Where the 5% goes: the engine's tick and draw lists 1.2%, drawing pixels 0.3%, the rest is
the 40 wakeups a second themselves (the timer, handing the layer its pixels, the window
server's turn, the audio thread) and decoding. The processor is asleep in all but a few of
every hundred samples; each wake runs cold. Only the part of a window that changed is drawn
and handed over (`render::damage` compares the draw list with the last one), which is what
keeps a large window like Bento's cheap. What is left is the engine's own work in a tick
that changes nothing but the visualizer. Of the start, 30 to 60 ms is the skin opening
(`--bench` prints it); the rest is the process and AppKit coming up.

## Status

Updated with every step. Whoever picks this up, person or model, starts here.

Since 2026-11-29 the Mac's app is the desktop shell (`apps/desktop`), as on Windows and
Linux; the Swift shell and the C interface it used are gone. The items below that were done
in the Swift shell say what the app did then. The desktop shell does not do these yet, and
they come back in this order (What to do next has it too):

- [x] `--bench`, the way to measure a run with its windows
- [x] tooltips, drawn by the core in the panels' look as one more window, on every system
- [x] a skin's cursors, moving ones too. Seen in the Windows VM with a test skin, by drawing
  the session's cursor from inside it (VNC leaves a cursor with alpha out); on the Mac the
  path ran, the cursor itself was not seen.
- [x] Now Playing and the media keys on the Mac. The system shows the app, the song, its
  length and whether it plays (read back from the system with a song playing). The keys
  were not pressed: nothing here may send one, so play, pause, next and previous from the
  keyboard or Control Center still want a try by hand.
- [x] the same on Windows (the System Media Transport Controls) and Linux (MPRIS). In the
  Windows VM the system's media session showed the song and its state, and pause, play,
  next and stop sent through it reached the player, also after another skin was put on.
  On Linux, in a container with a session bus, `playerctl` read the song and sent the
  same keys and seeks. No keyboard's media key was pressed on either.
- [x] Milkdrop: in the skin's place for the visualizer and in the Milkdrop window, with its
  keys, its settings and the window's place kept. Seen on the Mac, with the x86-64 build
  in the Windows VM, and on Linux in the container. On Windows the window over the skin
  fades with the skin (seen in the VM at 60%, Milkdrop still moving). It is given the
  skin's cursor for the place; no skin at hand has a cursor there, so only the arrow
  was seen.
- [x] going through the app's windows by a key: Command-` on the Mac, Ctrl+Tab as in Winamp
  everywhere, Shift for back. Pressed in the Windows VM; on the Mac the windows were gone
  through with `--cycle`, the key itself was not pressed.

- [x] 1. Windows: one desktop window for each of the skin's, drawn only when it changes;
  drags, docking and snapping by the engine; double size; always on top; the skin's close,
  minimize, menu and clutter bar buttons; the skin's popup menus as Mac menus.
  - [x] A click on a clear part of a shaped window goes to what is under it (seen by the owner
    on 2026-11-24).
  - [x] More than one screen: the windows go onto any screen and come back on the screen and
    at the place they were left; a screen gone brings them back whole onto the main screen,
    a docked group together; no window is left where no screen shows it. They snap to the
    edges of the screen the main window is on.
  - [x] A skin that builds on another finds it beside its own file: Bento reads Big Bento's
    scripts and pictures from `../Big Bento/`, and shows whole with `BigBento.wal` or a
    `Big Bento` folder next to `Bento.wal`. Checked with Bento, MMD3, Winamp3's default and
    CornerAmp from the local corpus.
- [x] 2. Playback: MP3, AAC, ALAC, FLAC, Ogg Vorbis, WAV and AIFF files; the playlist; play,
  pause, stop, next, previous, seek, shuffle, repeat; volume and balance; Winamp's keys.
  - [x] The playlist window's own buttons (add, remove, select, sort) open their menus
    (Other systems, the player's basics).
  - [x] Gapless playback: the next song is decoded ahead once the current one is read to its
    end and starts in the same audio block. MP3 and AAC encoder delay and padding are trimmed.
    A next song at another sample rate still reopens the output, with a short gap.
- [x] 3. Equalizer (ten bands, preamp) and the skin's spectrum and oscilloscope from what is heard.
- [x] 4. The Mac around it: the skin, its size and places, the volume, the playlist and the
  effects are kept between runs; media keys and Now Playing; Finder opens songs, folders,
  playlist files and skins with the app; files dropped on a window; nothing runs or draws
  while no window is in sight.
  - [x] Internet radio: an `http(s)` address in the playlist plays as a stream (MP3, AAC,
    Ogg, FLAC), with the station's name and the song's title from the stream. File > Add
    Radio Stream…, the playlist's Add menu, a playlist file, or the command line.
  - [x] The equalizer's factory presets, the mouse wheel for the volume, View > Opacity.
  - [x] An icon.
  - [x] The mouse wheel on a list, classic and modern.
  - [x] Hover: a modern skin gets the mouse with no button down (`onEnterArea`,
    `onLeaveArea`, `onMouseMove`), and a button shows its hover picture.
  - [x] Tooltips with Winamp's timing (350 ms, shown for 3 s), drawn by the Mac above the
    mouse. Not yet drawn with the skin's own `wasabi.tooltip.group`, as Winamp3x restyles it.
  - [x] While another app has the focus every window is drawn inactive: classic title bars
    unlit, a modern skin's `inactivealpha` and inactive pictures.
- [x] 5. Effects: Alpaca's `.lua` plug-in format (`core/src/dsp`): the loader in a shut-in
  Lua, the checks, the program and the engine, with the arithmetic of the Kotlin original;
  the six plug-ins Alpaca ships; the rack after the equalizer, each effect fading when
  switched; the Effects window (View > Effects…) with switches, presets, controls and
  Add Plug-in….
  - [x] A plug-in's `ui` block is laid out in the Effects window: its controls in its
    order and under its names, a title over each group, a group's switch (`enabledBy`) as
    the group's first row with the rest dim until it is on. A widget given the wrong kind
    of parameter, an option a widget does not have and a group whose switch the graph
    never reads are refused with the reason, as in the Android app
    (`core/dsp/src/lua/ui.rs`). What a control or a group says of itself (`help`) shows
    as a tooltip half a second after the mouse came to its row, for ten seconds or until
    a press; seen on the Mac in a dump with the mouse on a row.
  - [x] The Android app's built-in Karaoke, Pitch Modulation and Reverb come with the app
    as plug-ins (`core/resources/plugins`): `karaoke.lua`, `reverb.lua`, and the modulation
    as three, `chorus.lua`, `flanger.lua` and `phaser.lua`, since a plug-in has no control
    that changes which nodes exist, as Android's Mode does. The arithmetic is the Kotlin
    graphs'; a feedback pair is a frame long in a plug-in, so the reverb's lines are read a
    frame earlier. Tested by what they do to a signal (the tail falls about 60 dB in the
    decay time, level 0 is the dry sound), not against Android's samples. Cost on the M1:
    Reverb 3.9% of a core, with its feedback a frame at a time, Phaser 1.3%, Chorus and
    Flanger 0.5%, Karaoke 0.1%.
  - [x] The block runner: a buffer runs through the effects a block of frames per
    instruction, with the same samples as a frame at a time.
- [ ] 6. Milkdrop and AVS
  - [x] Milkdrop in its first form: the Visualizer window (View > Visualizer, or the skin's
    button for it) draws `.milk` presets with libprojectM to what plays. The engine is a
    library of its own, `vis/lib/libprojectM-4.dylib`, built by `vis/build-projectm.sh` from a
    projectM 4.1 checkout (it needs CMake) and copied into the app when it is there; without
    it the app builds and runs, and the window says what is missing. Presets come from a
    folder the listener picks (View > Choose Milkdrop Presets…); none come with the app.
    Right and left arrows, R for a random one, space to keep the one shown.
  - [ ] What it costs: about 8 points of a core at the 30 frames a second it runs at, at 640
    by 400 (13% with a song playing, against 5% without the window), 2.5 to 3 ms of the main
    thread a frame; `--bench` prints both. Of a frame, projectM's own work is about half
    and the system's OpenGL, which macOS runs on top of Metal, the rest: handing the frame
    to the window server (`flushBuffer`) is a third of the main thread's time. projectM
    refilled its vertex buffers in place, which made the driver submit work to the GPU
    several times a frame; `vis/build-projectm.sh` now gives them new storage first
    (`vis/fresh-buffers.h`), which took a quarter off. Not tried at 60. Warp detail in
    Preferences: Coarse (24 by 16 in place of 48 by 32) takes about a fifth more off.
  - [x] Milkdrop shows in the skin: a classic skin's visualizer window, framed by `gen.bmp` and
    titled MILKDROP as Winamp titles it, opens with View > Visualizer, docked to the main
    window's right and at Winamp's size the first time, where it was and as large later; a
    modern skin's own visualizer window or its place for it (Winamp Modern's), wherever it
    shows. In a classic skin every way to Milkdrop (Visualization > Milkdrop Window, the
    preference, a double click on the main window's visualizer) opens that window, as in
    Winamp, and a classic skin worn while the Milkdrop window is open takes it from there.
    Other skins open the Milkdrop window with those, which takes it while open. A skin with
    no place for it opens the Milkdrop window instead (MMD3, and Big Bento, whose visualizer
    window shows nothing at first).
  - [x] In the skin's own visualizer window the arrows, R and space change the preset, as in
    the Milkdrop window; in the player's windows they stay Winamp's. Random presets
    (Visualization > Random Presets, Preferences, or a skin's Random button as Winamp
    Modern's, which walkit hands to the host as `visrandom` and `VIS_RANDOM`) pick the preset
    after a stay at random; kept between runs.
  - [x] projectM's sources are one submodule at the root, `third_party/projectm` (4.1.8),
    which the Android app and the Mac's both build, and a shell for another system will.
  - [ ] AVS: Alpaca's is 15,000 lines of Kotlin on a framebuffer of its own, with the ns-eel
    evaluator in C. A port, not started.
- [ ] 7. The App Store
- [ ] 8. Music sources
  - [x] A first slice in the core (`core/src/sources.rs`), the same on every system: a
    source is a program in a folder of the listener's `Sources` folder that lists its tracks
    and writes a track's sound as plain samples; the player plays it through the same chain
    as a file, gapless, with seeking; its tracks stay in the playlist between runs. The main
    menu's Play names each source and plays all it has. Played on the Mac with the example
    `tones` (now in the alpaca-sources repository). Not run on Windows.
  - [x] A track says more of itself, for the Media Library to file it by: after its
    length its number on the album, the disc, the year, the genre and who the album is by.
    A line may end after any part, so a source written before this is read as it was, and
    the lines' version stays 1.
  - [x] A source gives a track's picture, the cover of its album (`picture <track>`, a
    PNG or a JPEG file), and may say a stamp (`ask stamp`): a text that stays the same
    while all it has is as it was. Both are optional; a source with neither is used as
    before.
  - [x] A source may have an account. It says who is signed in (`account`), signs the
    listener in (`account in`: a line each for a page to open in the browser and for
    what to tell the listener, until it is done) and out (`account out`). Preferences >
    Sources has each source with how much the library holds of it, who is signed in,
    Sign In… or Sign Out, what the source says while a sign-in runs with a way to give it
    up, and why one failed. The app opens the pages itself, on the web only. A program
    that fails says why in its last line on its standard error, which the listener is
    shown. A program is given a folder to keep things in (`ALPACA_SOURCE_DATA`, `Source
    Data/<id>` beside `Sources`), apart from the one it is in, for the listener alone. A
    source nobody is signed in to is not asked by a scan and keeps what the library holds
    of it, so a sign-in that ran out empties nothing; its tracks stay out of the playlist
    with a word on where to sign in, and the library's window says so in its bottom line.
    After Sign Out its tracks go from the library. All of it is optional and the lines'
    version stays 1. The example `tones` has a pretend sign-in on a page it serves.
    Seen on the Mac in the dev app. Not run on Windows or Linux.
    Not yet: a program that never answers is waited for without end, as it was before;
    what a source's program starts itself is not ended with it.
  - [x] A song that cannot be played says why: a track a source cannot give (in the
    source's own words), a file that cannot be read, a station that cannot be reached. The
    player goes on to the next song; the skin shows "Could not play …" with the reason
    where it shows the title, and the library's window in its bottom line, for eight
    seconds. After three such songs in a row the player stops and the listener is told,
    so a playlist of songs that cannot be played is not run through, nor one on repeat
    for ever. The reason is still written to the log.
  - [x] A group may say its kind, `album`, `artist` or `playlist`, as a fifth part of its
    line, so that a search can answer albums and artists beside tracks. An album's detail
    is who it is by. The tracks of such a group are asked for by its id. A group of no
    kind in a search's answer is passed over, so older sources are read as before.
  - [x] A source lists the artists the listener keeps there (`ask artists`) and says an
    artist's albums by the artist's id (`ask albums <id>`), as it says an artist's
    tracks. Both are a source's to leave out, and the lines' version stays 1.
  - [x] A source may have settings: what the listener can set of it, as the quality it
    plays in. It says them (`settings`: a line each, a switch, one of a list of options,
    or text that is only read) and is told what the listener picked (`set <id> <value>`);
    the source keeps it. Preferences > Sources shows them under the source, after its
    account, also with nobody signed in. A row shows what was picked at once; what the
    source says it has after it was told takes its place, with the source's reason where
    it did not take the value. A source hears what was set one at a time, in the order
    it was set; a slow source keeps no other waiting. A source is asked what it has to
    set each time the Preferences or the library's window comes up and after a sign-in
    or sign-out; one that cannot say just now keeps the rows it had. Optional, and the lines' version stays 1. The example `tones` has a wave
    to pick and a switch to play softly. Seen on the Mac in the shell with `tones`. Not
    yet: a number in a range, text the listener types; a setting that changes what a
    source lists shows in the library after the next scan, not at once.
  - [x] A source that stays running (2026-12-03): a plugin, asked in frames (see the log).
  - [x] Built-in sources and HTTP stream playback with seeking (2026-12-03): Subsonic is
    built into the player through `alpaca-sources-builtin` (named only in the root
    `Cargo.toml`, so player code stays party-agnostic). Built-in sources stay hidden until
    added through Preferences > Sources > Add Source…, sign in through a player-drawn form
    dialog with masked secrets, keep credentials in a user-only file under `Source Data/`,
    and hand over HTTP stream addresses that the player decodes over `ureq` + Symphonia
    with HTTP `Range` seeking (or server-side `timeOffset` / `StartTimeTicks` when
    transcoding). Verified on the Mac with `--dump` and against live Navidrome 0.65.0 and
    Jellyfin 12.4.0 containers in Docker (44.1 kHz FLAC, 48 kHz FLAC, 192 kbps MP3,
    seeking, cover art, playlists, folders, genres, and 128 kbps transcoding).
  - [x] Jellyfin built into the desktop player (2026-12-03): `alpaca-source-jellyfin`
    added in `alpaca-sources` (`fcb9e53`) and enabled in `Cargo.toml` alongside Subsonic
    (`features = ["subsonic", "jellyfin"]`), with zero service names in `.rs` files. Uses
    `MediaBrowser` token authentication (`Users/AuthenticateByName`, `Sessions/Logout`,
    token stored with `0600` permissions on Unix, password never written to disk),
    server-paged library queries, cover art with album fallback, and `Sound::Stream`
    direct play and MP3 transcoding with `StartTimeTicks`. Verified with `--dump` and
    end-to-end against a live Jellyfin 12.4.0 Docker container.
  - [x] Plex built into the desktop player (2026-12-03): `alpaca-source-plex` added in
    `alpaca-sources` (`ee6dac2`) and enabled in `Cargo.toml` alongside Subsonic and
    Jellyfin (`features = ["subsonic", "jellyfin", "plex"]`), with zero service names in
    `.rs` files. Uses plex.tv PIN linking (`Step::Open("https://plex.tv/link")` +
    `Step::Say` code), server & music library discovery (local-first probing with plain
    HTTP fallback for `plex.direct`, switchable in Preferences), `DELETE /api/v2/users/signout`
    on sign-out, `0600` token storage, server-paged library queries, cover art, and
    `Sound::Stream` direct play and MP3 transcoding with `offset` seeking. Verified with
    recorded-response tests, conformance, and `--dump` on the Mac (not run against a live
    plex.tv account).
  - [x] Rust music source plugin template (2026-12-03): `alpaca-source-template` added
    under `template/` in `alpaca-sources` (`#4`, `0b05265`), with a working `MusicSource`
    implementation, `alpaca_sources::plugin::serve` binary entry point, `source.txt`,
    `README.md`, and conformance tests covering both direct calls and compiled-binary
    discovery via `alpaca_sources::find`.
  - [x] Installing desktop plugins by GitHub address or archive file (2026-12-04):
    Preferences > Sources now offers **Install from GitHub…** (accepts `owner/repo`,
    `https://github.com/owner/repo`, or a release `.zip` URL; picks the archive for the
    current OS and CPU architecture; verifies the published SHA-256 digest before
    unpacking; records `origin.txt` and offers **Check for Update**), **Install from
    File…** (prompts for a `.zip` archive, shows where it comes from and that a plugin
    runs as a program on this computer before unpacking without carrying quarantine
    flags), and **Remove** for installed plugins. Unpacking validates `source.txt` (and
    its contract major version), blocks zip-slip paths and symlinks, and sets execute
    permissions on Unix (`core/app/src/install.rs`).
  - [x] App version check (2026-12-04): Preferences > About offers **Check for
    Updates**, which fetches `https://alpaca.fm/update.json` off the main thread
    (bounded to 16 KiB, matching Android's `SourceUpdates` schema: `version` +
    `https://` `page`), compares versions numerically, and shows **Download Update…**
    (opening the page in the browser; no automatic install) when a newer release exists
    (`core/app/src/update.rs`).
  - [x] Built-in Rust music sources on Android (`core/android` JNI + `:core:shared`,
    2026-12-04): `core/android/src/sources.rs` exposes `alpaca-sources-builtin` (the same
    built-in sources enabled in root `Cargo.toml`, with zero service names in `.rs` or
    `.kt` files) via `SourcesNative` and `SourceAuthNative`, wrapped in
    `apps/android/core/shared` (`BuiltinSources`, `BuiltinSource`, `SignInCancellation`).
    Builds for `arm64-v8a`, `x86_64`, and host JVM test fixtures; verified with JVM unit
    tests against the compiled native library. Wired into `apps/android/app` and
    `:backend:media3` (`BuiltinSourceRegistry`, `BuiltinExtraSource`, `BuiltinBrowseSource`,
    `BuiltinSourcePage`, `SourcesPrefs` add-builtin dialog, and `streamMedia3Backend` with
    per-track HTTP stream & header resolution): built-in sources stay hidden until added in
    Preferences > Music sources, support form and browser/code sign-in, settings, library
    browsing, and Media3 playback with EQ/balance/DSP/visualizer tap. Not yet tested live on
    a phone against a server.
  - [ ] Open: the App Store's sandbox (ExtensionKit there, `spikes/`).
- [ ] 9. The Media Library: every song the listener has, and later what the sources have,
  by artist, album, genre and folder, searched as one types, played or enqueued from
  there, for hundreds of thousands of tracks. Decided with the owner on 2026-11-30: an
  index in SQLite (`Library.db` beside the settings, play counts in it) behind a crate
  of the core that Android takes later; no folder until the listener picks one, a scan
  at start and on request; untagged files named from their folders; albums by album
  artist, Various Artists for compilations; a window in the app's modern look, tree at
  the left and panes at the right, with album art in the list and Winamp's keys; the
  local copy of an album before a source's. Budgets at 300,000 tracks: a first page
  under 5 ms, a search under 15 ms a key, the app under 60 MB with the library open.
  - [x] `alpaca-tags` (`core/tags`): a file's tags, length and picture.
  - [x] `alpaca-library` (`core/library`): the index, the scan, the questions a window
    asks. Every track has its place in the library's order as a number, and its words are
    filed under that place, so a page is a range and what a search finds needs no
    sorting; the places are worked out again after a scan that changed something. With
    300,000 made-up tracks, the index in a file: a page 0.04 ms wherever in the list, a
    key typed into the search 6.5 ms at worst (count and first page), a page of artists,
    albums and an album's tracks 0.1 ms together; filling it from nothing 16 s without
    the reading of tags, of which putting it in order is 5 s each time; the whole budget
    run stays at 51 MB. These are in `tools/budgets.txt`. Not in it yet: folders as a
    view, the play log, sources, pictures.
  - [x] `alpaca-ui`: a list with columns of any length (`list.rs`: it knows how many rows
    there are and asks for those that show; keys, wheel, a handle to drag) and the
    window made of four of them (`browser.rs`: places down the side, artists and albums
    to narrow by, the tracks, a search field, Play and Enqueue, a corner to size it by).
    The tree is a plain list for now: nothing in it has parts yet.
  - [x] The Library window, files only (`core/app/src/library.rs`, `library/window.rs`):
    Media Library in the menus and Alt+L, as in Winamp. Folders are picked in
    Preferences > Library and scanned on a thread of the app's, at start, when the list
    of folders changes and on request; the window says how far a scan is. Artists and
    albums narrow the tracks, the field searches them as one types, a column's title
    sorts, Return or a double click plays and Shift+Return enqueues (with no track
    chosen, all that shows, up to 5,000), the corner sizes the window, and where it was
    is kept. Used on the Mac, in the Windows VM and in the Linux container with 424
    made-up files: scanned, narrowed, searched, played by a double click, sized.
    Not yet: after a scan that changed something the album picked is let go (the artist
    is found again); the window does not come in front of the Preferences by a press.
  - [x] Folders and what was played: down the side also Folders (the folders that hold
    music, each by its path from the folder picked, and the tracks in it), Most Played,
    Recently Played and Never Played, with a Plays column. A play counts once half of a
    song was heard, or four minutes of it. Seen on the Mac: a six-second song counted
    after three, and showed under Most Played.
  - [x] Art in the list: every album in the list of albums has its cover, the picture
    one of its files carries or a `cover`, `folder`, `front`, `album` or `albumart`
    picture beside it. Covers are read on a thread of their own when their rows come
    into sight, made as small as they show, and the last 240 are kept in memory (5 MB at
    most on a sharp screen); nothing is stored. Seen on the Mac with made-up covers,
    also while the list is scrolled.
  - [x] Genres down the side, and a search that narrows the artists and the albums to
    those it finds a track of, as Winamp's does, when it finds 2,000 tracks or fewer; a
    broader search leaves the two lists whole. 4.8 ms a key at 300,000 tracks, with its
    own budget (`library_narrow_ms`); with the search itself a key is 11 ms.
  - [x] Several tracks picked at once: Shift with a press or an arrow picks from the
    track picked before, Command (Ctrl elsewhere) with a press adds one or takes one
    out; Play and Enqueue take what is picked. Pressed with the real keys held in the
    Linux container.
  - [x] Sources in the library, and all of them as one. A scan lists what each music
    source has after the folders, a page at a time, and files it in the index as a catalog:
    the tracks show and are found while the source is slow or away, and a source that
    cannot answer keeps what the index has of it. Among all the music an album shows once,
    by who it is by and its title without regard to capitals: the files' copy before a
    source's, and the sources in their order; a song on no album likewise, by its artist
    and title. The first copy shows whole and as it is, also where a later source has more
    of the album. Down the side of the window, when there is a source, come Files and
    each source: one alone, with all it has, the artists and albums it has, search and
    narrowing. A Source column says where a track is from. A source's track plays and is
    counted as a file is. With 100,000 tracks of a source beside the 300,000 files: listed
    and put in order in 16 s, a page 0.04 ms and a key typed into the search 9.7 ms at
    worst in each of the three views; each track's words are then filed twice, under its
    place among all the music and under its place in its source, in two search indexes so
    that the first costs what it did. Seen on the Mac with the example source `tones`:
    its row, its tracks among all the music, a search, a track played and counted.
    Not yet: genres and the lists of what was played for one source alone; a source's
    covers; the artist picked in one source is let go after a scan that changed something.
  - [x] Return on a track, or a double click, plays the list the track is in from that
    track on, as the owner chose: every track the window shows, or of a list longer than
    5,000 the 5,000 from the track on. With several tracks picked Return plays those, and
    the Play button plays what is picked, as before.
  - [x] A double click on a row of the lists over the tracks, or of the list down the
    side, plays what the row names: an artist, an album, a folder, a genre, a playlist,
    a place. It plays every track the window then shows, 5,000 at most, from the first
    on. Where a source has yet to say which tracks those are (a playlist, an album or
    an artist a search found there) it plays when the answer is in, unless something
    else was picked or typed meanwhile.
  - [x] The track that plays stands out in the list of tracks while it is among the rows
    in sight: its title in the accent's color, in bold. Paused it still does; stopped it
    does not. A track is known by where it plays from, so the same file in the playlist
    by another path is not marked. Seen in the kept pictures of the UI crate, not in
    the app on a screen.
  - [x] Add Folder… in the window, where the files are looked at: under Folders, under
    Files, and anywhere while the library has no music at all. Not among all the music:
    files may be the lesser part of a library, as the owner said. Seen on the Mac.
  - [x] The sources' playlists: with a source there is a Playlists place down the side.
    Its list has every source's playlists, and the one picked shows its tracks in the
    order the source has them, searched by what is typed. They are asked of the source
    when the place is looked at, on a thread each, and kept while the window is open:
    nothing of them is in the index, so a scan does not list every playlist's tracks.
  - [x] A search also asks the sources: among all the music, and in a source's place,
    what a source finds among all it could play comes under what the library holds,
    once the typing rests 0.3 s and from two letters on; the first 100 a source finds,
    less what the index has. The line at the bottom says how many came from there and
    while a source is asked. Such a track plays and joins the playlist as any other; it
    is not filed, and its plays are not counted. Seen on the Mac with `tones`, which is
    laid out as a service now: three tones are the listener's, six more are found by a
    search or through its two playlists.
    Not yet: playlists of the listener's files; a way to add what was found to the
    library at the source.
  - [x] The albums and the artists a source's search finds come last in the lists of
    albums and of artists, the first 50 of each a source finds, less those the library
    holds by that name (an album also by who it is by). An album shows with who it is by.
    One picked shows the tracks the source says it has, in the source's order, in place
    of what the search found; they play as any other. With an artist picked the list of
    albums is that artist's alone: a found artist's are the ones the source says it has.
    Seen on the Mac with `tones`. Not yet: a found album's cover.
  - [x] The artists a source lists are among the library's artists: those the listener
    keeps there, as a service has artists one follows, whether or not a track of theirs
    is the listener's. A scan asks for them and files them in the index (version 5; a
    file of version 4 or 3 is taken along as it is), unasked while the source's stamp is
    the one it had when they were last listed; a source that cannot say them keeps those
    it had and is asked again at the next scan, its tracks unasked. So they show at once
    and while the source is away, in the alphabet among the others, with no counts where
    the library has none of their tracks, and among that source's artists alone too.
    One picked shows what the library holds of it, then what the source has besides: its
    albums that the library does not hold after the library's, and after the library's
    tracks what the source says the artist plays. An album picked among those shows its
    tracks. None of that is filed: a followed artist's tracks are not the listener's
    until they keep them. A source is asked 0.3 s after the picking rests, so rows
    stepped over cost it nothing. The bottom line says how many tracks are the source's. Seen on
    the Mac with `tones`, which lists two artists now, one of them with no track in the
    library. Not yet: the listed artists do not show in a search that finds none of
    their tracks in the library, other than as the source finds them; a track of the
    artist that the library holds on an album by somebody else is left out of what the
    source adds; a cover for an album of the source's.
  - [x] A source that says a stamp is listed again only when the stamp is another: a
    scan then asks it one question. A listing that broke off is done again whatever the
    stamp. The index is at version 4 for it, and a file of version 3 is taken along as
    it is, plays and all: the first change of the tables that does not empty the file.
  - [x] Covers of a source's albums: asked of the source for a track of the album, on a
    thread apart from the one that reads the files' covers, so a slow source does not
    hold those up. Seen on the Mac with `tones`.
  - [x] A picture a source gave is kept on disk, in `Covers` beside the settings, under
    the source and the track it was asked for. The next run reads it there, on the thread
    for files, with the source unasked and also while it is away. After 90 days the
    source is asked again, and the picture kept shows when it gives none. The folder
    holds 256 MB at most; past that the pictures kept longest ago go. Files' covers are
    not kept: reading them is quick. Not yet: a way to empty the folder from the
    Preferences; a source that has no picture of a track is asked again every run.
  - [x] Found by two readings of the code and by measuring, and mended (2026-12-01).
    Speed: a list in another order than the library's (a column's title pressed,
    Recently Added, the played lists) cost 110 to 590 ms a page with 300,000 tracks,
    asked again with every step; the index now keeps such a view as a list of rows
    once (60 to 270 ms) and a page of it costs 0.06 ms (`library_sorted_ms`,
    `library_sorted_page_us`). The scan: it held the index for itself from start to
    end, so a play counted meanwhile made the app wait a tenth of a second a step and
    could be lost; now it holds it only while it writes, lets go before it asks a
    source, and the app says a play again a second later until it is taken. What a
    scan changed and did not get to put in order (the app was quit) is put in order by
    the next. A file moved or named anew keeps its plays and when it was added (by
    size and date); so does a folder picked in place of one inside it, or the other way
    round. A file or a folder that cannot be read at this moment stays as the index has
    it, and a picked folder that is empty where it held music counts as away. A source
    that goes round in its pages takes nothing out. An index made by a newer build is
    left alone and said so, not emptied. A disc with no number sorts with disc 1. A
    search for "r.e.m." or "don't" is words that follow each other.
    The window: putting the library in order again no longer lets go of everything:
    the artist, folder, genre and album picked are found again by name, the lists stay
    where they were scrolled to, and the tracks picked stay while there are as many. A
    search's finds at a source no longer follow the tracks of an artist or album of
    the library. A key for the window while it is closed no longer cost the app its
    index. A row picked twice with Command or Shift held is not a double click. The
    lists of what was played follow a play. An answer of a source is kept by when it
    was last looked at; a source that could not answer is asked again after ten
    seconds; a playlist stepped over is not asked for; the playlists stay while a
    source is asked again. The bottom line starts with what went wrong, says why the
    index could not be opened, and says "1 track". A window left on a screen that is
    gone opens where a screen shows it.
    Left: names compare without their accents only for ASCII letters (an accented
    capital sorts after Z; "BJÖRK" and "Björk" are two artists); forward Delete in the
    search acts as Backspace; a song on repeat counts once.
  - [x] The window's look (2026-12-01). Down the side the places stand under three
    headings, Library, Lists and Sources, each with an icon drawn from lines
    (`alpaca-ui`'s `icon.rs`); all the music is called Music. An album picked shows in
    a card over its tracks: its cover large, its title, who it is by, the year, how
    many tracks and how long. Its tracks then have their numbers, and no column for the
    album. Any other list is of many albums: each track starts with its album's cover,
    small, made from the one the list of albums shows. The title has the most room of a
    track's columns, and a window too narrow for all of them does without the year, the
    plays and the source, in that order, never drawing past its edge. A third press on
    a column's title gives the list back the order it has by itself. The list the keys
    go to has a line around it. The search says what it searches. The window opens a
    little larger. Seen on the Mac with the owner's library of a music source.
  - [x] What a source has beyond the library, with its pictures (2026-12-01). A source
    is asked for an album's cover by the id it named the album by (`picture <id>`,
    optional as all of the contract is): an album a search found there, or one of an
    artist it lists, has its cover in the list of albums and in the card over its
    tracks. A track the index does not hold, of a playlist, a search or such an
    artist, starts with its album's cover too, asked for by the track once for all
    the tracks of one album. An artist a source lists is found by a search for its
    name also when no track of it is the listener's, and picked then shows what the
    source has of it. Seen on the Mac with a signed-in source: an artist followed
    there with nothing in the library, its album with the cover and eleven tracks.
    For such checks the shell writes its pictures later when told to
    (`--dump-after <seconds>`). The example source `tones` gives a cover by an
    album's id.
  - [x] Order and search in every list (2026-12-01). A press on a column's title sorts
    the artists (by name, albums or tracks), the albums (by title, year or tracks), the
    genres and the folders (by name or tracks), as it did the tracks, which now also
    sort by artist and by album; a second press turns the order round, a third gives
    the list its own back. Such a list is put in order once and kept (`ranked`), so a
    page of 20,000 albums by title costs 0.15 ms (`library_arranged_ms`). What is
    picked stays picked at its new row. A search narrows the genres and the folders
    too, and no longer lets go of what is picked: the artist picked stays while the
    search finds it, and still is when the search is emptied. A search that finds
    more than 2,000 tracks narrows the lists once the typing rests (up to 100,000
    found), where they stayed whole before. The key that selects everything picks
    every track while nothing is typed. The window opens at the place it was left at.
    The rows are asked of the index only when what the window shows is another than
    at the last step, not forty times a second while a song plays.
    Names are compared without their accents and capitals in every script the letters
    have them in (`names.rs`): "Ólafur Arnalds" is among the O, and "BJÖRK", "Björk"
    and "Bjork" are one artist. The index is at version 6 for it; a file of version 5,
    4 or 3 is taken along with its plays, its artists and albums made again by the
    next scan. A sort of 300,000 tracks by title costs 0.39 s for it, where it was
    0.22 s (`library_sorted_ms` raised to 600).
    Left: "The" is not passed over in the alphabet; "10cc" comes before "2Pac".
  - [x] The albums by their covers (2026-12-01). A place Albums, after Music: every
    album a tile, its cover with the title and who it is by and the year under it, as
    many side by side as the window's width holds and as many lines as fit whole. The
    one picked shows its tracks under the tiles; a tile pressed twice plays the album.
    The arrows go all four ways, the titles over the tiles sort them, a search narrows
    them. The tile for all the albums, and an album with no cover, shows a record. It
    is the list widget with its rows laid out as tiles (`List::set_tiles`), so it
    pages, scrolls and picks as the lists do, for any number of albums. Covers are
    read as large as a tile shows them at most, and as many are kept as 12 MB hold.
    Seen on the Mac with the owner's library of a music source: twelve covers in two
    lines, one picked with its track below.
  - [x] A right click on a row of the window shows a menu (2026-12-01): Play, Enqueue,
    and for a file Show in Folder. The row is picked first, as by a press; on one of
    several tracks picked the menu is about all of them. On an artist, an album, a
    folder, a genre, a playlist or a place, Play plays every track of it. It is one of
    the app's menus (`Menu::LibraryRow`), shown by a shell as it shows the others.
  - [x] A track's artist, album and source are names that lead there (2026-12-01): under
    the mouse the name has a line under it and the mouse is a hand, and a press on it
    shows the artist picked among the artists, the album picked under who it is by, or
    the source's place. From a place without artists the window goes to all the music;
    what was searched for is emptied, so that all of it shows. A name the library does
    not list, as of a playlist's track, is searched for instead, which asks the sources
    for it too. A press twice on a name leads there once, and the second press does
    nothing to what shows then; twice beside the name plays the track. With a key held
    that picks more rows a press on a name picks the row, and a right click shows the
    row's menu. The list keeps where each name was drawn (`Hit::Link`), so
    only the name answers, not the room after it. Not there: a way back to where the
    window was, and the same from the keys or the menu.
  - [x] With shuffle on, a list the library plays starts with any of its tracks
    (2026-12-01): an artist, an album, a folder, a genre or a playlist pressed twice,
    and Play with no one track picked; so does all a music source has, from its menu.
    A track pressed twice plays that track. The player's `play_from_start` picks by a
    number of the clock's, and the app stirs one into what shuffle picks by when it
    starts (`Player::stir`): every run picked the same songs in the same order. Files
    opened, a playlist loaded and a bookmark still start with their first.
  - [x] A music source's playlists are rows under the source down the side
    (2026-12-01): each with the playlist's icon, further in than the source. Picked, a
    playlist shows its tracks in its order under a card with its name and what the
    source says of it; what is typed searches it, a press twice plays it, and the menu
    of a right click plays or enqueues it. The playlists are asked for once when the
    window opens and when the library was put in order anew, not of a source that says
    nobody is signed in, so that the rows are there wherever the window is; a source
    that cannot say them just now keeps the rows it had. A playlist stepped over with
    the keys is not asked for its tracks. The place of all the playlists stays. The
    list widget has rows that stand under another (`List::set_nested`). Left at a
    playlist, the window opens again at the playlist's source. The playlists are out of
    sight until asked for: a source that has any ends with an arrow head, and a press
    on it, or the arrow keys right and left on the source's row, shows and hides them
    (`List::set_folds`, `Hit::Fold`). Which sources show theirs is kept between runs.
  - [x] Refresh asks a source for its playlists again (2026-12-01): the button before
    Play, where a source's playlist or the playlists show. With a playlist picked its
    tracks and the playlists of its source are asked for anew; in the place of all the
    playlists, those of every source. The tracks go while they are asked for, and the
    place says so.
  - [x] The place of the tracks says why it is empty (2026-12-01): that the playlist's
    source is being asked, that a search found nothing, or that the source gave no
    tracks for the playlist (`Browser::note`). Before, it was blank in all three.
  - [ ] A list of plays by date (today there is how often and when last).

### The repository

- [ ] For Android and the browser on the shared crates, still in the way: the player
  decodes on threads it starts, reads files by path and takes its effects from a rack that
  needs Lua; Lua has no build for plain wasm (a plug-in only builds a graph, so the
  browser could take compiled programs); the skin host asks the clock for its timings and
  looks for the system's Arial and Tahoma by path; `alpaca-ui` reads fonts with the skin
  engine's reader. An interface over the skin engine waits for a second engine to shape
  it: the app calls walkit's runtime directly in 54 places.
  - [x] What a library shows beside its index is a crate with no window in it
    (2026-12-02), `alpaca-shelves`: the places (`Place`, `side_rows`), which tracks of the
    index each has, the questions to the music sources and their answers (`Asks`, with
    what starts a question handed in, so the crate starts no thread unless its
    `threads` feature says so; it does ask the clock, for when a source that could
    not answer is asked again), a source's track as a list has it and what an empty
    list says; then the playlists gathered from the sources (`lists`) and what is
    asked of a source for what is picked, with what comes of its answer (`looks`: a
    window says what is picked and whether the typing and the picking rest, and gets
    tracks, artists and albums back). The desktop's window lays them out and draws what
    it drew (the pictures of a run before and after are the same bytes, compared for
    each of the two steps). Still in `alpaca-app`, written against the window's lists:
    what a pick in one list does to the others, the lists counted again after a scan,
    where a click on a name leads, when the typing and the picking count as rested,
    and what the window does when the playlist picked is gone (its source is picked).
  - [ ] The phones show the library the core draws (owner, 2026-12-02: "core-draw
    please, I'd like to keep android / ios close"), not one of their own. Done: the
    window is a crate a shell hosts, `alpaca-browse`, with no app in it; the desktop's
    app hosts it as before. Its browser has a layout for a phone (`set_compact`): one list
    at a time across the screen, a pick going one list on and Back one back, Back and
    the field on top, the buttons sharing the bottom, rows for a finger that say what
    their columns would in two lines, a tap that plays a track, a finger that drags a
    list along a row at a time. What any host does with the window is the window's too
    (`act`, `ready`, `says`, `paint`): the desktop's app hands over the index, the sources,
    the covers and the fonts, and plays what it is asked to. To do: the window hosted by
    `core/android`
    with its pixels shown in a view of the Android app and its touches sent back, then
    the same for iOS. The Android app's sources reach it once a pack is a `MusicSource`.
  - [x] The Android app's library of the phone's music is the shared index (2026-12-01):
    `core/android` is a JNI library over `alpaca-library`, the app's `:core:shared` module
    builds it for arm64 and x86-64 and, for the unit tests, for the machine it builds on, and
    `IndexedPhoneLibrary` asks it where it asked SQLite in Kotlin. The phone's media index
    is a catalog: a track's id there is its id in the media index, so its location is the
    content URI that plays it, and a phone that did not change is not listed again. For
    that a catalog may say when the listener got a track (`Read::added`), the index gives
    the tracks at some locations (`Index::at`), and a name has a text in it whatever the
    capitals and accents (`names::like`, which is SQLite's `LIKE` in the index); a
    question of several parts sees the index at one moment (`Index::steady`). What the
    listener may notice: a search finds songs by the start of a word of the title, the
    artist or the album, where it found text anywhere in them (artists and albums are
    still found by any part of their name); an album's year is its latest track's, not
    its earliest; a row that shows a track's number shows none for a file that has none,
    where it showed its place on the album; files tagged as by "Various Artists" are
    with the compilations. Run on a Pixel 9 Pro as a device test: the packaged library
    lists 5,000 tracks into a file and answers. Measured there with made-up tracks,
    20,000 and 100,000 of them: a first listing takes 3 s and 31 s, during which the
    window waits; the phone listed again with nothing changed 0.3 s and 1 s; a phone
    that did not change 4 ms; a key typed into the search 2 to 9 ms for the songs, in
    the library's order (by title it was 40 to 270 ms, so they come in that order
    now), and 1 to 8 ms for the artists and the albums; every album 17 and 27 ms.
    The first listing is the cost to look at next: the window could show what the index
    has while it is listed, as the desktop's does. Still Kotlin: what is kept of a source behind a server (`LibraryIndex`), all
    the sources as one (`AllLibrary`), and the plays (`PlayLog`). Catalog tracks now also
    file their folder (`Read::folder`, 2026-12-04), so the shared index and the core-drawn
    Media Library populate the Folders place on Android without a schema version bump.

- [x] One repository for every app, named Alpaca (formerly Andamp): the core in `core/`, what
  every app brings in `core/resources/`, the Mac's app in `apps/mac/`, the Android app in
  `apps/android/`, `apps/web/` kept for a shell on the core in WebAssembly (PORTING.md, The
  web). The repository is the Android one (`mattijsf/andamp`, renamed `alpaca`) with its
  commits, tags, releases and pull requests up to #210 as they were. The move, the rename and
  the Mac's and the core's history came in as one squashed commit (#211).
- [x] Renamed everywhere but where a name is a contract: the Mac's bundle id is
  `nl.mattix.alpaca.mac` and its folder `Application Support/Alpaca`; a first start moves the
  `Andamp` folder there, and paths into the old folder come along (tested in `tests/app.rs`
  and `tests/settings.rs`; run once by hand on a copy of real settings); a built-in skin
  worn then, which the app no longer comes with, gives way to walkit-classic. The effect plug-ins keep
  their ids (`nl.mattix.andamp.*`) on both apps, since racks are saved by them. Android keeps
  its Play application id, its intent actions, Binder descriptors, widget class, stored
  names and its SDK's Maven group (`apps/android/ENGINEERING.md`, Names kept from Andamp).
- [x] The built-in skins are walkit's two example skins, as on Android: walkit-classic, shown
  first and laid under every classic skin, and walkit-modern. `core/resources/skins` holds
  the copies of the walkit release `core/Cargo.toml` names; copy them again with each
  release. Alpaca Dark, Light and Spot are gone; a listener who wore one gets walkit-classic.
- [x] One `lefthook.yml` at the root: the desktop gate for pushes that touch the core or the
  Mac, `./gradlew gate` for pushes that touch `apps/android/`; the Android commit-type check
  only for commits that touch it. Workflows: `desktop-ci.yml`, `android-ci.yml`,
  `android-apk.yml`, `release-please.yml` for the Android app (package `apps/android`).
- [x] What Android has had since `v0.17.0` (the walkit renderer, #180–#209) was not
  released from the old layout. Release-please now reads only commits under
  `apps/android/`, so #211's description lists those changes again, one `feat:` or `fix:`
  entry each, in a `BEGIN_COMMIT_OVERRIDE` block (an HTML comment), for the first release
  from here.
- [x] The GitHub repository `andamp` is renamed `alpaca`; GitHub sends the old addresses on.
- [x] Release PR #181, on the old layout, is closed. `andamp-monorepo`, an older attempt
  with the brand, the site and the sources, is not part of this.
- [ ] The CI workflows were moved and pointed at their folders. `release-please.yml` runs on
  every push to main; `desktop-ci.yml` and `android-ci.yml` run only when started by hand and
  have not been started yet.

### Other systems

- [x] The core compiles for Windows and Linux (`tools/cross-check.sh`: every line, its tests
  and examples, type-checked from the Mac; nothing linked or run there yet). The audio device
  is the one part with a version for each system; the portable one (`cpal`, with a sample
  rate converter) was also built into the Mac's app and measured there: the right speed, no
  underruns, the same cost.
- [x] Settings, what an opened file is, folders of songs, Winamp's keys and the effects'
  loading, state and readouts moved from Swift into the core.
- [ ] `.github/workflows/desktop-ci.yml` builds and tests on the three systems; it has never
  been started.
- [x] The app itself is in the core (`app.rs`, `vis.rs`): the command line, the menu and
  what its items do, what each of the skin's actions leads to, the Visualizer's presets and
  keys, the order of a start, what is kept for the next run, the listener's own plug-ins. A
  shell draws the menu from lines of text and answers a short list of requests (quit, hide,
  let the listener pick a file, show a menu at a place). The Mac's shell lost about 600
  lines; what is left in Swift opens windows, panels and timers.
- [x] A refactor pass: the C interface is its own module (`ffi`, the only one with unsafe
  code) and lost the 41 functions no shell needs since the app moved into the core; the app
  module is split by concern; rustfmt, clippy's pedantic set, doc comments on every public
  item and Apple's swift-format are held by one gate (`tools/gate.sh`) that a pre-push hook
  runs. ENGINEERING.md has the rules.
- [x] The player's basics the first use found missing (2026-11-24). Every item of the
  playlist's menus does what it says: select all, none and invert; remove selected, crop,
  clear, dead files and duplicates; sorting by title, file name or path, reversing and
  randomizing; file info; the list as a web page; reading files again; a right click on a row;
  and a modern skin's five playlist buttons, which open these as menus. The clutter bar's O,
  I and V open the options, file info and the visualization menu. A Preferences window
  (Command and comma) holds the skin, the size, shuffle and repeat, the time shown, the classic
  visualizer's mode and style, and the Milkdrop window's presets, stay and frame rate; all of
  it is kept between runs. The core describes the window; the Mac draws it. The delete key
  removes the selected entries and return plays the first; in the playlist's window the
  arrows, page up and down, home and end move the selection, and the list follows it. The
  wheel and the trackpad scroll the playlist under them, classic or modern, and turn the
  volume over the volume slider, and do nothing elsewhere. Command-` goes through the app's
  windows, and the skin draws the one the keys go to as the one in front. A classic playlist follows the
  song that plays: when another song becomes current the list brings it into view. A press
  too short to see, as a tap on a trackpad, still shows the button pressed for a moment. On
  the Mac the skin's windows are one group around the main one, which Mission Control shows
  as one, and the app has Alpaca's icon.
- [x] A kept playlist comes back at the start without its files being opened (2026-12-02),
  and songs, folders and playlist files added by hand (open, drop, Add Files/Folder,
  playlist files, and the Media Library) are read off the main thread too (2026-12-03).
  The settings keep each file's title and length beside the list (`songs.shown`), as
  Winamp's list keeps them; a file is read on the background reader (`alpaca-read`), when
  it plays on the decoder's thread, or when its file info is asked. Overlapping drops keep
  all background batches alive, and playing from the Media Library uses the title, artist
  and length SQLite already holds without opening the files on the main thread. A file no
  longer there stays in a kept list, as in Winamp, and is passed over when its turn comes.
- [x] The Mac's shell tells the app where its screens are, and again when one comes, goes or
  changes (`alpaca_app_set_screens`).
- [ ] A shell for Windows and Linux (`apps/desktop`, Rust, on `alpaca_core::app::App` as a
  crate). First step done (2026-11-28): run in the Windows 11 ARM VM, built on the Mac by
  `tools/build-windows.sh` for `aarch64-pc-windows-gnullvm`. walkit-classic and
  walkit-modern show as layered windows with their shapes; drags, docking and undocking by
  the engine; clicks, Winamp's keys, the skin's menu button as a Windows popup menu, double
  size both ways, minimize and back from the taskbar, another skin from the menu; a song plays through WASAPI (the portable device, first run on another
  system than the Mac; at volume 0, the analyzer moving from the device's blocks). Playing 4.4% of a core in the VM, idle 0.0%, 27 MB.
  - [x] Since then, on Windows as on the Mac: the panels that pick files, the Preferences
    and Effects windows, Milkdrop, tooltips, a skin's cursors, the media controls, the
    keys the menus show, `--dump` and `--bench`, and the size chosen from the screen: a
    listener who never chose one gets double size where the system shows everything half
    as large again or more (`App::set_panel_scale`).
  - [x] Files dropped on a window, as in Winamp: on the playlist (its window, or a list
    wherever the skin has one) they join it; anywhere else they take its place and the
    first plays; several dropped together are one drop (before, each took the place of
    the one before it). Dragged from Explorer in the Windows VM, two files both ways. On
    the Mac and Linux the same code, not tried by a real drag.
  - [ ] The app has no installer and no file types it is known for. Its icon shows on
    its windows and in the taskbar
    (`core/resources/icon.png`, set as each window's icon) and on the program's file,
    which also says it is Alpaca and which version (`apps/desktop/windows/alpaca.ico`
    and the resources `tools/build-windows.sh` compiles in with zig).
  - The skin's other windows are owned by the main one, as Winamp's are: one taskbar button,
    minimized and brought back together, and always above the main window, whatever order
    the engine has.
  - [x] The same shell runs on the Mac (2026-11-28), the first step towards one shell for
    all three systems: `present/mac.rs` puts the pixels in an `IOSurface` on a layer, as the
    Swift shell does, with the menu bar and the popups as the system's menus, the windows one
    group around the main one, Hide and About. Seen on the Mac: walkit-classic at single and
    double size, the menu bar's commands, a click, a key, the docked group dragged as one and
    the playlist dragged off it. Measured back to back with the Swift app, noise playing,
    the Mac under other load: 5.6 and 5.7% of a core against 5.5 and 5.9%, 23 MB each; idle
    0.0% with no wakeups. The start was not timed.
  - [x] The Preferences are drawn by the core (`core/src/panel.rs`), the owner's choice over
    each system's own controls: one window for every system, a choice opening the system's
    popup menu. Shown by the desktop shell as one more window; pressed and looked at on the
    Mac and in the Windows VM. `--dump` and `--click` work in the desktop shell
    (`App::dump`).
  - [x] The panels look like a present-day app's, the owner's choice over the skin's colors
    and pixels: the pages listed at the left, the rows in groups at the right, switches,
    sliders with knobs, round corners, smooth text in the system's font (San Francisco,
    Segoe UI, else the app's own), dark or light as the system is. They are drawn at the
    screen's own pixels by `core/src/paint.rs` and keep their size when the skin is shown
    double. On the Mac they have the system's shadow.
  - [x] A window that asks, drawn by the core (`alpaca_ui::dialog`, `core/app/src/dialogs.rs`):
    a field to type in, with a caret, a selection, the clipboard and the keys for them, and
    under it a list that scrolls by the keys and the wheel. It asks for a radio stream's
    address on every system (Windows had no way to; the Mac's and Linux's own boxes for
    it are gone), and is Winamp's Jump to file (J: every word typed has to be in the
    song's name) and Jump to time (Ctrl+J). Seen typed into on all three systems, pasted
    into on Windows and Linux; Command with V on the Mac was not pressed.
  - [x] Panels by the keys: Tab and Shift+Tab go through the list of pages and the rows
    that can be set, the arrows set a slider, a choice or a switch and show another page,
    Space or Return presses. What has the keys shows a line around it. Until Tab is
    pressed every key but Escape stays the player's, as before.
  - [ ] Panels still lack what a screen reader needs. Bold text on the Mac is the regular
    letters thickened, since walkit's `Font` reads the first face of a file and no weight
    of a variable font. A screen of another sharpness than the main one gets the main
    one's scale until a window moves to it.
  - [x] The Effects window is drawn by the core too: the rack as pages named down the side,
    a mark on those that are on; each effect's switch, presets, controls (set as they are
    dragged), who made it, Add Plug-in… and Remove. Files, folders and skins are picked with
    the system's own panels on the Mac and on Windows (`Ask::picker` says how).
  - [x] The menus are Winamp's (5.666 in the VM, and the Android app's): a right click
    anywhere with no menu of its own shows the main menu, item for item where the app has
    the thing (Play, View file info, the windows, Options, Playback, Visualization, Skins,
    Exit), the playlist's menus in Winamp's words, and the keys the menus show do what
    their items do (L, Ctrl+L, Shift+L, Alt+3, Alt+E, Alt+G, Ctrl+P, Ctrl+T, Ctrl+A, Ctrl+D,
    R, S, Shift+V, Ctrl+V, Ctrl+Z, Ctrl+B, the playlist's Ctrl+A, Ctrl+I, Ctrl+R and the
    rest). New with it: Stop w/ fadeout, Stop after current, the list's start and end, ten
    tracks back and on, the playlist's and the equalizer's windows closed and shown.
  - [x] Winamp's Skin Browser (Alt+S): the skins in a list in the app's own dialog; the
    arrows wear one as they go, Return keeps it, Escape goes back to the one worn before.
    Bookmarks (Alt+I, Ctrl+Alt+I and the Bookmarks menu under Play): kept as
    `Bookmarks.m3u8` beside the settings; picked from the menu one plays in place of the
    playlist; in the list of them Delete takes one out.
  - [ ] Not in the menus yet, as Winamp has them: the Video window, EasyMove. Wanted from
    walkit: a right click that does not press first (a press moves a slider; the volume and the
    balance are put back, the seek bar is not).
  - [ ] Wanted from walkit: a host window by any name and title with a client area, framed
    by the skin (gen.bmp in a classic skin, the standard frame in a modern one), so a panel
    sits in a window the engine frames, docks and sizes. Today only `ml`, `avs` and `video`
    exist, with fixed titles, and only a classic skin says where the client area is. The
    Preferences and the Effects no longer wait for it: they are windows with a look that is
    not the skin's.
  - [x] The Mac's app is this shell (2026-11-29): `tools/bundle-mac.sh` makes `Alpaca.app`
    with `apps/mac/Info.plist`, the icon and `core/resources`; songs and skins opened from
    Finder, at the start and while it runs, reach `App::open`. Used on the Mac in the
    background, a silent song playing: the transport, the seek bar and the volume, the
    equalizer and the playlist shown and hidden, the group dragged and a window taken off
    it, both built-in skins, the Preferences' pages, switches, sliders and double size, an
    effect switched on, a stream's address asked for, files opened both ways. Letter keys,
    right clicks and pasting were not reached that way. Beside the Windows build in the VM,
    all six windows of the two built-in skins are the same pixels.
  - [x] What only the Swift shell used is out of the crates: the preferences and the rack
    as JSON, the requests that asked a shell to show a window of controls
    (`set_draws_panels`), a menu and a command line option looked up by a number or a name.
  - [x] Linux, on X11: run in a container (`tools/linux-run.sh`: Xvfb, Mesa's software
    OpenGL, a sound server that plays into nothing, a session bus, openbox). Seen there:
    the skin's windows drawn, dragged and shaped as the skin is, with the mouse going
    through their clear parts; a song playing; Milkdrop in the skin; MPRIS; popup menus
    by the mouse and by the keys, with their submenus, from a right click and from the
    skin's menu button; zenity picking files; under openbox the windows where the app
    puts them, with no frames, the others named as going with the main one.
  - [ ] Linux, still: a real desktop (GNOME, KDE) and real hardware were not tried, nor
    Wayland, where the shell needs XWayland. With no compositor a partly clear pixel
    shows over black and View > Opacity does nothing; with one (picom in the container)
    such a pixel is blended and the skin's windows fade, Milkdrop in the skin with them. The
    menu bar a modern skin draws opens the app's menus as popups, which is what Linux
    has. The screens are whole screens: a panel of the desktop is not left out.
  - [x] Milkdrop on Windows: `vis/build-projectm-windows.sh` builds libprojectM and GLEW
    with zig, for ARM64 and x86-64. The VM's display driver (VMware SVGA 3D) has an OpenGL
    driver for x86-64 and 32-bit programs only (`vm3dgl64.dll` is an x86-64 library), so the
    ARM64 build gets Windows' software OpenGL 1.1 there and says Milkdrop needs 3.3; the
    x86-64 build, emulated, draws Milkdrop on the driver. `ARCH=x86_64 tools/build-windows.sh`
    builds that one.
- [x] The portable device's sample rate converter is a windowed-sinc one
  (`core/audio/src/resample.rs`): Windows mixes at the device's rate, mostly 48 kHz, so
  nearly every song goes through it there. Flat to 20 kHz within 0.001 dB between 44.1
  and 48 kHz, what lies above half the lower rate kept 96 dB or more under (measured by
  its tests), the place counted in whole numbers. 0.15% of a core on the M1; in the
  Windows VM a song played costs the same with it as with the one before, within what
  the VM's figures vary by.

### Known about the engine

- The engine is walkit 0.10.6, from its git repository by tag (`v0.10.6`), not crates.io; for
  now a revision of main after it (`abdd912`, the gen window's grip), until 0.10.7 is tagged.
  What the app uses from the releases after 0.10.3:
  - the focus given to a window (`focus_window`), a row of a playlist brought into view
    (`show_playlist_row`) and the list under a point scrolled (`scroll_at`): #26, #27;
  - a frame's divider dragged, and the cursor that belongs at a point (`pointer_shape_at`):
    #28; the divider's place kept for the next run, by the frame's id: #31;
  - a wider snap for the equalizer's and the balance's sliders (`Presentation::snap_reach`):
    #30;
  - a modern playlist that brings a row into view and follows the song
    (`follow_playlist_song`), as Winamp's does: #32; the part of a skin the keys go to
    after a press (`focused_part`) and several rows selected in a modern playlist: #33;
  - hover (`pointer_hover`, `pointer_leave`) and windows drawn inactive when the app loses
    the focus (`set_app_active`): #34;
  - tooltips with Winamp's timing (`tooltip`): #35;
  - older skins' playlists as Winamp draws them (MMD3: the list inside its frame, the
    scrollbar's colors and thumb): #37;
  - the example skins with the visualizer and library windows framed (#38) and, in
    walkit-modern, equalizer, visualizer and library windows (#39), its equalizer presets
    and band levels (#42), walkit-classic's title lines and button art (#40);
    `core/resources/skins` holds 0.10.6's copies;
  - every classic title button drawn pressed while held (#41);
  - and the fix for the debug check below: #24.
- It has the fix for the engine's own check, under debug assertions, that a
  window drawn in parts equals the window drawn whole: 0.10.4 stopped two tests of
  `tests/windows.rs` at it. The check can still trip when the player's own time moves
  between its two paintings, such as the second changing, so the gate tests in release. The
  tests were not run in debug again with it.
- A window's new place (`place_window`) shows in `window_rect` after the next tick.
- The engine does not say how many rows a classic playlist shows or how high they are. A
  page of the list, for page up and page down, is counted with rows of 16 pixels at most
  (`app/playlist.rs`), so it is never more than a screen and can be a row or two less.
- Nothing says which control is under a point but for a list (`scroll_at`): a modern
  skin's volume slider is found by the id `volume`, and one a skin names otherwise does not
  turn by the wheel.
- The engine has one viewport, and a window snaps to its edges only: the app gives it the
  screen the main window is on. A window apart on another screen snaps to the other windows
  there, not to that screen's edges.

### What to do next, in this order

As of 2026-12-03:

1. Music sources on every system, by the cross-platform sources design (decided with the
   owner on 2026-12-03): the contract in the `alpaca-sources` repository (step 1, done),
   a desktop plugin that stays running (step 2, done), Librespot as a plugin on every
   desktop (step 3, merged; the owner's sign-in and playback in the Windows VM and the
   Linux container are not checked yet), Subsonic, Jellyfin and Plex built into the
   player on the desktop and the Rust plugin template in `alpaca-sources` (done), and
   Android (step 5: built-in Rust sources bridged and wired into Preferences, library
   browsing, and Media3 HTTP stream playback; live device test against a server still to
   do). A service's name goes in one build file only; the player stays party agnostic.
2. The library the core draws on the phones: Folders on Android now populated through
   `Read::folder` (2026-12-04); covers still to verify with real music on the Pixel, then
   iOS on the same crates.
3. What the engine could offer, since the rest of the cost is its own: done (2026-12-04) —
   `alpaca-player` + `SkinPlayer` now expose `playlist_version()` so `walkit` caches the
   playlist per change instead of reading it whole on every tick, and `alpaca-skin`
   (`Skin::step`) now uses `walkit`'s `changed_windows()` / `draw_changed_windows()` to skip
   unchanged windows.
4. Milkdrop's cost further: the rest is projectM's arithmetic and the system's OpenGL,
   which a shell cannot reach. What was tried and is not worth it is in the log, ANGLE
   included. Left: a Metal renderer for projectM, which is a port of its own.
5. Step 7, the App Store: the sandbox (files by bookmark, the network for radio), signing.
   The plug-in folder and the settings are already under the app's own names.
6. AVS.

What comes with the app: walkit-classic (the skin shown first, and the one under every
classic skin) and walkit-modern, walkit's example skins; Alpaca's own element set under modern
skins (`core/resources/wasabi`, from Alpaca's `defaultset`); the stand-in fonts, drawn only
where the system has no Arial or Tahoma (`core/app/src/fonts.rs`).

### Log

- 2026-12-16, unified Desktop Settings, Effects Rack, and Music Sources around the listener-friendly
  mobile-style hierarchy (`Music sources`, `Sound`, `Look & feel`, `App`): created the portable
  `core/prefs` (`alpaca-prefs`) schema and localized builder with capability flags (`Capabilities::DESKTOP`),
  synced `core/ui` palettes and design tokens to `design/tokens.json` via `core/ui/build.rs`, built the
  modern responsive `SettingsView` widget in `core/ui/src/settings/` (2-pane desktop sidebar + compact
  1-pane fallback, card groups, collapsible disclosures, pill/segmented controls, inline source sign-in,
  accordion Effects Rack with pinned Preamp input, reorderable chain, fader banks, Save/Restore snapshots,
  Reset with 5s Undo toast, Peak Limiter, and Plug-ins management), and wired `core/app` to open both
  Preferences and Effects (`command::EFFECTS` -> `Route::Effects`) inside the single `PREFERENCES_WINDOW`.

- 2026-12-10, shipped a cross-platform File Info Viewer & Editor across desktop (macOS, Windows,
  Linux) and mobile (Android, iOS) plus `alpaca-sources` v1.3 rich track detail/artwork/editing:
  extended `alpaca-sources` (`contract`, `wire`, `plugin`, `program`, and built-in Subsonic,
  Jellyfin, and Plex sources) with `track_detail`, multi-slot `artwork`, and `update_track`
  (tags, ratings, favorites, synced/plain lyrics, technical specs, ReplayGain); built a pluggable
  `TagRegistry` + `LoftyBackend` + `SymphoniaBackend` + sidecar `.lrc`/folder-art engine in
  `core/tags` covering 13+ audio formats (MP3, FLAC, MP4/M4A/ALAC/AAC, Ogg Vorbis/Opus/Speex,
  WAV, AIFF, WavPack, APE, Musepack, ADTS, Matroska/WebM) with WAV RIFF INFO + ID3v2 syncing and
  trailing-metadata fallback; built an adaptive compact desktop `InfoWindow` (`INFO_WINDOW`) in
  `core/ui` + `core/app` (Tags view/edit with `+ Add field` & Guess from Filename, multi-slot
  Artwork gallery with add/replace/retype/remove/export, synced/plain Lyrics viewer & editor,
  Technical specs/ReplayGain/tag formats/location/raw tags, source rating/favorite bar, Prev/Next
  navigation, Library row inspection, and live playlist refresh on save) visually checked across
  all tabs and sparse files via `--dump`; and wired the shared mobile `AlpacaFileInfoDialog` over
  `core/mobile` + `core/mobile-ffi` (UniFFI) into `mobile/shared-ui`, Android (`TrackInfoDialog`),
  and iOS (`AlpacaIosHost` / `IosCoreBridge`).

- 2026-12-10, unified `main` with `origin/main` (`#311`–`#368`), docked-cluster desktop parity
  (macOS/Windows/Linux), and the DSP migration from `core/dsp` to `rackkit` (with new
  `pitch_shifter.lua`, `tremolo.lua`, and `vinyl.lua` plug-ins, updated `karaoke.lua` and
  `reverb.lua`, logarithmic slider taper, and `test-release` test profile). Preserved the
  stereo-linked `-1 dBFS` output peak limiter, live peak telemetry, signal-chain reordering, and
  batch parameter updates over `rackkit` in `alpaca_player::rack` for both desktop and mobile.

- 2026-12-08, shipped desktop polish across macOS, Windows, and Linux: fixed multi-monitor DPI
  scale switching in `apps/desktop/src/shell.rs` and `core/app/src/panels.rs` (`sync_scale` on
  `ScaleFactorChanged` and cross-monitor `Moved` events, refreshing display bounds and redrawing
  open panels/dialogs at the new resolution); added real bold font lookup across macOS (`SF Pro` /
  `Arial Bold`), Windows (`Segoe UI Semibold`/`Bold`), and Linux (`Inter`/`Noto`/`Ubuntu`/
  `Cantarell`/`DejaVu`/`Liberation`), plus on-demand system CJK fallback fonts for `zh-CN` in
  `core/app/src/ui_fonts.rs` (zero memory impact on Latin locales); added Linux single-instance
  Unix socket file forwarding (`apps/desktop/src/present/other/ipc.rs`), expanded
  `apps/desktop/linux/alpaca.desktop` MIME types, and added per-user Linux `install.sh` /
  `uninstall.sh` XDG installer bundled by `tools/package.sh linux`; and added macOS Hardened
  Runtime entitlements (`apps/mac/Entitlements.plist`), Developer ID signing in
  `tools/bundle-mac.sh`, `.dmg` + optional notarization packaging in `tools/package.sh macos`, and
  `.m3u`/`.pls`/`.milk`/`.lua` + 5-locale declarations in `apps/mac/Info.plist`.

- 2026-12-07, shipped M6 unified localization across all 4 platforms (`en`, `de`, `fr`, `nl`,
  `zh-CN`): created `design/strings/{en,de,fr,nl,zh-CN}.json` (331 keys) as the single source of
  truth alongside `design/tokens.json`, added `tools/check-locales.py` (`--check` wired into
  `tools/gate.sh`, `--sync` generating `mobile/shared-ui/.../AlpacaStrings.kt`), and filled the 10
  missing built-in source translations in Android's `values-{de,fr,nl,zh-rCN}/strings_prefs.xml`;
  added zero-dependency `[portable]` `core/i18n` (`alpaca-i18n`) compiling static lookup tables at
  build time (`wasm32` + `android` verified); wired OS locale detection (`NSUserDefaults`
  `AppleLanguages` on macOS, `GetUserDefaultLocaleName` on Windows, `LC_ALL`/`LANG` on Linux, plus
  `--locale`) and a live **Look > Language** preference into `apps/desktop` and `core/app`
  (`menu.rs`, `prefs.rs`, `effects.rs`); persisted normalized `SettingsVm.locale` in `core/mobile`,
  provided `LocalAlpacaStrings` via `systemLocaleTag()` on Android (`CoreLibrary.kt`) and iOS
  (`AlpacaIosHost.kt`), localized `AlpacaContextMenu.kt`, `LibraryScreen.kt`,
  `AlpacaPreferencesScreen.kt` (with live Language selector), `SourceSettingsScreen.kt`, and
  `AlpacaAbout.kt`, and declared `knownRegions` / `CFBundleLocalizations` for all 5 languages in
  `apps/ios/project.yml`.

- 2026-12-07, shipped M5 CI parity, `--prod` build verification across all 4 platforms, real-device
  iOS benchmark tooling, and Windows ARM64 Milkdrop compatibility fallback: added `--prod`
  (`--no-default-features`) support to `tools/bundle-mac.sh` and `tools/package.sh` (Windows and
  Linux), wired `-Pprod=true` into `.github/workflows/android-apk.yml` and
  `apps/android/tools/release.py` so Android releases also exclude `alpaca-dev-synth`, and added
  `tools/verify-prod.sh` to verify all desktop and mobile crates build cleanly without `dev-music`
  and carry zero `alpaca_dev_synth` symbols; added `.github/workflows/ios-ci.yml`
  (`workflow_dispatch`, running Rust mobile core tests, `--prod` XCFramework build, and Simulator
  `xcodebuild`), updated `.github/workflows/desktop-ci.yml` to verify `--prod` builds on macOS,
  Windows, and Linux, expanded `tools/gate.sh` to run `actionlint` across every workflow file
  (`.github/workflows/*.yml`), and added `tools/bench-ios.sh` wrapping `xcrun xctrace record` for
  repeatable on-device Animation Hitches and Time Profiler traces; and hardened
  `apps/desktop/src/milkdrop/canvas.rs` with default OpenGL context fallback, `GL_VENDOR` /
  `GL_RENDERER` diagnostics, and actionable Windows ARM64 OpenGL compatibility guidance, verified
  by cross-compiling `vis/lib/windows-arm64/{libprojectM-4.dll,glew32.dll}` and installing and
  running the `--prod` Windows ARM64 package on the Windows 11 ARM VM.

- 2026-12-07, shipped M4 mobile shelves & shared-UI convergence: wired `alpaca-shelves` into
  `core/mobile` (`tools/layers.txt`, `core/mobile/Cargo.toml`, `core/mobile/src/library.rs`,
  `lib.rs`, `vm.rs`, `sources.rs`) so iOS and Android share Desktop's smart shelves (`Most Played`
  and `History` scoped to `Scope::Played`, `Unplayed` to `Scope::Unplayed`, `Recent` to
  `Sort::Added`) with automatic play-count recording on track playback (`set_playing` ->
  `Index::played`), `FILES` local-device source switching, remote source **Playlists** (`Playlists`
  chip + `Drill::Playlist`), and live remote source search (`Question::Search` merging remote
  artists, albums, and tracks with `OpenRemoteArtist` / `OpenRemoteAlbum` drill-in); updated
  `mobile/shared-ui` (`Models.kt`, `LibraryScreen.kt`) to render playlists, remote drill-in, and
  demand-driven `PollShelves` polling; and converged Android's `CoreLibrary.kt`,
  `CoreLibraryPlay.kt`, and `AndroidMobileBridge.kt` onto shared source-data storage, `source:`
  URI normalization, and `MobileCoreBridge` sign-in flow methods.

- 2026-12-07, shipped M3 desktop parity (macOS & Windows effects peak limiter & chain reordering,
  online Winamp Skin Museum browser, and Milkdrop starter packs & preset manager): added a
  lock-free stereo-linked `-1 dBFS` output peak limiter with live gain-reduction and clip telemetry
  to `alpaca-dsp` (`Rack`/`RackVoice`), preserving both effect order and limiter state across
  `Rack::state`/`Rack::restore`; added an Output peak-limiter page and Move Up / Move Down
  reordering controls to the desktop Effects window and Preferences (`core/app/src/effects.rs`,
  `prefs.rs`); added an off-main-thread Winamp Skin Museum browser (`core/app/src/skin_museum.rs`,
  `dialogs.rs`, Skins menu, Preferences > Look) supporting live search, golden-ratio catalog
  shuffle, pagination, and one-click `.wsz` download + immediate skin wear into `Skins/`; and
  added managed Milkdrop preset packs (`core/app/src/milkdrop_packs.rs`, `visualizer.rs`,
  `dialogs.rs`) that auto-seed the 6 built-in Alpaca Starter presets out-of-the-box, import `.zip`
  preset packs (with zip-slip protection) and standalone `.milk` files, star favorites (`f` /
  `Ctrl+F`), and browse presets in a searchable dialog.

- 2026-12-07, shipped M2 Windows parity (single-instance file forwarding, installer, and file
  associations): added per-user local named-pipe IPC (`apps/desktop/src/present/windows_ipc.rs`)
  so double-clicking associated audio, playlist, skin, Milkdrop, or Lua plugin files forwards paths
  to the running `alpaca.exe` instance and focuses its window (while bypassing `--dump`/`--bench`
  CLI runs); added Inno Setup installer (`apps/desktop/windows/alpaca.iss`) and zero-dependency
  PowerShell installer/uninstaller (`apps/desktop/windows/install.ps1`, `uninstall.ps1`) bundled by
  `tools/package.sh windows`, registering Start Menu shortcuts, App Paths, Default Apps capabilities,
  and `.mp3`/`.flac`/`.ogg`/`.wav`/`.m4a`/`.aac`/`.opus`/`.m3u`/`.m3u8`/`.pls`/`.wsz`/`.wal`/`.milk`/`.lua`
  file associations; and added `PROD=1` (`--no-default-features`) support to `tools/build-windows.sh`.

- 2026-12-07, shipped M1 iOS daily-driver parity: enabled portrait/landscape/iPad orientations in
  `apps/ios/project.yml`, 2-column landscape phone layout & iPad free-windows presentation in
  `core/mobile/src/skin_host.rs` and `AlpacaSkinPlayerScreen.kt` (with horizontal safe-area insets);
  added persistent security-scoped music folder bookmarks in `IosCoreBridge.swift` so picked folders
  are restored and scanned across restarts without copying files; wired asynchronous browser/PIN
  OAuth sign-in (`start_source_sign_in`, `poll_source_sign_in`, `cancel_source_sign_in`) across
  `core/mobile`, `core/mobile-ffi`, `IosCoreBridge.swift`, and `AlpacaPreferencesScreen.kt`; added
  M3U/M3U8/PLS playlist import & export (`load_playlist_file`, `save_playlist_file`, plus Open-In
  handling), Winamp `Jump to File…` and `Jump to Time…` dialogs (`AlpacaJumpToFileDialog`,
  `AlpacaJumpToTimeDialog`), and automatic per-track EQ auto-load (`maybe_apply_auto_eq`) on track
  change.

- 2026-12-07, profiled fast scrolling on Preferences on physical iPhone SE (3rd gen) via `xctrace`
  Animation Hitches & Time Profiler and cut Main Thread CPU load by 57.4% (793 -> 338 samples
  over a 4.5 s fast-scroll sweep at locked 60 FPS with 0 hitches): enabled `parallelRendering = true`
  and `opaque = true` on `ComposeUIViewController` in `AlpacaIosHost.kt` to move Skia Metal command
  encoding off the Main Thread; added `SkinHost::poll_now_playing` / `AlpacaSkinSession::poll_now_playing`
  so paused overlay polling skips `walkit` stepping and eliminates 48 ms of redundant 400 KB BGRA
  UniFFI buffer copies during scrolling; hid the background skin `Canvas` (`hidden = skinCovered`)
  once full-screen Library/Preferences settle to remove full-screen texture overdraw; moved
  `milkdropBridge.state()` in `AlpacaPreferencesScreen.kt` and `rackEffects`/`peakReading` polling
  in `AlpacaRackScreen.kt` onto `Dispatchers.Default`; replaced per-frame analytic `.shadow()` on
  `AlpacaSwitch` with a crisp hairline border; and replaced shared `mutableStateMapOf` thumbnails in
  `AlpacaOnlineSkinsScreen.kt` with a non-snapshot LRU cache so each thumbnail decode only recomposes
  its own card.

- 2026-12-07, enabled live Playlist & Milkdrop window resizing and eliminated iOS animation
  hitches: set `presentation.stretch_last = false` and enlarged grip touch slop in
  `core/mobile/src/skin_host.rs` so `walkit` keeps both classic Playlist (`pledit`) and Milkdrop
  (`avs` / `gen.bmp`) resize grips live; added a 24 pt bottom-right corner pass-through notch
  (`EmbeddedMilkdropHitShape`) on the embedded Milkdrop SwiftUI overlay so corner drags reach
  `walkit` cleanly; latched drag transform (`dragScale`/`dragOriginX`/`dragOriginY`) across
  `pointerInput` in `AlpacaSkinPlayerScreen.kt` so resize gestures are never canceled mid-drag;
  replaced the byte-by-byte `toKotlinByteArray` loop in `IosCoreBridge.swift` with zero-loop
  `NSData` + `platform.posix.memcpy` in `AlpacaIosHost.kt`; throttled `MPNowPlayingInfoCenter`
  and `IosPlaybackController` updates to state/metadata changes; synchronized skin polling with
  display VSync (`withFrameMillis`) and paused BGRA decoding during full-screen Library /
  Preferences transitions; moved initial Library and Preferences FFI reads off Frame 1 onto
  `Dispatchers.Default`; and upgraded `MTKView.preferredFramesPerSecond` to follow the display's
  maximum refresh rate (up to 120 Hz ProMotion).

- 2026-12-07, added double-tap detection (`450 ms`, `12` layout-px slop, monotonic touch ID) in
  `core/mobile/src/skin_host.rs` forwarding `s.runtime.double_tap(x, y, touch)` to `walkit` so
  double-tapping a Playlist Editor row starts playing that track (and double-tapping a title bar
  shades/unshades the window), verified live on the iOS Simulator.

- 2026-12-07, fixed mobile visualizer volume independence, About screen transitions, EQ Presets
  Android parity, and `SettingValueVm` JSON decoding: upgraded `alpaca-player`'s lock-free
  pre-volume `Tap` to stereo (`since_stereo`) and switched `core/mobile/src/audio_out.rs` to
  drain Milkdrop PCM directly from pre-volume track output instead of post-volume audio; added
  `@JsonClassDiscriminator("kind")` on `SettingValueVm` in `Models.kt` to fix the crash when
  opening Preferences / Milkdrop Presets with sources that expose settings; added smooth scrim
  fade + spring scale enter/exit transitions to `AlpacaAboutOverlay`; and added full Winamp 2.x
  `Load` / `Save` / `Delete` EQ preset parity (`core/mobile/src/eq_presets.rs`, `AlpacaPresetPickerDialog`,
  `AlpacaNamePromptDialog`, and `buildEqPresetsMenu`), verified live on the iOS Simulator.

- 2026-12-07, added `core/dev-synth` (`alpaca-dev-synth`), a zero-asset pure-Rust procedural
  synthesizer music source gated behind the `dev-music` Cargo feature (omitted from production
  builds via `--no-default-features`, `./tools/build-ios.sh --prod`, or Gradle `-Pprod=true`):
  14 multi-section stereo tracks across 5 albums/genres (Synthwave, Lo-Fi, Chiptune, Electronic,
  Ambient) rendered live at 44.1 kHz with analog pads, FM electric piano, plucks, resonant bass,
  8-bit PWM/triangle, drum machine, tempo-synced stereo ping-pong delay, and procedural 128×128
  PNG covers; auto-seeded once on first mobile dev launch (`AlpacaMobile::open`) and removable/
  re-addable in Preferences; fixed `SkinHost::make_entry` to normalize `<scheme>:<id>` library
  tracks for `alpaca-player` and fixed `IosAudioPlayer` to connect `AVAudioSourceNode` with
  non-interleaved float32 stereo (`interleaved: false`), verified live on the iOS Simulator.

- 2026-12-07, added directional forward/backward slide + fade transitions and smooth spring
  size-morphing (`AnimatedContent` + `SizeTransform`) to shared `AlpacaContextMenuPopup` in
  `mobile/shared-ui` so cascading context submenus animate cleanly on both iOS and Android.

- 2026-12-07, switched macOS desktop Milkdrop onto our shared Apple Metal backend (Milestone 3),
  dropping deprecated macOS OpenGL (`glutin`, `glutin-winit`, `NSOpenGL`, `OpenGL.framework`)
  completely from both `alpaca-desktop` and `vis/lib/libprojectM-4.dylib`: added
  `vis/metal/macos_canvas.mm` (`CAMetalLayer` host + `--dump` blit readback), registered
  `alpaca-milkdrop-shader` dynamically via `alpaca_metal_set_glsl_compiler`, updated
  `vis/build-projectm.sh` to build shared `libprojectM-4.dylib` linked against `Metal.framework`,
  added `apps/desktop/src/milkdrop/metal.rs`, and verified live HLSL + idle preset rendering and
  `--bench 5 --show-vis` (5.5% CPU, 1.10 ms/frame at 30 fps, 54 MB — down from 12.8% CPU,
  3.5 ms/frame, 68 MB on deprecated OpenGL).

- 2026-12-07, shipped Milkdrop preset management, shared preset/settings UI, and the embedded
  skin visualizer window (Milestone 2): added `core/mobile/src/milkdrop.rs` (`MilkdropStore`)
  with a bundled 6-preset `Alpaca Starter` pack, `.zip`/`.milk` import with texture directory
  discovery, favorites, shuffle, lock, and auto-cycle persistence; exposed `vis_area` / `vis_open`
  from `core/mobile/src/skin_host.rs` and `core/mobile-ffi`; built shared `AlpacaMilkdropScreen.kt`
  (live preview, Now Showing transport bar, search, source chips, favorites, pack import/settings);
  wired the single Metal `MTKView` seamlessly across the Winamp `gen.bmp` Milkdrop window, the
  preset picker preview, and the fullscreen HUD in `apps/ios`; and visually verified all three
  modes on iOS Simulator.

- 2026-12-06, built native Apple Metal Milkdrop rendering (Milestone 1) on top of unmodified
  `third_party/projectm` 4.1.8: added leaf crate `core/milkdrop-shader` (`naga 29`) compiling
  GLSL 330/ES 3.00 shaders (including HLSL-transpiled warp/comp shaders, blur passes, motion
  vectors, and transition shaders) to MSL 2.4 with std140 uniform reflection; implemented a
  67-function OpenGL-to-Metal shim (`vis/metal/gl_metal.mm`, `vis/metal/alpaca_milkdrop_bridge.mm`,
  `vis/metal/include/OpenGL/gl3.h`) and iOS XCFramework build (`vis/build-projectm-ios.sh`);
  added live stereo PCM tapping in `core/mobile/src/audio_out.rs`; wired **Visualization ->
  Milkdrop** in `mobile/shared-ui` and `apps/ios/AlpacaApp/AlpacaMilkdropView.swift` (`MTKView`);
  and visually verified live animated Milkdrop rendering across HLSL warp+comp, classic spiral
  wave + motion vectors, smooth transitions, and projectM's built-in idle preset on iOS Simulator.

- 2026-12-06, consolidated Android's `AboutDialog`, `AboutAnimation`, `TrackInfoDialog`,
  `LimiterCard`, and `RackSection` node badges onto shared `mobile/shared-ui` components
  (`AlpacaAbout.kt`, `AlpacaAboutAnimation.kt`, `AlpacaTrackInfoBody`, `AlpacaPeakLimiterCard`,
  `AlpacaRackNodeBadge`) so iOS gets the exact Winamp-warped Alpaca ↔ mattix.nl About dialog
  and identical Track Info table; added Plug-ins manager (`user_plugins`, `remove_user_plugin`)
  and live Player display preferences (`skin_list_font`, `row_height`, `tap_assist`) in
  `core/mobile`, `core/mobile-ffi`, and `AlpacaPreferencesScreen.kt`; and added iOS Lock Screen
  artwork (`MPMediaItemArtwork`), scrubbing (`changePlaybackPositionCommand` -> `seek_to_ms`),
  audio interruption / headphone-unplug handling, and Open-In file associations (`.wsz`, `.wal`,
  `.lua`, audio) in `apps/ios`.

- 2026-12-06, brought the shared Effects Rack (`AlpacaRackScreen.kt` + `AlpacaRackDrag.kt`)
  to full visual and functional parity with Android's `EffectsPage` / `RackSection` /
  `RackLayout` / `RackControls` / `LimiterCard`: added `Rack::move_effect` and
  `Rack::set_values` in `core/dsp`, a realtime `-1 dBFS` output peak limiter with live
  gain-reduction and clip telemetry in `core/mobile/src/audio_out.rs`, full Lua `ui` tree /
  per-effect presets / remembered snapshots / pinned Input stage in `core/mobile` and
  `core/mobile-ffi`, consolidated Android's `RackDrag.kt` onto shared `AlpacaRackDrag`, and
  visually verified the new expandable signal-chain cards, presets, nested groups, and Peak
  limiter card on iOS Simulator.

- 2026-12-06, brought Online Skins Museum polish (`Museum` / `Shuffled` golden-ratio coprime
  stepping / `Installed` filter chips, Uninstall action, and monospaced `readme_text` card)
  into `core/mobile/src/skin_museum.rs`, `core/mobile-ffi`, and shared
  `AlpacaOnlineSkinsScreen.kt`, and consolidated Android's `AmpContextMenu` in
  `apps/android/app/src/main/java/nl/mattix/alpaca/ui/menu/AmpModals.kt` onto the shared
  `AlpacaContextMenuPopup` in `mobile/shared-ui/src/commonMain/`.

- 2026-12-06, brought iOS full-screen Winamp player layout and hierarchical menus to visual
  and behavioral parity with Android: enabled `walkit`'s `stretch_last`, `view_size`, `touch`,
  and `list_row_extra` presentation in `core/mobile/src/skin_host.rs` so Main + EQ + Playlist
  fill the iPhone screen cleanly over a pure black safe-area canvas, lifted Android's
  hierarchical `AlpacaContextMenu` (`Play`, `View file info`, `Bookmarks`, `Playlist Editor`,
  `Equalizer`, `Media Library`, `Options`, `Playback`, `Visualization`, `Skins`, `About`)
  plus `EQ_PRESETS` and `PLAYLIST` button menus into `mobile/shared-ui/src/commonMain/`,
  and aligned `AlpacaPreferencesScreen.kt` to Android's section order.

- 2026-12-06, added cross-platform Internet Radio / Open URL playback, Bookmarks, Track
  Info, Playlist Tools (Sort/Randomize/Reverse/Deduplicate/Stop After Current/Clear),
  Crossfade, custom `.wsz`/`.wal` skin & `.lua` DSP plugin file imports, and About Alpaca
  in `core/mobile`, `core/mobile-ffi`, `mobile/shared-ui` (`AlpacaModals.kt`), and `apps/ios`.

- 2026-12-06, replaced the temporary iOS `AVPlayer` wrapper with desktop's full Rust
  `alpaca-player` + `alpaca-dsp` engine inside `core/mobile` (`audio_out.rs`, `skin_host.rs`)
  and `core/mobile-ffi` (`alpaca_mobile_audio_fill`), bringing live 75-band FFT spectrum,
  waveform, VU meters, 10-band Winamp EQ + 18 EQ presets, and all 11 bundled Lua DSP effects
  to iOS via a thin `AVAudioEngine`/`AVAudioSourceNode` output host, plus shared
  `AlpacaRackScreen.kt` in `mobile/shared-ui` (`commonMain`).

- 2026-12-06, reused desktop's `alpaca-tags` and `alpaca-library` scanner in `core/mobile`
  (`sync_library` + embedded/folder `cover_bytes`) and `core/mobile-ffi` so local audio
  files and signed-in music sources index together with zero duplicated tag parsing, enabled
  iOS Files app sharing (`UIFileSharingEnabled` / `LSSupportsOpeningDocumentsInPlace`), and
  added a "Local Music" Files importer to `AlpacaPreferencesScreen.kt` and `apps/ios`.

- 2026-12-06, added the cross-platform Winamp Skin Museum client, screenshot disk cache,
  installed `.wsz`/`.wal` skin loader, and persisted active skin selection to `core/mobile`
  (`skin_museum.rs`, `skin_host.rs`) and `core/mobile-ffi`, built shared
  `AlpacaOnlineSkinsScreen.kt` in `mobile/shared-ui` (`commonMain`), and wired it into
  `AlpacaPreferencesScreen.kt` and `apps/ios`.

- 2026-12-06, added live playlist queue syncing (`sync_playlist` in `core/mobile/src/skin_host.rs`
  and `core/mobile-ffi`), immediate slider drag redraws on `PointerMove`, and full Winamp skin
  transport/volume/seek/shuffle/repeat/playlist-track wiring in `AlpacaIosHost.kt`,
  `IosAudioPlayer.swift`, `IosCoreBridge.swift`, and `AlpacaApp.swift`.

- 2026-12-06, wired authenticated stream resolution (`AVURLAssetHTTPHeaderFieldsKey`),
  background music-source catalog syncing on launch and after sign-in, and 250 ms live
  playback clock/title synchronization into the Winamp skin host in `apps/ios`
  (`IosCoreBridge.swift`, `IosAudioPlayer.swift`, `AlpacaApp.swift`).

- 2026-12-06, added the cross-platform `walkit` Winamp skin host to `core/mobile`
  (`skin_host.rs`) and `core/mobile-ffi` (`AlpacaSkinSession` via UniFFI) with docked
  mobile stack mode (`free_windows = false`, `doublesize = true`, `touch_slop = 6`),
  built shared `AlpacaSkinPlayerScreen.kt` and `AlpacaPreferencesScreen.kt` in
  `mobile/shared-ui` (`commonMain`), wired both into `apps/ios`, and upgraded
  `tools/ios-sim-remote.py` to 30 FPS raw BGRA→`ffmpeg` over WebSocket.

- 2026-12-06, scaffolded the thin iOS shell (`apps/ios`, `tools/build-ios.sh`,
  `mobile/shared-ui/src/iosMain/kotlin/nl/mattix/alpaca/mobile/AlpacaIosHost.kt`) linking
  `AlpacaMobileFFI.xcframework` (Rust UniFFI) and `AlpacaSharedUI.xcframework` (Compose
  Multiplatform 120 Hz Metal UI) into `Alpaca.app` with `CADisableMinimumFrameDurationOnPhone`,
  added `tools/ios-sim-remote.py` for low-latency remote iOS Simulator control, and fixed
  `SkinViewer.kt` upright scrolling and status/navigation bar insets.

- 2026-12-06, prevented the skin stack from refitting or shifting the Main Window when the
  soft keyboard opens inside a modal dialog, clamped connected docked skin window groups
  rigidly inside the viewport (`SurfaceScreen.kt`, `FloatingWindow.kt`, `WalLayer.kt`,
  `WalEngine.kt`), and unified all remaining cross-platform dialogs, context menus,
  Welcome, Milkdrop preset manager, Online Skins Museum, Plugins, Effects Rack, and
  Preferences sub-pages onto `AlpacaTokens` (`AlpacaControls.kt`, `AlpacaDialogs.kt`,
  `PrefsChrome.kt`, `AmpModals.kt`, `PresetPickerDialog.kt`, `ChoiceSheetDialog.kt`,
  `TrackInfoDialog.kt`, `BookmarkSheetDialog.kt`, `SkinSettingsDialog.kt`, `AboutDialog.kt`,
  `WelcomeScreen.kt`, `MilkdropScreen.kt`, `OnlineSkinsScreen.kt`, `PluginsSection.kt`,
  `RowFormatPage.kt`, `ListPrefs.kt`, `RackSection.kt`, `RackLayout.kt`, `LimiterCard.kt`).

- 2026-12-06, unified Preferences, Effects, Dialogs, and Online Skins onto custom
  `AlpacaTokens` Compose Multiplatform UI in `mobile/shared-ui` (`PrefsChrome.kt`,
  `AlpacaControls.kt`, `AlpacaDialogs.kt`, `SourceSettingsScreen.kt`, `LibraryScreen.kt`,
  `PreferencesScreen.kt`, `PrefsTopBar.kt`, `PrefsRows.kt`, `RackSection.kt`, `RackControls.kt`,
  `RackLayout.kt`, `LimiterCard.kt`, `EffectsPage.kt`, `PluginsSection.kt`, `SourcesPrefs.kt`,
  `AmpDialog.kt`, `OnlineSkinsScreen.kt`). Replaced stock Material3 switches, sliders,
  segmented pickers, popup menus, snackbars, buttons, text fields, and dialogs with custom
  120 Hz spring-animated components shared between Android and iOS.

- 2026-12-05, moved built-in music source settings UI into `mobile/shared-ui`
  (`SourceSettingsScreen.kt`, `Models.kt`, `MobileCoreBridge.kt`, `AndroidMobileBridge.kt`,
  `BuiltinSourcePage.kt`) and removed the superseded CPU-drawn `CoreLibraryView.kt` and
  `PhoneCovers.kt`. Built-in source account status, form/browser sign-in, source settings
  toggles/choices, and source removal now render from shared Compose Multiplatform
  `commonMain` code for both Android and iOS.

- 2026-12-05, built the shared 120 Hz Compose Multiplatform mobile UI (`mobile/shared-ui`,
  `apps/android/core/shared/build.gradle.kts`, `AndroidMobileBridge.kt`, `CoreLibrary.kt`,
  `WinampScreen.kt`). `mobile/shared-ui` compiles for `android`, `iosArm64`, and
  `iosSimulatorArm64` (`AlpacaSharedUI.framework`) from `commonMain`, rendering the Direction B
  Media Library (filter chips, source switcher, 2-column album grid, editorial split album
  header, 60dp track rows with 120 Hz equalizer bars, bounded LRU GPU cover cache, and
  zero-flicker preloaded page snapshots) backed by `core/mobile-ffi` (`UniFFI` 0.28).

- 2026-12-05, added the shared cross-platform mobile core, `UniFFI` bindings, and design
  tokens (`design/tokens.json`, `core/mobile`, `core/mobile-ffi`, `tools/uniffi-bindgen`,
  `Cargo.toml`). `core/mobile` (`alpaca-mobile`) implements a pure unidirectional
  `Action -> (ViewModel, Vec<Effect>)` state machine owning Media Library navigation, filter
  chips, search, virtualized SQLite paging, party-agnostic built-in music source lifecycle,
  and persisted app settings; `core/mobile-ffi` (`alpaca-mobile-ffi`) exposes
  `AlpacaMobileSession` via `UniFFI` 0.28 for Kotlin (Android) and Swift (iOS) shells; and
  `design/tokens.json` defines the shared dark/light palette, spacing, radii, typography, and
  120 Hz spring motion tokens.

- 2026-12-05, wired built-in music sources into Android's core-drawn Media Library, made it
  the default, and fixed dynamic source navigation in Preferences (`core/android/src/screen.rs`,
  `core/android/src/sources.rs`, `core/android/src/covers.rs`, `ScreenNative.kt`,
  `LibraryScreen.kt`, `BuiltinSources.kt`, `BuiltinExtraSource.kt`, `IndexedPhoneLibrary.kt`,
  `Libraries.kt`, `PhoneCovers.kt`, `CoreLibrary.kt`, `CoreLibraryPlay.kt`,
  `ListStyleStore.kt`, `PreferencesScreen.kt`). `Screen` now receives live built-in source
  handles and signed-out state, `IndexedPhoneLibrary` scans signed-in built-in source catalogs
  into `music-index.db` alongside local music, `PhoneCovers` decodes remote source covers,
  `CoreLibraryPlay` routes remote `<scheme>:` tracks to Media3, `coreLibrary` defaults to
  `true`, and `PreferencesScreen` uses a parameterized `source/{id}` route so adding a source
  never crashes navigation.

- 2026-12-05, polished the mobile Media Library (`core/browse/src/laid.rs`,
  `core/browse/src/art.rs`, `core/ui/src/paint.rs`, `core/ui/src/list.rs`,
  `core/ui/src/browser.rs`, `core/ui/src/browser/draw.rs`, `core/ui/src/browser/finger.rs`,
  `core/android/src/screen.rs`, `WinampScreen.kt`, `CoreLibrary.kt`, `CoreLibraryView.kt`,
  `LibraryScreen.kt`, `ScreenNative.kt`). Deduplicated the source switcher (plain `Library`
  title for a single local source; `All Sources`, `This Phone`, and external sources when
  multiple sources exist); removed the compact bottom status bar so lists scroll edge-to-edge
  behind the gesture pill with bottom scroll padding; added interior scanline fast paths to
  `gradient()` and `image()` for smooth 2-column album grid scrolling; kept a consistent cover
  cache size in compact mode so switching between Albums and Tracks reuses cached covers
  without reloading; added horizontal fling inertia to the filter chip strip; and added smooth
  transitions for screen enter/exit, gliding active chip pill, directional tab slides,
  crossfading search bar, and popover dropdown menus.

- 2026-12-05, redesigned mobile Media Library navigation with filter chips, source switcher,
  collapsible search, full-bleed lists, bold 2-column album art grid, and editorial split
  album header (`core/ui/src/browser.rs`, `core/ui/src/browser/draw.rs`,
  `core/ui/src/browser/finger.rs`, `core/ui/src/list.rs`, `core/ui/src/list/draw.rs`,
  `core/browse/src/laid.rs`, `core/ui/tests/browser.rs`, `core/ui/tests/golden.rs`,
  `core/android/src/screen.rs`). Compact mode now opens directly on Albums (2-column cover
  art grid with 12dp rounded corners) with a horizontally scrollable filter chip strip
  (`Albums`, `Music`, `Folders`, `Genres`, `Playlists`, `Recent`, `Most Played`, `History`,
  `Unplayed`), a top-left source switcher pill (`This Phone ▾` + external sources), a
  top-right `⌕` toggle for the inline search bar, edge-to-edge full-bleed lists without outer
  card boxes, and an editorial split album header (`84dp` art + title/subtitle + `▶ Play`
  and `+ Queue` pills over a hairline divider).

- 2026-12-04, added animated 3-bar playing equalizer indicator, richer 46dp cover / 60dp
  mobile track row layout, and long-press Back to root (`core/ui/src/list.rs`,
  `core/ui/src/list/draw.rs`, `core/ui/src/browser.rs`, `core/ui/src/browser/finger.rs`,
  `core/browse/src/art.rs`, `core/android/src/screen.rs`, `ScreenNative.kt`,
  `LibraryScreen.kt`, `CoreLibrary.kt`, `CoreLibraryView.kt`). Mobile track rows now draw
  an animated 3-bar equalizer (`┃┃┃`) in accent color before the playing track's title
  (dancing while `Transport.Playing`, resting calmly when paused), request sharp 46dp
  thumbnails in 60dp rows with 15.5px/13px typography, and jump straight to the root Places
  list when Back (`←`) is held for 450 ms.

- 2026-12-04, added fallback symbol fonts, `.notdef` tofu suppression, and top/bottom touch
  list padding (`core/ui/src/text.rs`, `core/ui/src/list.rs`, `core/android/src/screen.rs`).
  `UiFonts::with_fallbacks` now falls back to Android's `NotoSansSymbols` fonts for missing
  glyphs and cleanly skips unrenderable characters (e.g. color emojis) instead of drawing
  `.notdef` tofu boxes. Added `TOUCH_PAD = 6` top/bottom internal padding inside touch list
  cards so the first and last rows have clean breathing room from the rounded card edge.

- 2026-12-04, vertically centered track duration in mobile stacked rows
  (`core/ui/src/list/draw.rs`) so it aligns with the per-track `⋮` overflow button, and
  clipped the subtitle line to the same width so long subtitles never collide with the
  duration. Regenerated and visually verified `browser-compact-tracks-dark-1x.png`.

- 2026-12-04, added per-track overflow (`⋮`) menus to the mobile Media Library
  (`core/ui/src/list.rs`, `core/ui/src/list/draw.rs`, `core/ui/src/browser.rs`,
  `core/ui/src/browser/draw.rs`, `core/browse/src/screen.rs`). Each compact track row now
  shows a right-edge `⋮` button (`Hit::More(row)`) that opens an anchored dropdown menu
  with **Play** and **Enqueue** for that single track (clearing selection immediately after).
  Verified with `alpaca-ui` and `alpaca-android` tests, visually inspected the updated
  compact tracks golden picture, and passed `tools/gate.sh`.

- 2026-12-04, highlighted the currently playing track and streamlined the mobile Media
  Library (`core/android/src/screen.rs`, `LibraryScreen.kt`, `ScreenNative.kt`,
  `CoreLibrary.kt`, `CoreLibraryView.kt`, `core/browse/src/laid.rs`,
  `core/browse/src/screen.rs`, `core/ui/src/browser.rs`, `core/ui/src/browser/draw.rs`,
  `core/ui/src/list/draw.rs`). Wired `vm.state.currentTrack?.uri` through
  `LibraryScreen.playing(location)` into `Window::shows`, adding a subtle accent tint behind
  the playing track row on touch lists. Replaced the bottom Play/Enqueue bar with a top-bar
  overflow (`⋮`) menu (`Play All`, `Enqueue All`, optional `Refresh`) to give lists full
  vertical room, restored single-tap track playback without lingering selection, removed
  track numbers from mobile track rows, kept the album info card visible on mobile when
  opening an album from the tile grid, and updated the local search placeholder to
  `Search library`. Verified with `alpaca-ui` and `alpaca-android` tests, visually inspected
  compact golden pictures, `tools/gate.sh`, and `./gradlew gate`.

- 2026-12-04, wired compact search caret visibility and blinking to keyboard state
  (`core/ui/src/browser.rs`, `core/ui/src/browser/draw.rs`, `core/ui/src/browser/finger.rs`,
  `core/android/src/screen.rs`, `LibraryScreen.kt`, `CoreLibrary.kt`, `CoreLibraryView.kt`).
  The search caret and focus ring now hide whenever the soft keyboard is dismissed
  (`WindowInsets.ime` / `Typing.done()` / window focus loss), and blink at a 530 ms cadence
  driven by `LibraryScreen.BLINKING` while the keyboard is accepting input.

- 2026-12-04, polished mobile Media Library proportions, spacing, and visual balance
  (`core/ui/src/browser.rs`, `core/ui/src/browser/draw.rs`, `core/ui/src/list.rs`,
  `core/ui/src/list/draw.rs`). Standardized on a 16dp outer horizontal grid, 12dp corner
  radii, generous breathing room around the list card and bottom action bar (16dp bottom
  margin, solid play triangle), a calm mobile search bar with a magnifying-glass icon that
  only shows its focus ring and caret while actively searching, symmetric touch row pills
  with a sleek 3px scroll indicator, and proper initial Places focus highlight. Verified
  with updated browser/Android tests, visually inspected golden pictures, and `tools/gate.sh`.

- 2026-12-04, redesigned the compact/mobile Media Library UX (`core/ui/src/browser.rs`,
  `core/ui/src/browser/draw.rs`, `core/ui/src/browser/finger.rs`, `core/browse/src/screen.rs`).
  Added a two-row mobile header with a navigation bar (Back arrow, screen title, always-visible
  Close button) above a full-width search bar with a one-tap clear button, smooth 180 ms
  ease-out horizontal slide transitions when moving forward or back between lists, and
  tap-to-select/deselect on track rows instead of single-tap auto-play (with a clear `▶ Play`
  button and hairline-separated bottom action bar). Updated compact browser/Android tests and
  visually verified all three regenerated compact golden pictures.

- 2026-12-04, wired `walkit`'s change-only window draws and playlist version caching into
  Alpaca (`core/player`, `core/app/src/skin_player.rs`, `core/skin/src/lib.rs`).
  `Player::playlist_version` now bumps on every playlist or entry title/length mutation and
  is exposed through `SkinPlayer::playlist_version`, so `walkit` reads the playlist once per
  change instead of cloning it every tick and row. `Skin::step` now queries
  `SkinRuntime::changed_windows()` (`Nothing` / `Placed` / `Windows` / `All`) and calls
  `draw_changed_windows()` so unchanged windows keep their pixels without diffing. Verified
  with `alpaca-player`, `alpaca-skin`, `alpaca-app` tests, and full `tools/gate.sh`.

- 2026-12-04, catalog folders in `alpaca-library` and the core-drawn Media Library on
  Android (`core/library`, `core/android`, `:core:shared`, `apps/android/app`). Added
  `Read::folder` so catalog tracks (such as Android's MediaStore tracks) file their folder
  row (`root = -1`, pruned when emptied, no SQLite schema bump) while keeping `place + name`
  locations for playback, `Index::at`, `Index::played`, and cover loading. Passed
  `PhoneFile.folder` through `ListedTrack` / `PhoneListing` and bumped
  `IndexedPhoneLibrary.SHELF_VERSION` to 3 so existing phones populate Folders on next open.
  Verified with `alpaca-library` and `alpaca-android` Rust tests, `:core:shared` JVM tests
  against the rebuilt native library, `tools/gate.sh`, and `./gradlew gate`.

- 2026-12-04, built-in Rust music sources wired into the Android app (`apps/android/app`,
  `:backend:media3`). Added `ResolvedStream` + `streamMedia3Backend` in `:backend:media3`
  (resolving `<source>:<track>` URIs to HTTP stream URLs and auth headers on Media3's
  loading thread through `ResolvingDataSource`, keeping EQ/balance/DSP/visualizer tap),
  `BuiltinBrowseSource`, `BuiltinExtraSource`, `BuiltinSourceRegistry` (hidden until added
  in Preferences > Music sources, persisted privately), and `BuiltinSourcePage` (form and
  browser/code sign-in, settings, remove). Verified with `:backend:media3` unit tests,
  `BuiltinSourceRegistryTest`, `NamesNoServiceTest`, `SourcesPrefsTest`, and full
  `./gradlew gate` (not yet run live on a phone against a server).

- 2026-12-04, built-in Rust music sources bridged to Android (`core/android/src/sources.rs`,
  `apps/android/core/shared`). Added packed-buffer JNI bindings (`SourcesNative` and
  `SourceAuthNative`, plus ProGuard keep rules for `SignInSteps`) exposing
  `alpaca-sources-builtin` (discovery, opening, account state, form/OAuth sign-in with
  cancellation, sign-out, settings, queries, stream URLs/headers, and cover art) with zero
  service names in `.rs` or `.kt` files. Wrapped in Kotlin (`BuiltinSources`,
  `BuiltinSource`, `SignInCancellation`) and verified with `cargo ndk` (`arm64-v8a`,
  `x86_64`), `:core:shared:testDebugUnitTest` against the compiled native library,
  `detekt`, and `tools/gate.sh`.

- 2026-12-04, desktop app version check (`core/app/src/update.rs`). Preferences > About
  adds **Check for Updates**, fetching `https://alpaca.fm/update.json` off the main
  thread (matching Android's `SourceUpdates` two-field schema), comparing numeric version
  parts, and offering **Download Update…** to open the release page in the browser when a
  newer version is published. Verified with unit tests, `--dump` on the Mac, and
  `tools/gate.sh`.

- 2026-12-04, installing desktop music source plugins from GitHub or a local `.zip`
  archive (`core/app/src/install.rs`). Preferences > Sources adds **Install from
  GitHub…** (resolves the latest release asset for the current OS/arch, verifies its
  published SHA-256 digest via GitHub's asset `digest` or checksum file, unpacks safely
  into `Sources/<id>/`, records `origin.txt` for **Check for Update**), **Install from
  File…** (opens a confirmation dialog warning that a plugin runs as a program on this
  computer, unpacks fresh files without carrying quarantine flags), and **Remove** for
  installed plugins. Verified with unit tests (NIST SHA-256 vectors, zip-slip and bad
  API rejection, GitHub asset selection, SHA-256 mismatch, update checks), app
  integration tests, `--dump` on the Mac, and `tools/gate.sh`.

- 2026-12-03, Rust music source plugin template added in `alpaca-sources` (`#4`,
  `0b05265`). `template/` provides a starter `MusicSource` crate, `plugin::serve` binary,
  `source.txt`, `README.md`, and conformance tests verifying both direct execution and
  discovery via `alpaca_sources::find`.

- 2026-12-03, Plex built into the desktop player. Added `alpaca-source-plex` and the
  `plex` feature on `alpaca-sources-builtin` in `alpaca-sources` (`#3`, `ee6dac2`), then
  enabled `features = ["subsonic", "jellyfin", "plex"]` in root `Cargo.toml` (keeping
  `.rs` files free of service names). Supports plex.tv PIN linking, server & music
  library discovery and switching in Preferences, server-paged library queries, cover
  art, and direct/transcoded HTTP streaming with `X-Plex-Token` in headers. Verified with
  recorded-response tests, conformance, `--dump` on the Mac, and `tools/gate.sh`.

- 2026-12-03, Jellyfin built into the desktop player. Added `alpaca-source-jellyfin` and
  the `jellyfin` feature on `alpaca-sources-builtin` in `alpaca-sources` (`#2`, `fcb9e53`),
  then enabled `features = ["subsonic", "jellyfin"]` in root `Cargo.toml` (keeping `.rs`
  files free of service names). Verified recorded-response tests and conformance, visual
  `--dump` of Add a music source and Sign in to Jellyfin on the Mac, and end-to-end
  sign-in, library scan, 44.1 kHz / 48 kHz FLAC and MP3 playback, HTTP `Range` seeking,
  and 128 kbps MP3 transcoding with `StartTimeTicks` against a live Jellyfin 12.4.0 Docker
  container.

- 2026-12-03, songs, folders and playlist files added by hand (open, drop, Add
  Files/Folder, `.m3u`/`.m3u8`/`.pls`, and playing from the Media Library) no longer open
  audio files on the main thread. `Player::add_location`, `add_locations` and `add_list`
  append `Entry::unread` entries immediately (using `#EXTINF` title and length when
  present) and read their tags on a background `alpaca-read` thread; `read_later` now
  tracks multiple concurrent batches so a second drop never cancels the first, and
  `clear` drops pending readers. `play_library` adds local tracks directly from the
  SQLite metadata without reopening files. `Player::seek_to` no longer clamps to 0 when
  seeking an unread file whose duration is not yet loaded. Covered by player and app
  tests.

- 2026-12-03, built-in music sources and HTTP stream playback with Range seeking (step 4
  of the cross-platform sources design): the contract (`alpaca-sources` v1.2) gained
  `Sound::Stream` / `StreamAddress` and form sign-in fields (`Field`, `sign_in_fields`,
  `sign_in_with`), plus the `alpaca-source-subsonic` and feature-gated
  `alpaca-sources-builtin` crates. The player decodes HTTP stream sources through a
  seekable `ureq` `MediaSource` (`HttpRangeSource`) with lazy `Range` requests, skips
  range seeking for server-sought transcodes, and handles mixed sample-rate transitions
  cleanly. `alpaca-ui` gained masked password inputs and multi-field form dialogs, and
  Preferences > Sources gained Add Source… and Remove for built-in sources while keeping
  player Rust code party-agnostic (the feature is named only in the root `Cargo.toml`).
  Verified with recorded tests, conformance checks, `--dump` captures of the Add Source,
  Sign In form, and Sources preferences windows on the Mac, and a live Navidrome 0.65.0
  Docker container (FLAC 44.1/48 kHz, MP3, Range seek, 128 kbps transcode, covers,
  playlists, folders, genres).

- 2026-12-03, a source's program is found on Windows: `run` in `source.txt` names the
  program without `.exe`, and the contract now looks for it with the system's suffix too,
  so one `source.txt` serves every system. Before, the player on Windows started no
  plugin, and the Sources page showed the source with no account. A source's program now
  starts with no console window on Windows, where one opened over the player before. A
  plugin request that panics is now answered as failed instead of left waiting. Seen in
  the Windows VM with a plugin installed in `%APPDATA%\Alpaca\Sources`.

- 2026-12-03, a music source can be a plugin: a program that stays running (`kind plugin` in
  its `source.txt`), started the first time it is asked and asked in frames over its
  standard input and output, many requests at once, sound pulled a chunk at a time with
  the next asked ahead. A question costs about 35 µs, against about 2 ms to start even a
  program that does nothing (measured with the Mac under load). A plugin that stops fails
  what waited with its last words and is started again at the next question; one that
  answers to another major version is not asked. All of it is in the alpaca-sources
  repository (step 2 of the cross-platform sources design); the player only takes the new
  revision. An app test plays a Python plugin's two tracks to their end; not tried in the
  app on a screen.

- 2026-12-03, the contract with music sources (`alpaca-sources`) moved to a repository of
  its own, with its history, so the sources can depend on it without the player: step 1 of
  the cross-platform sources design. The player takes it by revision; nothing the app does
  changed. The contract gained folders and genres as questions, an `unknown` answer for a
  question a source does not know, and a version: a program source says `api` in its
  `source.txt`, 1.0 when left out, and one of another major version is not offered. Beside
  it, a conformance crate whose checks every source runs; the example `tones` passes them.

- 2026-12-02, the brand: the icon is an alpaca in headphones on a deep green plate, redrawn
  from the owner's pick: cream head and wool, tan ears and muzzle, an orange
  headband and cups with dark pads. The themed icon is its silhouette with eyes and nose cut
  out and a gap round the head. Android, Android Auto (headphones in the wheel's dark, meeting
  the spokes), Play graphics, the Mac and Windows icons and `core/resources/icon.png` are
  regenerated from it; the skins' 13-pixel logo is the same alpaca in headphones.
- 2026-12-02, with one album in sight the row of all albums shows that album's cover, or
  its colors, in place of its own (`List::set_stand_in`): owner's wish.
- 2026-12-02, the library's window opens inside the screen it opens on, less what a
  taskbar takes, also when it was left larger on a larger screen; every edge and corner
  sizes it, with the system's cursor for it, and the left and top move it as a system's
  windows do. Seen in the Windows VM by the owner: the window did not fit, and only the
  corner off the screen sized it.
- 2026-12-02, the start opens no file of the playlist: what each file showed is kept in
  the settings, and a file is read as it plays (the decoder says its format, as a radio
  stream's does) or on a thread for a list kept before. Covered by tests of the player and
  the app; not seen in the app on a screen.
- 2026-12-02, an album with no cover shows two soft colors its name picks (`alpaca_ui::tint`),
  the same on every system: its tile with a faint record over them, its row, the tracks
  on it and the card over them. Picked by the owner over a record with a colored label,
  seen side by side on the Pixel.
- 2026-12-02, the library's covers on a phone: which covers the window wants and those it
  keeps are `alpaca-browse`'s (`Covers`, `Window::pictures`), read by the host's `Reader`.
  The desktop's reads files and sources as before; Android's view reads the phone's media
  index off the main thread (`loadThumbnail`, before Android 10 the picture a file
  carries). No change to what the desktop does.
- 2026-12-02, Android: the main menu has one Media Library entry; which source it shows is
  picked in the library, which lists them all.
- 2026-12-02, a phone's library lists follow the finger by part of a row, and a list let
  go of while it moves goes on, slower and slower, until it stops or reaches its end; a
  finger on it stops it. On the Pixel a frame of a scrolled list took 3.8 ms in the
  middle and 12.9 at most (60 frames, 3,000 tracks).
- 2026-12-02, Android: the library the core draws opens in place of the skinned one when
  Preferences > Player > Lists > New library look is on (off by default). A view shows the
  window's pixels and hands it touches and the keyboard; the phone's music only, no covers,
  rows scroll a whole row at a time. Drawn on the Pixel by a device test with its own fonts;
  a search typed at the places shows the tracks it finds.
- 2026-12-02, what a host does with the library's window (a press acted on, its line,
  its drawing) is the window's, for a phone to host it as the desktop does.
- 2026-12-02, the library's browser has a layout for a phone's screen.
- 2026-12-02, the library's window is a crate a shell hosts (`alpaca-browse`), for the
  phones to show the same library the desktop does. No change to what the app does.
- 2026-12-02, what the library asks a source for what is picked is `alpaca-shelves`'
  too. No change to what the app does.
- 2026-12-02, the library's places and its questions to the sources are a crate with
  no window in it (`alpaca-shelves`). No change to what the app does.
- 2026-12-01, Android: the phone's music is in the index the desktop has, through a JNI
  library (`core/android`). The library window is as it was but for how a search finds
  songs.
- 2026-12-01, the library: Refresh asks a source for a playlist again.
- 2026-12-01, the library: an empty list of tracks says why: asking, nothing found, or
  no tracks given.
- 2026-12-01, the library: a source's playlists fold away under it, and are out of sight
  until asked for.
- 2026-12-01, the library: a music source's playlists are rows under the source.
- 2026-12-01, the library: with shuffle on, a list it plays starts with any of its
  tracks.
- 2026-12-01, the library: a track's artist, album and source lead there when pressed.
  Check runs take `--then-click` and `--then-hover`, after the keys.
- 2026-12-01, the library: a right click on a row shows Play, Enqueue and Show in
  Folder.
- 2026-12-01, the library has a place Albums: every album as a tile with its cover.
- 2026-12-01, the library: every list sorts by its columns, a search narrows every
  list and keeps what is picked, names compare without accents (index version 6).
- 2026-12-01, the library shows covers for albums and tracks only a music source has,
  and finds an artist a source lists by name.
- 2026-12-01, the library's window: places under headings with icons, an album's
  cover large over its tracks and small beside each track of a mixed list, columns
  that fit the window.
- 2026-12-01, the library: sorted lists stay quick at 300,000 tracks, a scan keeps
  nobody waiting, plays survive a move of files or folders, and what is picked stays
  through a scan; from two reviews of its code.
- 2026-11-30, a source's settings show under it in Preferences > Sources and are set
  there.
- 2026-11-30, the artists a source lists show among the library's artists with the
  albums and tracks the source has of them, and a found artist has its albums. Asked
  for by the owner, with the rule that the library names what works for any kind of
  source, not what one service calls it.
- 2026-11-30, a song that cannot be played says why in the skin and the library, and
  three in a row stop the player.
- 2026-11-30, the library's window: a double click on an artist, an album, a folder, a
  genre, a playlist or a place plays it, and the track that plays stands out in the list
  of tracks. Both asked for by the owner while listening.
- 2026-11-30, tests write in folders they get again at the next run (`core/scratch`).
  Before, every test left a folder for each run in the temporary folder: 13,500 of them
  and 2.8 GB on the owner's Mac when its disk ran full during a gate.
- 2026-11-30, a search shows the albums and artists a source finds, not its tracks only.
- 2026-11-30, a source with an account: sign-in and sign-out from Preferences > Sources,
  a folder for what a source keeps, a failed program's own words shown. For the owner's
  streaming service on the desktop, whose source is a program outside this repository.
- 2026-11-30, the covers sources gave are kept on disk between runs.
- 2026-11-30, sources give covers and say whether what they have changed.
- 2026-11-30, the library asks the sources while its window shows: their playlists, and
  what a search finds beyond what the library holds. For a library that is mostly a
  service, as the owner said his may be.
- 2026-11-30, the library: Add Folder… in the window under Folders and Files only.
- 2026-11-30, the library: a double click on a track plays its list from there (the
  owner's choice over the track alone).
- 2026-11-30, the library holds what the music sources have, and shows all the music as
  one; the owner chose to grow the sources' lines for it (number, disc, year, genre,
  album artist). Each track's words were filed twice in the one search index at first,
  under its place among all the music and under its place in its source: a search of
  several words then walks every list of the index whole, and a key cost up to 18 ms
  with a source of 100,000 tracks. In two indexes it is 9.7 ms, and without a source
  what it was.
- 2026-11-30, the library: several tracks picked at once.
- 2026-11-30, the library: Genres, and a search narrows the lists of artists and
  albums. Narrowing asked the search three times at first, 23 ms a key; asked once, with
  what it found kept for the two lists, it is 4.8 ms.
- 2026-11-30, album covers in the library's list of albums.
- 2026-11-30, the library counts plays and shows folders, Most Played, Recently Played
  and Never Played.
- 2026-11-30, the Media Library has a window: folders in the Preferences, a scan on a
  thread of the app's, artists, albums and tracks, search, Play and Enqueue. On all three
  systems.
- 2026-11-30, `alpaca-library`: the Media Library's index, measured at 300,000 tracks.
  A first try kept a track's place in a column beside the search index: a search then
  cost 17 to 29 ms, for the sorting of what it found; filed under the place itself it
  is 0.03 to 0.7 ms a page.
- 2026-11-30, the Media Library begins, after the owner's answers (SQLite in a crate of
  the core, the app's modern look, tree and panes, art in the list, Android's whole set).
  First step: `alpaca-tags` (`core/tags`), which reads a file's tags, length and picture;
  the player reads its songs' tags through it. A WAV file's names no longer end in the
  zero the file ends them with, and a disc number is `disc` whatever the file calls it.
- 2026-11-30, the Effects window: a control's help as a tooltip.
- 2026-11-30, effect plug-ins: the `ui` block decides the Effects window's rows (groups,
  labels, a group's switch).
- 2026-11-30, files dropped on the playlist join it, and several dropped together stay
  together (`App::drop_at`).
- 2026-11-30, Windows: Milkdrop in the skin fades with View > Opacity, and its window
  takes the skin's cursor.
- 2026-11-30, Linux: the windows have a 32-bit visual, so a compositor blends partly
  clear pixels (round corners, soft edges), and View > Opacity works through
  `_NET_WM_WINDOW_OPACITY`. Seen in the container with picom.
- 2026-11-30, Windows: the program's file has Alpaca's icon, name and version (read back
  in the VM from the file's version information and its icon).
- 2026-11-30, Linux: text copied or cut from a field reaches other programs (read back
  with `xclip` in the container, and pasted into the field again).
- 2026-11-30, the sample rate converter of the portable audio device: windowed sinc in
  place of straight lines between samples, with its cost in the budgets
  (`resample_percent`).
- 2026-11-30, `tools/package.sh`: the Windows and Linux builds as one archive each in
  `target/dist`, with `resources` and Milkdrop's libraries, debug info stripped (the
  program is 9 MB on Windows, 13 MB on Linux; the archives 6 to 7 MB). The x64 zip was
  unpacked and run in the Windows VM and the Linux one in the container, both with
  Milkdrop. Nothing is signed and there is no installer yet.
- 2026-11-30, cost measured again with the desktop shell (the table and the lines under
  it). A sample of the Mac's main thread while a song plays shows no place to gain in the
  shell: it sleeps in all but a few of every thousand samples, spread over the timer, the
  layer and the run loop. On Windows the system's media controls cost 0.2% of a core for
  the first seconds and 8 MB even with nothing to play: they are made with the first song
  now, as the Linux side goes on the bus with it.
- 2026-11-30, the Skin Browser and Bookmarks, both on the dialog. Wearing a skin makes
  every window anew, the dialog's too: the shell gives a window that asks for typing the
  keys when it shows, so the arrows go on through the skins. A key pressed in the moment
  between the old windows and the new ones is lost.
- 2026-11-30, the app asks in its own window. The UI crate got a line of text being
  typed (`field`) and a dialog (`dialog`: a sentence, the field, a list, two buttons),
  drawn with the pen the panels draw with, which moved to a module both share. A long
  list costs nothing while it is not looked at: the dialog knows how many rows there are
  and asks for the ten it shows. Jump to file keeps every entry's name in small letters
  while it is open and looks through them at each key. A shell hands over what a key
  types (`App::type_text`), from winit's own text of the key, so a keyboard's layout and
  its dead keys are the system's. A key that was down when a window got the keys is told
  again by winit on X11: the L of Ctrl+L landed in the field it opened, until such keys
  were left out. On the Mac Command with X, C, V and A is the menu bar's, for the player;
  the watch that takes Command and backtick takes those too while a field is typed in.
  New checks: `--key <name>` and `--type <text>`.
- 2026-11-29, Linux made whole on X11. Popup menus: the UI crate lays a menu out and
  draws it (`alpaca_ui::menu`), the app turns a menu's items into one
  (`alpaca_app::MenuPainter`), and the shell shows it in windows of its own on a second
  connection to the X server, in a loop that ends with the pick, as `TrackPopupMenu` and
  `NSMenu` do. winit's connection cannot be used for it, and its loop cannot be run from
  inside itself. A grab of the mouse fails while a button is held on one of winit's
  windows, so a menu from a button waits for the release, asking every 15 ms for at most
  three seconds. Shapes: softbuffer shows no alpha, so a window is cut to what the skin
  draws with the Shape extension, from the runs of solid pixels in each row; only the rows
  that were drawn again are looked at, and the server is told only when the boxes differ.
  `tools/linux-run.sh` keeps the container and its parts in the repository: `build`,
  `test`, `projectm`, `run`, `shot`, `sh`.
- 2026-11-29, media controls on Windows and Linux. Windows goes through souvlaki, which
  wraps the System Media Transport Controls without a thread of its own. Its MPRIS
  backends, on zbus and on libdbus alike, wait on a channel for 10 ms at a time, so an
  idle player would wake a hundred times a second; the Linux side is written on zbus 6
  directly (`present/media/mpris.rs`: the two MPRIS interfaces, the song handed over
  with `zbus::block_on`). Measured in the container, nothing playing: no thread of the
  app woke in ten seconds. The app goes on the bus with the first song, so a start
  connects to nothing. The core's media keys gained a seek by an amount and a quit
  (`MediaKey::SeekBy`, `MediaKey::Quit`), which those systems send. zbus 6 wants Rust
  1.89: the workspace says so now, and clippy's new advice for that version to walk
  samples with `as_chunks` is switched off, as the other lints that fight sample code are.
- 2026-11-29, Linux run for the first time, in a container: Debian with Xvfb, Mesa,
  PulseAudio with a null sink behind ALSA, and a session bus. softbuffer's X11 side needs
  `libx11-xcb` to build, beside ALSA's headers. The skin's windows come up where the core
  puts them with no window manager; a drag by the title bar moves all of them, the
  Milkdrop window over the skin included.
- 2026-11-29, Milkdrop in the desktop shell. libprojectM is loaded when the visualizer
  first shows (`milkdrop/engine.rs`, by libloading); glutin makes the OpenGL context
  (`milkdrop/canvas.rs`), which goes along to a new window when Milkdrop moves between the
  skin and the Milkdrop window, so the engine draws on. A preset's text is handed over,
  not its file's name, which projectM opens in the system's old encoding on Windows. The
  core keeps the Milkdrop window's frame (`App::milkdrop_frame`), writes a frame of it
  with `--dump` and words the line `--bench` prints for it. On the Mac the picture is a
  pixel to a point, as before: 30.0 frames a second at 3.4 ms of the main thread a frame
  in the classic skin's window (567 by 441). The shell now steps the app only when the
  app is due, not at every frame of Milkdrop or of a moving cursor. Windows: OpenGL in a
  layered window shows nothing, so the window over the skin is a plain one whose input
  the shell hands to the skin's window; winit's way to let the mouse through makes a
  window layered. A context can come back older than asked for: where the card has no
  driver for the program's processor Windows gives OpenGL 1.1, in which projectM calls a
  function that is not there. The shell reads the version first. Seen in the VM: the
  x86-64 build with Milkdrop in the classic skin, following a drag, the right arrow
  changing the preset, the Milkdrop window with the modern skin, its close button; the
  ARM64 build with the message. `--press-pref`, `--key-window`, `--then-skin` and
  `--hidden`, which only the Swift shell did, work again.
- 2026-11-29, the keys through the app's windows. The order is the core's
  (`App::window_after`: the skin's from the top down, then the app's own). The Mac's own
  Command-` leaves out the windows of a group, which the skin's are, so the shell takes the
  key with a local event monitor before the system does. To look at a cursor in the VM,
  the scheduled task `AlpacaCur` there draws the session's cursor into
  `C:\alpaca\cursor.png`.
- 2026-11-29, Now Playing and the media keys in the desktop shell, on the Mac. The core
  says what to tell the system and when (`App::now_playing_change`: another song, the
  transport, a seek of more than a second and a half), and takes the keys
  (`App::media_key`); `present/media.rs` is the Mac's part, on `objc2-media-player`. A
  key's handler only wakes the event loop, so it does not matter which thread the system
  calls it on.
- 2026-11-29, tooltips, skin cursors and `--bench` in the desktop shell. The tooltip is a
  window the core draws (`alpaca_ui::tip`, placed by `core/app/src/tips.rs` just above the
  mouse, under it at a screen's top): a shell shows it without giving it the keys. On the
  Mac winit's `set_visible` makes a window key, so the shell orders a tooltip in front
  itself; on Windows a window made not to take the focus is shown without it. `--hover
  x,y` moves the mouse for a `--dump`, which also says the desktop point the layout counts
  from. Seen on the Mac and in the VM: "Play" over the modern skin's button, for 3 s, the
  main window still the one in front. `--bench` on a Mac under other load (load average
  5): walkit-classic playing a tone 3.0% of a core, 22 MB, idle 0.0%; in the Windows VM
  3.7% and 27 MB. The table above was not changed for a figure from a busy machine.
- 2026-11-29, one shell: the owner chose the Rust shell for the Mac too. `apps/mac/Sources`,
  the Xcode project, `core/ffi` with its C header, and their checks in the gate and the
  hooks are gone; `apps/mac/` keeps `Info.plist` and the icon. The Mac hands files to a
  running app as an "open documents" Apple Event, which winit does not pass on: the shell
  installs a handler for it when the app has finished launching
  (`present::accept_files`). `open -n -a <app> <file>` is the way to try it; without `-a`
  the file goes to the system's default app. With the Swift shell went Milkdrop's window,
  tooltips, a skin's cursors, Now Playing, Command-` and `--bench`, until the desktop
  shell has them.
- 2026-11-29, the core as a workspace of crates: the owner asked that the core does not
  grow into one crate that knows everything, with more skin engines, native effects, a
  media library, sources installed apart from the app, Android on the same engine and a
  player in the browser to come. One cargo workspace now holds the shared crates under
  `core/` and the desktop shell: `alpaca-dsp`, `alpaca-sources`, `alpaca-player`,
  `alpaca-audio`, `alpaca-ui`, `alpaca-skin`, `alpaca-app` and `alpaca-ffi` (ENGINEERING.md
  says what each is for). The player, the skin host and the panels do not know each other;
  the app ties them. The gate holds each crate to `tools/layers.txt`, lists long files,
  checks what we depend on (cargo-deny, cargo-machete), spelling and scripts, runs the
  tests with cargo-nextest and keeps what the app costs within `tools/budgets.txt`. The
  effects' engine, the sources' contract, the panels and the skin host build for the
  browser and for Android.
- 2026-11-29, the panels' look: the owner found the first Preferences and Effects windows
  looked like a debug overlay, and chose the look of a present-day app over the skin's. The
  cause was not the way of drawing them but what was drawn: the skin's pixel size doubled on
  a sharp screen, a pixel font, boxes of one line. `core/src/paint.rs` now draws smooth
  shapes and text at the screen's pixels, and `panel.rs` lays the rows out in units. A shell
  says how sharp the screen is in two numbers, since winit counts the Mac's desktop in
  points and the others' in pixels: pixels to a unit and pixels to a point. The mouse on a
  panel is finer than a layout pixel of a skin shown double, so the shell names its point
  with each pointer call. A list of shapes always has the same length for a page, whatever
  the mouse is on, so that only what changed is drawn again.
- 2026-11-28, the desktop shell on the Mac: the owner wants one shell for every system, with
  Winamp in the VM (through walkit) and the Android app as the references, not the Swift
  shell. `present/mac.rs` is the Mac's part. winit counts the desktop in points there and in
  pixels on Windows, so each system's part says which (`present::position`, `size`). The
  menu bar's picks come back through the event loop's proxy. A window that the engine does
  not move with the main one is let go of the group before the move and taken back after
  it, as in Swift. A run of this shell on a Mac reads and writes the Mac app's own settings
  folder: give a run for checking its own `HOME`.
- 2026-11-28, the desktop shell's first step: `apps/desktop`, winit for the windows and the
  events, layered windows (`UpdateLayeredWindow`) for the pixels on Windows, softbuffer
  elsewhere. The core took what a Rust shell would otherwise write again: `App::frames` and
  `App::layout_point` (places in points), `menu_items` (menus as trees), `App::guarded` (a
  panic breaks the skin, not the app; the C interface goes through it too). Two traps on
  Windows: winit writes a window's extended style anew whenever one of its flags changes,
  which drops `WS_EX_LAYERED`, so the shell sets it again before each update; and a layered
  window grown by `UpdateLayeredWindow` alone kept showing only the size it was made at, so
  the shell sizes it with `SetWindowPos` first. zig's MinGW for ARM64 has no `sincos`,
  which Rust's standard library calls; `tools/build-windows.sh` brings it. Seen in the VM
  over VNC, beside Winamp 5.666. A right click on the main window opens no menu, and one on
  the volume slider moves it: the press goes to the engine first (`App::right_click`), the
  same on the Mac.
- 2026-11-28, the skin's own visualizers rest while Milkdrop shows: Winamp 5.666 in the VM
  (base skin, MilkDrop 2.25c, noise playing) leaves the main window's analyzer flat while
  MilkDrop runs and brings it back when it closes. The skin now gets silence from
  `SkinPlayer` while Milkdrop shows anywhere, the song playing on. Dumps with noise playing,
  Winamp Base, with and without `--show-vis`: bars without, the flat dotted baseline with,
  as in the VM. The oscilloscope and modern skins' visualizers were not compared in the VM.
- 2026-11-28, the gen window's grip: walkit pasted gen.bmp's plain patch over the grip of
  every gen window that sizes, so the Milkdrop window had none where Winamp 5.666 shows one
  (base skin, VM). Fixed in walkit (walkit#47); Alpaca takes main at `abdd912` until 0.10.7.
  Dragging the grip sizes the window in gen.bmp's steps (25 across, 29 down) and the
  visualizer with it. Dump: Winamp Base with `--show-vis`, corner as in the VM.
- 2026-11-28, Milkdrop in a classic skin as in Winamp: Milkdrop Window, the preference and a
  double click on the main window's visualizer open the skin's visualizer window, not the
  shell's. A visualizer window opened while wearing a skin is placed as the Visualizer
  command places it, and the visualizer's area belongs to that window even under others (it
  opened over the main window and moved the equalizer). Dumps: walkit-classic with
  `--show-vis`, and a modern skin with no place for it into walkit-classic by `--then-skin`.
- 2026-11-28, Milkdrop's warp detail: Preferences > Visualizer > Warp detail, Fine (48 by 32,
  the default) or Coarse (24 by 16), kept as `milk.mesh` and read by the shell through
  `alpaca_app_vis_mesh`. Four paired 10 s runs with a song and the skin's visualizer window
  (`--bench`, under a load average of 5 to 8, so the figures are rough): 9.6% of a core
  against 7.6%, 2.2 ms of the main thread a frame against 1.6. The pictures are nearly the
  same with Geiss - Vortex 2.
- 2026-11-28, the built-in skins as on Android: walkit-classic is the default and the base
  under classic skins, walkit-modern the other; Alpaca Dark, Light and Spot no longer come
  with the app, and the Andamp-era skin-name carry-over went with them. A skin kept from
  before that is gone gives way to walkit-classic. walkit-classic has no `avs.bmp`, `mb.bmp`
  or `video.bmp`, which Alpaca Dark had; the app opens none of those windows.
- 2026-11-28, walkit 0.10.6: the engine comes from walkit's git repository by release tag,
  not crates.io, since it changes too often in this phase for a publish each time; the pin to
  a revision of its main branch is gone. walkit-classic and walkit-modern are 0.10.6's.
- 2026-11-27, the visualizer's keys and Random: walkit already had Winamp Modern's Random
  button as the host's (`window_open("visrandom")`, the `VIS_RANDOM` action); the app now
  answers both, keeps the choice as `milk.random`, and offers it in the Visualization menu and
  in Preferences. Keys in the skin's visualizer window go to the presets. Tested in the core
  (a click on a skin's Random button both ways, the keys in the visualizer's window and in
  the main window, the order at random); not yet tried on the screen.
- 2026-11-26, Milkdrop in the skin: walkit says where a skin shows the visualizer
  (`SkinRuntime::vis_rect`), for a classic skin's visualizer window as for a modern skin's
  holder. PLAN.md listed this as missing from the engine; it was there. The core finds the
  window and the part of it (`App::vis_area`, `alpaca_app_vis_area`, a `visarea` request when
  it changes); the Mac's shell shows the one Milkdrop view in a borderless child window over
  that part, which lets the mouse through. Not inside the skin's view: projectM draws into
  framebuffer 0, which a layer-backed view does not have. Compared with Winamp 5.666 and
  MilkDrop 2.25c in the VM, base skin: its frame reads MILKDROP 2, the plug-in's name, where
  Alpaca's showed the preset's in a font with letters only; it now reads MILKDROP. Winamp
  opened it at 586 by 475, over the playlist; Alpaca opens it at that size, against the main
  window's right edge. Looked at with `--dump`, which now draws the visualizer into its skin
  window's picture: base-2.91, Alpaca Dark, Winamp Modern and Winamp3x show it in the skin,
  MMD3 and Big Bento in the Milkdrop window. The owner saw base-2.91 on the screen.
- 2026-11-26, projectM in one place: Android's submodule moved from
  `apps/android/visualizer/projectm/third_party/` to `third_party/projectm` at the root, at
  the same commit (4.1.8), and `vis/build-projectm.sh` builds it with no `PROJECTM_SRC`.
  `ignore = dirty`: a build regenerates projectm-eval's scanner in the source tree. Android's
  visualizer module and the Mac's app were built from it, and the Mac's looked at with
  `--dump`.
- 2026-11-26, the docs brought up to date: the engine's pin and what the app uses of walkit's
  main branch, by pull request; the module layout (`app/pointer.rs`, `fonts.rs`,
  `Tooltip.swift`, `vis/fresh-buffers.h`, the tests); the workflows' names; the items done since (release PR #181
  closed, the playlist's buttons, a click on a clear pixel); the Mac's README on hover,
  tooltips, cursors, dividers, screens and the playlist's keys; PORTING.md's table on hover,
  tooltips and the app losing the focus.
- 2026-11-26, Milkdrop's cost, what did not pay. A Core Animation layer (`CAOpenGLLayer`) in
  place of the OpenGL view, with projectM's picture sent to the layer's framebuffer: the
  main thread's time in a frame went from 3.3 to 2.2 ms, but the whole cost stayed the same
  (16.0 and 15.7% of a core), since Core Animation's commit took what the flush had. A
  display link in place of the timer cost more. A warp mesh of 32 by 24 in place of 48 by
  32 saves 1.3 points (15.9 to 14.4%), coarser than Winamp's own, so it stays 48 by 32.
  And ANGLE: projectM built for OpenGL ES (its CMake allows that on Linux only, and its GL
  header picks Apple's OpenGL on a Mac, so a scratch copy was changed), drawing through
  ANGLE's Metal back end into an EGL surface on the view's layer, with the ANGLE that comes
  with Visual Studio Code. It draws the same pictures, at 2.6 to 2.8 times the processor time
  a frame: 1.6 to 1.85 ms against 0.6 to 0.7 ms, 600 frames back to back on two presets.
  Measured with the windows covered, so neither way paid for showing its frames; a paced
  `--bench` could not run then.
- 2026-11-26, Milkdrop's cost: profiled with `sample` at 30 frames a second. projectM refills
  its vertex buffers with `glBufferSubData`, and Apple's OpenGL on Metal answers a write to a
  buffer the GPU may still read by submitting the command buffer there and then, several
  times a frame. A header the build includes ahead of projectM's sources
  (`vis/fresh-buffers.h`) gives the buffer new storage first; projectM's sources are not
  changed, and every caller draws only what it just wrote. With a song playing and the
  window open, in turns: 18.1 and 15.9% of a core before, 15.4 and 13.1% after, against
  5% with no window; the system's share of it went from 6% to 4%. The picture is the same
  (`--dump` with Geiss's Vortex 2). `--bench` now prints the window's frames a second and the
  main thread's time a frame. A display link in place of the timer kept the same 30 frames
  and cost more, so the timer stays. In early runs the timer gave 16 to 23 frames a second
  instead of 30, not seen again. projectM was built from Alpaca on Android's checkout of
  4.1.8, with CMake from Homebrew. The first preset of the Winamp 5.2 folder used for this
  draws black, and so does the dump of it.
- 2026-11-26, the effects in blocks: the engine runs a buffer through each instruction over
  up to 32 frames before the next, as Alpaca on Android's `BlockRunner` does, where nothing
  in the block needs a sample it has not made yet (`Program::block`). Unlike Android's, a
  block never holds a control tick, so the parameters move on the same frames, and a filter
  whose frequency follows a signal still gets its coefficients every frame: the samples are
  the same to the bit as a frame at a time, tested on every plug-in that comes with the app
  or as an example and on one that uses every primitive, in buffers of 1 to 512 frames with
  controls moving. `effectcost`, all six: 2.4% of a core before, 0.9% after. In the app with
  all six on, a song playing: 8.7, 8.7 and 12.6% before, 6.6, 6.3 and 9.9% after, measured
  in turns on a Mac with a load average of 7, so the figures are rough. A `maxTime` that is
  not a number is now refused; it made a line that read_line could not clamp into.
- 2026-11-26, the brand: the icon is an alpaca seen from the front, a cloud of wool over a
  gold face with dark lines, in place of the profile. The themed icon and the notification
  draw its lines (`mark-mono.svg` in the brand tools, holes kept with `evenOdd`), and the
  brand tools now write `apps/mac/icon/alpaca.svg` too. The skins' 13-pixel logo is the same
  alpaca from the front.
- 2026-11-25, older skins' playlists: MMD3's list covered its frame, the bottom bar and its
  own scrollbar. The engine gave a skin's redefined standard frame the behavior of Alpaca's
  own (`behavior="standardframe"`), so the list went where Alpaca's frame has room, not where
  MMD3's script puts it; and the scrollbar's colors and thumb were walkit's own picks.
  walkit #37 places the list by the skin's script, works the scrollbar's colors out from the
  window as Winamp does for a skin older than version 1, and draws the thumb as the skin's
  button, 8 by 18 from the list's top. Checked against Winamp 5.666 in the VM: the
  scrollbar's colors match to the pixel on all seven MMD3 color themes, the thumb on MMD3
  and Winamp Modern but for the grip. Alpaca's element set now draws the grip as lines
  (`scrollgrip.png`, `scrollgrip-h.png`, our own) in place of a plain block.
- 2026-11-25, the brand: the icon is an alpaca in profile, on the Mac (`apps/mac/icon/alpaca.svg`,
  `AppIcon.icns`) as on Android, all drawn from one source the Android app's brand tools keep.
  The built-in skins carry a 13-pixel alpaca in the main window's logo spot, drawn in the
  skin's `edge` grey so the app's theme still takes the skin's accent.
- 2026-11-25, the rename and one repository: Andamp is Alpaca, and this repository holds
  every app. `app/` became `apps/mac/`; the skins, fonts, wasabi and plug-ins every app
  brings went to `core/resources/`; the Android repository became this one, its app moved
  to `apps/android/` and renamed there in its own commits (its gate and `assembleDebug`
  pass), with the Mac's history merged in. What a Mac
  user kept as Andamp comes along on the first start. The core does not build for
  WebAssembly yet: `ring` under `ureq`'s TLS is the first crate that stops it.

- 2026-11-24, right after: the owner asked for one place for the player, not one for each
  skin. Another skin now opens with its main window at the corner of the one before, in the
  same run and the next (`corner` and `screen` in the settings); what a skin keeps for
  itself is only how its other windows sit around its main window. Places kept by skin
  before are read once, for the skin worn at the start. Tested in the core
  (`every_skin_opens_where_the_last_one_was`).
- 2026-11-24, after the skins' state: the owner found the player did not come back on the
  screen it was left on. The Mac's shell took the screen with the keys at the start
  (`NSScreen.main`) as the only one, and places were kept from its top left: with the player
  on the laptop's screen left of a monitor, a restart put it at the monitor's left edge (seen
  here: kept at -1000,300, back at 0,300), and with the keys on the other screen at the start
  every place counted from that screen instead. Now the shell reports every screen as a
  rectangle on one desktop and again when they change; the core keeps the places on that
  desktop with the screen the main window was on, gives the engine that screen as its
  viewport, and keeps every window where a screen shows it (`app/screens.rs`): a group of
  windows that touch moves as one, from a screen gone to one of its size if there is one,
  else to the main screen, at the place it had there and then whole. Places kept before
  count from the main screen's top left. Tested in the core with two screens
  (`tests/screens.rs`). On the Mac it was checked with this Mac's two screens by starting the
  app with places on each; the screens' coming and going while it runs only in the core.
- 2026-11-24, after that: the owner found the wheel dead on a modern skin. Big Bento shows
  its playlist inside its one window, and the app scrolled only over a playlist window. The
  wheel now asks the engine for the list under the point (`scroll_at`, written in walkit's
  branch `feat/scroll-list-under-point`): a playlist wherever a skin shows it, a list of
  color themes too. Checked in the core on Winamp3x, Winamp Modern, MMD3 and Big Bento: on
  each a list is found where it shows, and a turn of the wheel draws it anew.
- 2026-11-24, after that again: the owner found that Bento's panels cannot be resized,
  where Winamp's can: the engine drew a frame's divider and had no drag for it. Written in
  walkit's branch `feat/frame-divider-drag`: the divider follows the pointer between the
  frame's limits. Checked in the core on Big Bento: the playlist's pane goes from 35 pixels
  wide to all but 141 of its row. Not compared with Winamp in the VM, which did not answer:
  whether 5.666 moves the divider in steps, and what `jump` does below the minimum. The
  place of a divider is not kept between runs.
- 2026-11-24, and again: the owner found the divider thin to take and without a cursor. It
  is 8 pixels, as Winamp lays it out; a press now takes it from up to 6 pixels beside it
  where nothing else takes the press (the engine's touch slop), and the engine says which
  cursor belongs at a point (`pointer_shape_at`): left and right or up and down over a
  divider, and the same or a diagonal over a window's resize grip. The Mac's shell follows
  the mouse over the skin's windows and sets it. Checked in the core on Big Bento and with
  a test on a classic playlist's corner; the cursor itself was not seen on the screen.
- 2026-11-24, once more: two things the owner found. A classic skin's own cursors, moving
  ones too: the engine had them, the app now says which belongs where
  (`alpaca_app_cursor`, 100 and up) and gives its pictures, and the Mac's shell makes
  cursors of them. Tested in the core with a skin given a cursor file; no cursor was seen
  on the screen by me. And a skin's windows came back twice as far apart, or half, when
  the size had changed while another skin was worn: places were kept in points only. The
  size is now kept with them (`at.<skin>.zoom`), and the windows other than the main one
  come back as far from it in the skin's own pixels as they were. Places kept before this
  have no size with them and are read as kept at the plain size.
- 2026-11-24, later still: the owner saw the cursor change at a slightly other place in
  Winamp. Read from how Winamp 5.666's frame works: the divider is taken and shows its
  cursor on its 8 pixels and nowhere beside them; dragged, its edge goes under the pointer,
  pixel by pixel; under its minimum a pane counted from the right shuts to nothing. walkit
  now does the same, and the app tells the engine a mouse drives it (a touch slop of 0), so
  a press means what is under it for every control. Not seen in the VM, which did not
  answer; one over the other, a pane still stops at its minimum.
- 2026-11-24, at the end: Command-` went nowhere. The Mac leaves a window that belongs to
  another's group out of its cycling, and the skin's windows are one group since Mission
  Control shows them as one. The shell now goes through the app's windows itself, the
  skin's from the top down and then the others, back with Shift. Checked by posting the
  key to a copy of the app: main, equalizer, playlist and round, and back; not by a hand on
  the keys. It answers the key left of 1 and the character it types, not another key the
  listener may have set for it in the system's settings.
- 2026-11-24, the last entry of the day: the equalizer's sliders seemed not to snap to
  flat. They did, as Winamp's do: on a classic skin within a pixel of the middle. The owner
  asked for more, and for the balance too. walkit has a setting for it
  (`Presentation::snap_reach`), and the app asks for
  two pixels either side. Four, about
  what a modern skin's sliders have by themselves, was tried first and held on too long
  for the owner.
- 2026-11-24, one more: a skin is found as it was left. The app kept nothing of what a
  skin keeps for itself; now what its scripts wrote down (a drawer, a tab, a window's
  size) and its color theme are in the settings by the skin's file name (`kept.<skin>.`),
  written when the skin goes and at a save, and handed to the engine before the skin
  loads. A divider's place is the engine's to keep: by the frame's id, as Winamp keeps it. Checked in the core:
  Big Bento's playlist pane and Winamp Modern's color theme come back after a restart.
- 2026-11-24, the playlist's rules from Winamp's code: a modern skin's playlist in Winamp
  5.666 is Winamp's own playlist window, embedded and drawn in the skin's colors, so both
  kinds behave alike. A selection the keys move is brought into view as little as it must;
  the song that plays, when it does not show, comes into the middle. walkit has a call for
  each, for both kinds; the app used the first rule
  for both before. Checked in the core with walkit's modern example skin and the classic
  one; not on Big Bento, whose playlist is in its main window, where the arrow keys still
  turn the volume.
- 2026-11-24, after the playlist's rules: a skin's text is drawn in the real Arial and Tahoma, as walkit-cli
  draws it when given them (`--fonts`), which is how its text comes to match Winamp's. Before,
  Alpaca's text was already walkit-cli's without them, pixel for pixel: the same engine
  drawing, the same free stand-ins (Liberation Sans for Arial, DejaVu Sans Condensed for
  Tahoma) under the same names. The stand-ins have Arial's widths but not its letters. macOS
  has both real fonts (`/System/Library/Fonts/Supplemental`, Monotype's hinted cuts with the
  `gasp` ranges Windows uses), Windows has them, Linux has Arial with Microsoft's core fonts:
  the core reads them from there when a skin first draws text, keeps them for every skin
  after, and draws the stand-ins where they are missing (`core/src/fonts.rs`). Nothing of
  them is in the repository. Compared with walkit-cli (its main branch, 0.1.4 and on) given
  the Mac's fonts, as Winamp 5.666: the playlist's rows of base-2.91, Alpaca Dark and
  walkit-classic are the same to the pixel, and so is the title text of Winamp3x, Winamp
  Modern and walkit-modern; Big Bento's tabs are in Tahoma as walkit-cli draws them; MMD3
  brings its own fonts and does not change. What still differs is the player's state, not text: the selected row, the
  time, the bitrate, the visualizer. Cost: the same, within what the bench can tell on a
  screen that was partly covered (Winamp Modern playing 5.5 to 8.1% of a core before, 7.4%
  after; walkit-modern 2.1 to 5.4% before, 4.6% after; idle no steps in either; the first
  window 150 to 200 ms in both).
- 2026-11-24, a playlist inside another window: Bento's playlist did not take the arrow
  keys. In Winamp the playlist inside a skin is its own window, which takes the keyboard on
  a click (its window procedure gives itself the focus on a left button press), and the
  owner saw the same in the VM. walkit now says which part of a skin has the keys
  (`focused_part`), and a modern playlist selects several rows by Command and Shift as a
  classic one does. The app sends the keys
  there; Shift with the arrows selects a run, Command and Shift with a click as in
  Winamp's playlist. Select All, Invert, Delete and Return already reached the playlist
  from any window. Checked in the core, also on Big Bento; not by hand.
- 2026-11-24, last of all: a folder of the listener's own skins (`Skins` in the app's
  folder, beside the settings). What is in it is offered in the Skins menu and in the
  Preferences window under the skins that come with the app; Preferences has a button that
  shows the folder. The owner asked for Winamp3x, Winamp Modern, MMD3 and Big Bento: they
  are in that folder on this Mac, not in the repository, and each was looked at with
  `--dump`. A file added while the app runs is in the menu bar when the bar is next made
  anew; the popup menus and the Preferences window read the folder each time.
- 2026-11-24, last: the engine pinned to walkit's main branch for its three new calls. The
  title bars follow the window the keys go to (Command-`), a modern skin's playlist scrolls
  by the wheel, and the app no longer counts a classic playlist's scrolling itself: the
  engine brings a row into view from wherever the list stands, a drag of its scroll bar
  included. Checked with `--key-window` and `--dump` on walkit's classic skin: the title bar
  of the window given the keys is lit and the other's is not, for the main window and for
  the playlist. Command-` itself was not tried by a hand on the keys, and the wheel on a
  modern list only in a test.
- 2026-11-23: plan written. Spikes done before it: a source in another app works through
  ExtensionKit; the example app's cost is where and how large it draws, not the engine.
- 2026-11-23, night: steps 1 to 3 in their first form. `core/` is the engine's host, a
  renderer that draws one window at one pixel per layout pixel, and the audio (Symphonia,
  the default output unit, a ring between them). `apps/mac/` is the AppKit shell. Tests in
  `core/tests` cover windows, drags, the skin's buttons, the player, the equalizer and the
  spectrum; none makes a sound. Checked by `--dump` with Alpaca Dark, walkit's two skins,
  two classic skins and four modern ones from the local test corpus.
- 2026-11-24, morning: prepared for Windows and Linux: the audio device behind one small
  interface with a portable version, the core cross-checked for both systems, and what every
  shell would write again moved out of Swift.
- 2026-11-24, night: the playlist's menus and a Preferences window, after the owner found
  both missing. The playing cost was not measured again: the screen was out of sight, and the
  step and the renderer were not touched.
- 2026-11-24, evening: the owner used the app for the first time and found nothing wrong.
- 2026-11-24, later still: a refactor pass and the gate; ENGINEERING.md written. No change to
  what the app does; cost and start-up measured again.
- 2026-11-24, later: the app itself moved into the core, behind `alpaca_app_`: the Mac's
  shell asks the core what the menu is and does what the core requests. Start-up, cost and
  what a restart brings back were measured again and are as before. The songs of a start
  are now read after the skin's first drawing, also when the command line names them.
- 2026-11-24, night, later: damage-only drawing, Bento through its sibling skin, internet
  radio, the equalizer's presets, and Milkdrop through libprojectM in a window of its own.
- 2026-11-24, night: steps 4 and 5 in their first form: settings, media keys, Finder, the
  playlist window's buttons, and the effect rack with Alpaca's plug-in format ported from
  Kotlin. The eleven plug-ins of Alpaca (six shipped, five examples) load and build; the two
  made to be refused are refused.
