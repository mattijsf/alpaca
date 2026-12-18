// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.playback.PcmRingBuffer
import nl.mattix.alpaca.core.playback.PeakReading
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

class MeterReadingTest {
    private val signal = FloatArray(ScopeAnalysis.N) { (0.5 * sin(it * PI / 32)).toFloat() }
    private val zero = FloatArray(signal.size)

    @Test
    fun phaseAndLevelsDoNotDependOnTheMonoMixSurviving() {
        val frame = ScopeFrame()
        val tap = PcmRingBuffer(nanoTime = { 0L })
        tap.onFormatChanged(48000)
        // The newest decoded window is silent. Both planes must use the earlier audible window.
        tap.write(zero, signal.size, signal)
        tap.write(zero, signal.size, zero)
        tap.reportAhead(signal.size.toLong())
        tap.holdAhead()
        assertTrue(ScopeAnalysis(tap).read(frame, 33))
        assertEquals(ScopeFrame.FLOOR, frame.peak, 0f)
        with(frame.meter) {
            assertTrue(stereo)
            assertEquals(-1f, correlation, 0.0001f)
            assertEquals(-6.02f, leftPeak, 0.02f)
            assertEquals(-9.03f, rightRms, 0.02f)
            assertEquals(3.01f, crest, 0.02f)
            assertEquals(0.5f, field[32], 0.001f)
            assertEquals(0f, field[33], 0.001f)
        }
    }

    @Test
    fun alignedQuadratureAndOneSidedChannelsHaveDifferentReadings() {
        val meter = MeterReading()
        meter.measure(signal, zero, PeakReading.NONE)
        assertEquals(1f, meter.correlation, 0.0001f)
        assertEquals(-0.5f, meter.field[33], 0.001f)
        val quadrature = FloatArray(signal.size) { (0.5 * cos(it * PI / 32)).toFloat() }
        meter.measure(signal, quadrature, PeakReading.NONE)
        assertEquals(0f, meter.correlation, 0.0001f)
        meter.measure(signal, signal, PeakReading.NONE)
        assertEquals(ScopeFrame.FLOOR, meter.leftRms, 0f)
        assertEquals(0f, meter.rightPeak, 0.001f)
        assertTrue(meter.correlation.isNaN())
        meter.measure(signal, null, PeakReading.NONE)
        assertFalse(meter.stereo)
        assertTrue(meter.correlation.isNaN())
        assertEquals(-9.03f, meter.rms, 0.02f)
        meter.measure(zero, zero, PeakReading.NONE)
        assertTrue(meter.correlation.isNaN())
        assertTrue(meter.crest.isNaN())
    }

    @Test
    fun fullScaleDoesNotImplyClippingAndRealClipExpires() {
        val meter = MeterReading()
        meter.measure(signal, signal, PeakReading.NONE)
        assertFalse(meter.clipped)
        val output = PeakReading(-3.2f, 10L)
        meter.measure(signal, zero, output, 100L)
        assertTrue(meter.clipped)
        assertEquals(-3.2f, meter.gainDb, 0f)
        meter.measure(signal, zero, output, 2_000_000_010L)
        assertFalse(meter.clipped)
    }

    @Test
    fun bothHistoryViewsShareTimeAndWrapWithoutLeakingThePreviousFormat() {
        val history = MeterHistory()
        val frame = ScopeFrame().apply { sampleRate = 48000 }

        fun advance(ms: Int) {
            frame.endSample += frame.sampleRate * ms / 1000
            history.append(frame)
        }
        frame.db[120] = -21f
        frame.meter.leftPeak = -2f
        advance(33)
        frame.db[120] = -6f
        frame.meter.leftPeak = -4f
        advance(33)
        assertEquals(1, history.size)
        advance(17)
        assertEquals(2, history.size)
        assertEquals(-2f, history.peak[history.row(1)], 0f)
        assertEquals(-21f, history.level(1, 120), 0f)
        assertEquals(-6f, history.level(0, 120), 0f)
        repeat(MeterHistory.ROWS) { advance(50) }
        assertEquals(MeterHistory.ROWS, history.size)
        assertEquals(-6f, history.level(MeterHistory.ROWS - 1, 120), 0f)
        advance(400)
        assertEquals(1, history.size)
        advance(50)
        assertEquals(2, history.size)
        repeat(5) { advance(80) }
        assertEquals(10, history.size)
        frame.sampleRate = 96000
        advance(33)
        assertEquals(1, history.size)
    }
}
