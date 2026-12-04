// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The library's window through the native library, built for this machine by the test fixtures. */
class LibraryScreenTest {
    @get:Rule val folder = TemporaryFolder()

    /** A screen over an index in a file that has the phone's three songs. */
    private fun screen(): LibraryScreen {
        val file = folder.newFile("music.db").also { it.delete() }
        MusicIndex.open(file).use { index ->
            val songs =
                listOf(
                    ListedTrack("10", "Seed", "Apple", "Core", "", "Rock", 1991, 1, 0, 200_000, 1_001L, "Music/Apple"),
                    ListedTrack("11", "Pip", "Apple", "Core", "", "Rock", 1992, 2, 0, 200_000, 1_002L, "Music/Apple"),
                    ListedTrack("20", "Mist", "Björk", "Clouds", "", "Rock", 1991, 1, 0, 200_000, 1_001L, "Music/Björk"),
                )
            index.scan(listOf(IndexCatalog("phone", "This phone", PLACE, "1"))) { _, _ -> ListedPage(songs, more = false) }
        }
        return LibraryScreen.open(file, dark = true)
    }

    @Test
    fun `the window is drawn whole at the view's size, then only where it changed`() {
        screen().use { screen ->
            screen.size(1200, 2280, 3f)
            val first = screen.step()
            assertEquals(LibraryScreen.DREW or LibraryScreen.WHOLE, first and (LibraryScreen.DREW or LibraryScreen.WHOLE))
            val frame = screen.frame()
            assertEquals(listOf(1200, 2280), frame.take(2))
            val pixels = IntArray(1200 * 2280)
            screen.pixels(pixels, whole = true)
            assertTrue("the window is opaque", pixels.all { it ushr 24 == 0xff })
            assertEquals("nothing changed", 0, screen.step() and LibraryScreen.DREW)
        }
    }

    @Test
    fun `back from the places asks to close, once`() {
        screen().use { screen ->
            screen.size(1200, 2280, 3f)
            screen.step()
            screen.key("back")
            assertEquals(listOf(ScreenRequest.Close), screen.taken())
            assertEquals(emptyList<ScreenRequest>(), screen.taken())
        }
    }

    @Test
    fun `the covers of the tracks in sight are wanted once, and show once they are read`() {
        screen().use { screen ->
            screen.size(1200, 2280, 3f)
            screen.step()
            screen.text("ap")
            screen.step()
            // the albums, each by a track of it: the one the tracks are on, and the other
            val wanted = screen.coversWanted()
            assertEquals(listOf("${PLACE}10", "${PLACE}20"), wanted.map { it.location })
            assertEquals(emptyList<CoverWanted>(), screen.coversWanted())
            val red = 0xffff0000.toInt()
            screen.cover(wanted.first(), IntArray(16) { red }, 4, 4)
            assertTrue("it draws", screen.step() and LibraryScreen.DREW != 0)
            val pixels = IntArray(1200 * 2280)
            screen.pixels(pixels, whole = true)
            assertTrue("the cover shows", pixels.any { it == red })
        }
    }

    @Test
    fun `a closed screen is not asked`() {
        val screen = screen()
        screen.close()
        screen.close()
        assertThrows(IllegalStateException::class.java) { screen.step() }
    }

    private companion object {
        const val PLACE = "content://media/external/audio/media/"
    }
}
