// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PackArtworkTest {
    private val old = "https://example.test/old"
    private val fresh = "https://example.test/new"

    @Test
    fun restoredQueueCanRecoverMissingArtwork() =
        runTest {
            assertEquals(fresh, loadPackArtwork(null, null, { fresh }) { it })
            assertNull(loadPackArtwork(null, null, { null }) { it })
        }

    @Test
    fun knownArtworkAvoidsMetadataCalls() =
        runTest {
            assertEquals(old, loadPackArtwork(old, null, { error("unexpected lookup") }) { it })
            assertEquals(fresh, loadPackArtwork(null, fresh, { error("unexpected lookup") }) { it })
        }

    @Test
    fun staleAddressesAreTriedOnceBeforeRefreshing() =
        runTest {
            val tried = mutableListOf<String>()
            val image =
                loadPackArtwork(old, old, { fresh }) { url ->
                    tried += url
                    url.takeIf { it == fresh }
                }
            assertEquals(listOf(old, fresh), tried)
            assertEquals(fresh, image)
        }

    @Test
    fun insecureAndRepeatedUrlsAreIgnored() =
        runTest {
            var requests = 0
            val result =
                loadPackArtwork<String>("http://example.test/old", old, { old }) {
                    requests++
                    null
                }
            assertNull(result)
            assertEquals(1, requests)
        }
}
