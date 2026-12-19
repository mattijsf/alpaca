# Building the modern skins

The generators use Python 3.11 or later through uv. Each script declares its
dependencies. Keep a checkout of [Walkit Studio](https://github.com/mattijsf/walkit-studio)
beside the Alpaca repository or set `WALKIT_STUDIO` to its location.
Use Studio 0.2.1 or later with Walkit 1.3.1 or later.

Run either generator from the repository root.

```sh
uv run design/signal/build_signal.py
uv run design/folio/build_folio.py
```

The compiler checks native method flags and return values before compiling the
same source bytes that go into the WAL. Keep the 1× layout coordinates when
adding a higher-resolution bitmap.

## Compatibility checks for new skins

- Use `art.alpaca` for Alpaca branding. It reads the official icon from
  `apps/mac/icon/alpaca.svg`. Keep the original paths.
- Use `make.widget` and `make.write_wal`. Give each layout a bitmap background.
  Include a 1× image and exact density companions. Keep coordinates in 1× units.
- Use rectangular hit regions for controls with transparent padding. Bind
  shuffle and repeat with `make.config`. Use the pointer event coordinates
  when dragging and apply the last position on release.
- Start `guid:avs` hidden. Let its holder close the plug-in on departure.
  Use `make.native_holder` for Winamp's playlist and library. Keep host
  panels separate and retain a useful fallback when the host is absent.
- Set dynamic parent-relative geometry with `setXmlParam` where gen_ff
  restores the XML values. Check the first frame and the state after resizing.
- Compare unpacked files against the previous release. Run the Android checks
  below and exercise a real Winamp installation with music, artwork, missing
  tags, transparent control corners, a short drag, Library, Queue and VIS → ART.
  Record Wine and Windows results separately.

```sh
(cd apps/android && ./gradlew :app:testDebugUnitTest --rerun --tests '*wal.*')
```
