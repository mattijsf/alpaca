// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import org.junit.Assert.assertEquals
import org.junit.Test

/** What names are compared by, and who an album of the phone's is by when its files do not say. */
class LibraryNamesTest {
    private var nextId = 1L

    private fun file(
        artist: String,
        folderAlbum: Long,
        albumArtist: String? = null,
    ): PhoneFile {
        val id = nextId++
        return PhoneFile(
            id,
            "content://media/$id",
            "Song $id",
            artist,
            "Album",
            albumArtist,
            folderAlbum,
            null,
            null,
            null,
            1000,
            0,
            "Music/",
            null,
        )
    }

    private fun albumArtists(vararg files: PhoneFile) = LibraryNames.albumArtists(files.toList(), various = "Several")

    @Test
    fun `a name is folded to small letters without accents, its space made one`() {
        assertEquals("sigur ros", LibraryNames.fold(" Sigur  Rós "))
        assertEquals("motley crue", LibraryNames.fold("MÖTLEY\tCRÜE"))
        assertEquals("", LibraryNames.fold("   "))
    }

    @Test
    fun `an album is its album artist's, and a file without one is on its artist's`() {
        assertEquals(
            listOf("Air", "Portishead", "Portishead"),
            albumArtists(
                file("Massive Attack", 1, albumArtist = " Air "),
                file("Portishead", 2),
                file("Portishead", 2, albumArtist = "  "),
            ),
        )
    }

    @Test
    fun `an untagged album of several artists in one place is a compilation`() {
        assertEquals(listOf("Several", "Several", "Gamma"), albumArtists(file("Alpha", 7), file("Beta", 7), file("Gamma", 8)))
    }

    @Test
    fun `case, accents and spacing do not make several artists of one`() {
        assertEquals(listOf("Sigur Rós", "Sigur Rós"), albumArtists(file("Sigur Rós", 1), file("sigur  ros ", 1)))
    }

    @Test
    fun `files that name nobody are on nobody's album`() {
        assertEquals(listOf("", "", "Alpha"), albumArtists(file("", 3), file("  ", 3), file("Alpha", 4)))
    }

    @Test
    fun `a file that names nobody does not make a compilation of an album by one artist`() {
        assertEquals(listOf("Alpha", "Alpha"), albumArtists(file("Alpha", 5), file("", 5)))
    }
}
