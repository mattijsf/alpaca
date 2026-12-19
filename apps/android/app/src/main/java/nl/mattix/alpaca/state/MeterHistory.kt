// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import kotlin.math.roundToInt

/** Ten seconds of displayed measurements. Owned by the display thread, independent of plot size.
 * One row every 50 ms, with a shared timeline for the level trace and log-frequency spectrogram.
 */
internal class MeterHistory {
    val peak = FloatArray(ROWS) { ScopeFrame.FLOOR }
    val rms = FloatArray(ROWS) { ScopeFrame.FLOOR }
    val bins = Array(ROWS) { ByteArray(ScopeFrame.COLUMNS) }
    var sequence = 0L
        private set
    var size = 0
        private set
    private var lastSample = 0L
    private var remainder = 0L
    private var rate = 0
    private var stereo = false

    /** Age zero is the most recent row. */
    fun row(age: Int): Int = ((sequence - 1 + ROWS - age) % ROWS).toInt()

    fun level(
        age: Int,
        column: Int,
    ): Float = ScopeFrame.FLOOR + (bins[row(age)][column].toInt() and 0xff) * 0.5f

    /** Follow the audible sample clock. A discontinuity starts a fresh chart instead of joining
     * unrelated passages after a hold, a seek or a source switch.
     */
    fun append(frame: ScopeFrame) {
        val meter = frame.meter
        val delta = frame.endSample - lastSample
        lastSample = frame.endSample
        val step = frame.sampleRate * STEP_MS
        val gap = delta < 0 || delta * 1000 >= 2 * step
        val formatChanged = rate != frame.sampleRate || stereo != meter.stereo
        if (size == 0 || formatChanged || gap) {
            size = 0
            remainder = 0
            rate = frame.sampleRate
            stereo = meter.stereo
        } else {
            remainder += delta * 1000
            if (remainder < step) return
            remainder -= step
            // A slow frame can cross two row boundaries. Hold the preceding reading for one
            // slot so ten seconds stays ten seconds even at less than 20 display frames/s.
            if (remainder >= step) {
                val previous = row(0)
                advance()
                peak[row(0)] = peak[previous]
                rms[row(0)] = rms[previous]
                bins[previous].copyInto(bins[row(0)])
                remainder -= step
            }
        }
        advance()
        val index = row(0)
        peak[index] = meter.peak
        rms[index] = meter.rms
        val dst = bins[index]
        for (i in dst.indices) {
            dst[i] = ((frame.db[i] - ScopeFrame.FLOOR) * 2f).roundToInt().coerceIn(0, 180).toByte()
        }
    }

    private fun advance() {
        sequence++
        size = minOf(size + 1, ROWS)
    }

    companion object {
        const val STEP_MS = 50L
        const val ROWS = 201
    }
}
