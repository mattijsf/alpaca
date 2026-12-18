// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.playback.PcmRingBuffer
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ScopeTimingTest {
    @Test
    fun spectrumCentersOnPlaybackAndNeverFeedsFutureSamplesToTheWaveform() {
        val tap = PcmRingBuffer { 0L }
        tap.onFormatChanged(48000)
        val signal = FloatArray(24000)
        signal[12000] = 1f
        tap.write(signal, signal.size, signal)
        val analysis = ScopeAnalysis(tap)
        val frame = ScopeFrame()

        fun readAt(position: Long): Float {
            tap.reportAhead(signal.size - position)
            assertTrue(analysis.read(frame, 33))
            assertEquals(position, frame.endSample)
            return frame.db.max()
        }
        val early = readAt(12000 - ScopeAnalysis.N / 4L)
        assertEquals(0f, frame.wave.max(), 0f)
        assertEquals(ScopeFrame.FLOOR, frame.meter.peak, 0f)
        val onTime = readAt(12001)
        assertEquals(1f, frame.wave.last(), 0f)
        assertEquals(-1f, frame.meter.field.last(), 0f)
        val late = readAt(12000 + ScopeAnalysis.N / 4L)
        assertEquals(6.02f, onTime - early, 0.01f)
        assertEquals(6.02f, onTime - late, 0.01f)
    }

    @Test
    fun waveformCoversAnOverrunAndKeepsBothPolaritiesAtHighRates() {
        for (rate in listOf(44100, 48000, 96000, 192000)) {
            val trace = ScopeWaveform()
            val frame = ScopeFrame().apply { sampleRate = rate }
            val pcm = FloatArray(ScopeAnalysis.N)
            frame.endSample = 24000L
            trace.update(frame, pcm)
            assertEquals(20, frame.spanMs)
            val delta = rate / 30
            frame.endSample += delta
            pcm[pcm.size - delta] = 0.95f
            pcm[pcm.size - delta + 1] = -0.75f
            trace.update(frame, pcm)
            assertEquals(40, frame.spanMs)
            assertEquals(0.95f, frame.wave.max(), 0f)
            assertEquals(-0.75f, frame.wave.min(), 0f)
            frame.endSample += pcm.size - 1
            trace.update(frame, pcm)
            assertTrue(frame.spanMs >= 40)
        }
    }

    @Test
    fun interveningTickUsesFreshWaveformAndHoldsTheOriginalCenteredSpectrum() {
        var time = 0L
        val tap = PcmRingBuffer { time }
        tap.onFormatChanged(48000)
        val signal = FloatArray(30000)
        signal.fill(0.75f, 15100, 15148)
        signal[17000] = 0.9f
        tap.write(signal, signal.size, signal)
        tap.reportAhead(15000)
        val analysis = ScopeAnalysis(tap)
        val first = ScopeFrame()
        val second = ScopeFrame()
        assertTrue(analysis.read(first, 33))
        time += 17_000_000L
        assertTrue(analysis.read(second, 17, first))
        assertEquals(17L, second.pendingMs)
        assertTrue(second.wave.max() > 0.7f)
        assertEquals(0f, first.wave.max(), 0f)
        val reference = ScopeFrame()
        assertTrue(ScopeAnalysis(tap).read(reference, 17))
        tap.write(FloatArray(300000), 300000)
        val held = ScopeAnalysis(tap).completeHeld(second)
        assertArrayEquals(reference.db, held.db, 0f)
        assertArrayEquals(second.wave, held.wave, 0f)
    }

    @Test
    fun liveBalanceAndPhaseFollowAChannelChangeWhileTheOldTrailFades() {
        val tap = PcmRingBuffer { 0L }
        tap.onFormatChanged(48000)
        val mix = FloatArray(24000) { if (it < 21600) 0.75f else 0f }
        val difference = FloatArray(24000) { if (it < 21600) 0f else 0.25f }
        tap.write(mix, mix.size, difference)
        tap.reportAhead(0)
        val frame = ScopeFrame()
        assertTrue(ScopeAnalysis(tap).read(frame, 17))
        assertEquals(2400, frame.levelSamples)
        assertEquals(-1f, frame.meter.correlation, 0.0001f)
        assertEquals(-12.04f, frame.meter.peak, 0.01f)
        assertEquals(-2.50f, frame.meter.fieldPeak, 0.01f)
        assertEquals(-0.75f, frame.meter.field[1], 0f)
        assertEquals(0.25f, frame.meter.field[frame.meter.field.size - 2], 0f)
    }

    @Test
    fun drainsWithoutFallingBackToOldAudio() {
        var time = 0L
        val tap = PcmRingBuffer { time }
        tap.onFormatChanged(48000)
        tap.write(FloatArray(48000), 48000)
        tap.reportAhead(960)
        val analysis = ScopeAnalysis(tap)
        val frame = ScopeFrame()
        assertTrue(analysis.read(frame, 33))
        time += 40_000_000L
        assertTrue(analysis.read(frame, 40))
        assertEquals(48000L, frame.endSample)
        assertFalse(analysis.read(frame, 17))
        time += 3_000_000_000L
        assertFalse(analysis.read(frame, 17))
    }
}
