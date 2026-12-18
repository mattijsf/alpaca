// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.app.Application
import android.database.sqlite.SQLiteDatabase
import androidx.test.core.app.ApplicationProvider
import nl.mattix.alpaca.core.model.LibraryGroup
import nl.mattix.alpaca.core.model.Track
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** What the library keeps of a source behind a server: stored a piece at a time, read back in order. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class LibraryIndexTest {
    private val index = LibraryIndex(ApplicationProvider.getApplicationContext<Application>(), null)
    private val at = LibraryIndex.Stored(1, whole = true)

    private fun artist(
        id: String,
        name: String,
        albums: Int,
        tracks: Int,
    ) = Shelf.ShelfArtist(id, name, LibraryNames.fold(name), albums, tracks)

    private fun album(
        id: String,
        title: String,
        artistId: String,
        artist: String,
        tracks: Int,
    ) = Shelf.ShelfAlbum(id, title, LibraryNames.fold(title), artistId, artist, null, tracks, 0)

    private fun track(
        id: String,
        artist: String,
        title: String,
    ) = Track(id, artist, title, 1000, uri = "x:$id")

    private val dummy = album("l1", "Dummy", "a1", "Portishead", 3)
    private val mezzanine = album("l2", "Mezzanine", "a2", "Massive Attack", 2)

    /** Two artists with an album each, as a source [source] answered them, stored in [into]. */
    private fun store(
        source: String = SOURCE,
        into: LibraryIndex = index,
    ) {
        into.storeArtists(source, listOf(artist("a1", "Portishead", 1, 3), artist("a2", "Massive Attack", 1, 2)), at)
        into.storeAlbums(source, listOf(mezzanine, dummy), at)
        into.storeArtistAlbums(source, "a1", listOf(dummy), at)
        into.storeArtistAlbums(source, "a2", listOf(mezzanine), at)
        into.storeTracks(
            source,
            "l1",
            "Dummy",
            listOf(
                track("t1", "Portishead", "Mysterons"),
                track("t2", "Portishead", "Sour Times"),
                track("t5", "Portishead", "Glory Box"),
            ),
            at,
        )
        into.storeTracks(
            source,
            "l2",
            "Mezzanine",
            listOf(track("t3", "Massive Attack", "Teardrop"), track("t4", "Massive Attack", "Angel")),
            at,
        )
    }

    @Test
    fun `what a source answered reads back by name, by artist and in album order`() {
        store()

        assertEquals(listOf("Massive Attack", "Portishead"), index.artists(SOURCE).map { it.name })
        assertEquals(listOf("Dummy", "Mezzanine"), index.albums(SOURCE).map { it.title })
        assertEquals(listOf("Dummy"), index.albums(SOURCE, "a1").map { it.title })
        assertEquals(listOf("Mysterons", "Sour Times", "Glory Box"), index.tracks(SOURCE, "l1").map { it.title })
        assertEquals(at, index.stored(SOURCE, LibraryIndex.Piece.ARTISTS))
        assertEquals(at, index.stored(SOURCE, LibraryIndex.Piece.album("l1")))
    }

    @Test
    fun `a piece stored again replaces the one before`() {
        store()

        index.storeArtists(SOURCE, listOf(artist("a2", "Massive Attack", 1, 2)), LibraryIndex.Stored(2, whole = false))
        index.storeTracks(SOURCE, "l1", "Dummy", listOf(track("t1", "Portishead", "Mysterons")), at)

        assertEquals(listOf("Massive Attack"), index.artists(SOURCE).map { it.name })
        assertEquals(LibraryIndex.Stored(2, whole = false), index.stored(SOURCE, LibraryIndex.Piece.ARTISTS))
        assertEquals(listOf("Mysterons"), index.tracks(SOURCE, "l1").map { it.title })
    }

    @Test
    fun `each source has what it answered, and no other's`() {
        store()

        assertEquals(emptyList<Any>(), index.artists("source:elsewhere"))
        assertNull(index.stored("source:elsewhere", LibraryIndex.Piece.ARTISTS))
        assertEquals(emptyList<Any>(), index.tracks("source:elsewhere", "l1"))
    }

    @Test
    fun `a search finds a track by its title, its artist or its album, and keeps to its limit`() {
        store()

        assertEquals(listOf("Teardrop"), index.search(SOURCE, "tear", 10).tracks.map { it.title })
        assertEquals(3, index.search(SOURCE, "dummy", 10).tracks.size)
        assertEquals(2, index.search(SOURCE, "dummy", 2).tracks.size)
        assertEquals(emptyList<Any>(), index.search(SOURCE, "zzz", 10).tracks)
        assertEquals(listOf("Portishead"), index.search(SOURCE, "PORTIS", 10).artists.map { it.name })
        assertEquals(listOf("Mezzanine"), index.search(SOURCE, "zzan", 10).albums.map { it.title })
    }

    @Test
    fun `a search treats the signs of a LIKE pattern as plain text`() {
        index.storeAlbums(SOURCE, listOf(album("l9", "Play", "a9", "Moby", 1)), at)
        index.storeTracks(SOURCE, "l9", "Play", listOf(track("t9", "Moby", "100% Pure")), at)

        assertEquals(listOf("100% Pure"), index.search(SOURCE, "100%", 10).tracks.map { it.title })
        assertEquals(emptyList<Any>(), index.search(SOURCE, "1_0", 10).tracks)
    }

    @Test
    fun `a track is followed to its album and its artist`() {
        store()

        val (album, artist) = index.homeOf(SOURCE, "t3")

        assertEquals("Mezzanine", album?.title)
        assertEquals("Massive Attack", artist?.name)
        assertEquals(null to null, index.homeOf(SOURCE, "t99"))
    }

    @Test
    fun `a release list keeps multiple appearances only for an exact recording URI`() {
        store()
        val song = track("t3", "Massive Attack", "Teardrop")
        index.storeTracks(SOURCE, "l3", "Anthology", listOf(song), at)
        index.storeTracks(SOURCE, "l4", "Different version", listOf(song.copy(uri = "x:T3")), at)
        assertEquals(listOf(TrackRelease("Anthology"), TrackRelease("Mezzanine")), index.releases("x:t3"))
    }

    @Test
    fun `a list finds what is kept of a track by its address`() {
        store()

        assertEquals(mapOf("x:t3" to TrackInfo("Mezzanine", 1, null, null)), index.infoOf(listOf("x:t3", "x:t99")))
    }

    @Test
    fun `a source's track has its place on the album for a number, and its album's year`() {
        index.storeAlbums("source:x", listOf(Shelf.ShelfAlbum("l1", "Dummy", "dummy", "a1", "Portishead", 1994, 2, 0)), at)
        index.storeTracks(
            "source:x",
            "l1",
            "Dummy",
            listOf(
                Track("t1", "Portishead", "Mysterons", 1000, uri = "x:1"),
                Track("t2", "Portishead", "Sour Times", 1000, uri = "x:2"),
            ),
            at,
        )

        assertEquals(TrackInfo("Dummy", 2, 1994, null), index.infoOf(listOf("x:2"))["x:2"])
    }

    @Test
    fun `the fields offered to a list are the ones the index has for some track`() {
        assertEquals(setOf(TrackField.ARTIST, TrackField.TITLE), index.knownFields())

        store()

        assertEquals(setOf(TrackField.ARTIST, TrackField.TITLE, TrackField.ALBUM, TrackField.NUMBER), index.knownFields())
    }

    @Test
    fun `a source's folders read back in its order, found by name, and go with the source`() {
        val folders =
            listOf(LibraryGroup("/srv/b", "music/b", 2), LibraryGroup("/srv/a", "music/a"), LibraryGroup("/old/a", "music/a", 1))

        index.storeGroups("source:example", LibraryIndex.Piece.FOLDERS, folders, at)
        index.storeGroups("source:example", LibraryIndex.Piece.GENRES, listOf(LibraryGroup("rock", "Rock", 4)), at)

        assertEquals(folders, index.storedGroups("source:example", LibraryIndex.Piece.FOLDERS))
        assertEquals(listOf("/srv/a", "/old/a"), index.groupIds("source:example", LibraryIndex.Piece.FOLDERS, "music/a"))
        assertEquals(at, index.stored("source:example", LibraryIndex.Piece.FOLDERS))

        index.clear("source:example")

        assertEquals(emptyList<LibraryGroup>(), index.storedGroups("source:example", LibraryIndex.Piece.GENRES))
        assertNull(index.stored("source:example", LibraryIndex.Piece.FOLDERS))
    }

    @Test
    fun `a file of the schema before keeps what the sources answered and loses the phone's rows`() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        val file = File(app.noBackupFilesDir, "before.db")
        // a file as schema 4 left it: these tables, the phone's music among the rows, and `shelf`
        val before = LibraryIndex(app, file.name)
        store(into = before)
        before.storeArtists("phone", listOf(artist("p1", "Local", 1, 1)), at)
        before.storeAlbums("phone", listOf(album("pl", "Tapes", "p1", "Local", 1)), at)
        before.storeTracks("phone", "pl", "Tapes", listOf(track("p9", "Local", "Demo")), at)
        assertEquals(listOf("Demo"), before.tracks("phone", "pl").map { it.title })
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { db ->
            db.execSQL("CREATE TABLE shelf (source TEXT PRIMARY KEY, stamp TEXT NOT NULL)")
            db.execSQL("INSERT INTO shelf VALUES ('phone', 's1')")
            db.version = 4
        }

        val updated = LibraryIndex(app, file.name)

        assertEquals(listOf("Massive Attack", "Portishead"), updated.artists(SOURCE).map { it.name })
        assertEquals(listOf("Mysterons", "Sour Times", "Glory Box"), updated.tracks(SOURCE, "l1").map { it.title })
        assertEquals(at, updated.stored(SOURCE, LibraryIndex.Piece.ARTISTS))
        assertEquals(emptyList<Any>(), updated.artists("phone"))
        assertEquals(emptyList<Any>(), updated.tracks("phone", "pl"))
        assertNull(updated.stored("phone", LibraryIndex.Piece.ARTISTS))
        assertEquals(emptyMap<String, TrackInfo>(), updated.infoOf(listOf("x:p9")))
    }

    @Test
    fun `a file of an older schema starts empty`() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        val file = File(app.noBackupFilesDir, "older.db")
        store(into = LibraryIndex(app, file.name))
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { it.version = 3 }

        val updated = LibraryIndex(app, file.name)

        assertEquals(emptyList<Any>(), updated.artists(SOURCE))
        assertNull(updated.stored(SOURCE, LibraryIndex.Piece.ARTISTS))
    }

    private companion object {
        const val SOURCE = "source:x"
    }
}
