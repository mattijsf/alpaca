// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import nl.mattix.alpaca.core.model.BrowseCapabilities
import nl.mattix.alpaca.core.model.LibraryAlbum
import nl.mattix.alpaca.core.model.LibraryArtist
import nl.mattix.alpaca.core.model.LibraryPlaylist
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.playback.BrowseSource
import nl.mattix.alpaca.core.playback.SourceUnreachable
import nl.mattix.alpaca.core.shared.BuiltinSource
import nl.mattix.alpaca.core.shared.SourceAnswer
import nl.mattix.alpaca.core.shared.SourceGroupKind
import nl.mattix.alpaca.core.shared.SourceQuestion
import nl.mattix.alpaca.core.shared.SourceTrack
import java.io.IOException
import kotlin.coroutines.CoroutineContext

/**
 * Adapts a built-in Rust [BuiltinSource] to the Android library's [BrowseSource] contract.
 *
 * Every JNI query runs on [io]; an [IOException] from the source is mapped to
 * [SourceUnreachable] so the library window keeps any cached shelves instead of showing empty.
 */
class BuiltinBrowseSource(
    private val source: BuiltinSource,
    private val scheme: String,
    private val isSignedIn: () -> Boolean,
    private val io: CoroutineContext = Dispatchers.IO,
) : BrowseSource {
    override val capabilities =
        BrowseCapabilities(
            hasArtists = true,
            hasAlbums = true,
            canSearch = true,
            hasPlaylists = true,
            hasCatalogue = true,
        )

    override val available: Boolean get() = isSignedIn()

    /** Cached library tracks from a full-library walk, keyed by synthetic album key. */
    @Volatile
    private var albumTracksByKey: Map<String, List<Track>> = emptyMap()

    override suspend fun artists(): List<LibraryArtist> {
        val groups = askAll(SourceQuestion.Artists).flatMap { it.groups }
        if (groups.isNotEmpty()) {
            return groups.map { LibraryArtist(id = it.id, name = it.name) }
        }
        return allTracks()
            .groupBy { it.albumArtist.ifBlank { it.artist } }
            .entries
            .sortedBy { it.key.lowercase() }
            .map { (name, tracks) ->
                LibraryArtist(
                    id = "$SYNTH_ARTIST$name",
                    name = name,
                    trackCount = tracks.size,
                )
            }
    }

    override suspend fun albums(artistId: String?): List<LibraryAlbum> {
        if (artistId == null) {
            return albumsFromTracks(allTracks())
        }
        if (artistId.startsWith(SYNTH_ARTIST)) {
            val wanted = artistId.removePrefix(SYNTH_ARTIST)
            return albumsFromTracks(
                allTracks().filter { it.albumArtist.ifBlank { it.artist } == wanted },
            )
        }
        return askAll(SourceQuestion.Albums(artistId))
            .flatMap { it.groups }
            .map { LibraryAlbum(id = it.id, title = it.name, artist = it.detail) }
    }

    override suspend fun tracks(albumId: String): List<Track> {
        if (albumId.startsWith(SYNTH_ALBUM)) {
            return albumTracksByKey[albumId] ?: run {
                albumsFromTracks(allTracks())
                albumTracksByKey[albumId].orEmpty()
            }
        }
        return askAll(SourceQuestion.Tracks(albumId)).flatMap { it.tracks }.map(::toTrack)
    }

    override suspend fun search(
        query: String,
        limit: Int,
    ): List<Track> = ask(SourceQuestion.Search(query)).tracks.take(limit).map(::toTrack)

    override suspend fun playlists(): List<LibraryPlaylist> =
        askAll(SourceQuestion.Playlists)
            .flatMap { it.groups }
            .map { LibraryPlaylist(id = it.id, name = it.name, owner = it.detail.ifBlank { null }) }

    override suspend fun playlistTracks(id: String): List<Track> =
        askAll(SourceQuestion.Tracks(id)).flatMap { it.tracks }.map(::toTrack)

    override suspend fun findArtists(
        query: String,
        limit: Int,
    ): List<LibraryArtist> =
        ask(SourceQuestion.Search(query))
            .groups
            .filter { it.kind == SourceGroupKind.ARTIST }
            .take(limit)
            .map { LibraryArtist(id = it.id, name = it.name) }

    private suspend fun ask(
        question: SourceQuestion,
        page: Int = 0,
    ): SourceAnswer =
        withContext(io) {
            try {
                source.ask(question, page)
            } catch (error: IOException) {
                throw SourceUnreachable(error.message ?: "Source unreachable", error)
            }
        }

    private suspend fun askAll(question: SourceQuestion): List<SourceAnswer> {
        val pages = mutableListOf<SourceAnswer>()
        var page = 0
        while (page < MAX_PAGES) {
            val answer = ask(question, page)
            if (answer.unknown) break
            pages.add(answer)
            if (!answer.more) break
            page++
        }
        return pages
    }

    private suspend fun allTracks(): List<SourceTrack> = askAll(SourceQuestion.Tracks()).flatMap { it.tracks }

    private fun albumsFromTracks(tracks: List<SourceTrack>): List<LibraryAlbum> {
        val byKey = LinkedHashMap<String, MutableList<SourceTrack>>()
        tracks.forEach { track ->
            val artist = track.albumArtist.ifBlank { track.artist }
            val key = "$SYNTH_ALBUM$artist\u0000${track.album}"
            byKey.getOrPut(key) { mutableListOf() }.add(track)
        }
        val mapped = LinkedHashMap<String, List<Track>>(byKey.size)
        val albums =
            byKey.entries
                .map { (key, list) ->
                    val sorted =
                        list.sortedWith(
                            compareBy<SourceTrack>(
                                { if (it.disc > 0) it.disc else 1 },
                                { if (it.number > 0) it.number else Int.MAX_VALUE },
                                { it.title.lowercase() },
                            ),
                        )
                    mapped[key] = sorted.map(::toTrack)
                    val first = sorted.first()
                    val artist = first.albumArtist.ifBlank { first.artist }
                    LibraryAlbum(
                        id = key,
                        title = first.album.ifBlank { artist },
                        artist = artist,
                        year = sorted.map { it.year }.filter { it > 0 }.maxOrNull(),
                        trackCount = sorted.size,
                    )
                }.sortedBy { it.title.lowercase() }
        albumTracksByKey = mapped
        return albums
    }

    private fun toTrack(track: SourceTrack): Track {
        val uri = "$scheme:${track.id}"
        return Track(
            id = uri,
            artist = track.artist,
            title = track.title,
            durationMs = track.lengthMs.toLong(),
            uri = uri,
        )
    }

    private companion object {
        const val SYNTH_ARTIST = "builtin-artist::"
        const val SYNTH_ALBUM = "builtin-album::"
        const val MAX_PAGES = 500
    }
}
