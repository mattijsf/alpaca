// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import nl.mattix.alpaca.state.ScopeAnalysis

/** Follow display timestamps without rounding each interval or replaying missed frames. */
internal class MeterClock {
    private var last = -1L
    private var next = 0L
    private var period = 0L

    /** Zero skips this vsync. The audio reader needs the real elapsed time, including stalls. */
    fun step(
        now: Long,
        fast: Boolean,
    ): Long {
        val interval = if (fast) LIVE_NS else 2 * LIVE_NS
        if (period != interval) {
            period = interval
            next = now
        }
        if (now + TOLERANCE_NS < next) return 0L
        next = if (now - next >= period - TOLERANCE_NS) now + period else next + period
        val elapsed = if (last < 0L) ScopeAnalysis.FRAME_MS else now / NS_PER_MS - last / NS_PER_MS
        last = now
        return elapsed
    }

    private companion object {
        const val LIVE_NS = 1_000_000_000L / 60
        const val NS_PER_MS = 1_000_000L
        const val TOLERANCE_NS = NS_PER_MS / 2
    }
}
