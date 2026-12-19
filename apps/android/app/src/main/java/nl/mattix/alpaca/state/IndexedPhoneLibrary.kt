// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.content.Context
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import nl.mattix.alpaca.core.model.BrowseCapabilities
import nl.mattix.alpaca.core.model.LibraryAlbum
import nl.mattix.alpaca.core.model.LibraryArtist
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.playback.BrowseSource
import nl.mattix.alpaca.core.shared.IndexCatalog
import nl.mattix.alpaca.core.shared.IndexGroup
import nl.mattix.alpaca.core.shared.IndexScope
import nl.mattix.alpaca.core.shared.IndexSort
import nl.mattix.alpaca.core.shared.IndexView
import nl.mattix.alpaca.core.shared.ListedPage
import nl.mattix.alpaca.core.shared.ListedTrack
import nl.mattix.alpaca.core.shared.MusicIndex
import kotlin.coroutines.CoroutineContext

/** A library whose search finds artists and albums as well as tracks, each kind apart. */
interface SectionedSearch {
    suspend fun searchSections(
        query: String,
        limit: Int = BrowseSource.SEARCH_LIMIT,
    ): Sections

    data class Sections(
        val artists: List<LibraryArtist>,
        val albums: List<LibraryAlbum>,
        val tracks: List<Track>,
    )
}

/** A library that can be read again while it is shown; [revision] rises each time it was. */
interface ShelfUpdates {
    val revision: StateFlow<Int>
}

/**
 * The phone's music, from the index Alpaca shares with its desktop apps ([MusicIndex]).
 *
 * The phone's media index is a catalog to that index: its files are listed in one pass
 * ([PhoneShelfReader], [PhoneListing]) and every page is answered from the copy. Before it
 * answers, the library checks whether the phone's music changed since: always after the phone
 * said so (a [ContentObserver] on its audio), and otherwise at most once every
 * [CHECK_EVERY_MS]. The check is one small query; only a change lists everything again, and
 * the index then writes what differs.
 *
 * What the index answers becomes the window's rows in [PhoneRows].
 *
 * Without the permission to read music it answers empty, as the phone's media index would.
 */
class IndexedPhoneLibrary(
    private val canRead: () -> Boolean,
    private val reader: PhoneShelfReader,
    /** The index, opened when it is first asked, which is on [io]. */
    opened: Lazy<MusicIndex>,
    private val words: Words,
    private val io: CoroutineContext = Dispatchers.IO,
    private val clock: () -> Long = System::currentTimeMillis,
    private val extraCatalogs: () -> List<Pair<IndexCatalog, (Int) -> ListedPage>> = { emptyList() },
) : BrowseSource,
    SectionedSearch,
    ShelfUpdates,
    TrackHomes,
    EveryTrack,
    FoldersAndGenres {
    override val capabilities = BrowseCapabilities(hasArtists = true, hasAlbums = true, canSearch = true)

    override val available: Boolean get() = canRead()

    private val _revision = MutableStateFlow(0)
    override val revision: StateFlow<Int> = _revision.asStateFlow()

    private val index by opened
    private val gate = Mutex()
    private val rows = PhoneRows(words)

    /** Set when the phone said its music changed, so the next read checks at once. */
    @Volatile
    private var dirty = true

    /** When the phone's music was last checked; see [CHECK_EVERY_MS]. */
    @Volatile
    private var checkedAt = 0L

    /** How the phone's music stood when it was last checked. */
    @Volatile
    private var stamp = ""

    /** The folders that hold music with the addresses of their files, and the stamp they were read at. */
    @Volatile
    private var folders: Pair<String, Map<String, List<String>>>? = null

    /** The phone's music changed, or may have: the next read checks before it answers. */
    fun markDirty() {
        dirty = true
    }

    /**
     * Brings the index level with the phone's music, when it may be behind; see the class
     * KDoc. True when the index holds something else than before.
     */
    suspend fun refresh(): Boolean =
        withContext(io) {
            gate.withLock {
                if (!dirty && clock() - checkedAt < CHECK_EVERY_MS) return@withLock false
                val now = "$SHELF_VERSION:${reader.stamp()}"
                val changed = list(now)
                stamp = now
                dirty = false
                checkedAt = clock()
                if (changed) _revision.value++
                changed
            }
        }

    /**
     * Has the index take the phone's music as it is at [stamp]: with the stamp it had, the
     * phone is not read; with another, every file is, once, and handed over a page at a time.
     */
    private fun list(stamp: String): Boolean {
        var files: List<ListedTrack>? = null
        val phone = IndexCatalog(key = SOURCE, name = SOURCE, place = PhoneRows.PLACE, stamp = stamp)
        val extras = extraCatalogs()
        val extraByKey = extras.associate { it.first.key to it.second }
        val done =
            index.scan(listOf(phone) + extras.map { it.first }) { catalog, page ->
                if (catalog.key == SOURCE) {
                    val all = files ?: PhoneListing.of(reader.read()).also { files = it }
                    val from = (page * PAGE).coerceAtMost(all.size)
                    val until = (from + PAGE).coerceAtMost(all.size)
                    ListedPage(all.subList(from, until), more = until < all.size)
                } else {
                    extraByKey[catalog.key]?.invoke(page) ?: ListedPage(emptyList(), more = false)
                }
            }
        return done.changed
    }

    override suspend fun artists(): List<LibraryArtist> = read(emptyList()) { rows.artists(index.artists(SOURCE)) }

    override suspend fun albums(artistId: String?): List<LibraryAlbum> =
        read(emptyList()) {
            val theirs =
                when (artistId) {
                    null -> index.albums(SOURCE)

                    // an id this library did not hand out names nobody here
                    else -> rows.artistNamed(artistId)?.let { index.albums(SOURCE, artist = it) }.orEmpty()
                }
            rows.albums(theirs)
        }

    override suspend fun tracks(albumId: String): List<Track> =
        read(emptyList()) {
            val album = rows.albumNamed(albumId) ?: return@read emptyList()
            index.tracks(IndexView(SOURCE, album)).map(rows::track)
        }

    override suspend fun search(
        query: String,
        limit: Int,
    ): List<Track> = read(emptyList()) { found(query, limit) }

    override suspend fun searchSections(
        query: String,
        limit: Int,
    ): SectionedSearch.Sections =
        read(NOTHING_FOUND) {
            SectionedSearch.Sections(
                rows.artists(index.artists(SOURCE, named = query)).take(limit),
                rows.albums(index.albums(SOURCE, named = query)).take(limit),
                found(query, limit),
            )
        }

    /**
     * The tracks a search finds, in the library's order: by album artist, album and number,
     * which is the order the index finds them in and costs it no sorting. What is typed with no
     * letter or digit in it finds none: the index searches by words, and would take it for
     * nothing typed.
     */
    private fun found(
        query: String,
        limit: Int,
    ): List<Track> {
        if (query.none { it.isLetterOrDigit() }) return emptyList()
        return index.tracks(IndexView(SOURCE, search = query), most = limit).map(rows::track)
    }

    override suspend fun albumOf(track: Track): LibraryAlbum? = read(null) { homeOf(track)?.let(rows::album) }

    override suspend fun artistOf(track: Track): LibraryArtist? =
        read(null) {
            val by = homeOf(track)?.by ?: return@read null
            val key = LibraryNames.fold(by)
            index.artists(SOURCE, named = by).firstOrNull { LibraryNames.fold(it.name) == key }?.let(rows::artist)
        }

    /** The album [track] is on, as the index has it. */
    private fun homeOf(track: Track): IndexGroup? = track.uri?.let { index.albumOf(SOURCE, it) }

    override suspend fun everyTrack(): List<Track> =
        read(emptyList()) {
            index.tracks(IndexView(SOURCE, sort = IndexSort.ALBUM)).map(rows::track)
        }

    override suspend fun folders(): List<Pair<String, Int?>> =
        read(emptyList()) {
            byFolder().map { (folder, files) -> folder to files.size }.sortedBy { it.first.lowercase() }
        }

    override suspend fun folderTracks(folder: String): List<Track> =
        read(emptyList()) {
            index.at(byFolder()[folder].orEmpty()).map(rows::track)
        }

    /** The phone says where its files are; the index files folders for music it reads itself. */
    private fun byFolder(): Map<String, List<String>> {
        val at = stamp
        folders?.takeIf { it.first == at }?.let { return it.second }
        return reader.folders().also { folders = at to it }
    }

    override suspend fun genres(): List<Pair<String, Int?>> =
        read(emptyList()) {
            index.genres().filter { it.name.isNotEmpty() }.map { it.name to it.tracks.toInt() }
        }

    override suspend fun genreTracks(genre: String): List<Track> =
        read(emptyList()) {
            index.tracks(IndexView(SOURCE, IndexScope.Genre(genre))).map(rows::track)
        }

    /** The phone's music by when it arrived, the newest first, at most [limit]. */
    suspend fun recentlyAdded(limit: Int): List<Track> =
        read(emptyList()) {
            index.tracks(IndexView(SOURCE, sort = IndexSort.ADDED, turned = true), most = limit).map(rows::track)
        }

    /** How many artists, albums and tracks the library window lists; null without the permission. */
    suspend fun counts(): Triple<Int, Int, Int>? =
        read(null) {
            Triple(index.artists(SOURCE).size, index.albums(SOURCE).size, index.count(IndexView(SOURCE)))
        }

    /**
     * What the index has of the phone's tracks among [uris] besides artist and title, by their
     * address; as the index stands, with no look at the phone first. Blocks.
     */
    fun infoOf(uris: Collection<String>): Map<String, TrackInfo> =
        index.at(uris.filter { it.startsWith(PhoneRows.PLACE) }).associate {
            it.location to
                TrackInfo(it.album, it.number.takeIf { n -> n > 0 }, it.year.takeIf { y -> y > 0 }, it.genre.ifEmpty { null })
        }

    /** One exact lookup across the phone and source catalogs, without a refresh or a scan. */
    internal fun indexedTrack(location: String) = index.at(listOf(location)).firstOrNull { it.location == location }

    /** The fields besides artist and title that the index has for some track of the phone. Blocks. */
    fun knownFields(): Set<TrackField> {
        val albums = index.albums(SOURCE)
        return buildSet {
            if (albums.any { it.name.isNotEmpty() }) add(TrackField.ALBUM)
            if (albums.isNotEmpty()) add(TrackField.NUMBER)
            if (albums.any { it.year > 0 }) add(TrackField.YEAR)
            if (index.genres().any { it.name.isNotEmpty() }) add(TrackField.GENRE)
        }
    }

    /**
     * Answers from the index once it is level with the phone; [none] without the permission,
     * and when the permission is taken away during the read.
     */
    private suspend fun <T> read(
        none: T,
        answer: () -> T,
    ): T {
        if (!available) return none
        return withContext(io) {
            try {
                refresh()
                answer()
            } catch (refused: SecurityException) {
                Log.i(TAG, "music access went away mid-read", refused)
                none
            }
        }
    }

    /**
     * Follows the phone's audio for as long as the process runs: a change marks the index
     * dirty and, after the phone has been quiet for [SETTLE_MS], reads it again, so the library
     * is up to date when it is next looked at. A scan of many files is one read, not many. It
     * also checks once as it starts, for music added while the app was closed.
     */
    fun follow(context: Context) {
        val scope = CoroutineScope(SupervisorJob() + io)
        var settling: Job? = null
        val observer =
            object : ContentObserver(Handler(Looper.getMainLooper())) {
                override fun onChange(selfChange: Boolean) {
                    markDirty()
                    settling?.cancel()
                    settling =
                        scope.launch {
                            delay(SETTLE_MS)
                            // only a library that has been opened is kept up to date
                            if (available && index.catalogs().any { it.by == SOURCE }) runCatching { refresh() }
                        }
                }
            }
        context.contentResolver.registerContentObserver(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, true, observer)
        // music added while the app was closed is read soon after it starts, not when the
        // library is next opened
        observer.onChange(false)
    }

    companion object {
        /** The index's name for the phone's music. */
        const val SOURCE = "phone"

        /**
         * The version of how the files are listed to the index ([PhoneListing]). It is part of
         * the stamp, so a change to the listing reads the phone again.
         */
        private const val SHELF_VERSION = 3

        /** How many files the index is handed at a time. */
        private const val PAGE = 2_000

        /** The longest the library answers without checking the phone, when nothing said it changed. */
        const val CHECK_EVERY_MS = 30_000L

        /** How long the phone's audio is quiet before a change is read. */
        const val SETTLE_MS = 3_000L

        private const val TAG = "IndexedPhoneLibrary"

        private val NOTHING_FOUND = SectionedSearch.Sections(emptyList(), emptyList(), emptyList())

        /** The phone's library over the index in [index], reading the phone's media index and any [extraCatalogs]. */
        fun of(
            context: Context,
            index: Lazy<MusicIndex>,
            extraCatalogs: () -> List<Pair<IndexCatalog, (Int) -> ListedPage>> = { emptyList() },
        ): IndexedPhoneLibrary {
            val app = context.applicationContext
            val access = MediaStoreAudio(app)
            return IndexedPhoneLibrary(
                access::hasPermission,
                PhoneShelfReader(app.contentResolver),
                index,
                Words.of(app),
                extraCatalogs = extraCatalogs,
            )
        }
    }
}
