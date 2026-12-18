// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.test.runTest
import nl.mattix.alpaca.backend.pack.PackDetails
import nl.mattix.alpaca.core.model.Track
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class TrackReleasesTest {
    @Test
    fun cachesPerExactUriAndReusesInFlightRequests() =
        runTest {
            var calls = 0
            val releases =
                PackReleases { uri ->
                    calls++
                    delay(100)
                    PackDetails(Track(uri, "Artist", "Title", 3000, uri = uri), mapOf("album" to "Album $calls"))
                }
            val player = async { releases.lookup("source:track:X") }
            val details = async { releases.lookup("source:track:X") }
            assertSame(player.await(), details.await())
            assertSame(player.await(), releases.lookup("source:track:X"))
            assertEquals(1, calls)
            assertEquals("Album 2", releases.lookup("source:track:x")?.tags?.get("album"))
            assertEquals("Album 3", releases.lookup("source:track:X", refresh = true)?.tags?.get("album"))
        }

    @Test
    fun olderPacksCanStillSupplyExactMembershipThroughAlbumPages() {
        val pages = PackReleases { null }
        val uri = "source:track:X"
        pages.remember(uri, TrackRelease("Live", 2007))
        pages.remember(uri, TrackRelease("Anthology"))
        pages.remember(uri.lowercase(), TrackRelease("Another song"))
        assertEquals(listOf(TrackRelease("Anthology"), TrackRelease("Live", 2007)), pages.albums(uri))
    }
}
