// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.shared.ListedTrack
import nl.mattix.alpaca.core.shared.MusicIndex
import org.junit.Assert.assertEquals
import org.junit.Test

/** How the phone's files are listed to the shared index. */
class PhoneListingTest {
    private var nextId = 1L

    private fun file(
        title: String,
        artist: String,
        album: String,
        folderAlbum: Long,
        albumArtist: String? = null,
    ): PhoneFile {
        val id = nextId++
        return PhoneFile(
            id,
            "content://media/$id",
            title,
            artist,
            album,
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

    @Test
    fun `a file is listed by its id in the phone's media index, with what its tags say`() {
        val roads =
            PhoneFile(
                mediaId = 42,
                uri = "content://media/external/audio/media/42",
                title = "Roads",
                artist = "Portishead",
                album = "Dummy",
                albumArtist = "Portishead",
                folderAlbum = 7,
                number = 8,
                disc = 1,
                year = 1994,
                durationMs = 303_000,
                addedAt = 1_700_000_000,
                folder = "Music/Portishead/Dummy/",
                genre = "Trip-Hop",
            )

        val listed = PhoneListing.of(listOf(roads)).single()

        assertEquals(
            ListedTrack(
                "42",
                "Roads",
                "Portishead",
                "Dummy",
                "Portishead",
                "Trip-Hop",
                1994,
                8,
                1,
                303_000,
                1_700_000_000,
                "Music/Portishead/Dummy/",
            ),
            listed,
        )
    }

    @Test
    fun `what a file does not say is listed as not known`() {
        val listed = PhoneListing.of(listOf(file("Track 1", "", "", 3))).single()

        assertEquals(ListedTrack("1", "Track 1", "", "", "", "", 0, 0, 0, 1000, 0, "Music/"), listed)
    }

    @Test
    fun `an album with no album artist is its only artist's, Various Artists' or nobody's`() {
        val listed =
            PhoneListing.of(
                listOf(
                    file("One", "Alpha", "Mix", 7),
                    file("Two", "Beta", "Mix", 7),
                    file("Roads", "Portishead", "Dummy", 8),
                    file("Numb", "portishead", "Dummy", 8),
                    file("Untitled", "", "Recordings", 9),
                    file("Teardrop", "Massive Attack", "Late Night Tales", 10, albumArtist = "Air"),
                ),
            )

        assertEquals(
            listOf(MusicIndex.VARIOUS, MusicIndex.VARIOUS, "Portishead", "Portishead", "", "Air"),
            listed.map { it.albumArtist },
        )
    }

    @Test
    fun `space around a name and runs of it inside are taken out`() {
        val listed =
            PhoneListing
                .of(
                    listOf(file("  Sour   Times ", "Portishead\t", " Dummy", 8, albumArtist = " Portishead  ")),
                ).single()

        assertEquals(
            listOf("Sour Times", "Portishead", "Dummy", "Portishead"),
            listOf(listed.title, listed.artist, listed.album, listed.albumArtist),
        )
        assertEquals("", PhoneListing.tidy("   "))
    }
}
