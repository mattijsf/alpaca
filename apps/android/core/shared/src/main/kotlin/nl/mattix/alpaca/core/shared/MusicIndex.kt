// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

import java.io.Closeable
import java.io.File
import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write

/**
 * Music from somewhere, listed to the index: [key] is what it is known by between scans, [name]
 * what it is called, and a track's location is [place] with the track's id there after it. A
 * catalog whose [stamp] is the one it had when it was last listed whole is not listed again; an
 * empty stamp is none.
 */
data class IndexCatalog(
    val key: String,
    val name: String,
    val place: String,
    val stamp: String,
)

/**
 * A track as its catalog lists it. Empty text and 0 stand for not known; [added] is when the
 * listener got it, in seconds since 1970.
 */
data class ListedTrack(
    val id: String,
    val title: String,
    val artist: String,
    val album: String,
    val albumArtist: String,
    val genre: String,
    val year: Int,
    val number: Int,
    val disc: Int,
    val lengthMs: Int,
    val added: Long,
    val folder: String = "",
)

/** A page of a catalog's tracks, and whether another follows. */
class ListedPage(
    val tracks: List<ListedTrack>,
    val more: Boolean,
)

/** What a scan did: tracks listed, tracks written because they were new or changed, tracks taken out. */
data class Scanned(
    val listed: Int,
    val written: Int,
    val gone: Int,
    val stopped: Boolean,
) {
    /** Whether the index holds something else than before the scan. */
    val changed: Boolean get() = written > 0 || gone > 0
}

/** A track as the index has it; [location] is what plays it. */
data class IndexTrack(
    val location: String,
    val title: String,
    val artist: String,
    val album: String,
    val genre: String,
    val year: Int,
    val number: Int,
    val lengthMs: Int,
    val plays: Int,
)

/**
 * An artist, an album, a genre or a catalog as a list shows it. [by] is who an album is by, and
 * a catalog's key; [albums] is how many albums an artist has.
 */
data class IndexGroup(
    val name: String,
    val by: String,
    val year: Int,
    val albums: Long,
    val tracks: Long,
)

/** Which tracks a view is of. Artists, albums and genres are named as the lists name them. */
sealed interface IndexScope {
    data object All : IndexScope

    data class Artist(
        val name: String,
    ) : IndexScope

    data class Album(
        val title: String,
        val by: String,
    ) : IndexScope

    data class Genre(
        val name: String,
    ) : IndexScope

    data object Played : IndexScope

    data object Unplayed : IndexScope
}

/** The order a view's tracks come in; [LIBRARY] is by album artist, album, disc and number. */
enum class IndexSort { LIBRARY, TITLE, ARTIST, ALBUM, YEAR, LENGTH, ADDED, PLAYS, LAST_PLAYED }

/**
 * The tracks a list shows: of the catalog with the key [source], or of all the music as one for
 * an empty key; [search] narrows them to those where each word typed starts a word of the
 * title, the artist or the album.
 */
data class IndexView(
    val source: String = "",
    val scope: IndexScope = IndexScope.All,
    val search: String = "",
    val sort: IndexSort = IndexSort.LIBRARY,
    val turned: Boolean = false,
)

/**
 * The Media Library's index, the one Alpaca's desktop apps have (`core/library` at the
 * repository's root): one SQLite file that answers a page at a time, whatever the size of the
 * library.
 *
 * Every call blocks, and may come from any thread. A scan and a question do not wait for each
 * other on an index in a file, which is opened twice for that. One kept in memory answers after
 * the scan, so what lists a catalog to it must not ask it. After [close] a call throws
 * [IllegalStateException].
 */
class MusicIndex private constructor(
    private var asked: Long,
    private var scanned: Long,
) : Closeable {
    private val open = ReentrantReadWriteLock()

    /**
     * Brings the index up to date with [catalogs], in the order an album that several have shows
     * from: a catalog not among them goes with its tracks. A catalog whose stamp changed is
     * listed by [page], a page at a time with the first being 0, on the calling thread; null from
     * it leaves the catalog as the index has it. What [page] throws ends the scan and is thrown
     * here.
     */
    fun scan(
        catalogs: List<IndexCatalog>,
        page: (catalog: IndexCatalog, page: Int) -> ListedPage?,
    ): Scanned {
        val packed = PackedWriter().int(catalogs.size)
        catalogs.forEach {
            packed
                .text(it.key)
                .text(it.name)
                .text(it.place)
                .text(it.stamp)
        }
        val lister =
            Lister { key, number ->
                catalogs.firstOrNull { it.key == key }?.let { page(it, number) }?.let(::packed)
            }
        val done = PackedReader(scanning { Native.indexScan(it, packed.bytes(), lister) })
        return Scanned(done.int(), done.int(), done.int(), done.flag())
    }

    /** A number that goes up whenever a scan changed what the index has. */
    fun generation(): Long = asking { Native.indexGeneration(it) }

    /** How many tracks [view] has. */
    fun count(view: IndexView): Int = asking { Native.indexCount(it, packed(view)) }

    /** The tracks of [view] from its row [from], [most] of them at most. */
    fun tracks(
        view: IndexView,
        from: Int = 0,
        most: Int = Int.MAX_VALUE,
    ): List<IndexTrack> = tracks(asking { Native.indexTracks(it, packed(view), from, most) })

    /** The tracks at [locations] that the index holds, each once, a catalog's in its order. */
    fun at(locations: Collection<String>): List<IndexTrack> {
        if (locations.isEmpty()) return emptyList()
        val packed = PackedWriter().int(locations.size)
        locations.forEach { packed.text(it) }
        return tracks(asking { Native.indexAt(it, packed.bytes()) })
    }

    /** The artists the albums of [source] are by whose name has [named] in it, in the alphabet. */
    fun artists(
        source: String = "",
        named: String = "",
    ): List<IndexGroup> = groups(ARTISTS, source, null, named)

    /**
     * The albums of [source] whose title has [named] in it: those by [artist], or by anyone for
     * null. Artist after artist, and an artist's by year.
     */
    fun albums(
        source: String = "",
        artist: String? = null,
        named: String = "",
    ): List<IndexGroup> = groups(ALBUMS, source, artist, named)

    /** The genres of all the music, in the alphabet; the tracks with no genre are one with no name. */
    fun genres(): List<IndexGroup> = groups(GENRES, "", null, "")

    /** The album the track at [location] is on as [source] has it; null for a track the index does not hold. */
    fun albumOf(
        source: String,
        location: String,
    ): IndexGroup? = groups(asking { Native.indexAlbumOf(it, source, location) }).firstOrNull()

    /** The catalogs the index has, in their order: [IndexGroup.by] is a catalog's key. */
    fun catalogs(): List<IndexGroup> = groups(asking { Native.indexCatalogs(it) })

    /** Lets go of the index. A scan that is running ends first. */
    override fun close() {
        open.write {
            if (scanned != asked) Native.indexClose(scanned)
            Native.indexClose(asked)
            asked = 0
            scanned = 0
        }
    }

    private fun groups(
        kind: Int,
        source: String,
        artist: String?,
        named: String,
    ): List<IndexGroup> {
        val packed =
            PackedWriter()
                .int(kind)
                .text(source)
                .flag(artist != null)
                .text(artist.orEmpty())
        packed.text(named).int(0).int(Int.MAX_VALUE)
        return groups(asking { Native.indexGroups(it, packed.bytes()) })
    }

    /** Runs [call] on the handle that answers, while the index is open. */
    private inline fun <T> asking(call: (Long) -> T): T = open.read { call(opened(asked)) }

    /** Runs [call] on the handle that scans, while the index is open. */
    private inline fun <T> scanning(call: (Long) -> T): T = open.read { call(opened(scanned)) }

    /** [handle] as read while the index cannot be closed; a closed index has none. */
    private fun opened(handle: Long): Long {
        check(handle != 0L) { "the index is closed" }
        return handle
    }

    companion object {
        /** Who the index says an album is by when its catalog says it is by several artists. */
        const val VARIOUS = "Various Artists"

        private const val ARTISTS = 0
        private const val ALBUMS = 1
        private const val GENRES = 2

        // a question gives up after a tenth of a second when the scan is writing just then, and
        // the scan waits ten for a question that is being answered: as on the desktop
        private const val ASKED_PATIENCE_MS = 100
        private const val SCAN_PATIENCE_MS = 10_000

        /** The index in [file], made when there is none. Throws when the file cannot be opened as one. */
        fun open(file: File): MusicIndex {
            val asked = Native.indexOpen(file.path, ASKED_PATIENCE_MS)
            var scanned = 0L
            try {
                scanned = Native.indexOpen(file.path, SCAN_PATIENCE_MS)
            } finally {
                // the first is let go of when the second could not be opened
                if (scanned == 0L) Native.indexClose(asked)
            }
            return MusicIndex(asked, scanned)
        }

        /**
         * The index in [file], for one that holds nothing that cannot be listed again: a file
         * that cannot be opened, damaged or made by a newer Alpaca than this one, is removed and
         * the index starts empty.
         */
        fun openOrStartOver(file: File): MusicIndex =
            try {
                open(file)
            } catch (_: RuntimeException) {
                // the file, and what SQLite keeps beside it while it is written
                listOf("", "-wal", "-shm").forEach { File(file.path + it).delete() }
                open(file)
            }

        /** An index kept nowhere, for a test. */
        fun inMemory(): MusicIndex = Native.indexOpen("", ASKED_PATIENCE_MS).let { MusicIndex(it, it) }

        private fun packed(view: IndexView): ByteArray {
            val (kind, first, second) =
                when (val scope = view.scope) {
                    IndexScope.All -> Triple(0, "", "")
                    is IndexScope.Artist -> Triple(1, scope.name, "")
                    is IndexScope.Album -> Triple(2, scope.title, scope.by)
                    is IndexScope.Genre -> Triple(3, scope.name, "")
                    IndexScope.Played -> Triple(4, "", "")
                    IndexScope.Unplayed -> Triple(5, "", "")
                }
            val packed =
                PackedWriter()
                    .text(view.source)
                    .int(kind)
                    .text(first)
                    .text(second)
            return packed
                .text(view.search)
                .int(view.sort.ordinal)
                .flag(view.turned)
                .bytes()
        }

        private fun packed(page: ListedPage): ByteArray {
            val packed = PackedWriter().flag(page.more).int(page.tracks.size)
            page.tracks.forEach {
                packed
                    .text(it.id)
                    .text(it.title)
                    .text(it.artist)
                    .text(it.album)
                    .text(it.albumArtist)
                    .text(it.genre)
                packed
                    .int(it.year)
                    .int(it.number)
                    .int(it.disc)
                    .int(it.lengthMs)
                    .long(it.added)
                    .text(it.folder)
            }
            return packed.bytes()
        }

        private fun tracks(answer: ByteArray): List<IndexTrack> =
            PackedReader(answer).list { IndexTrack(text(), text(), text(), text(), text(), int(), int(), int(), int()) }

        private fun groups(answer: ByteArray): List<IndexGroup> =
            PackedReader(answer).list { IndexGroup(text(), text(), int(), long(), long()) }
    }
}
