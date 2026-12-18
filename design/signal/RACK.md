# Skinning the effects rack

Alpaca Signal uses the same RackKit effects and settings as Android's
Preferences screen. The skin switches pages and positions the rack.
Android draws the live modules, including both EQs, inside that space using
the skin's graphics. New plug-ins supply their own controls.

## Adding a rack to a mobile WAL

Use one resizable main window with minimum width and height. Name a
visible background layer `alpaca.portrait`. Add a visible layer named
`alpaca.landscape` if the skin also handles a wide layout. Inside the
group for the rack page, place this holder.

```xml
<windowholder id="rack.host" hold="guid:alpaca.rack"
              x="0" y="0" w="0" h="0" relatw="1" relath="1" />
```

Walkit clips the holder to its parents. Android mounts the first visible
holder of at least 300 × 160 layout units when the library and visualizer
are hidden. Hiding the parent unmounts the controls. Leave transport and
page buttons outside the holder. A label underneath can direct older
hosts to Preferences.

Add any of these named colors to `<elements>`. Omitted colors fall back to
the app's dark palette. The host chooses contrasting text on the accent
unless the skin supplies `onaccent`.

```xml
<color id="alpaca.rack.accent"     value="255,137,60" />
<color id="alpaca.rack.background" value="13,15,17" />
<color id="alpaca.rack.panel"      value="37,40,43" />
<color id="alpaca.rack.control"    value="28,30,33" />
<color id="alpaca.rack.lit"        value="54,59,64" />
<color id="alpaca.rack.edge"       value="66,71,76" />
<color id="alpaca.rack.text"       value="243,245,246" />
<color id="alpaca.rack.dim"        value="171,180,188" />
<color id="alpaca.rack.onaccent"   value="0,0,0" />
```

The following PNG files are optional. Supply companions at exactly double or
triple both dimensions, such as `img/rack.cap@2x.png` and `img/rack.cap@3x.png`.
The loader accepts base images up to 640 × 400 pixels. Above 2× it tries 3×
first, then 2× and the base image. Invalid sizes are skipped. Keep labels out of the graphics so names,
values and translations stay live.

| File in `img/` | Use |
| --- | --- |
| `rack.face.png` | Module faceplate. Base height sets the row height in dp, clamped to 40–64. Default 44. |
| `rack.on.png`, `rack.off.png` | Power switch states |
| `rack.thumb.png` | Horizontal slider thumb |
| `rack.cap.png` | Vertical fader cap |
| `rack.channel.png` | Vertical fader track and scale |

An object named `alpaca.rack.mono` selects monospace module labels. It
can be hidden. See [Signal's rack artwork](build_signal.py) for the controls
and colors used by the skin.

## Connecting another UI

Use [RackPort in Rust](../../core/player/src/rack_api.rs) or the
[Kotlin interface](../../mobile/shared-ui/src/commonMain/kotlin/nl/mattix/alpaca/mobile/RackPort.kt).
The Rust implementation lives on the player's `Rack`. A GPUI view can
take a `&mut dyn RackPort` without depending on Walkit or Android.

1. Read `rack_effects()` and `limiter_on()` on the control thread. Keep the
   ordered effects and key widgets by effect ID. A pinned input stays first.
2. Walk each effect's optional `ui` tree of groups, rows, labels, controls
   and faders. Indices inside the tree and presets address that snapshot's
   parameters. With no tree, render the parameters in declaration order.
   Use the supplied units, taper, ranges, choices and formatted readouts.
3. Send a typed `RackCommand` through `dispatch`. Commands support enable,
   set, preset, reset, move and limiter. Use stable IDs for edits and a
   target effect ID for moves. On rejection, refresh the snapshot and
   discard the stale gesture.

For example, the serialized form of a cut to the first EQ band is
`{"op":"set","id":"nl.mattix.andamp.eq_10","param":"b01","value":-3.0}`.
Kotlin callers serializing commands should use `op` as the discriminator.
Local controls call the interface directly. Refresh descriptions on
changes and keep image decoding, serialization and UI work off the audio
callback. Android [reuses unchanged controls](../../apps/android/app/src/main/java/nl/mattix/alpaca/state/AndroidRackPort.kt)
and supplies its own save and restore menu and live limiter readings.
