// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.app.Application
import android.os.Build
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.test.runTest
import nl.mattix.alpaca.core.model.LibraryAlbum
import nl.mattix.alpaca.core.playback.BrowseSource
import nl.mattix.alpaca.core.playback.BrowseSourceContractTest
import nl.mattix.alpaca.core.shared.MusicIndex
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/**
 * The phone's own library, from the library's index, against the shared browse contract.
 *
 * The phone's media index is a content provider backed by SQLite ([FakeMediaStore]), so the
 * one read of every file is answered as the platform would answer it.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class IndexedPhoneLibraryTest : BrowseSourceContractTest() {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private lateinit var provider: FakeMediaStore

    /** The phone's media index as the library reads it, counting the full reads. */
    private inner class CountingReader : PhoneShelfReader(app.contentResolver) {
        var reads = 0

        override fun read(): List<PhoneFile> {
            reads++
            return super.read()
        }
    }

    private val reader by lazy { CountingReader() }

    /** The clock the library checks the phone by; moved by hand. */
    private var now = 1_000_000L

    @Before
    fun grantAndRegister() {
        shadowOf(app).grantPermissions(permission())
        provider =
            org.robolectric.Robolectric
                .buildContentProvider(FakeMediaStore::class.java)
                .create(FakeMediaStore.AUTHORITY)
                .get()
    }

    private fun permission() =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            android.Manifest.permission.READ_MEDIA_AUDIO
        } else {
            android.Manifest.permission.READ_EXTERNAL_STORAGE
        }

    private fun library() =
        IndexedPhoneLibrary(
            canRead = { true },
            reader = reader,
            opened = lazyOf(MusicIndex.inMemory()),
            words = EnglishWords,
            io = Dispatchers.Unconfined,
            clock = { now },
        )

    override fun createSource(shelf: Shelf): BrowseSource {
        provider.seed(shelf)
        return library()
    }

    /**
     * Access revoked between the permission check and the query makes the
     * provider throw a SecurityException. Each read then returns an empty list.
     */
    @Test
    fun `access taken away mid-read reads as nothing rather than a crash`() =
        runTest {
            val source = createSource(shelf())
            provider.refuse = true

            assertEquals(emptyList<Any>(), source.artists())
            assertEquals(emptyList<Any>(), source.albums(null))
            assertEquals(emptyList<Any>(), source.tracks("1"))
            assertEquals(emptyList<Any>(), source.search("wow", 10))
        }

    /**
     * MediaStore identifies an album by its tags and the folder its files sit
     * in, so one album split across two folders arrives as two rows. This case
     * is outside the shared contract because it is specific to MediaStore.
     */
    @Test
    fun `an album split across two folders is one album`() =
        runTest {
            val source = createSource(shelf())
            // the same album, filed again under a second id, as MediaStore would
            provider.splitOff("The Wow! Signal", "Space Debris")

            val wow = source.albums(null).filter { it.title == "The Wow! Signal" }

            assertEquals("the split album is listed once", 1, wow.size)
            assertEquals(4, source.tracks(wow.single().id).size)
        }

    /** The track from the other folder sorts by its track number with the rest of the album. */
    @Test
    fun `the strays from another folder sort into the album`() =
        runTest {
            val source = createSource(shelf())
            provider.splitOff("The Wow! Signal", "Space Debris")

            val album = source.albums(null).first { it.title == "The Wow! Signal" }
            val titles = source.tracks(album.id).map { it.title }

            assertEquals(listOf("The Dark Forest", "Cryogen", "Hexagons", "Space Debris"), titles)
        }

    /** A file with no track number sorts first. */
    @Test
    fun `a track with no number still has a place`() =
        runTest {
            val source = createSource(shelf())
            provider.unnumber("Cryogen")

            val album = source.albums(null).first { it.title == "The Wow! Signal" }
            val titles = source.tracks(album.id).map { it.title }

            assertEquals("Cryogen", titles.first())
        }

    /**
     * An artist id that is not one the library made did not come from this source. It
     * has no albums here.
     */
    @Test
    fun `an artist id this source never handed out has no albums`() =
        runTest {
            val source = createSource(shelf())

            assertEquals(emptyList<LibraryAlbum>(), source.albums("remote:artist:artist-1"))
        }

    @Test
    fun `an album tagged with an album artist is filed under that artist`() =
        runTest {
            val source = createSource(shelf())
            provider.tagAlbumArtist("Dummy", "Portishead & Friends")

            val names = source.artists().map { it.name }

            assertTrue(names.contains("Portishead & Friends"))
            assertFalse("the track artist has no album of their own left", names.contains("Portishead"))
            assertEquals("Portishead & Friends", source.albums(null).first { it.title == "Dummy" }.artist)
        }

    @Test
    fun `an untagged album of many artists in one folder is filed under Various Artists`() =
        runTest {
            val source = createSource(shelf())
            provider.add("Teardrop", "Massive Attack", "Late Night Tales", albumId = 900)
            provider.add("Unfinished Sympathy", "Massive Attack", "Late Night Tales", albumId = 900)
            provider.add("Glory Box", "Portishead", "Late Night Tales", albumId = 900)

            val various = source.artists().single { it.name == "Various Artists" }
            val names = source.artists().map { it.name }

            assertFalse("a compilation does not make an artist of each of its artists", names.contains("Massive Attack"))
            assertEquals(listOf("Late Night Tales"), source.albums(various.id).map { it.title })
            assertEquals("Various Artists", source.albums(null).first { it.title == "Late Night Tales" }.artist)
            assertEquals("Various Artists sorts after the named artists", "Various Artists", names.last())
        }

    @Test
    fun `the phone is read again once it says its music changed, and not before`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary
            assertEquals(2, source.artists().size)
            provider.add("Teardrop", "Massive Attack", "Mezzanine", albumId = 901)

            assertEquals("nothing said it changed, and it was checked a moment ago", 2, source.artists().size)
            source.markDirty()
            assertEquals(3, source.artists().size)
            assertEquals(2, source.revision.value)
        }

    @Test
    fun `the phone is checked again after a while even when nothing said so`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary
            source.artists()
            provider.add("Teardrop", "Massive Attack", "Mezzanine", albumId = 901)

            now += IndexedPhoneLibrary.CHECK_EVERY_MS

            assertEquals(3, source.artists().size)
        }

    @Test
    fun `music that did not change is not read again`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary
            source.artists()

            source.markDirty()
            source.artists()
            now += IndexedPhoneLibrary.CHECK_EVERY_MS
            source.albums(null)

            assertEquals(1, reader.reads)
            assertEquals(1, source.revision.value)
        }

    @Test
    fun `a search finds artists, albums and tracks, each kind apart`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary

            assertEquals(listOf("Portishead"), source.searchSections("portis").artists.map { it.name })
            assertEquals(listOf("Dummy"), source.searchSections("dumm").albums.map { it.title })
            assertEquals(listOf("Sour Times"), source.searchSections("sour").tracks.map { it.title })
            // a track is found by its album and its artist too
            assertTrue(
                source
                    .searchSections("dummy")
                    .tracks
                    .map { it.title }
                    .containsAll(listOf("Mysterons", "Sour Times")),
            )
        }

    @Test
    fun `the songs a search finds come as the library has them, album by album`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary

            // Muse before Portishead, Absolution (2003) before The Wow! Signal (2014), and
            // that album's tracks by their numbers
            assertEquals(
                listOf("Stockholm Syndrome", "The Dark Forest", "Cryogen", "Hexagons", "Space Debris"),
                source.search("muse", 10).map { it.title },
            )
            assertEquals(
                listOf("Stockholm Syndrome", "The Dark Forest"),
                source.searchSections("muse", 2).tracks.map { it.title },
            )
        }

    @Test
    fun `a search ignores case and accents`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary
            provider.add("Hoppípolla", "Sigur Rós", "Takk...", albumId = 902)

            assertEquals(listOf("Sigur Rós"), source.searchSections("SIGUR ROS").artists.map { it.name })
            assertEquals(listOf("Hoppípolla"), source.searchSections("hoppipolla").tracks.map { it.title })
        }

    @Test
    fun `a search for signs alone finds no songs, and the names that have them`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary

            assertEquals(emptyList<Any>(), source.search("!!!", 10))
            assertEquals(emptyList<Any>(), source.search("  ", 10))
            val found = source.searchSections("!")
            assertEquals(emptyList<Any>(), found.tracks)
            assertEquals(listOf("The Wow! Signal"), found.albums.map { it.title })
        }

    @Test
    fun `files tagged as by various artists are with the compilations, however they spell it`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary
            provider.add("Teardrop", "Massive Attack", "Late Night Tales", albumId = 900)
            provider.add("Glory Box", "Portishead", "Late Night Tales", albumId = 900)
            repeat(3) { provider.add("Song $it", "Artist $it", "Hits", albumId = 904, albumArtist = "VARIOUS ARTISTS") }

            val artists = source.artists()

            assertEquals("Various Artists", artists.last().name)
            assertEquals(1, artists.count { it.name.equals("various artists", ignoreCase = true) })
            assertEquals(listOf("Hits", "Late Night Tales"), source.albums(artists.last().id).map { it.title })
            assertEquals("Various Artists", source.albums(null).first { it.title == "Hits" }.artist)
        }

    @Test
    fun `the counts are of the artists and albums the window lists`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary

            assertEquals(Triple(2, 3, 7), source.counts())
        }

    @Test
    fun `an album kept from before still opens after the phone was read again`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary
            val muse = source.artists().first { it.name == "Muse" }
            val dummy = source.albums(null).first { it.title == "Dummy" }
            // an artist that sorts before both, so the index numbers everything anew
            provider.add("Xtal", "Aphex Twin", "Selected Ambient Works", albumId = 903)
            source.markDirty()

            assertEquals(listOf("Mysterons", "Sour Times"), source.tracks(dummy.id).map { it.title })
            assertEquals(listOf("Absolution", "The Wow! Signal"), source.albums(muse.id).map { it.title })
            assertEquals(muse.id, source.artists().first { it.name == "Muse" }.id)
        }

    @Test
    fun `a song plays from its address in the phone's media index`() =
        runTest {
            val source = createSource(shelf())
            val dummy = source.albums(null).first { it.title == "Dummy" }

            val mysterons = source.tracks(dummy.id).first()

            assertEquals("media:1005", mysterons.id)
            assertEquals("content://media/external/audio/media/1005", mysterons.uri)
            assertEquals(240_000L, mysterons.durationMs)
        }

    @Test
    fun `a song is followed to its album and to that album's artist`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary
            val hexagons = source.search("hexagons", 1).single()

            assertEquals("The Wow! Signal", source.albumOf(hexagons)?.title)
            assertEquals(source.artists().first { it.name == "Muse" }, source.artistOf(hexagons))
            val stranger = hexagons.copy(uri = "content://media/external/audio/media/1")
            assertEquals(null, source.albumOf(stranger))
            assertEquals(null, source.artistOf(stranger))
        }

    @Test
    fun `every track comes album by album, and the newest arrivals first when asked so`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary

            assertEquals(
                listOf("Stockholm Syndrome", "Mysterons", "Sour Times", "The Dark Forest", "Cryogen", "Hexagons", "Space Debris"),
                source.everyTrack().map { it.title },
            )
            assertEquals(listOf("Sour Times", "Mysterons", "Stockholm Syndrome"), source.recentlyAdded(3).map { it.title })
        }

    @Test
    fun `the folders are the phone's, each with the songs in it`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary

            assertEquals(
                listOf<Pair<String, Int?>>(
                    "Music/Muse/Absolution/" to 1,
                    "Music/Muse/The Wow! Signal/" to 4,
                    "Music/Portishead/Dummy/" to 2,
                ),
                source.folders(),
            )
            assertEquals(listOf("Mysterons", "Sour Times"), source.folderTracks("Music/Portishead/Dummy/").map { it.title })
            assertEquals(emptyList<Any>(), source.folderTracks("Music/Nobody/"))
            // a folder that comes with new music is there once the phone was read again
            provider.add("Teardrop", "Massive Attack", "Mezzanine", albumId = 901)
            source.markDirty()
            assertTrue(source.folders().any { it.first == "/music/Mezzanine" })
        }

    @Test
    fun `what the index knows of a song is found by its address`() =
        runTest {
            val source = createSource(shelf()) as IndexedPhoneLibrary
            source.artists()
            val cryogen = "content://media/external/audio/media/1000"

            val info = source.infoOf(listOf(cryogen, "content://media/external/audio/media/1", "example:track:2"))

            assertEquals(mapOf(cryogen to TrackInfo(album = "The Wow! Signal", number = 4, year = 2014, genre = null)), info)
            assertEquals(setOf(TrackField.ALBUM, TrackField.NUMBER, TrackField.YEAR), source.knownFields())
        }

    @Test
    fun `a phone with no music knows no fields`() =
        runTest {
            val source = library()
            source.artists()

            assertEquals(emptySet<TrackField>(), source.knownFields())
            assertEquals(emptyMap<String, TrackInfo>(), source.infoOf(listOf("content://media/external/audio/media/1")))
        }
}
