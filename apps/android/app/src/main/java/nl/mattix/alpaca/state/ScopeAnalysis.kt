// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.playback.AudioTap
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.roundToInt

/** One reusable frame of PCM measurements. dBFS uses full-scale peak as 0 dB. */
internal class ScopeFrame(
    val meter: MeterReading = MeterReading(),
) {
    var pendingMs = 0L
    val spectrumInput = FloatArray(ScopeAnalysis.N)
    var spanMs = SPAN_MS
    val wave = FloatArray(WAVE_POINTS)
    val db = FloatArray(COLUMNS) { FLOOR }
    val hold = FloatArray(COLUMNS) { FLOOR }
    var sampleRate = 0
    var endSample = 0L
    val levelSamples get() = (sampleRate / 20).coerceIn(1, ScopeAnalysis.N)
    val peak get() = meter.monoPeak
    val rms get() = meter.monoRms

    fun frequency(column: Int): Float = LOW_HZ * RATIO.pow(column.toFloat() / (COLUMNS - 1))

    companion object {
        const val FLOOR = -90f
        const val LOW_HZ = 20f
        const val RATIO = 1000f
        const val COLUMNS = 512
        const val WAVE_POINTS = 1024
        const val SPAN_MS = 20
    }
}

/** Follow the output clock while a scope holder is on screen.
 * Cache the logarithmic bin mapping at each format change. A column covers all its bins
 * so narrow high-frequency tones are retained. The periodic Hann has coherent gain 0.5. */
internal class ScopeAnalysis(
    private val tap: AudioTap,
) {
    private val fallback = SmoothTapReader(tap, FRAME_MS)
    private val trace = ScopeWaveform()
    private val fft = Fft(N)
    private val side = FloatArray(N)
    private val pcm = FloatArray(N)
    private val hann = FloatArray(N) { (0.5 - 0.5 * cos(2 * PI * it / N)).toFloat() }
    private val magnitude = FloatArray(N / 2)
    private val center = FloatArray(ScopeFrame.COLUMNS)
    private val lows = IntArray(ScopeFrame.COLUMNS)
    private val highs = IntArray(ScopeFrame.COLUMNS)
    private val peaks = FloatArray(ScopeFrame.COLUMNS)
    private var rate = 0
    private var sinceTransformMs = 0L
    private var lastPlaybackSample = -1L

    fun read(
        frame: ScopeFrame,
        elapsedMs: Long,
        previous: ScopeFrame? = null,
        presentAtNanos: Long = 0L,
    ): Boolean {
        val hz = tap.sampleRateHz
        if (hz <= 0) return false
        if (hz != rate) configure(frame, hz)
        if (!capture(frame, elapsedMs, presentAtNanos)) return false
        frame.sampleRate = rate
        val difference = side.takeIf { tap.readSideAt(frame.endSample, it) }
        frame.meter.measure(pcm, difference, tap.peaks, window = frame.levelSamples)
        trace.update(frame, pcm)
        sinceTransformMs += elapsedMs
        if (previous?.sampleRate == hz && sinceTransformMs < FRAME_MS) {
            frame.pendingMs = sinceTransformMs
            previous.db.copyInto(frame.db)
            previous.hold.copyInto(frame.hold)
        } else {
            transform(frame, sinceTransformMs)
        }
        return true
    }

    private fun capture(
        frame: ScopeFrame,
        elapsedMs: Long,
        presentAtNanos: Long,
    ): Boolean {
        val heard = tap.playbackSample
        if (heard < 0) return captureUntimed(frame, elapsedMs)
        val remaining = (presentAtNanos - System.nanoTime()).coerceIn(0L, MAX_LEAD_NS)
        val written = tap.writtenSamples
        frame.endSample = minOf(written, heard + remaining * rate / SECOND_NS)
        if (frame.endSample == lastPlaybackSample || !tap.readAt(frame.endSample, pcm)) return false
        lastPlaybackSample = frame.endSample
        // A Hann window weights its midpoint most. Center it on the output when enough
        // audio is already buffered. The waveform and both channels end at the output.
        val fftEnd = minOf(written, frame.endSample + N / 2)
        if (fftEnd == frame.endSample || !tap.readAt(fftEnd, frame.spectrumInput)) pcm.copyInto(frame.spectrumInput)
        return true
    }

    private fun captureUntimed(
        frame: ScopeFrame,
        elapsedMs: Long,
    ): Boolean {
        // Once locked, never jump back to the guessed delay when playback stalls.
        if (lastPlaybackSample >= 0L || !fallback.read(pcm, elapsedMs)) return false
        frame.endSample = fallback.readPos
        pcm.copyInto(frame.spectrumInput)
        return true
    }

    /** Complete the FFT from the captured samples, even if the tap has moved or been flushed. */
    fun completeHeld(source: ScopeFrame): ScopeFrame {
        val frame = ScopeFrame(source.meter)
        frame.sampleRate = source.sampleRate
        frame.endSample = source.endSample
        frame.spanMs = source.spanMs
        source.wave.copyInto(frame.wave)
        source.spectrumInput.copyInto(frame.spectrumInput)
        configure(frame, frame.sampleRate)
        source.hold.copyInto(peaks)
        transform(frame, source.pendingMs)
        return frame
    }

    private fun transform(
        frame: ScopeFrame,
        elapsedMs: Long,
    ) {
        sinceTransformMs = 0L
        frame.pendingMs = 0L
        for (i in pcm.indices) pcm[i] = frame.spectrumInput[i] * hann[i]
        fft.magnitudes(pcm, magnitude)
        spectrum(frame, elapsedMs)
    }

    private fun configure(
        frame: ScopeFrame,
        hz: Int,
    ) {
        rate = hz
        lastPlaybackSample = -1L
        peaks.fill(ScopeFrame.FLOOR)
        for (i in center.indices) center[i] = frame.frequency(i) * N / rate
        for (i in center.indices) {
            val prev = center[maxOf(0, i - 1)]
            val next = center[minOf(i + 1, center.lastIndex)]
            lows[i] = ((prev + center[i]) / 2).roundToInt().coerceAtLeast(1)
            highs[i] = ((center[i] + next) / 2).roundToInt().coerceAtMost(magnitude.size)
        }
    }

    private fun spectrum(
        frame: ScopeFrame,
        elapsedMs: Long,
    ) {
        val decay = DECAY_DB_S * elapsedMs / SECOND_MS
        for (i in center.indices) {
            val bin = center[i].toInt()
            var value = 0f
            if (bin in 0 until magnitude.lastIndex) {
                val frac = center[i] - bin
                value = magnitude[bin] * (1f - frac) + magnitude[bin + 1] * frac
            }
            for (b in lows[i] until highs[i]) value = maxOf(value, magnitude[b])
            val level = amplitudeDb(value * 2f)
            frame.db[i] = level
            peaks[i] = maxOf(level, peaks[i] - decay)
            frame.hold[i] = peaks[i]
        }
    }

    companion object {
        const val N = 8192
        const val FRAME_MS = 33L
        private const val SECOND_NS = 1_000_000_000L
        private const val MAX_LEAD_NS = SECOND_NS / 30
        private const val SECOND_MS = 1000L
        private const val DECAY_DB_S = 14f
    }
}
