// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import nl.mattix.alpaca.skin.BundledSkins
import nl.mattix.walkit.FakePlayer
import nl.mattix.walkit.Rect
import nl.mattix.walkit.SkinRuntime
import nl.mattix.walkit.SkinSetup
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit

/**
 * Presses in the classic main window's upper bezel (`y = 14..23`, just below the 14 px title bar)
 * drag the window instead of snapping via [nl.mattix.walkit.Presentation.touchSlop] to the song
 * ticker, while dragging inside the ticker box still scrolls the title and small corner buttons
 * keep their slop.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class ClassicTitleBezelTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val engines = ArrayList<WalEngine>()

    @After
    fun closeAll() = engines.forEach { it.close() }

    private fun startClassicEngine(): WalEngine {
        val file = WalBundled.fileOf(app, BundledSkins.BASE)
        val files = WalFiles.open(file, emptyMap())
        val host = WalHost(files, app.cacheDir)
        val player =
            FakePlayer().apply {
                title = "The Marquee Scrollers - A Song Title Long Enough To Scroll In The Ticker"
                lengthMs = 240_000
            }
        val engine = WalEngine("classic-bezel", host, classic = true) {}.also { engines += it }
        val started = CompletableFuture<Throwable?>()
        engine.start(onStart = { started.complete(it) }) {
            SkinRuntime(files, host, player, SkinSetup(hostActions = true)).apply { load() }
        }
        assertNull(started.get(5, TimeUnit.SECONDS))
        engine.fit(WalFit(widthPx = 1080, heightPx = 2100, density = 3f, sideways = false))
        awaitThat("classic frame is fitted") { engine.frame?.layout != null }
        return engine
    }

    private fun <T> onEngine(
        engine: WalEngine,
        read: (SkinRuntime) -> T,
    ): T {
        val out = CompletableFuture<T>()
        engine.post(publish = false) { out.complete(read(it)) }
        return out.get(5, TimeUnit.SECONDS)
    }

    private fun mainRect(engine: WalEngine): Rect = onEngine(engine) { rt -> rt.windowRect(checkNotNull(rt.mainWindow)) }

    private fun awaitThat(
        what: String,
        done: () -> Boolean,
    ) {
        repeat(500) {
            if (done()) return
            Thread.sleep(10)
        }
        fail(what)
    }

    @Test(timeout = 20_000)
    fun `dragging slightly below the classic main title bar moves the window instead of the song ticker`() {
        val engine = startClassicEngine()
        val initialSlop = onEngine(engine) { it.presentation.touchSlop }
        assertTrue("phone touch slop reaches across the 10 px bezel: $initialSlop", initialSlop >= 10)
        val before = mainRect(engine)

        // y = 18 is 4 px below the 14 px title bar, in the bezel directly above TitleText (117..267, 24..36)
        val grabX = before.left + 170
        val grabY = before.top + 18
        engine.pointerDown(grabX, grabY, seq = 7)
        assertEquals("touchSlop is restored right after pointerDown", initialSlop, onEngine(engine) { it.presentation.touchSlop })

        engine.pointerMove(grabX + 30, grabY + 45)
        engine.pointerUp(grabX + 30, grabY + 45)

        val moved = mainRect(engine)
        assertTrue(
            "expected main window to move from $before, got $moved",
            moved.left > before.left && moved.top > before.top,
        )

        // Pressing inside the LCD song-ticker box (y = 29) still grabs the ticker rather than moving the window
        val tickerX = moved.left + 170
        val tickerY = moved.top + 29
        engine.pointerDown(tickerX, tickerY, seq = 8)
        engine.pointerMove(tickerX - 25, tickerY + 12)
        engine.pointerUp(tickerX - 25, tickerY + 12)
        assertEquals("dragging the song ticker keeps the window still", moved, mainRect(engine))

        // Tapping 3 px below the Shade button (254..263, 3..13 -> y = 16) still reaches Shade
        val shadeX = moved.left + 258
        val shadeY = moved.top + 16
        engine.pointerDown(shadeX, shadeY, seq = 9)
        engine.pointerUp(shadeX, shadeY)
        assertEquals("main window shades to 14 px", 14, mainRect(engine).height)
    }

    @Test(timeout = 20_000)
    fun `in compact stack mode the upper bezel marks moveTarget while the song ticker does not`() {
        val engine = startClassicEngine()
        engine.fit(WalFit(widthPx = 825, heightPx = 348, density = 3f, sideways = false, compact = true))
        awaitThat("compact stack mode is applied") { onEngine(engine) { !it.presentation.freeWindows } }
        val main = mainRect(engine)

        engine.pointerDown(main.left + 170, main.top + 18, seq = 11)
        assertEquals("bezel press moves the compact stack", 11, onEngine(engine) { it.moveTarget })
        engine.pointerUp(main.left + 170, main.top + 18)

        engine.pointerDown(main.left + 170, main.top + 29, seq = 12)
        assertNull("song ticker press scrolls text instead of moving the stack", onEngine(engine) { it.moveTarget })
        engine.pointerUp(main.left + 170, main.top + 29)
    }
}
