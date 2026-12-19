// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.compose.ui.graphics.toArgb
import nl.mattix.alpaca.mobile.AlpacaTokens
import nl.mattix.alpaca.state.ScopeFrame
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35])
class ScopePlotTest {
    @Test
    fun plotKeepsHeaderAndDeckClearInTallAndShortViews() {
        for (height in listOf(160, 460)) {
            val bitmap = Bitmap.createBitmap(432, height + 350, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            canvas.translate(8f, 50f)
            val plot = ScopePlot(AlpacaTokens.Dark, 416f, height.toFloat(), 1f)
            val samples = ScopeFrame().apply { sampleRate = 48000 }
            plot.draw(canvas, samples, false, null)
            plot.draw(canvas, samples, true, 208f)
            assertEquals(0, bitmap.getPixel(216, 18))
            assertEquals(0, bitmap.getPixel(216, height + 65))
            assertEquals(AlpacaTokens.Dark.window.toArgb(), bitmap.getPixel(9, 51))
            assertNotEquals(0, bitmap.getPixel(216, height))
        }
    }
}
