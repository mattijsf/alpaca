# Embedding lists and File Info on Android

The host reads the visible slot from the skin and paints controls in
that rectangle. The WAL owns placement, colors and entry points. Alpaca
owns access to songs, source accounts and edits.

## File Info

Reserve a rectangle on the main layout and add an ordinary track info
button. Signal covers its main window. A resizable Bento-style layout can
reserve just the detail pane instead. Keep the slot in the main window
and at least 300 × 300 in layout units. Use the same ID as the example.

```xml
<windowholder id="alpaca.fileinfo.inline" hold="guid:alpaca.fileinfo"
              x="0" y="0" w="0" h="0" relatw="1" relath="1" ghost="1" />
<button id="info" action="TRACKINFO" image="info.normal"
        downImage="info.down" x="370" y="4" w="50" h="64" />
```

Declare the button images in the skin's elements. The holder passes
touches through until the user asks for File Info. The queue's File Info
command also uses this surface for the selected row. Closing the panel
returns to the previous tab. Without an eligible slot the existing dialog
handles the command. The skin cannot choose arbitrary files, grant itself
permissions or save edits.

Signal supplies its own File Info controls. The panel slides
over the current page and retracts when closed. The selected track stays
visible through the animation. Tap its cover for Artwork, then tap the
large image to expand it. A preview from a source or the media library
does not count as an editable tag.

The File Info header exposes the same rating as the player through
`TrackRatingPort`. The app uses a 0–100 score, with zero meaning cleared.
Walkit 1.3 exposes zero through five stars via `getCurrentTrackRating`,
`setCurrentTrackRating` and `onCurrentTrackRated`. Skin scripts only rate
the current track. File Info uses the selected row even if playback moves on.

To supply a faceplate, include `img/fileinfo.face.png` in the archive.
The other images are optional. Provide exact `@2x.png` and `@3x.png`
companions for high density screens. The loader uses the same bounds as the rack. Keep text
off the key caps. Labels, hit areas and accessibility stay live.

| PNG in `img/` | Signal size | Use |
| --- | --- | --- |
| `fileinfo.face` | 432 × 50 | Title strip, stretched across the window |
| `fileinfo.brand` | 105 × 28 | Wordmark at the leading edge |
| `fileinfo.key`, `fileinfo.active`, `fileinfo.down` | 112 × 40 | Normal, selected and pressed buttons |
| `fileinfo.close`, `fileinfo.pressed` | 36 × 34 | Close button at rest and pressed |

Use the named colors `alpaca.fileinfo.glass` and `alpaca.fileinfo.readout`
for the display background and signal text. Other colors come from the
list palette. Without a faceplate the host uses its standard controls.
See [File Info resources](build_signal.py) and the [optional source pack
question](../../apps/android/docs/source-packs.md#file-info).

For another renderer, use the [Rust FileInfoPort](../../core/tags/src/port.rs)
on a local tag registry or the source-aware mobile session. The
[Kotlin FileInfoPort](../../mobile/shared-ui/src/commonMain/kotlin/nl/mattix/alpaca/mobile/FileInfoModels.kt)
uses the corresponding view model and typed edits. Inspect the host's
selected location on a worker, render the supported fields and fetch
artwork by slot ID. Enable editing according to the returned capabilities.
Submit a user-confirmed edit and replace the old snapshot with the returned
one. Android keeps storage access, pickers and media write requests in
the host. Neither interface requires a windowing system.

## Lists

For a single resizable phone window with the `alpaca.portrait` marker,
put this holder inside the queue group. Hide the parent on other tabs.
Walkit clips the holder to its visible ancestors.

```xml
<windowholder id="alpaca.queue.inline" hold="guid:alpaca.queue"
              x="0" y="0" w="0" h="0" relatw="1" relath="1" />
```

The library uses a group named `alpaca.library.inline`. Both slots need
at least 240 × 160 layout units. Supply optional named colors such as
`<color id="alpaca.list.accent" value="100,203,255" />` in the elements.
The queue, library and File Info use the same roles as the
[rack palette](RACK.md). For each role Android first checks
`alpaca.list.*`, then `alpaca.rack.*`, then available Wasabi list colors
and the host default. The palette is cached per engine and color theme.

## Visualizer and meters

The Android plug-in menu reuses any visible Walkit visualizer holder. If
the holder is on a hidden page, handle the following command strings in
`System.onKeyDown(String key)`. These commands use the existing MAKI
keyboard event channel and are independent of the names of the skin's tabs.

| Command | Skin response |
| --- | --- |
| `alpaca.vis.show` | Select the owning page and reveal the `guid:avs` holder. |
| `alpaca.vis.hide` | Hide the holder and restore the previous display. |
| `alpaca.scope.ready` | Hide the basic waveform and analyzer when the host supplies the live plot. |

The host checks the resulting visible rectangle before falling back to
the separate window. Reveal the holder immediately and animate its contents.
An explicit Detach action still opens a separate window.

Put the analysis holder in the page that should own the meters. Signal
labels this tab **METERS**. The existing `alpaca.scope` identifier and
ready command work unchanged, including in skins that label it Scope.
Keep a basic fallback in a separate group for Winamp and older hosts.

```xml
<windowholder id="alpaca.scope.inline" hold="guid:alpaca.scope"
              x="0" y="0" w="0" h="0" relatw="1" relath="1" />
```

The host uses the list palette and draws at the display's pixel density.
Android targets 60 updates per second for Stereo, Levels and the Scope
waveform. The mono FFT and Spectrogram run at about 30 Hz. Analysis runs
off the audio and UI threads. Holding or pausing completes any pending
FFT from the captured samples, so switching to Scope inspects the same
instant. Live updates stop while held, paused or hidden.
The frequency cursor reports the level of a display column. A column can
contain several FFT bins at high frequencies.

Android supplies Stereo, Levels, Scope and Spectrogram within the same
rectangle. Leave the entire holder free of overlaid controls. The panel
handles view selection, hold and inspection gestures.

A timed tap supplies `AudioTap.playbackSample` at the output. The host
projects it to the next display interval, bounded by the decoded audio.
The phase plot uses the last 8192 sample pairs. Levels and correlation use
the most recent 50 ms, capped at 8192 samples. The 8192-point Hann FFT
centers on that output position when the buffer allows. Short buffers
can delay the spectrum. Sources without a running clock use the existing
smoothed estimate and a trailing FFT.

The stereo companion is optional. A tap can implement `readSideAt` with
(R − L) / 2 at the same end sample as the (L + R) / 2 mix from `readAt`.
Return false for unavailable channels, including multichannel downmixes.
Level history and the spectrogram share a 50 ms time step, keeping 201
rows. See [Reading the meters](README.md#reading-the-meters).
