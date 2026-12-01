// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The shared index through its native library, built for this machine by the test fixtures. */
class MusicIndexTest {
    @get:Rule val folder = TemporaryFolder()

    private val index = MusicIndex.inMemory()

    @After
    fun close() = index.close()

    private fun phone(stamp: String) = IndexCatalog("phone", "This phone", PLACE, stamp)

    private fun track(
        id: String,
        artist: String,
        album: String,
        number: Int,
        title: String,
    ) = ListedTrack(id, title, artist, album, "", "Rock", 1990 + number, number, 0, 200_000, 1_000L + number)

    private val songs =
        listOf(
            track("11", "Apple", "Core", 2, "Pip"),
            track("10", "Apple", "Core", 1, "Seed"),
            track("20", "Björk", "Clouds", 1, "Mist"),
        )

    /** Lists [tracks] as the phone's, two to a page. */
    private fun list(
        stamp: String,
        tracks: List<ListedTrack> = songs,
        into: MusicIndex = index,
    ): Scanned =
        into.scan(listOf(phone(stamp))) { _, page ->
            val pages = tracks.chunked(2)
            ListedPage(pages.getOrElse(page) { emptyList() }, more = page + 1 < pages.size)
        }

    private fun titles(tracks: List<IndexTrack>) = tracks.map { it.location.removePrefix(PLACE) to it.title }

    @Test
    fun `a catalog is listed a page at a time and asked in the library's order`() {
        assertEquals(Scanned(listed = 3, written = 3, gone = 0, stopped = false), list("1"))

        val all = IndexView(source = "phone")
        assertEquals(3, index.count(all))
        assertEquals(listOf("10" to "Seed", "11" to "Pip", "20" to "Mist"), titles(index.tracks(all)))
        assertEquals(listOf("11" to "Pip"), titles(index.tracks(all, from = 1, most = 1)))
        val seed = index.tracks(all).first()
        assertEquals(IndexTrack("${PLACE}10", "Seed", "Apple", "Core", "Rock", 1991, 1, 200_000, 0), seed)
    }

    @Test
    fun `artists albums and genres are lists, and a view is of one of them by name`() {
        list("1")

        assertEquals(listOf("Apple" to 2L, "Björk" to 1L), index.artists("phone").map { it.name to it.tracks })
        assertEquals(listOf("Björk"), index.artists("phone", named = "jor").map { it.name })
        assertEquals(
            listOf(IndexGroup("Core", "Apple", 1992, 0, 2), IndexGroup("Clouds", "Björk", 1991, 0, 1)),
            index.albums("phone"),
        )
        assertEquals(listOf("Clouds"), index.albums("phone", artist = "bjork").map { it.name })
        assertEquals(listOf("Rock" to 3L), index.genres().map { it.name to it.tracks })
        assertEquals(listOf(IndexGroup("This phone", "phone", 0, 0, 3)), index.catalogs())

        val core = IndexView("phone", IndexScope.Album(title = "Core", by = "Apple"))
        assertEquals(listOf("Seed", "Pip"), index.tracks(core).map { it.title })
        val bjork = IndexView("phone", IndexScope.Artist("Björk"))
        assertEquals(listOf("Mist"), index.tracks(bjork).map { it.title })
        val newest = IndexView("phone", sort = IndexSort.ADDED, turned = true)
        assertEquals(listOf("Pip", "Seed", "Mist"), index.tracks(newest).map { it.title })
        val found = IndexView("phone", search = "bjo mi")
        assertEquals(listOf("Mist"), index.tracks(found).map { it.title })
        // what the index does not have has nothing
        assertEquals(0, index.count(IndexView("elsewhere")))
        assertEquals(emptyList<IndexTrack>(), index.tracks(IndexView("phone", IndexScope.Artist("Nobody"))))
    }

    @Test
    fun `a track is found at its location, with the album it is on`() {
        list("1")

        val found = index.at(listOf("${PLACE}20", "${PLACE}none", "${PLACE}10"))

        assertEquals(listOf("10" to "Seed", "20" to "Mist"), titles(found))
        assertEquals(IndexGroup("Core", "Apple", 1992, 0, 2), index.albumOf("phone", "${PLACE}11"))
        assertNull(index.albumOf("phone", "${PLACE}none"))
        assertEquals(emptyList<IndexTrack>(), index.at(emptyList()))
    }

    @Test
    fun `a catalog with the stamp it had is not listed again, one with another is`() {
        list("1")
        val before = index.generation()

        val same = index.scan(listOf(phone("1"))) { _, _ -> error("not asked") }
        assertFalse(same.changed)
        assertEquals(before, index.generation())

        val fewer = list("2", songs.dropLast(1))
        assertEquals(Scanned(listed = 2, written = 0, gone = 1, stopped = false), fewer)
        assertTrue(fewer.changed)
        assertEquals(listOf("Seed", "Pip"), index.tracks(IndexView("phone")).map { it.title })
        assertTrue(index.generation() > before)
    }

    @Test
    fun `a catalog that is no longer told goes with its tracks`() {
        list("1")

        val done = index.scan(emptyList()) { _, _ -> null }

        assertEquals(3, done.gone)
        assertEquals(emptyList<IndexGroup>(), index.catalogs())
        assertEquals(0, index.count(IndexView()))
    }

    @Test
    fun `what the lister throws ends the scan and is thrown from it`() {
        val thrown =
            assertThrows(IllegalStateException::class.java) {
                index.scan(listOf(phone("1"))) { _, _ -> error("no permission") }
            }

        assertEquals("no permission", thrown.message)
        // the index is as it was, and answers
        assertEquals(0, index.count(IndexView("phone")))
        assertEquals(3, list("1").written)
    }

    @Test
    fun `an index in a file is there again when it is opened again`() {
        val file = folder.newFile("music.db").also { it.delete() }
        MusicIndex.open(file).use { list("1", into = it) }

        MusicIndex.open(file).use { again ->
            assertEquals(3, again.count(IndexView("phone")))
            assertFalse(list("1", into = again).changed)
        }
    }

    @Test
    fun `a file that is no index is started over, where that is asked for`() {
        val file = folder.newFile("music.db")
        file.writeText("not an index at all, and long enough to be read as the start of a file of another kind")

        assertThrows(RuntimeException::class.java) { MusicIndex.open(file) }

        MusicIndex.openOrStartOver(file).use { fresh ->
            assertEquals(0, fresh.count(IndexView()))
            assertEquals(3, list("1", into = fresh).written)
        }
    }

    @Test
    fun `a closed index says so`() {
        val closed = MusicIndex.inMemory()
        closed.close()

        assertThrows(IllegalStateException::class.java) { closed.count(IndexView()) }
        assertThrows(IllegalStateException::class.java) { closed.scan(emptyList()) { _, _ -> null } }
        // closing again is nothing
        closed.close()
    }

    private companion object {
        const val PLACE = "content://media/external/audio/media/"
    }
}
