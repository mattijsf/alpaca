# Alpaca Folio

A record sleeve player for Alpaca. Tap the jacket to see a larger cover. Tap
the exposed record to play or pause. With no track loaded, either opens Library.

Choose **Vis** for the visualizer or **Meters** to inspect the signal. Tap the
level bars for Meters, the format line for DSP or the track number for Queue.
The info button opens File Info and ratings.

Drag the scale to preview a time and release to seek. Tap the clock to switch
between elapsed and remaining time. Tap the speaker to adjust balance and tap
the balance symbol to go back to volume. Open replaces the queue. Use Add in
Queue to append tracks.

The double chevron in Library, Queue and DSP switches between the mini player
and full controls. Tap the mini player's cover or text to return to the player.
In a wide window the controls stay beside the selected page.

Android hosts the media browser, effects rack and analysis tools inside the
skin. On Alpaca desktop, Library offers shortcuts to the separate browser and
file controls. DSP has a ten-band equalizer and a shortcut to the effects rack.

Folio 1.0. Artwork and scripts licensed under GPL-3.0-or-later.

## Downloads

On Android, import the [phone skin](../../mobile/skins/Alpaca%20Folio.wal).
On desktop, pick [Alpaca Folio](../../core/resources/skins/Alpaca%20Folio.wal)
in the Skins menu. Both versions reflow when you resize the player.

[Watch the sleeve and seek controls](motion.mp4) in a seven-second silent
demo rendered with sample playback data in Android's Walkit runtime.

![Folio on Android with the illustrated sleeve for tracks without artwork](preview.png)

## Building both skins

Run `uv run design/folio/build_folio.py` from the repository root with
[the shared compiler setup](../wal). Each archive
contains the MAKI source, compiled script, and 1×, 2× and 3× artwork.
