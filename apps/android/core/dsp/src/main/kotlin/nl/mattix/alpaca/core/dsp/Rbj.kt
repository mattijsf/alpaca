// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.core.dsp

import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.cosh
import kotlin.math.exp
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * Biquad coefficients computed in double precision: both the Audio EQ Cookbook (RBJ) shapes
 * and Martin Vicanek's Nyquist-matched second-order designs (`design = "matched"`) for
 * `lowpass`, `highpass`, and `peaking`.
 */
internal object Rbj {
    private const val TWO_PI_D = 2 * Math.PI
    private const val NYQUIST_FRACTION = 0.49
    private const val MIN_Q = 0.05
    private const val SHELF_DB = 40.0
    private const val GAIN_DB_DIV = 20.0
    private const val FLAT_DB_EPSILON = 1e-6f
    private const val DEN_EPSILON = 1e-18
    private const val KIND_MASK = 0xff
    private const val DESIGN_SHIFT = 8
    private val GAIN_KINDS = setOf(BiquadKind.PEAKING, BiquadKind.LOWSHELF, BiquadKind.HIGHSHELF)
    private val MATCHED_KINDS = setOf(BiquadKind.LOWPASS, BiquadKind.HIGHPASS, BiquadKind.PEAKING)

    /**
     * Writes the five coefficients (`b0 b1 b2 a1 a2`), normalized by `a0`, into [state] at [base].
     * [spec] packs [BiquadKind.ordinal] in the low byte and the `matched` design flag in bit 8.
     */
    fun coefficients(
        state: FloatArray,
        base: Int,
        spec: Int,
        frequency: Float,
        q: Float,
        gainDb: Float,
        sampleRate: Int,
    ) {
        val kind = BiquadKind.entries[spec and KIND_MASK]
        val matched = (spec ushr DESIGN_SHIFT) != 0

        // Exact unity short-circuit for flat peaking/shelf bands.
        if (kind in GAIN_KINDS && abs(gainDb) < FLAT_DB_EPSILON) {
            state[base] = 1f
            state[base + 1] = 0f
            state[base + 2] = 0f
            state[base + 3] = 0f
            state[base + 4] = 0f
            return
        }

        if (matched && kind in MATCHED_KINDS) {
            matchedCoefficients(state, base, kind, frequency, q, gainDb, sampleRate)
            return
        }

        val w = TWO_PI_D * frequency.toDouble().coerceIn(1.0, sampleRate * NYQUIST_FRACTION) / sampleRate
        val alpha = sin(w) / (2.0 * q.toDouble().coerceAtLeast(MIN_Q))
        val cosine = cos(w)
        val amplitude = 10.0.pow(gainDb.toDouble() / SHELF_DB)
        val (b, a) = shape(kind, alpha, cosine, amplitude)
        val a0 = a[0]
        state[base] = (b[0] / a0).toFloat()
        state[base + 1] = (b[1] / a0).toFloat()
        state[base + 2] = (b[2] / a0).toFloat()
        state[base + 3] = (a[1] / a0).toFloat()
        state[base + 4] = (a[2] / a0).toFloat()
    }

    /** Impulse-invariant pole placement for a second-order matched digital filter (Vicanek 2016). */
    private fun matchedPoles(
        w0: Double,
        qPole: Double,
    ): Pair<Double, Double> {
        val inv2q = 1.0 / (2.0 * qPole)
        val e = exp(-w0 * inv2q)
        val a1 =
            if (inv2q <= 1.0) {
                -2.0 * e * cos(sqrt((1.0 - inv2q * inv2q).coerceAtLeast(0.0)) * w0)
            } else {
                -2.0 * e * cosh(sqrt((inv2q * inv2q - 1.0).coerceAtLeast(0.0)) * w0)
            }
        return a1 to (e * e)
    }

    /** Recovers minimum-phase `(b0, b1, b2)` from squared basis weights `(B0, B1, B2)`. */
    private fun matchedNumerator(
        b0Sq: Double,
        b1Sq: Double,
        b2Weight: Double,
    ): Triple<Double, Double, Double> {
        val sb0 = sqrt(b0Sq.coerceAtLeast(0.0))
        val sb1 = sqrt(b1Sq.coerceAtLeast(0.0))
        val w = 0.5 * (sb0 + sb1)
        val b1 = 0.5 * (sb0 - sb1)
        val sd = sqrt((w * w + b2Weight).coerceAtLeast(0.0))
        return Triple(0.5 * (w + sd), b1, 0.5 * (w - sd))
    }

    /** Martin Vicanek's Nyquist-matched coefficients eliminating bilinear frequency cramping. */
    @Suppress("LongParameterList")
    private fun matchedCoefficients(
        state: FloatArray,
        base: Int,
        kind: BiquadKind,
        frequency: Float,
        q: Float,
        gainDb: Float,
        sampleRate: Int,
    ) {
        val rate = sampleRate.toDouble()
        val w0 = TWO_PI_D * frequency.toDouble().coerceIn(1.0, rate * NYQUIST_FRACTION) / rate
        val safeQ = q.toDouble().coerceAtLeast(MIN_Q)
        val sinHalf = sin(w0 * 0.5)
        val phi1 = sinHalf * sinHalf
        val phi0 = 1.0 - phi1
        val phi2 = 4.0 * phi0 * phi1

        when (kind) {
            BiquadKind.PEAKING -> {
                matchedPeaking(state, base, w0, safeQ, gainDb, phi0, phi1, phi2)
            }

            BiquadKind.LOWPASS -> {
                matchedLowpass(state, base, w0, safeQ, phi0, phi1, phi2)
            }

            else -> {
                matchedHighpass(state, base, w0, safeQ, phi0, phi1, phi2)
            }
        }
    }

    @Suppress("LongParameterList")
    private fun matchedPeaking(
        state: FloatArray,
        base: Int,
        w0: Double,
        q: Double,
        gainDb: Float,
        phi0: Double,
        phi1: Double,
        phi2: Double,
    ) {
        val cut = gainDb < 0f
        val gain = 10.0.pow(abs(gainDb).toDouble() / GAIN_DB_DIV)
        val amp = sqrt(gain)
        val (a1, a2) = matchedPoles(w0, amp * q)
        val a0Sq = (1.0 + a1 + a2).let { it * it }
        val a1Sq = (1.0 - a1 + a2).let { it * it }
        val a2W = -4.0 * a2
        val pi = Math.PI
        val diff = (w0 * w0 - pi * pi).let { it * it }
        val numTerm = (amp * pi * w0 / q).let { it * it }
        val denTerm = (pi * w0 / (amp * q)).let { it * it }
        val mag2Nyq = (diff + numTerm) / (diff + denTerm)
        val b0Sq = a0Sq
        val b1Sq = a1Sq * mag2Nyq
        val denW0 = a0Sq * phi0 + a1Sq * phi1 + a2W * phi2
        val b2W = (gain * gain * denW0 - b0Sq * phi0 - b1Sq * phi1) / phi2.coerceAtLeast(DEN_EPSILON)
        val (b0, b1, b2) = matchedNumerator(b0Sq, b1Sq, b2W)
        if (cut) {
            val inv = 1.0 / b0.coerceAtLeast(DEN_EPSILON)
            writeCoeffs(state, base, inv, a1 * inv, a2 * inv, b1 * inv, b2 * inv)
        } else {
            writeCoeffs(state, base, b0, b1, b2, a1, a2)
        }
    }

    @Suppress("LongParameterList")
    private fun matchedLowpass(
        state: FloatArray,
        base: Int,
        w0: Double,
        q: Double,
        phi0: Double,
        phi1: Double,
        phi2: Double,
    ) {
        val (a1, a2) = matchedPoles(w0, q)
        val a0Sq = (1.0 + a1 + a2).let { it * it }
        val a1Sq = (1.0 - a1 + a2).let { it * it }
        val a2W = -4.0 * a2
        val r = w0 / Math.PI
        val r2 = r * r
        val mag2Nyq = (r2 * r2) / ((1.0 - r2).let { it * it } + r2 / (q * q))
        val b0Sq = a0Sq
        val b1Sq = a1Sq * mag2Nyq
        val denW0 = a0Sq * phi0 + a1Sq * phi1 + a2W * phi2
        val b2W = (q * q * denW0 - b0Sq * phi0 - b1Sq * phi1) / phi2.coerceAtLeast(DEN_EPSILON)
        val (b0, b1, b2) = matchedNumerator(b0Sq, b1Sq, b2W)
        writeCoeffs(state, base, b0, b1, b2, a1, a2)
    }

    @Suppress("LongParameterList")
    private fun matchedHighpass(
        state: FloatArray,
        base: Int,
        w0: Double,
        q: Double,
        phi0: Double,
        phi1: Double,
        phi2: Double,
    ) {
        val (a1, a2) = matchedPoles(w0, q)
        val a0Sq = (1.0 + a1 + a2).let { it * it }
        val a1Sq = (1.0 - a1 + a2).let { it * it }
        val a2W = -4.0 * a2
        val denW0 = a0Sq * phi0 + a1Sq * phi1 + a2W * phi2
        val b0 = q * sqrt(denW0.coerceAtLeast(0.0)) / (4.0 * phi1).coerceAtLeast(DEN_EPSILON)
        writeCoeffs(state, base, b0, -2.0 * b0, b0, a1, a2)
    }

    @Suppress("LongParameterList")
    private fun writeCoeffs(
        state: FloatArray,
        base: Int,
        b0: Double,
        b1: Double,
        b2: Double,
        a1: Double,
        a2: Double,
    ) {
        state[base] = b0.toFloat()
        state[base + 1] = b1.toFloat()
        state[base + 2] = b2.toFloat()
        state[base + 3] = a1.toFloat()
        state[base + 4] = a2.toFloat()
    }

    @Suppress("LongMethod") // eight shapes, each the cookbook's algebra for it
    private fun shape(
        kind: BiquadKind,
        alpha: Double,
        cosine: Double,
        amplitude: Double,
    ): Pair<DoubleArray, DoubleArray> {
        val root = 2.0 * sqrt(amplitude) * alpha
        return when (kind) {
            BiquadKind.LOWPASS -> {
                doubleArrayOf((1 - cosine) / 2, 1 - cosine, (1 - cosine) / 2) to
                    doubleArrayOf(1 + alpha, -2 * cosine, 1 - alpha)
            }

            BiquadKind.HIGHPASS -> {
                doubleArrayOf((1 + cosine) / 2, -(1 + cosine), (1 + cosine) / 2) to
                    doubleArrayOf(1 + alpha, -2 * cosine, 1 - alpha)
            }

            BiquadKind.BANDPASS -> {
                doubleArrayOf(alpha, 0.0, -alpha) to doubleArrayOf(1 + alpha, -2 * cosine, 1 - alpha)
            }

            BiquadKind.NOTCH -> {
                doubleArrayOf(1.0, -2 * cosine, 1.0) to doubleArrayOf(1 + alpha, -2 * cosine, 1 - alpha)
            }

            BiquadKind.ALLPASS -> {
                doubleArrayOf(1 - alpha, -2 * cosine, 1 + alpha) to doubleArrayOf(1 + alpha, -2 * cosine, 1 - alpha)
            }

            BiquadKind.PEAKING -> {
                doubleArrayOf(1 + alpha * amplitude, -2 * cosine, 1 - alpha * amplitude) to
                    doubleArrayOf(1 + alpha / amplitude, -2 * cosine, 1 - alpha / amplitude)
            }

            BiquadKind.LOWSHELF -> {
                doubleArrayOf(
                    amplitude * ((amplitude + 1) - (amplitude - 1) * cosine + root),
                    2 * amplitude * ((amplitude - 1) - (amplitude + 1) * cosine),
                    amplitude * ((amplitude + 1) - (amplitude - 1) * cosine - root),
                ) to
                    doubleArrayOf(
                        (amplitude + 1) + (amplitude - 1) * cosine + root,
                        -2 * ((amplitude - 1) + (amplitude + 1) * cosine),
                        (amplitude + 1) + (amplitude - 1) * cosine - root,
                    )
            }

            BiquadKind.HIGHSHELF -> {
                doubleArrayOf(
                    amplitude * ((amplitude + 1) + (amplitude - 1) * cosine + root),
                    -2 * amplitude * ((amplitude - 1) + (amplitude + 1) * cosine),
                    amplitude * ((amplitude + 1) + (amplitude - 1) * cosine - root),
                ) to
                    doubleArrayOf(
                        (amplitude + 1) - (amplitude - 1) * cosine + root,
                        2 * ((amplitude - 1) - (amplitude + 1) * cosine),
                        (amplitude + 1) - (amplitude - 1) * cosine - root,
                    )
            }
        }
    }
}
