// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

/** Keep the trace contiguous even when a vsync is missed. Never replay a queue of old traces. */
internal class ScopeWaveform {
    private var lastEnd = 0L
    private var rate = 0
    private var span = ScopeFrame.SPAN_MS
    private var widenedAt = 0L

    fun update(
        frame: ScopeFrame,
        pcm: FloatArray,
    ) {
        val delta = frame.endSample - lastEnd
        val continuous = rate == frame.sampleRate && delta in 1..pcm.size.toLong()
        rate = frame.sampleRate
        val gap = if (continuous) delta.toInt() else 0
        // Avoid alternating between two time scales at 90 Hz (11/22 ms between draws).
        var needed = ScopeFrame.SPAN_MS
        while (samples(needed) < gap) needed *= 2
        if (!continuous || needed >= span || frame.endSample - widenedAt > rate / 2) {
            span = needed
            widenedAt = frame.endSample
        }
        val length = samples(span).coerceIn(2, pcm.size)
        frame.spanMs = (length * 1000 + rate / 2) / rate
        // Search only inside the overlap. Otherwise a trigger can leave an unseen transient
        // between the end of one displayed trace and the start of the next.
        val latest = pcm.size - length
        val first = (latest - minOf(samples(3), length - gap)).coerceAtLeast(0)
        var start = latest
        while (start > first && !(pcm[start - 1] <= 0f && pcm[start] > 0f)) start--
        if (start <= first) start = latest
        lastEnd = frame.endSample - (latest - start)
        if (length <= frame.wave.size) {
            interpolate(frame.wave, pcm, start, length)
        } else {
            envelope(frame.wave, pcm, start, length)
        }
    }

    private fun samples(ms: Int) = (rate.toLong() * ms / 1000).toInt()

    private fun interpolate(
        wave: FloatArray,
        pcm: FloatArray,
        start: Int,
        length: Int,
    ) {
        for (i in wave.indices) {
            val at = i.toFloat() * (length - 1) / wave.lastIndex
            val left = start + at.toInt()
            val frac = at - at.toInt()
            wave[i] = pcm[left] * (1f - frac) + pcm[minOf(left + 1, pcm.lastIndex)] * frac
        }
    }

    /** At high sample rates or after a late frame retain both extrema, in time order. */
    private fun envelope(
        wave: FloatArray,
        pcm: FloatArray,
        start: Int,
        length: Int,
    ) {
        var from = start
        for (i in wave.indices step 2) {
            val until = start + (i + 2) * length / wave.size
            var low = from
            var high = from
            for (j in from + 1 until until) {
                if (pcm[j] < pcm[low]) low = j
                if (pcm[j] > pcm[high]) high = j
            }
            wave[i] = pcm[minOf(low, high)]
            wave[i + 1] = pcm[maxOf(low, high)]
            from = until
        }
    }
}
