# Alpaca Signal

Import [Alpaca Signal.wal](../../mobile/skins/Alpaca%20Signal.wal) for a phone
player that starts on **Art**. The top tabs switch the space above the
transport between Art, Vis, Meters, Queue and DSP. Use the bottom tabs for
the full Library, Queue or DSP with the mini player. Signal remembers the
page, upper tab and clock mode for each installed skin.

![Signal showing the stereo field of a test signal](signal-meters.png)

On Android, **DSP** opens the effects rack. Tap a module name to inspect
its controls, tap its power switch to enable it or hold the grip to move
it. Both graphic EQs show the band settings above the faders. The 24-band
overview stays in place when you scroll sideways. See [Skinning the effects
rack](RACK.md) for graphics, colors and the renderer interface.

**Queue** has a search field, a shortcut to the current track and an add
menu. Tap a track to play it. Drag the grip beside its cover to move it.
Hold it near the top or bottom to scroll. The row menu can move it next in line, show File
Info or remove it. Filtering keeps the original playback order.

Tap the thumbnail for artwork, the audio format for DSP or **ⓘ** for
File Info. The title, peak meter and large cover keep the current view.
The time display switches between elapsed and remaining.

**Open** plays a file or folder and replaces the queue. Use **Add** in
**Queue** to append music and keep the current track. The title and artist
stay in place as the album and audio details arrive. If neither is known,
the readout shows the track's position in a multi-track queue. File Info
lists any additional albums confirmed by the library or source.
Tap **ⓘ** to rate a song beside its cover. The stars remain visible above
every File Info tab. Tap the current star to clear it. Android saves
personal ratings in Alpaca, including for read-only sources. File Info
also updates the tag or provider when it supports rating writes.
See [Embedding lists and File Info](PANELS.md) to use these panels in
another skin.

- **VIS** embeds Alpaca's active visualizer in a `windowholder` with
  `hold="guid:avs"`. Tap for another preset, double-tap for fullscreen or
  hold for options. Starting a plug-in from the Android menu returns to
  Player and selects Vis. Stopping it restores the prior display.
- **Meters** opens four listening tools on Android. Tap the plot to freeze
  the readings while music continues. Switch views to inspect that same
  passage. Tap again to resume. The app remembers the last meter you chose.
- **PK** takes the louder of the two peak values Walkit supplies every
  40 ms while Player is playing. It displays the level in dB relative to
  255 and holds peaks for about half a second. Android supplies a mono mix.
  This measures sample levels, with no true-peak or loudness calculation.
- The track readout uses `alpaca.sample_rate_hz` when available. A tilde
  marks a whole-kHz approximation from older hosts.
- Drag the dial vertically or tap **−** and **+** for small volume changes.
  Tap the dial for balance. Hosts that support crossfade also show its switch.

In Winamp 5.666, both Queue shortcuts open the embedded playlist. The Library
tab hosts Winamp's Media Library and DSP shows Winamp's ten-band EQ. The
volume percentage opens balance. Android keeps both inline shortcuts, the
analysis panel, the full DSP rack and File Info. On Wine 11 with DXVK,
MilkDrop 2 can draw outside the holder or leave it black. ART closes it
and restores the sleeve.

## Reading the meters

The Android app reads the digital signal after EQ, the effects rack and
the output limiter, before the device's volume control. These measurements
describe the samples supplied to the output. They cannot tell you the
sound pressure at your ears, integrated LUFS or intersample true peaks.

- **Stereo** plots the stereo image. A centered signal draws a vertical
  line. A horizontal trace means the channels oppose each other and may
  cancel in mono. The L and R diagonals show single-channel signals. The
  brightest points show the newest samples. The readout compares channel
  RMS levels in dB over the interval shown. The plot rescales both axes
  together, so use the numbers to judge level. Correlation is blank when
  either channel is silent. Sources with only a mono mix say stereo is
  unavailable.
- **Levels** shows RMS in mint and sample peaks in orange, in dBFS.
  Watch the ten-second history when changing EQ. The peak uses the louder
  channel and RMS averages the two channels' power. Crest is the gap in dB.
  Drag across the trace to inspect a moment. Short panels keep the live
  bars. Limiter shows the output stage's latest gain change. CLIP lights
  for two seconds after that stage reports a clipped sample. Both output
  indicators can lead playback by the duration of the audio buffer.
- **Scope** shows the [mono waveform and spectrum](signal-scope.png).
  The waveform normally spans 20 ms. If a frame arrives late, the time
  scale can widen to keep brief hits visible. The faint spectrum line
  follows recent peaks. Drag to read frequency and level. Short displays
  show just the spectrum.
- **Spectrogram** shows ten seconds of the same mono spectrum. Time runs
  down the screen, with the newest audio at the bottom. A persistent tone
  leaves a vertical stripe. Drag across time and frequency to read a point.

The player keeps history while the panel is open. The new views require
the updated Android app. Winamp retains the skin's waveform and analyzer.

## Building the skin

Run `uv run design/signal/build_signal.py` from the repository root.
The [shared build tools](../wal) compile the MAKI source in the archive and
generate 1×, 2× and 3× artwork.
