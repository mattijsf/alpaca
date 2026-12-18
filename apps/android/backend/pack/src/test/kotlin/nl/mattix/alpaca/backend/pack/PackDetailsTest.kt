// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.backend.pack

import nl.mattix.alpaca.core.packapi.PackAnswer
import nl.mattix.alpaca.core.packapi.PackPlaylist
import nl.mattix.alpaca.core.packapi.PackTrack
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PackDetailsTest {
    @Test
    fun acceptOnlyOneMatchingTrackAndNonblankTags() {
        val uri = "example:7"
        val row = PackTrack(uri, "Artist", "Song", 120000, uri)
        val answer =
            PackAnswer(tracks = listOf(row), playlists = listOf(PackPlaylist("album", "Record"), PackPlaylist("year", "")))
        assertEquals(mapOf("album" to "Record"), answer.detailsFor(uri)?.tags)
        assertNull(answer.detailsFor("example:8"))
        assertNull(answer.copy(tracks = listOf(row, row)).detailsFor(uri))
        assertNull(answer.copy(failed = true).detailsFor(uri))
        assertNull(PackAnswer().detailsFor(uri))
    }
}
