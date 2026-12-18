// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.core.player

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import nl.mattix.alpaca.backend.mock.MockBackend
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.model.Transport
import nl.mattix.alpaca.core.playback.PlaybackBackend
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

/** A queue from a single pack that handles automatic advance but steps sequentially on Next. */
@OptIn(ExperimentalCoroutinesApi::class)
class PackShuffleTest {
    private fun row(id: String) = Track(id, "Artist", id, 2_000)

    @Test
    fun `a restored pack queue plays the displayed row then shuffles skips without resending the queue`() =
        runTest {
            val pack = MockBackend(emptyList(), backgroundScope)
            var queuesHanded = 0
            val sequential =
                object : PlaybackBackend by pack {
                    override fun setQueue(
                        tracks: List<Track>,
                        startIndex: Int,
                    ) {
                        queuesHanded++
                        pack.setQueue(tracks, startIndex)
                    }

                    override fun next() = error("this pack would always skip to the row below")

                    override fun previous() = error("this pack would always skip to the row above")
                }
            val phone = MixedQueueBackend.Lane({ false }, { MockBackend(emptyList(), backgroundScope) })
            val remote = MixedQueueBackend.Lane({ true }, { sequential }, nativeShuffleSteps = false)
            val tracks = List(590) { row("pack-$it") }
            val player = MixedQueueBackend(listOf(phone, remote), tracks, 52, backgroundScope, Random(7))
            player.setShuffle(true)
            player.setRepeat(true)
            val restoredNext = player.peekNext()
            assertEquals(Transport.Stopped, player.state.value.transport)
            player.play()
            runCurrent()
            assertEquals(52, player.state.value.currentIndex)
            player.pause()
            player.play()
            assertEquals(52, player.state.value.currentIndex)
            assertEquals(restoredNext, player.peekNext())
            val heard = mutableListOf(52)
            repeat(6) {
                val upcoming = player.peekNext()
                assertEquals(upcoming, player.peekNext())
                player.next()
                runCurrent()
                assertEquals(upcoming, player.state.value.currentTrack)
                val next = player.state.value.currentIndex
                assertTrue(next in tracks.indices)
                assertNotEquals(heard.last(), next)
                heard += next
            }
            assertTrue(heard.zipWithNext().any { (a, b) -> b != a + 1 })
            for (previous in heard.dropLast(1).reversed()) {
                player.previous()
                runCurrent()
                assertEquals(previous, player.state.value.currentIndex)
            }
            assertEquals(1, queuesHanded)
            assertEquals(tracks, player.state.value.queue)
            assertTrue(pack.state.value.shuffle)
            assertTrue(pack.state.value.repeat)
            assertEquals(Transport.Playing, player.state.value.transport)
        }

    @Test
    fun `a pack keeps its automatic advance and previous returns to the track heard before it`() =
        runTest {
            val pack = MockBackend(emptyList(), backgroundScope)
            val lane = MixedQueueBackend.Lane({ true }, { pack }, nativeShuffleSteps = false)
            val tracks = List(8) { row("remote-$it") }
            val player = MixedQueueBackend(listOf(lane), tracks, 3, backgroundScope, Random(26))
            player.setShuffle(true)
            player.play()
            runCurrent()
            // The pack reports an advance without a press on the player.
            pack.playAt(7)
            runCurrent()
            player.previous()
            runCurrent()
            assertEquals(3, player.state.value.currentIndex)
            player.stop()
            val expected = player.peekNext()
            player.next()
            runCurrent()
            assertEquals(expected, player.state.value.currentTrack)
            val parked = player.state.value.currentIndex
            assertNotEquals(3, parked)
            assertEquals(Transport.Stopped, player.state.value.transport)
            player.play()
            assertEquals(parked, player.state.value.currentIndex)
            player.setShuffle(false)
            assertEquals(tracks[(parked + 1) % tracks.size], player.peekNext())
            player.next()
            assertEquals((parked + 1) % tracks.size, player.state.value.currentIndex)
        }
}
