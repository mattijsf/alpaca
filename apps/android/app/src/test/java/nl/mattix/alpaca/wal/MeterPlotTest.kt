// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import nl.mattix.alpaca.core.model.Transport
import nl.mattix.alpaca.mobile.AlpacaTokens
import nl.mattix.alpaca.state.MeterHistory
import nl.mattix.alpaca.state.ScopeFrame
import nl.mattix.alpaca.ui.window.BIG_WINDOW
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = BIG_WINDOW)
class MeterPlotTest {
    @get:Rule
    val compose = createComposeRule()

    @Test
    fun remembersTheMeterWhenThePlayerPanelIsRecreated() {
        val page = mutableIntStateOf(1)
        compose.setContent {
            key(page.intValue) {
                WalScope(null, Transport.Stopped, "example", AlpacaTokens.Dark, Modifier.size(400.dp, 380.dp))
            }
        }
        for (mode in MeterView.entries) {
            compose.onNodeWithText(mode.name).performClick()
            compose.onNodeWithText(mode.name).assertIsSelected()
        }
        compose.runOnIdle { page.intValue++ }
        compose.onNodeWithText("Spectrogram").assertIsSelected()
    }

    @Test
    fun allViewsFitTheSlotAndCanInspectTheEndsOfAWrappedHistory() {
        val frame = ScopeFrame().apply { sampleRate = 48000 }
        frame.db[43] = -12f
        frame.meter.stereo = true
        frame.meter.leftPeak = -6f
        frame.meter.rightPeak = -12f
        frame.meter.correlation = -0.75f
        val history = MeterHistory()
        repeat(MeterHistory.ROWS + 10) {
            frame.endSample += 2400
            history.append(frame)
        }
        for (height in listOf(160, 272, 436)) {
            val bitmap = Bitmap.createBitmap(432, height + 100, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            canvas.translate(8f, 50f)
            val plot = MeterPlot(AlpacaTokens.Dark, 416f, height.toFloat(), 1f)
            for (mode in MeterView.entries) {
                bitmap.eraseColor(0)
                plot.draw(canvas, mode, frame, history, false, null)
                plot.draw(canvas, mode, frame, history, true, Offset(-20f, -20f))
                plot.draw(canvas, mode, frame, history, true, Offset(500f, 500f))
                assertEquals(0, bitmap.getPixel(216, 45))
                assertEquals(0, bitmap.getPixel(216, height + 55))
                assertNotEquals(0, bitmap.getPixel(216, height))
            }
        }
    }
}
