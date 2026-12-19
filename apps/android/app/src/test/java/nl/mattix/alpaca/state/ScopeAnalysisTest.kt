// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.playback.PcmRingBuffer
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.PI
import kotlin.math.sin

class ScopeAnalysisTest {
    @Test
    fun intermediateStereoTickFreezesTheDisplayedAudioEvenIfTheTapMoves() {
        val tap = PcmRingBuffer()
        tap.onFormatChanged(48000)
        val audio = FloatArray(48000) { (0.4 * sin(0.000002 * it * it)).toFloat() }
        tap.write(audio, audio.size, audio)
        val live = ScopeAnalysis(tap)
        val reference = ScopeAnalysis(tap)
        val first = ScopeFrame()
        val second = ScopeFrame()
        val eager = ScopeFrame()
        assertTrue(live.read(first, 33))
        assertTrue(reference.read(eager, 33))
        tap.write(audio, 816, audio)
        assertTrue(live.read(second, 17, first))
        assertTrue(reference.read(eager, 17))
        assertEquals(17L, second.pendingMs)
        assertTrue(second.endSample > first.endSample)
        assertArrayEquals(eager.meter.field, second.meter.field, 0f)
        assertArrayEquals(first.db, second.db, 0f)

        tap.write(audio, 768, audio)
        val frozen = ScopeAnalysis(tap).completeHeld(second)
        assertEquals(0L, frozen.pendingMs)
        assertEquals(eager.endSample, frozen.endSample)
        assertArrayEquals(eager.wave, frozen.wave, 0f)
        assertArrayEquals(eager.db, frozen.db, 0f)
        assertArrayEquals(eager.hold, frozen.hold, 0f)
        assertTrue(live.read(first, 16, second))
        assertEquals(0L, first.pendingMs)
        assertTrue(reference.read(eager, 16))
        assertArrayEquals(eager.db, first.db, 0f)
    }

    @Test
    fun calibratedToneAndSilence() {
        val tap = PcmRingBuffer()
        val analysis = ScopeAnalysis(tap)
        val frame = ScopeFrame()
        for (rate in listOf(44100, 48000, 96000)) {
            tap.onFormatChanged(rate)
            val tone = FloatArray(rate * 2) { (0.5 * sin(2 * PI * it * 128 / ScopeAnalysis.N)).toFloat() }
            tap.write(tone, tone.size)
            assertTrue(analysis.read(frame, 33))
            assertEquals(-6.02f, frame.peak, 0.02f)
            assertEquals(-9.03f, frame.rms, 0.02f)
            val bin = frame.db.indices.maxBy { frame.db[it] }
            assertEquals(-6.02f, frame.db[bin], 0.1f)
            assertEquals(rate * 128f / ScopeAnalysis.N, frame.frequency(bin), rate * 0.00025f)
            assertTrue(frame.wave.max() > 0.49f)
        }
        tap.write(FloatArray(192000), 192000)
        assertTrue(analysis.read(frame, 33))
        assertTrue(frame.db.all { it == ScopeFrame.FLOOR })
        assertTrue(frame.hold.any { it > ScopeFrame.FLOOR })
        assertEquals(ScopeFrame.FLOOR, frame.rms)
    }
}
