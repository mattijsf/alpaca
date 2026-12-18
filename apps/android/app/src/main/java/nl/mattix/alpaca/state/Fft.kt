// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * Real-input radix-2 FFT, allocation-free after construction.
 * [size] must be a power of two.
 */
class Fft(
    val size: Int,
) {
    init {
        require(size > 0 && size and (size - 1) == 0) { "size must be a power of two" }
    }

    private val pairs = size / 2
    private val real = FloatArray(pairs)
    private val imag = FloatArray(pairs)
    private val order = IntArray(pairs) { Integer.reverse(it) ushr (32 - pairs.countTrailingZeroBits()) }
    private val cosTable = FloatArray(size / 2) { cos(-2.0 * Math.PI * it / size).toFloat() }
    private val sinTable = FloatArray(size / 2) { sin(-2.0 * Math.PI * it / size).toFloat() }

    /**
     * Computes magnitudes of the first size/2 bins from [samples] (size
     * elements), normalized so a full-scale sine reads ~1.0 in its bin.
     */
    fun magnitudes(
        samples: FloatArray,
        out: FloatArray,
    ) {
        // A single half-size complex transform gives both the even and odd real transforms.
        for (i in order.indices) {
            val src = 2 * order[i]
            real[i] = samples[src]
            imag[i] = samples[src + 1]
        }
        transform()
        // Split each bin and its reflected conjugate into even and odd components, then
        // apply the final butterfly. The factor 1/2 from splitting cancels the 2 in 2/N.
        val norm = 1f / size
        for (k in 0 until pairs) {
            val j = (pairs - k) and (pairs - 1)
            val evenReal = real[k] + real[j]
            val evenImag = imag[k] - imag[j]
            val oddReal = imag[k] + imag[j]
            val oddImag = real[j] - real[k]
            val x = evenReal + cosTable[k] * oddReal - sinTable[k] * oddImag
            val y = evenImag + sinTable[k] * oddReal + cosTable[k] * oddImag
            out[k] = sqrt(x * x + y * y) * norm
        }
    }

    private fun transform() {
        // butterflies
        var len = 2
        while (len <= pairs) {
            val half = len shr 1
            val step = size / len
            for (base in 0 until pairs step len) {
                var k = 0
                for (offset in 0 until half) {
                    val i1 = base + offset
                    val i2 = i1 + half
                    val wr = cosTable[k]
                    val wi = sinTable[k]
                    val tr = real[i2] * wr - imag[i2] * wi
                    val ti = real[i2] * wi + imag[i2] * wr
                    real[i2] = real[i1] - tr
                    imag[i2] = imag[i1] - ti
                    real[i1] += tr
                    imag[i1] += ti
                    k += step
                }
            }
            len = len shl 1
        }
    }
}
