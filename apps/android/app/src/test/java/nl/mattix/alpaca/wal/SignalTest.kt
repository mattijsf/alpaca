// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import android.app.Application
import androidx.compose.ui.graphics.toArgb
import androidx.test.core.app.ApplicationProvider
import nl.mattix.walkit.AlbumArt
import nl.mattix.walkit.DrawCmd
import nl.mattix.walkit.FakePlayer
import nl.mattix.walkit.Player
import nl.mattix.walkit.Rect
import nl.mattix.walkit.SkinRuntime
import nl.mattix.walkit.ZipSkinFiles
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SignalTest {
    @Test
    fun anchorsTitleAndArtistWhileAlbumAndDecoderDataArriveAndDisappear() {
        val files = ZipSkinFiles(File("../../../mobile/skins/Alpaca Signal.wal"))
        val host = WalHost(files, ApplicationProvider.getApplicationContext<Application>().cacheDir)
        val track =
            FakePlayer().apply {
                title = "Restored stream"
                bitrateKbps = 0
                sampleRateKhz = 0
            }
        val metadata = mutableMapOf("artist" to "Artist")
        val playback =
            object : Player by track {
                override val tags: Map<String, String> = metadata
            }
        var now = 1000L
        val rt = SkinRuntime(files, host, playback, clock = { now }).apply { load() }
        WalFitting(host = host).apply(rt, WalFit(960, 1900, 2.25f, false), WalFitting.baseWOf(rt))

        fun info(id: String) = checkNotNull(rt.objectInfo(id))

        fun tick(ms: Long) {
            now += ms
            rt.tick()
            rt.ensureLayout()
        }

        tick(300)
        val title = info("title").stackRect
        val artist = info("artist").stackRect

        fun checkRows(
            showArtist: Boolean,
            album: Boolean,
            format: Boolean,
        ) {
            for (ms in listOf(1L, 35L, 90L, 300L)) {
                tick(ms)
                assertEquals(title, info("title").stackRect)
                assertEquals(artist, info("artist").stackRect)
                assertEquals(showArtist, info("artist").visible)
                assertEquals(album, info("albumname").visible)
                assertEquals(format, info("stream.dsp").visible)
                val rows =
                    listOf("title", "artist", "albumname", "stream.details")
                        .map(::info)
                        .filter { it.visible }
                        .map { it.stackRect }
                assertTrue(rows.toString(), rows.zipWithNext().all { (a, b) -> a.top + a.height <= b.top })
                assertTrue(rows.last().top + rows.last().height <= info("headline").stackRect.top + 81)
            }
        }

        checkRows(true, false, false)
        track.status = Player.Status.PLAYING
        track.bitrateKbps = 320
        checkRows(true, false, true)
        metadata["album"] = "Live in Utrecht"
        rt.displayCommand("alpaca.metadata.changed")
        checkRows(true, true, true)
        val labels =
            rt
                .drawWindows()
                .single()
                .second
                .filterIsInstance<DrawCmd.Text>()
                .map { it.text }
        assertTrue(labels.toString(), "Live in Utrecht" in labels)
        assertTrue(labels.toString(), labels.any { "320 kbps" in it })
        for (row in listOf(title, artist, info("albumname").stackRect)) {
            val x = row.left + row.width / 2
            val y = row.top + row.height / 2
            rt.pointerDown(x, y)
            rt.pointerUp(x, y)
            assertTrue(info("deck").visible)
        }
        track.status = Player.Status.PAUSED
        checkRows(true, true, true)
        track.status = Player.Status.STOPPED
        track.bitrateKbps = 0
        checkRows(true, true, false)
        metadata.clear()
        track.title = "Filename"
        checkRows(false, false, false)
        track.title = "Tagged file"
        track.sampleRateKhz = 48
        checkRows(false, false, true)
        rt.close()
    }

    @Test
    fun artworkAndHeadlineStayCentredDuringRepeatedTitleChangesAndRotation() {
        val files = ZipSkinFiles(File("../../../mobile/skins/Alpaca Signal.wal"))
        val host = WalHost(files, ApplicationProvider.getApplicationContext<Application>().cacheDir)
        val track = FakePlayer()
        var now = 1000L
        val rt = SkinRuntime(files, host, track, clock = { now }).apply { load() }
        val fitting = WalFitting(host = host)
        val base = WalFitting.baseWOf(rt)

        fun tick(ms: Long) {
            now += ms
            rt.tick()
            rt.ensureLayout()
        }

        fun rect(id: String) = checkNotNull(rt.objectInfo(id)).stackRect

        val upright = WalFit(960, 1900, 2.25f, false)
        val landscape = WalFit(2040, 850, 2.25f, true)
        for (box in listOf(upright, landscape, upright)) {
            fitting.apply(rt, box, base)
            tick(300)
            val art = rect("album")
            val panel = rect("art")
            val headline = rect("headline")
            assertTrue(kotlin.math.abs(2 * (art.left - panel.left) + art.width - panel.width) <= 1)
            assertTrue(kotlin.math.abs(2 * (art.top - panel.top) + art.height - panel.height) <= 1)
            repeat(12) {
                track.title = "Track $it"
                track.albumArt = AlbumArt(1, 1, intArrayOf(0xff000000.toInt() + it))
                tick(35)
                assertEquals(art, rect("album"))
                assertEquals(headline.left, rect("headline").left)
                val covers =
                    rt
                        .drawWindows()
                        .single()
                        .second
                        .filterIsInstance<DrawCmd.Pixels>()
                        .filter { it.stable }
                assertEquals(2, covers.size)
                for (cover in covers) {
                    assertEquals(255, cover.alpha)
                    assertEquals(track.albumArt!!.argb.single(), cover.argb.single())
                }
                if (it % 3 == 2) {
                    tick(300)
                    assertEquals(art, rect("album"))
                    assertEquals(headline, rect("headline"))
                }
            }
        }
        rt.close()
    }

    @Test
    fun transparentControlsAndReleaseOnlyDragsUseTheRealPlayerState() {
        val files = ZipSkinFiles(File("../../../mobile/skins/Alpaca Signal.wal"))
        val host = WalHost(files, ApplicationProvider.getApplicationContext<Application>().cacheDir)
        val track = FakePlayer().apply { volume = 100 }
        var now = 1000L
        val rt = SkinRuntime(files, host, track, clock = { now }).apply { load() }
        rt.displayCommand("alpaca.scope.ready")

        fun info(id: String) = checkNotNull(rt.objectInfo(id))

        fun tick() {
            now += 350
            rt.tick()
            rt.ensureLayout()
        }

        fun corner(id: String) {
            val r = info(id).stackRect
            rt.pointerDown(r.left + 2, r.top + 2)
            rt.pointerUp(r.left + 2, r.top + 2)
            tick()
        }

        tick()
        assertNull(rt.visRect)
        corner("shuffle")
        assertTrue(track.shuffle)
        corner("repeat")
        assertTrue(track.repeat)
        val dial = info("sound").stackRect
        val x = dial.left + dial.width / 2
        val y = dial.top + dial.height / 2
        val needle = info("pointer").stackRect
        rt.pointerDown(x, y)
        rt.pointerUp(x, y + 18)
        tick()
        assertEquals(64, track.volume)
        assertTrue(needle != info("pointer").stackRect)
        assertTrue(!info("tools").visible)
        rt.pointerDown(x, y)
        rt.pointerMove(x, y - 10)
        assertEquals(84, track.volume)
        rt.pointerUp(x, y - 18)
        tick()
        assertEquals(100, track.volume)
        assertTrue(!info("tools").visible)
        corner("options.volume")
        assertTrue(info("tools").visible)
        corner("dismiss")
        corner("tab.queue")
        assertTrue(info("alpaca.queue.inline").visible)
        assertEquals(432, info("ribbon").stackRect.width)
        corner("tab.eq")
        assertTrue(info("rack.host").visible)
        assertTrue(!info("bank").visible)
        corner("tab.library")
        assertTrue(info("alpaca.library.inline").visible)
        assertTrue(!info("native.ml").visible)
        assertTrue(info("full.library").visible)
        rt.close()
    }

    @Test
    fun switchesTheNativeVisualizerAndDisplaysTheRealStream() {
        val files = ZipSkinFiles(File("../../../mobile/skins/Alpaca Signal.wal"))
        val host = WalHost(files, ApplicationProvider.getApplicationContext<Application>().cacheDir)
        val track =
            FakePlayer().apply {
                title = "Song"
                decoderName = "flac"
                sampleRateKhz = 44
                bitrateKbps = 947
                status = Player.Status.PLAYING
                volume = 100
            }
        val playback =
            object : Player by track {
                override val tags = mapOf("alpaca.sample_rate_hz" to "44100", "title" to "Song")

                override fun vu() = 25 to 128
            }
        var now = 1000L
        val rt = SkinRuntime(files, host, playback, clock = { now }).apply { load() }
        val fitting = WalFitting(host = host)
        val base = WalFitting.baseWOf(rt)

        fun tick() {
            now += 60
            rt.tick()
            rt.ensureLayout()
        }

        fun tap(name: String) {
            val r = checkNotNull(rt.objectInfo(name)).stackRect
            val x = r.left + r.width / 2
            val y = r.top + r.height / 2
            rt.pointerDown(x, y)
            rt.pointerUp(x, y)
            tick()
        }

        tick()
        assertNull(rt.visRect)
        assertTrue(checkNotNull(rt.objectInfo("art")).visible)
        rt.displayCommand("alpaca.scope.ready")
        tap("source.vis")
        for (box in listOf(WalFit(960, 1900, 2.25f, false), WalFit(720, 1000, 2f, false))) {
            fitting.apply(rt, box, base)
            tick()
            val h = rt.stackSize.second
            val stage = Rect(8, 54, 416, h - 424)
            assertEquals(stage, rt.visRect)
            val lines =
                rt
                    .drawWindows()
                    .single()
                    .second
                    .filterIsInstance<DrawCmd.Text>()
                    .map { it.text }
            assertTrue(lines.toString(), lines.any { "44.1 kHz" in it })
            assertTrue(checkNotNull(rt.objectInfo("meter.live")).stackRect.width in 205..215)
            tap("source.scope")
            assertNull(rt.visRect)
            assertTrue(!checkNotNull(rt.objectInfo("scope.basic")).visible)
            assertEquals(stage, fitting.layout(rt, box, base, rt.stackSize, rt.drawnSize, rt.windowOpen, true).scopeRect)
            tap("source.art")
            assertNull(rt.visRect)
            val art = checkNotNull(rt.objectInfo("album")).stackRect
            assertEquals(art.width, art.height)
            tap("source.vis")
            assertEquals(stage, rt.visRect)

            fun layout() = fitting.layout(rt, box, base, rt.stackSize, rt.drawnSize, rt.windowOpen, true)

            checkChrome(h, ::layout)
            checkPlayerShortcuts(rt, stage, ::tap)
            assertNull(rt.objectInfo("star1"))
            assertNull(rt.objectInfo("ratings"))
            assertEquals(76, checkNotNull(rt.objectInfo("shuffle")).stackRect.width)
            tap("source.tracks")
            assertEquals(Rect(0, 50, 432, h - 416), layout().queueRect)
            tap("source.effects")
            assertEquals(Rect(0, 50, 432, h - 416), layout().rackRect)
            tap("tab.queue")
            assertTrue(rt.routeVisualizer(true))
            tick()
            assertEquals(stage, layout().visRect)
            assertNull(layout().queueRect)
            assertTrue(!rt.routeVisualizer(false))
            assertTrue(checkNotNull(rt.objectInfo("player.effects")).visible)
            tap("source.vis")
            now += 300
            tick()
            tap("stream.dsp")
            now += 300
            tick()
            assertNull(layout().visRect)
            assertNull(rt.objectInfo("page.graphic"))
            checkPages(rt, h, ::layout, ::tap)
            tap("tab.now")
            assertEquals(stage, rt.visRect)
            checkVolume(rt, track, ::tap)
        }
        val landscape = WalFit(2040, 850, 2.25f, true)
        fitting.apply(rt, landscape, base)
        tick()
        assertEquals(1200 to 500, rt.stackSize)
        assertEquals(Rect(8, 54, 752, 442), rt.visRect)
        tap("tab.eq")
        assertNull(rt.visRect)
        val split = fitting.layout(rt, landscape, base, rt.stackSize, rt.drawnSize, rt.windowOpen, false)
        assertEquals(Rect(0, 46, 1200, 380), split.rackRect)
        assertNull(split.queueRect)
        tap("tab.now")
        assertTrue(rt.visRect != null)
        track.status = Player.Status.PAUSED
        tick()
        assertTrue(!checkNotNull(rt.objectInfo("meter.live")).visible)
        tap("time.swap")
        tap("source.tracks")
        tap("tab.eq")
        val kept = rt.savedSettings()
        rt.close()
        val restored = SkinRuntime(files, host, playback, clock = { now })
        restored.restoreSettings(kept)
        restored.load()
        restored.ensureLayout()
        assertTrue(checkNotNull(restored.objectInfo("mixer")).visible)
        assertEquals(3, kept.ints["signal/display"])
        assertEquals(1, kept.ints["signal/remaining"])
        assertNull(restored.visRect)
        restored.close()
    }

    private fun checkVolume(
        rt: SkinRuntime,
        track: FakePlayer,
        tap: (String) -> Unit,
    ) {
        tap("sound")
        val images =
            rt
                .drawWindows()
                .single()
                .second
                .filterIsInstance<DrawCmd.Image>()
                .map { it.bitmap.file }
        assertTrue("img/pan.rail.png" in images)
        assertTrue(images.none { "crossfade" in it })
        tap("dismiss")
        tap("louder")
        assertEquals(105, track.volume)
        tap("softer")
        assertEquals(100, track.volume)
    }

    private fun checkChrome(
        h: Int,
        layout: () -> WalLayout,
    ) {
        assertNull(layout().rackRect)
        assertEquals(Rect(0, 0, 432, h), layout().fileInfoRect)
        val chrome = checkNotNull(layout().fileInfoSkin)
        val scale = if (layout().scale > 2f) 3 else 2
        assertEquals(432 * scale, chrome.face.width)
        assertEquals(112 * scale, chrome.active?.width)
        assertEquals(36 * scale, chrome.close?.width)
        assertTrue(chrome === layout().fileInfoSkin)
    }

    private fun checkPages(
        rt: SkinRuntime,
        h: Int,
        layout: () -> WalLayout,
        tap: (String) -> Unit,
    ) {
        val rack = layout()
        assertEquals(Rect(0, 46, 432, h - 186), rack.rackRect)
        assertEquals(0xff893c, checkNotNull(rack.rackSkin).palette.accent.toArgb() and 0xffffff)
        val scale = if (rack.scale > 2f) 3 else 2
        assertEquals(432 * scale, rack.rackSkin.face?.width)
        assertEquals(26 * scale, rack.rackSkin.cap?.width)
        assertTrue(rack.rackSkin === layout().rackSkin)
        assertNull(rack.libraryRect)
        assertNull(rack.visRect)
        tap("tab.queue")
        assertEquals(Rect(0, 0, 432, h - 140), layout().queueRect)
        assertEquals(rack.rackSkin.palette, layout().listPalette)
        assertNull(layout().rackRect)
        tap("tab.eq")
        assertEquals(rack.rackRect, layout().rackRect)
        tap("tab.library")
        assertEquals(Rect(0, 0, 432, h - 140), layout().libraryRect)
        assertNull(layout().queueRect)
        assertNull(rt.visRect)
    }

    private fun checkPlayerShortcuts(
        rt: SkinRuntime,
        stage: Rect,
        tap: (String) -> Unit,
    ) {
        tap("time.swap")
        assertTrue(checkNotNull(rt.objectInfo("left")).visible)
        tap("time.swap")
        assertTrue(checkNotNull(rt.objectInfo("elapsed")).visible)
        tap("thumb.art")
        assertNull(rt.visRect)
        tap("album")
        tap("title")
        tap("meter.live")
        assertNull(rt.visRect)
        assertTrue(checkNotNull(rt.objectInfo("art")).visible)
        tap("source.vis")
        assertEquals(stage, rt.visRect)
    }
}
