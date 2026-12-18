// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import org.junit.Assert.assertEquals
import org.junit.Test

class MeterClockTest {
    @Test
    fun keepsTimeAtCommonRefreshRates() {
        for (hz in listOf(60, 90, 120)) {
            for (stereo in listOf(true, false)) {
                val clock = MeterClock()
                val steps =
                    (0..hz * 2).map {
                        clock.step(1_000_000_000L + it * 1_000_000_000L / hz, stereo)
                    }
                assertEquals(if (stereo) 120 else 60, steps.drop(1).count { it > 0 })
                assertEquals(2000L, steps.drop(1).sum())
            }
        }
    }

    @Test
    fun skipsMissedFramesAndRespondsToTabChanges() {
        val clock = MeterClock()

        fun step(
            ms: Long,
            stereo: Boolean = true,
        ) = clock.step(ms * 1_000_000, stereo)
        assertEquals(33L, step(1000))
        assertEquals(0L, step(1008))
        assertEquals(183L, step(1183))
        assertEquals(0L, step(1191))
        assertEquals(17L, step(1200))
        assertEquals(8L, step(1208, false))
        assertEquals(0L, step(1225, false))
        assertEquals(25L, step(1233))
    }
}
