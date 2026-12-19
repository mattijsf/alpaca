// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import android.app.Application
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.IntRect
import androidx.test.core.app.ApplicationProvider
import nl.mattix.alpaca.core.model.TrackInfo
import nl.mattix.alpaca.mobile.AlpacaFileInfoDialog
import nl.mattix.alpaca.mobile.AlpacaMobileTheme
import nl.mattix.alpaca.mobile.AlpacaTokens
import nl.mattix.alpaca.mobile.FileInfoSourceVm
import nl.mattix.alpaca.mobile.FileInfoVm
import nl.mattix.alpaca.mobile.LocalFileInfoSkin
import nl.mattix.alpaca.state.WinampState
import nl.mattix.alpaca.ui.menu.AmpModals
import nl.mattix.alpaca.ui.window.BIG_WINDOW
import nl.mattix.walkit.FakePlayer
import nl.mattix.walkit.Rect
import nl.mattix.walkit.SkinRuntime
import nl.mattix.walkit.ZipSkinFiles
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = BIG_WINDOW)
class WalContentsTest {
    @get:Rule
    val compose = createComposeRule()

    @Test
    fun signalKeysWorkWithAPackAndNoNativeTagEditor() {
        val files = ZipSkinFiles(File("../../../mobile/skins/Alpaca Signal.wal"))
        val host = WalHost(files, ApplicationProvider.getApplicationContext<Application>().cacheDir)
        val runtime = SkinRuntime(files, host, FakePlayer()).apply { load() }
        val skin = checkNotNull(WalFileInfoSkin(host).resolve(runtime, runtime.colorTheme))
        val source =
            FileInfoSourceVm.fromLocation("example:track:7").copy(
                name = "My Music",
                outputSampleRate = 44100,
                outputChannels = 2,
            )
        val doc =
            FileInfoVm(
                location = "example:track:7",
                source = source,
                tags = mapOf("title" to "Song", "album" to "Record", "year" to "2022"),
            )
        var dismissed = false
        compose.setContent {
            AlpacaMobileTheme(darkTheme = true) {
                CompositionLocalProvider(LocalFileInfoSkin provides skin) {
                    AlpacaFileInfoDialog(location = doc.location, fallback = doc, inline = true) { dismissed = true }
                }
            }
        }
        compose.onNodeWithText("My Music").assertExists()
        compose.onNodeWithText("Local File").assertDoesNotExist()
        compose.onNodeWithTag("info.Album").assertExists()
        compose.onNodeWithText("AUDIO").performClick()
        compose.onNodeWithTag("info.PCM output").assertExists()
        compose.onNodeWithText("DETAILS").performClick()
        compose.onNodeWithTag("info.Year").assertExists()
        compose.onNodeWithTag("info.close").performClick()
        compose.runOnIdle { assertTrue(dismissed) }
    }

    @Test
    fun fileInfoUsesTheSlotInThePlayerWindow() {
        val surface = FakeWalSurface()
        val state = WinampState()
        val fit = WalFit(900, 1600, 2f, false)
        val frame =
            stackOf(400, 680, 2f)(fit).copy(
                fileInfoRect = Rect(10, 20, 380, 640),
                listPalette = AlpacaTokens.Dark,
            )
        val placed = WalPlacement.of(IntRect(0, 0, 900, 1600), frame, 3)
        val parts = partsFor(surface, state)
        val drag = WalDrag { _, _ -> }
        compose.setContent {
            Box(Modifier.fillMaxSize().testTag("screen")) {
                WalContents(parts, state, frame, placed, drag, { _, _ -> }, {})
                AmpModals(state, anchorBounds = { IntRect.Zero }, inlineInfo = true)
            }
        }
        compose.mainClock.autoAdvance = false
        compose.runOnIdle { state.trackInfo = TrackInfo("Test title", listOf(TrackInfo.Line("Title", "Test title"))) }
        Snapshot.sendApplyNotifications()
        compose.mainClock.advanceTimeBy(110)
        val entering = compose.onNodeWithTag("info.heading").fetchSemanticsNode().boundsInRoot
        assertTrue("The sheet enters from below", entering.top > 40f && entering.top < 1320f)
        compose.mainClock.advanceTimeBy(400)
        val info = compose.onNodeWithTag("info.heading").fetchSemanticsNode()
        assertSame(compose.onNodeWithTag("screen").fetchSemanticsNode().root, info.root)
        assertEquals(70f, info.boundsInRoot.left, 1f)
        assertEquals(40f, info.boundsInRoot.top, 1f)
        assertEquals(760f, info.boundsInRoot.width, 1f)
        compose.runOnIdle { state.trackInfo = null }
        Snapshot.sendApplyNotifications()
        compose.mainClock.advanceTimeBy(100)
        val exiting = compose.onNodeWithTag("info.heading").fetchSemanticsNode().boundsInRoot
        assertTrue("The sheet stays mounted until the exit finishes", exiting.top > 40f && exiting.top < 1320f)
        compose.mainClock.advanceTimeBy(300)
        compose.onNodeWithTag("info.heading").assertDoesNotExist()
    }
}
