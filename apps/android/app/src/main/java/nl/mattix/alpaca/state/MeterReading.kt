// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.playback.PeakReading
import kotlin.math.abs
import kotlin.math.log10
import kotlin.math.sqrt

internal fun amplitudeDb(value: Float): Float =
    if (value > 0f) (20f * log10(value)).coerceAtLeast(ScopeFrame.FLOOR) else ScopeFrame.FLOOR

/** Post-rack sample levels. Side is positive on the right, mid points up on the phase plot.
 * Correlation is the normalized channel dot product. It is undefined with either channel silent.
 */
internal class MeterReading {
    var stereo = false
    var leftPeak = ScopeFrame.FLOOR
    var rightPeak = ScopeFrame.FLOOR
    var leftRms = ScopeFrame.FLOOR
    var rightRms = ScopeFrame.FLOOR
    var rms = ScopeFrame.FLOOR
    var fieldPeak = ScopeFrame.FLOOR
    var monoPeak = ScopeFrame.FLOOR
    var monoRms = ScopeFrame.FLOOR
    var correlation = Float.NaN
    var gainDb = 0f
    var clipped = false
    val peak get() = maxOf(leftPeak, rightPeak)
    val crest get() = if (rms > ScopeFrame.FLOOR) peak - rms else Float.NaN

    // Interleaved x/y, chronological, ready to draw at any density. No FFT window applied.
    val field = FloatArray(2 * ScopeAnalysis.N)

    fun measure(
        mid: FloatArray,
        side: FloatArray?,
        output: PeakReading,
        now: Long = System.nanoTime(),
        window: Int = mid.size,
    ) {
        stereo = side != null
        gainDb = output.holdingDb
        clipped = output.clippedAtNanos != 0L && now - output.clippedAtNanos in 0 until CLIP_HOLD_NS
        // Preserve the full phase trail but keep an old transient out of the live numbers.
        val start = mid.size - window
        val trailPeak = trail(mid, side, start)
        var ll = 0.0
        var rr = 0.0
        var lr = 0.0
        var mp = 0f
        var lp = 0f
        var rp = 0f
        for (i in start until mid.size) {
            val m = mid[i]
            val s = side?.get(i) ?: 0f
            val l = m - s
            val r = m + s
            ll += l * l
            rr += r * r
            lr += l * r
            mp = maxOf(mp, abs(m))
            lp = maxOf(lp, abs(l))
            rp = maxOf(rp, abs(r))
            field[2 * i] = s
            field[2 * i + 1] = -m
        }
        monoPeak = amplitudeDb(mp)
        // M = (L + R) / 2. Reuse the same sums used for channel correlation.
        monoRms = amplitudeDb(sqrt((ll + rr + 2 * lr).coerceAtLeast(0.0) / (4 * window)).toFloat())
        fieldPeak = amplitudeDb(maxOf(trailPeak, lp, rp))
        leftPeak = amplitudeDb(lp)
        rightPeak = amplitudeDb(rp)
        leftRms = amplitudeDb(sqrt(ll / window).toFloat())
        rightRms = amplitudeDb(sqrt(rr / window).toFloat())
        rms = amplitudeDb(sqrt((ll + rr) / (2 * window)).toFloat())
        correlation =
            if (stereo && minOf(leftRms, rightRms) > ScopeFrame.FLOOR) {
                (lr / sqrt(ll * rr)).toFloat().coerceIn(-1f, 1f)
            } else {
                Float.NaN
            }
    }

    private fun trail(
        mid: FloatArray,
        side: FloatArray?,
        count: Int,
    ): Float {
        var peak = 0f
        for (i in 0 until count) {
            val m = mid[i]
            val s = side?.get(i) ?: 0f
            field[2 * i] = s
            field[2 * i + 1] = -m
            // max(|M-S|, |M+S|) = |M| + |S|. Keep the older points inside the graticule.
            peak = maxOf(peak, abs(m) + abs(s))
        }
        return peak
    }

    private companion object {
        const val CLIP_HOLD_NS = 2_000_000_000L
    }
}
