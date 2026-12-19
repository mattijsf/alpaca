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
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class FolioTest {
    private var now = 1000L
    private val files = ZipSkinFiles(File("../../../mobile/skins/Alpaca Folio.wal"))
    private val host = WalHost(files, ApplicationProvider.getApplicationContext<Application>().cacheDir)
    private val track =
        FakePlayer().apply {
            title = "Song"
            lengthMs = 240000
            clock = { now }
            play()
        }
    private val rt = SkinRuntime(files, host, track, clock = { now })
    private val fitting = WalFitting(host = host)
    private var box = WalFit(1296, 2580, 3f, false)
    private var base = 0

    @Before
    fun load() {
        rt.load()
        base = WalFitting.baseWOf(rt)
        rt.displayCommand("alpaca.scope.ready")
        fit(432, 860)
    }

    @After
    fun close() {
        rt.close()
    }

    private fun fit(
        w: Int,
        h: Int,
    ) {
        box = WalFit(w * 3, h * 3, 3f, w > h)
        fitting.apply(rt, box, base)
        tick()
    }

    private fun tick(ms: Long = 400) {
        now += ms
        rt.tick()
        rt.ensureLayout()
    }

    private fun info(id: String) = checkNotNull(rt.objectInfo(id))

    private fun rect(id: String) = info(id).stackRect

    private fun layout() = fitting.layout(rt, box, base, rt.stackSize, rt.drawnSize, rt.windowOpen, true)

    private fun tap(
        id: String,
        ms: Long = 400,
    ) {
        val r = rect(id)
        val x = if (id == "vinyl") r.right - 20 else r.left + r.width / 2
        val y = r.top + r.height / 2
        rt.pointerDown(x, y)
        rt.pointerUp(x, y)
        tick(ms)
    }

    @Test
    fun recordControlsPlaybackAndSleeveStaysRegisteredAcrossTracks() {
        val sleeve = rect("album")
        val disc = rect("vinyl")
        tap("vinyl")
        tick()
        assertEquals(Player.Status.PAUSED, track.status)
        assertTrue(rect("vinyl").right < disc.right)
        tap("vinyl")
        tick()
        assertEquals(Player.Status.PLAYING, track.status)
        assertEquals(disc, rect("vinyl"))
        tap("enlarge", 150)
        assertTrue(rect("album").width in (sleeve.width + 1)..367)
        tick()
        val larger = rect("album")
        assertEquals(Rect(32, 72, 368, 368), larger)
        repeat(5) {
            track.title = "An unusually long track name with a very long subtitle, movement $it"
            track.albumArt = AlbumArt(1, 1, intArrayOf(0xff000000.toInt() + it))
            tick(70)
            assertEquals(larger, rect("album"))
            val pixels =
                rt
                    .drawWindows()
                    .single()
                    .second
                    .filterIsInstance<DrawCmd.Pixels>()
                    .single { it.stable }
            assertEquals(track.albumArt!!.argb.single(), pixels.argb.single())
        }
        tap("enlarge")
        assertEquals(sleeve, rect("album"))
    }

    @Test
    fun seekPreviewsTheDestinationAndLeavesPlaybackControlsUsable() {
        val seek = rect("seek")
        val y = seek.top + 22
        val x = seek.left + 296
        rt.pointerDown(seek.left + 30, y)
        rt.pointerMove(x, y)
        tick(60)
        assertTrue(info("preview").visible)
        assertTrue(rect("preview").bottom < seek.top)
        assertTrue(
            rt
                .drawWindows()
                .single()
                .second
                .filterIsInstance<DrawCmd.Text>()
                .any { it.text == "3:00" },
        )
        rt.pointerUp(x, y)
        tick()
        assertTrue(!info("preview").visible)
        assertTrue(track.positionMs in 179000..181000)
        tap("time.swap")
        assertTrue(info("remaining").visible)
        tap("level.swap")
        assertTrue(info("balance").visible)
        tap("balance.swap")
        assertTrue(info("level").visible)
        tap("shuffle")
        tap("repeat")
        assertTrue(track.shuffle && track.repeat)
    }

    @Test
    fun anEmptySleeveBrowsesMusicAndARealTrackNamedAlpacaStillPlays() {
        track.stop()
        track.title = ""
        tick()
        assertTrue(info("empty").visible)
        tap("enlarge")
        assertEquals(rect("alpaca.library.inline"), layout().libraryRect)
        track.title = "Alpaca"
        tick()
        tap("tab.player")
        assertTrue(info("details").visible)
        tap("vinyl")
        assertEquals(Player.Status.PLAYING, track.status)
    }

    @Test
    fun expandedAndSplitPagesKeepTheirNativePanelsAndPlayer() {
        val stage = rect("stage")
        val full = Rect(0, 60, 432, 662)
        val player = layout()
        assertTrue(player.portrait && !player.filled)
        val paper = checkNotNull(player.listPalette).window
        assertEquals(0xfff6f3eb.toInt(), paper.toArgb())
        assertEquals(Rect(0, 0, 432, 860), player.fileInfoRect)
        val logo = checkNotNull(player.fileInfoSkin?.brand)
        assertEquals(rect("brand").width * 3, logo.width)
        assertEquals(rect("brand").height * 3, logo.height)
        assertEquals(logo.width, logo.height)
        tap("tab.library")
        assertEquals(full, layout().libraryRect)
        assertTrue(info("mini").visible)
        tap("collapse")
        assertEquals(stage, layout().libraryRect)
        assertTrue(info("deck").visible)
        tap("tab.queue")
        assertEquals(stage, layout().queueRect)
        assertEquals(paper, layout().listPalette?.window)
        tap("expand")
        assertEquals(full, layout().queueRect)
        assertEquals(paper, layout().listPalette?.window)
        tap("mini.back")
        tap("format.dsp")
        val rack = layout()
        assertEquals(full, rack.rackRect)
        assertNull(rack.queueRect)
        assertEquals(0x183dcd, checkNotNull(rack.rackSkin).palette.accent.toArgb() and 0xffffff)
        assertEquals(28 * 3, rack.rackSkin.cap?.width)
        assertEquals(rack.rackSkin.palette, rack.listPalette)
        tap("collapse")
        fit(432, 584)
        assertEquals(Rect(0, 60, 432, 160), layout().rackRect)
        fit(780, 584)
        assertTrue(info("brand").visible)
        assertTrue(rect("brand").right < rect("views").left)
        assertTrue(rect("views").right < rect("menu").left)
        assertEquals(rect("header").width, rect("views").left + rect("views").right)
        assertEquals(Rect(0, 60, 348, 524), layout().rackRect)
        fit(1000, 584)
        assertEquals(Rect(0, 60, 568, 524), layout().rackRect)
        assertTrue(rect("deck").left == rect("stage").right)
        tap("index.queue")
        assertEquals(rect("stage"), layout().queueRect)
    }

    @Test
    fun metersAndVisualizerShareTheStageAndReleaseItOnExit() {
        val stage = rect("stage")
        tap("vu.meters")
        assertEquals(stage, layout().scopeRect)
        tap("tab.queue")
        assertNull(layout().scopeRect)
        assertTrue(rt.routeVisualizer(true))
        tick()
        assertEquals(stage, layout().visRect)
        assertNull(layout().queueRect)
        rt.routeVisualizer(false)
        tick()
        assertEquals(stage, layout().scopeRect)
        tap("source.art")
        assertNull(layout().scopeRect)
        assertNull(layout().visRect)
    }
}
