// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.content.Context
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import nl.mattix.alpaca.backend.pack.PackBrowse
import nl.mattix.alpaca.core.model.LibraryAlbum
import nl.mattix.alpaca.core.playback.BrowseGroups
import nl.mattix.alpaca.core.playback.BrowseSource
import nl.mattix.alpaca.core.shared.IndexCatalog
import nl.mattix.alpaca.core.shared.ListedPage
import nl.mattix.alpaca.core.shared.ListedTrack
import nl.mattix.alpaca.core.shared.MusicIndex
import java.io.File
import java.util.concurrent.ConcurrentHashMap

/**
 * One library per source, for the library window, which chooses the source it shows.
 *
 * Cached per source, so the window can ask on every draw and a source keeps the shelves it
 * fetched while another is shown. A source's library is kept in the library's own index
 * ([CachedSourceLibrary]), with its folders and genres when its app says it gives them
 * ([GroupedSourceLibrary]), and a source with no library to give gets the phone's.
 * The phone's is one for the whole process: it follows the phone's audio
 * ([IndexedPhoneLibrary.follow]) from its first use.
 */
object Libraries {
    fun of(
        context: Context,
        source: MusicSource,
    ): BrowseSource {
        if (source == MusicSource.LOCAL) return phone(context)
        val app = context.applicationContext
        return synchronized(this) {
            held.getOrPut(source) {
                val extra = BuiltinSourceRegistry.allExtras().firstOrNull { it.source == source }
                val browse = extra?.browse(app)
                val offered = (extra as? PackSource)?.groupsOffered(app) ?: GroupsOffered.NONE
                when {
                    browse == null -> {
                        phone(app)
                    }

                    browse is BrowseGroups && offered.any -> {
                        GroupedSourceLibrary(keyOf(source), browse, browse, offered, index(app), background, wholeOf = ::wholeOf)
                    }

                    else -> {
                        CachedSourceLibrary(keyOf(source), browse, index(app), background, wholeOf = ::wholeOf)
                    }
                }
            }
        }
    }

    /** The phone's library, over the index shared with the desktop apps. */
    fun phone(context: Context): IndexedPhoneLibrary =
        synchronized(this) {
            val app = context.applicationContext
            phone ?: IndexedPhoneLibrary
                .of(app, lazy { MusicIndex.openOrStartOver(musicFile(app)) }, extraCatalogs = { builtinCatalogs(app) })
                .also {
                    it.follow(app)
                    phone = it
                }
        }

    /** Last set of active source keys synced into `music.db` during this process. */
    @Volatile
    private var lastSyncedSources: Set<String>? = null

    /** Returns true if the active source set changed since the last sync, and records it. */
    fun shouldResyncSources(activeKeys: Set<String>): Boolean =
        synchronized(this) {
            if (lastSyncedSources == activeKeys) {
                false
            } else {
                lastSyncedSources = activeKeys
                true
            }
        }

    /** The file of the index the phone's music is in; the library the core draws reads it too. */
    fun musicFile(context: Context): File = File(context.applicationContext.noBackupFilesDir, MUSIC_FILE)

    /**
     * Drops one source's cached library, so the next call builds it again (after a sign-in or
     * sign-out). The phone's is kept and checks the phone again before its next answer.
     */
    fun forget(source: MusicSource) {
        synchronized(this) {
            lastSyncedSources = null
            phone?.markDirty()
            if (source != MusicSource.LOCAL) held.remove(source)
        }
    }

    /**
     * Drops what the index keeps of [source] as well, when nobody is signed in to it any more:
     * the next account may be somebody else's.
     */
    fun clear(source: MusicSource) {
        forget(source)
        val kept = synchronized(this) { index } ?: return
        if (source != MusicSource.LOCAL) background.launch { kept.clear(keyOf(source)) }
    }

    /**
     * What the library knows of the tracks at [uris] besides artist and title, by their address:
     * the phone's from its index, a source's from what is kept of it. Blocks.
     */
    fun infoOf(
        context: Context,
        uris: Collection<String>,
    ): Map<String, TrackInfo> = index(context).infoOf(uris) + phone(context).infoOf(uris)

    /** The fields the library has for at least one song, of the phone or of a source. Blocks. */
    fun knownFields(context: Context): Set<TrackField> = index(context).knownFields() + phone(context).knownFields()

    /** What is kept of the sources' libraries, one for the whole process. */
    fun index(context: Context): LibraryIndex =
        synchronized(this) { index ?: LibraryIndex(context.applicationContext).also { index = it } }

    /** A source's name in the index, apart from the phone's. */
    private fun keyOf(source: MusicSource) = "source:${source.id}"

    /** Whether a source's pack walked its last question to the end. */
    private fun wholeOf(browse: BrowseSource) = (browse as? PackBrowse)?.whole?.value ?: true

    /** Where the questions a stored answer asks behind it run, for as long as the process. */
    private val background = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    private val held = mutableMapOf<MusicSource, BrowseSource>()
    private var phone: IndexedPhoneLibrary? = null
    private var index: LibraryIndex? = null

    /** The file of the phone's music as the shared index keeps it; nothing in it cannot be read again. */
    private const val MUSIC_FILE = "music-index.db"
}

private fun builtinCatalogs(context: Context): List<Pair<IndexCatalog, (Int) -> ListedPage>> {
    val builtins =
        BuiltinSourceRegistry.added
            .filter { it.looksSignedIn(context) }
            .map { extra ->
                val catalog =
                    IndexCatalog(
                        key = extra.scheme,
                        name = extra.descriptor.name,
                        place = "${extra.scheme}:",
                        stamp = extra.catalogStamp(),
                    )
                catalog to { page: Int -> extra.catalogPage(page) }
            }
    val packs =
        PackSources.found
            .filter { it.looksSignedIn(context) }
            .mapNotNull { pack -> packCatalog(context, pack) }
    return builtins + packs
}

internal object PackArtCache {
    // Browse callbacks are session-local. Share recent URLs with the player and queue,
    // keeping case-sensitive track IDs and leaving search results out of the disk index.
    private const val MAX_RECENT = 4096
    private val recent = android.util.LruCache<String, String>(MAX_RECENT)

    fun remember(
        key: String,
        url: String,
    ) {
        recent.put(key, url)
    }

    fun cached(key: String): String? = recent.get(key) ?: urls[key.lowercase()]

    private val urls = ConcurrentHashMap<String, String>()

    @Volatile
    private var loaded = false

    fun lookup(
        context: Context,
        key: String,
    ): String? {
        ensureLoaded(context)
        return cached(key)
    }

    fun put(
        key: String,
        url: String,
    ) {
        urls[key.lowercase()] = url
    }

    fun ensureLoaded(context: Context) {
        if (loaded) return
        synchronized(this) {
            if (loaded) return
            val file = file(context)
            if (file.isFile) {
                runCatching {
                    file.forEachLine { line ->
                        val tab = line.indexOf('\t')
                        if (tab > 0 && tab < line.lastIndex) {
                            urls.putIfAbsent(line.substring(0, tab).lowercase(), line.substring(tab + 1))
                        }
                    }
                }
            }
            loaded = true
        }
    }

    fun save(context: Context) {
        if (urls.isEmpty()) return
        runCatching {
            val file = file(context)
            val tmp = File(file.parentFile, "${file.name}.tmp")
            tmp.bufferedWriter().use { out ->
                for ((k, v) in urls) {
                    out.write(k)
                    out.write('\t'.code)
                    out.write(v)
                    out.newLine()
                }
            }
            tmp.renameTo(file)
        }
    }

    private fun file(context: Context): File = File(context.applicationContext.noBackupFilesDir, "pack-art-urls.tsv")
}

private const val PACK_ALBUMS_PER_PAGE = 10
private const val MAX_PACK_INDEX_ALBUMS = 100

private fun packCatalog(
    context: Context,
    pack: PackSource,
): Pair<IndexCatalog, (Int) -> ListedPage>? {
    PackArtCache.ensureLoaded(context)
    val browse = pack.browse(context) ?: return null
    val scheme = pack.source.id.lowercase()
    val albums: List<LibraryAlbum> =
        runBlocking(Dispatchers.IO) {
            runCatching { browse.albums(null) }.getOrDefault(emptyList())
        }
    val capped = albums.take(MAX_PACK_INDEX_ALBUMS)
    val stamp = "$scheme:v3:${capped.size}:${capped.firstOrNull()?.id.orEmpty()}"
    val catalog =
        IndexCatalog(
            key = scheme,
            name = pack.source.label,
            place = "$scheme:",
            stamp = stamp,
        )
    return catalog to { page ->
        val start = page * PACK_ALBUMS_PER_PAGE
        if (start >= capped.size) {
            PackArtCache.save(context)
            ListedPage(emptyList(), more = false)
        } else {
            val slice = capped.subList(start, (start + PACK_ALBUMS_PER_PAGE).coerceAtMost(capped.size))
            val tracks =
                runBlocking(Dispatchers.IO) {
                    coroutineScope {
                        slice
                            .map { album ->
                                async {
                                    album to runCatching { browse.tracks(album.id) }.getOrDefault(emptyList())
                                }
                            }.awaitAll()
                    }.flatMap { (album, found) ->
                        val albumArt = found.firstNotNullOfOrNull { it.artworkUri?.takeIf(String::isNotBlank) }
                        if (albumArt != null) {
                            PackArtCache.put("$scheme:album:${album.id}", albumArt)
                        }
                        buildList {
                            found.forEachIndexed { idx, t ->
                                val raw = t.uri?.takeIf { it.isNotBlank() } ?: t.id
                                val id =
                                    if (raw.startsWith("$scheme:", ignoreCase = true)) {
                                        raw.substring(scheme.length + 1)
                                    } else {
                                        raw
                                    }
                                if (id.isNotBlank()) {
                                    t.artworkUri?.takeIf { it.isNotBlank() }?.let {
                                        PackArtCache.put("$scheme:$id", it)
                                    }
                                    val albumArtist =
                                        if (album.artist.equals(t.artist, ignoreCase = true)) "" else album.artist
                                    add(
                                        ListedTrack(
                                            id = id,
                                            title = t.title,
                                            artist = t.artist,
                                            album = album.title,
                                            albumArtist = albumArtist,
                                            genre = "",
                                            year = album.year ?: 0,
                                            number = idx + 1,
                                            disc = 1,
                                            lengthMs = t.durationMs.coerceIn(0L, Int.MAX_VALUE.toLong()).toInt(),
                                            added = 0L,
                                        ),
                                    )
                                }
                            }
                        }
                    }
                }
            val more = start + slice.size < capped.size
            if (!more) PackArtCache.save(context)
            ListedPage(tracks, more = more)
        }
    }
}
