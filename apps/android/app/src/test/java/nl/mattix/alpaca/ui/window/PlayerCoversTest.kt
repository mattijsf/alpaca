// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import nl.mattix.alpaca.core.model.Track
import nl.mattix.walkit.AlbumArt
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PlayerCoversTest {
    private val songs = List(4) { Track("id$it", "Band", "Song $it", 5_000, uri = "source:$it") }
    private val images = List(4) { AlbumArt(1, 1, intArrayOf(it)) }
    private val frames = mutableListOf<AlbumArt?>()
    private val loads = mutableListOf<Pair<Int, Boolean>>()

    private fun CoverRequest.index(current: Boolean): Int = location.substringAfter(':').toInt().also { loads += it to current }

    @Test
    fun onePreparedCoverSwapsImmediatelyAndMetadataChangesLeaveItAlone() =
        runTest {
            val art = PlayerCovers(backgroundScope, { key, current -> images[key.index(current)] }, frames::add)
            art.update(songs[0], songs[3])
            advanceTimeBy(300)
            assertEquals(listOf(0 to true, 3 to false), loads)
            assertEquals(listOf(images[0]), frames)
            art.update(songs[0].copy(bitrateKbps = 320), songs[3])
            art.update(songs[3], songs[2])
            assertEquals(listOf(images[0], images[3]), frames)
            assertEquals(2, loads.size)
            advanceTimeBy(300)
            assertEquals(listOf(0 to true, 3 to false, 2 to false), loads)
        }

    @Test
    fun nextDuringDownloadUsesTheSameRequestAndDoesNotShowFallback() =
        runTest {
            val art =
                PlayerCovers(backgroundScope, { key, current ->
                    val index = key.index(current)
                    if (index == 1) delay(400)
                    images[index]
                }, frames::add)
            art.update(songs[0], songs[1])
            advanceTimeBy(250)
            art.update(songs[1], null)
            assertEquals(listOf(images[0]), frames)
            advanceTimeBy(500)
            assertEquals(listOf(images[0], images[1]), frames)
            assertEquals(listOf(0 to true, 1 to false), loads)
        }

    @Test
    fun rapidUnexpectedSkipsCannotPublishAnOldPictureOrItsTimeout() =
        runTest {
            val art =
                PlayerCovers(backgroundScope, { key, current ->
                    val index = key.index(current)
                    if (index == 1) withContext(NonCancellable) { delay(3_000) }
                    if (index == 2) delay(200)
                    images[index]
                }, frames::add)
            art.update(songs[0], songs[3])
            art.update(songs[1], null)
            advanceTimeBy(10)
            art.update(songs[2], null)
            assertEquals(listOf(images[0]), frames)
            advanceTimeBy(4_000)
            assertEquals(listOf(images[0], images[2]), frames)
            assertEquals(listOf(0 to true, 1 to true, 2 to true), loads)
        }

    @Test
    fun missingPreviewRetriesWithPlayerMetadataAndEmptyQueueClearsRightAway() =
        runTest {
            val art =
                PlayerCovers(backgroundScope, { key, current ->
                    images[key.index(current)].takeIf { current }
                }, frames::add)
            art.update(songs[0], songs[1])
            advanceTimeBy(250)
            art.update(songs[1], null)
            assertEquals(listOf(0 to true, 1 to false, 1 to true), loads)
            assertEquals(listOf(images[0], images[1]), frames)
            art.update(null, null)
            assertNull(frames.last())
        }

    @Test
    fun wrongAlbumIsRetiredOnAStalledRequestAndAnActualMissClearsIt() =
        runTest {
            val art =
                PlayerCovers(backgroundScope, { key, current ->
                    val index = key.index(current)
                    if (index == 1) delay(3_000)
                    images[index].takeUnless { index == 2 }
                }, frames::add)
            art.update(songs[0], null)
            art.update(songs[1], null)
            advanceTimeBy(1_600)
            assertNull(frames.last())
            advanceTimeBy(1_400)
            runCurrent()
            assertEquals(images[1], frames.last())
            art.update(songs[2], null)
            assertEquals(listOf(images[0], null, images[1], null), frames)
        }
}
