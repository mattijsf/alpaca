// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import nl.mattix.alpaca.core.model.Track
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class InlineQueueTest {
    @Test
    fun playNextAccountsForRemovingAnEarlierEntry() {
        assertEquals(2, afterCurrent(0, 2))
        assertEquals(2, afterCurrent(2, 2))
        assertEquals(3, afterCurrent(5, 2))
    }

    @Test
    fun filteredResultsKeepQueuePositionsEvenForDuplicateSongs() {
        val tracks = listOf(Track("a", "Muse", "Intro", 60_000), Track("b", "B", "Prelude", 20_000))
        val queue = tracks + tracks
        assertNull(queueMatches(queue, " "))
        assertEquals(listOf(0, 2), queueMatches(queue, "mUSe"))
        assertEquals(listOf(1, 3), queueMatches(queue, " preLUde "))
        assertEquals(emptyList<Int>(), queueMatches(queue, "absent"))
    }
}
