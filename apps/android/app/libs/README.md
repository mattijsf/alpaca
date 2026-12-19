# Libraries kept in the repository

`m2/` is a Maven-style folder `settings.gradle.kts` reads for the group `nl.mattix.walkit`:
walkit, the modern skin engine in native code, built from its own repository
(github.com/mattijsf/walkit) and published here with `./gradlew publishToMavenLocal` there and
a copy of `~/.m2/repository/nl/mattix/walkit/walkit/<version>/`. The AAR carries the engine for
`arm64-v8a` and `x86_64`; the test-fixtures AAR carries the engine built for the Mac it was
published on (`darwin-aarch64`) and the helpers the app's unit tests drive a skin with.

| version | walkit tag (commit) | notes |
|---|---|---|
| 0.3.0 | v0.3.0 (fce69c9) | first build kept here: consumer rules, host build and script helpers in the test fixtures |
| 0.3.2 | v0.3.2 (a2b9595) | a window is black where its skin draws nothing; a group with a stretched background reaches one pixel further up and left |
| 0.4.5 | v0.4.5 (cf30c95) | a skin's windows can sit apart, dock and snap and rise by a press as on Winamp's desktop, keep their place and linked width through a layout switch; a drag redraws no window (`Presentation.freeWindows`, off here until the player uses it) |
| 0.4.6 | v0.4.6 (99fa4ec) | among windows apart, a grip's resize snaps to the edges and a new window opens at its skin's spot; a host resize holds, and the move target is none (the player's Windows apart switch uses it) |
| 0.5.1 | v0.5.1 (f454ae5) | classic `.wsz` skins drawn as Winamp 5.666 draws them (main, equalizer, playlist, library and video windows, cursors), also when zipped inside a folder; a modern skin's balance and EQ sliders snap to their middle and a sideways drag sets band after band |
| 0.5.2 | v0.5.2 (c513398) | a classic skin's shuffle and repeat buttons show on and pressed from the right rows of `shufrep.bmp` |
| 0.5.3 | v0.5.3 (6980e2d) | a classic skin's clutter bar shows a held letter and lights A and D from the host's `ontop` and `doublesize` |
| 0.5.4 | v0.5.4 (7e5ed19) | windows apart snap to and stay inside the host's view size, not the default viewport, and the stack is that size |
| 0.5.5 | v0.5.5 (a540673) | a press on a classic window stays on its control while the finger is within the touch slop of where it went down |
| 0.5.6 | v0.5.6 (ca3219f) | `Presentation.touch`: under it a tap on a classic playlist button leaves its menu open for a second tap |
| 0.5.7 | v0.5.7 (92e3be2) | a press on a picture of an open playlist menu always closes it |
| 0.5.8 | v0.5.8 (68198df) | the host hears the classic playlist's selected row (`PLAYLIST_SELECT`) |
| 0.5.9 | v0.5.9 (29bc396) | a stacked classic playlist stretches down to fill the view in 29-pixel steps |
| 0.5.10 | v0.5.10 (4fe4754) | a classic playlist stretched to fill the view reaches its bottom; its grip sizes nothing then |
| 0.5.11 | v0.5.11 (f95b6a2) | a classic playlist sized apart still fills the view once the windows stack |
| 0.5.12 | v0.5.12 (1d3c1d4) | `Presentation.skinListFont`: a classic playlist spells its rows in the skin's TEXT.BMP letters |
| 0.5.13 | v0.5.13 (3a0fa9d) | classic playlist text at Winamp's 12-pixel em; `HintedFont` draws text hinted, one bit a pixel, as Windows does |
| 0.5.14 | v0.5.14 (138b2fc) | `Presentation.listRowExtra`: taller classic playlist rows |
| 0.5.15 | v0.5.15 (af1f00d) | host actions carry `ActionFrom`: the sender's rect and the pressed point |
| 0.5.16 | v0.5.16 (ae5f9e2) | under touch, a press beside a classic control takes the nearest one; the playlist grip takes its whole corner and a finger beside it |
| 0.5.17 | v0.5.17 (03b8f99) | `pressControls` and `setPointerPrecise`: a magnifier can list a held press's controls and steer it like a mouse |
| 0.5.18 | v0.5.18 (c95216b) | a modern playlist's status bar buttons fill the bar edge to edge over the skin's own status bar picture; centered and right-aligned text starts on a whole pixel; a raised window apart draws on top |
| 0.6.0 | v0.6.0 (98e6eef) | `classicSwitches` and `setClassicPlaylistSelection`: a host keeps a classic skin's time, equalizer auto, vis mode and playlist selection in step; a long press on a classic playlist row sends `PLAYLIST_MENU` with the row |
| 0.7.0 | v0.7.0 (2f43935) | `setClassicRowMarks`, `setPointerModifiers` and `setClassicShades`: a classic playlist shows a host's row marks and picks rows with Ctrl and Shift (`PLAYLIST_SELECTION`), and a host can turn window shades off |
| 0.7.1 | v0.7.1 (ff3136a) | a classic equalizer opens above the playlist, so the playlist stays last and keeps filling the view |
| 0.7.2 | v0.7.2 (a27a38d) | a classic main window's close and minimize buttons send `CLOSE` and `MINIMIZE` to the host |
| 0.7.3 | v0.7.3 (18b2440) | a press made precise (`setPointerPrecise`) and steered onto another control is let go as a click on that control |
| 0.10.4 | v0.10.4 (d3f32c6) | classic text, the equalizer graph and a modern skin's EQ curve land on Winamp's pixels, a modern skin's text is drawn smoothed; a classic skin can take the bitmaps it leaves out from a base skin under `wasabi-base/` |
| 1.0.0 | v1.0.0 | incremental redraw (`changedWindows`), `playlistVersion`, track album art (`albumArt` + `decoderName` + `AlbumArtLayer` + `DrawCmd.Pixels.stable`), dynamic containers (`openDynamicWindow`, `closeWindowById`, `windowContentRect`), classic ML/Video holders and dynamic `gen.bmp` frames, MAKI wheel/key/region/layout APIs, and `TOGGLE`/`windowOpen` alignment |
| 1.3.0 | v1.3.0 (888407d) | player ratings and changes through MAKI and JNI, including the test player |
| 1.3.1 | v1.3.1 (9d67e80) | faster skin drawing and script dispatch, paired with Studio 0.2.1 for native MAKI |

The version catalog selects the active library. Keep any local development builds separate when packaging a release.
