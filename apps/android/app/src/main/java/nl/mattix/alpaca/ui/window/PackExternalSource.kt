// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import android.content.Context
import android.util.LruCache
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import nl.mattix.alpaca.core.model.LibraryAlbum
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.playback.BrowseGroups
import nl.mattix.alpaca.core.playback.BrowseSource
import nl.mattix.alpaca.state.PackArtCache
import nl.mattix.alpaca.state.PackSource
import nl.mattix.alpaca.state.TrackRelease
import uniffi.alpaca_mobile_ffi.ExternalMusicSourceCallback
import uniffi.alpaca_mobile_ffi.FfiException
import java.net.HttpURLConnection
import java.net.URL

/**
 * Bridges an installed Android [PackSource] into the shared Rust `AlpacaMobileSession`
 * via UniFFI [ExternalMusicSourceCallback].
 */
internal class PackExternalSource(
    private val app: Context,
    private val pack: PackSource,
) : ExternalMusicSourceCallback {
    private val scheme: String = pack.source.id.lowercase()

    // Keep album titles across artist and library page changes, without another binder call.
    private val cachedAlbums = LruCache<String, LibraryAlbum>(2048)

    override fun id(): String = scheme

    override fun name(): String = pack.source.label

    override fun accountName(): String? = if (pack.looksSignedIn(app)) pack.source.label else null

    override fun ask(
        kind: String,
        id: String,
        page: UInt,
    ): String {
        val browse =
            pack.browse(app)
                ?: throw FfiException.Source("${pack.source.label} is not ready")
        return runBlocking(Dispatchers.IO) {
            runCatching { answer(browse, kind, id, page.toInt()) }
                .getOrElse { err ->
                    throw FfiException.Source(err.message ?: "${pack.source.label} failed to answer $kind")
                }
        }
    }

    override fun picture(id: String): ByteArray? {
        val cleanId = id.removePrefix("$scheme:")
        val url =
            PackArtCache.lookup(app, "$scheme:$cleanId")
                ?: PackArtCache.lookup(app, id)
                ?: return null
        return fetchUrlBytes(url)
    }

    private suspend fun answer(
        browse: BrowseSource,
        kind: String,
        id: String,
        page: Int,
    ): String =
        when (kind) {
            "tracks" -> answerTracks(browse, id, page)
            "albums" -> answerAlbums(browse, id, page)
            "artists" -> answerArtists(browse, page)
            "playlists" -> answerPlaylists(browse, page)
            "search" -> answerSearch(browse, id, page)
            "folders" -> answerFolders(browse, page)
            "genres" -> answerGenres(browse, page)
            "stamp" -> answerStamp(browse)
            else -> "unknown\n"
        }

    private suspend fun answerTracks(
        browse: BrowseSource,
        id: String,
        page: Int,
    ): String {
        // Companion packs serve albums, artists, playlists, and search on demand; do not walk
        // every album sequentially during a bulk catalog scan.
        if (id.isEmpty() || page > 0) return ""
        val sb = StringBuilder()
        when {
            id.startsWith("album:") -> {
                val albumId = id.removePrefix("album:")
                val album = cachedAlbums.get(albumId)
                val tracks = browse.tracks(albumId)
                appendAlbumTracks(sb, album, tracks, fallbackAlbumId = albumId)
            }

            id.startsWith("playlist:") -> {
                val tracks = browse.playlistTracks(id.removePrefix("playlist:"))
                tracks.forEachIndexed { idx, t -> appendTrack(sb, t, albumName = "", year = 0, number = idx + 1) }
            }

            id.startsWith("folder:") -> {
                val groups = browse as? BrowseGroups ?: return "unknown\n"
                groups.folderTracks(id.removePrefix("folder:")).forEach { t -> appendTrack(sb, t) }
            }

            id.startsWith("genre:") -> {
                val groups = browse as? BrowseGroups ?: return "unknown\n"
                groups.genreTracks(id.removePrefix("genre:")).forEach { t -> appendTrack(sb, t) }
            }

            id.startsWith("artist:") -> {
                val albums = browse.albums(id.removePrefix("artist:"))
                for (album in albums.take(MAX_ARTIST_ALBUMS)) {
                    val tracks = runCatching { browse.tracks(album.id) }.getOrDefault(emptyList())
                    appendAlbumTracks(sb, album, tracks)
                }
            }

            else -> {
                val tracks = browse.tracks(id)
                tracks.forEach { t -> appendTrack(sb, t) }
            }
        }
        return sb.toString()
    }

    private suspend fun answerAlbums(
        browse: BrowseSource,
        id: String,
        page: Int,
    ): String {
        if (page > 0) return ""
        val artistId = id.removePrefix("artist:").takeIf { it.isNotEmpty() }
        val albums = browse.albums(artistId)
        val sb = StringBuilder()
        for (album in albums) {
            cachedAlbums.put(album.id, album)
            sb.appendLine(
                tabLine(
                    "group",
                    "album:${album.id}",
                    album.title,
                    album.artist,
                    "album",
                ),
            )
        }
        return sb.toString()
    }

    private suspend fun answerArtists(
        browse: BrowseSource,
        page: Int,
    ): String {
        if (page > 0) return ""
        val sb = StringBuilder()
        for (artist in browse.artists()) {
            sb.appendLine(tabLine("group", "artist:${artist.id}", artist.name, "", "artist"))
        }
        return sb.toString()
    }

    private suspend fun answerPlaylists(
        browse: BrowseSource,
        page: Int,
    ): String {
        if (page > 0) return ""
        val sb = StringBuilder()
        for (playlist in browse.playlists()) {
            val detail =
                buildList {
                    playlist.trackCount?.takeIf { it > 0 }?.let { add("$it tracks") }
                    playlist.owner?.takeIf { it.isNotBlank() }?.let { add("by $it") }
                }.joinToString(", ")
            sb.appendLine(tabLine("group", "playlist:${playlist.id}", playlist.name, detail, "playlist"))
        }
        return sb.toString()
    }

    private suspend fun answerSearch(
        browse: BrowseSource,
        query: String,
        page: Int,
    ): String {
        if (page > 0 || query.isBlank()) return ""
        val sb = StringBuilder()
        for (track in browse.search(query)) {
            appendTrack(sb, track)
        }
        for (artist in runCatching { browse.findArtists(query) }.getOrDefault(emptyList())) {
            sb.appendLine(tabLine("group", "artist:${artist.id}", artist.name, "", "artist"))
        }
        return sb.toString()
    }

    private suspend fun answerFolders(
        browse: BrowseSource,
        page: Int,
    ): String {
        if (!pack.groupsOffered(app).folders) return "unknown\n"
        if (page > 0) return ""
        val groups = browse as? BrowseGroups ?: return "unknown\n"
        val sb = StringBuilder()
        for (folder in groups.folders()) {
            val detail =
                folder.trackCount
                    ?.takeIf { it > 0 }
                    ?.toString()
                    .orEmpty()
            sb.appendLine(tabLine("group", "folder:${folder.id}", folder.name, detail, "folder"))
        }
        return sb.toString()
    }

    private suspend fun answerGenres(
        browse: BrowseSource,
        page: Int,
    ): String {
        if (!pack.groupsOffered(app).genres) return "unknown\n"
        if (page > 0) return ""
        val groups = browse as? BrowseGroups ?: return "unknown\n"
        val sb = StringBuilder()
        for (genre in groups.genres()) {
            val detail =
                genre.trackCount
                    ?.takeIf { it > 0 }
                    ?.toString()
                    .orEmpty()
            sb.appendLine(tabLine("group", "genre:${genre.id}", genre.name, detail, "genre"))
        }
        return sb.toString()
    }

    private suspend fun answerStamp(browse: BrowseSource): String {
        val albums = browse.albums(null)
        albums.forEach { cachedAlbums.put(it.id, it) }
        return "stamp\t${pack.source.id}:${albums.size}:${albums.firstOrNull()?.id.orEmpty()}\n"
    }

    private fun appendAlbumTracks(
        sb: StringBuilder,
        album: LibraryAlbum?,
        tracks: List<Track>,
        fallbackAlbumId: String? = null,
    ) {
        val albumId = album?.id ?: fallbackAlbumId
        val firstArt = tracks.firstNotNullOfOrNull { it.artworkUri?.takeIf(String::isNotBlank) }
        if (albumId != null && firstArt != null) {
            PackArtCache.remember("$scheme:album:$albumId", firstArt)
        }
        tracks.forEachIndexed { idx, track ->
            appendTrack(
                sb = sb,
                track = track,
                albumName = album?.title.orEmpty(),
                albumArtist = album?.artist.orEmpty(),
                year = album?.year ?: 0,
                number = idx + 1,
            )
        }
    }

    internal fun appendTrack(
        sb: StringBuilder,
        track: Track,
        albumName: String = "",
        albumArtist: String = "",
        year: Int = 0,
        number: Int = 0,
    ) {
        val rawUri = track.uri?.takeIf { it.isNotBlank() } ?: track.id
        val trackId =
            if (rawUri.startsWith("$scheme:", ignoreCase = true)) {
                rawUri.substring(scheme.length + 1)
            } else {
                rawUri
            }
        if (trackId.isBlank()) return
        if (albumName.isNotBlank()) pack.releases.remember("$scheme:$trackId", TrackRelease(albumName, year))
        track.artworkUri?.takeIf { it.isNotBlank() }?.let { PackArtCache.remember("$scheme:$trackId", it) }
        val durationMs = track.durationMs.coerceIn(0L, Int.MAX_VALUE.toLong()).toInt()
        val albumArtistCol = if (albumArtist.equals(track.artist, ignoreCase = true)) "" else albumArtist
        sb.appendLine(
            tabLine(
                "track",
                trackId,
                track.title,
                track.artist,
                albumName,
                if (durationMs > 0) durationMs.toString() else "",
                if (number > 0) number.toString() else "",
                "",
                if (year > 0) year.toString() else "",
                "",
                albumArtistCol,
            ),
        )
    }

    companion object {
        private const val MAX_ARTIST_ALBUMS = 25
        private const val CONNECT_TIMEOUT_MS = 8_000
        private const val READ_TIMEOUT_MS = 10_000
        private const val MAX_IMAGE_BYTES = 16 * 1024 * 1024

        private fun tabLine(vararg parts: String): String =
            parts.joinToString("\t") { part ->
                part.replace('\t', ' ').replace('\n', ' ').replace('\r', ' ')
            }

        private fun fetchUrlBytes(url: String): ByteArray? =
            runCatching {
                val conn =
                    (URL(url).openConnection() as HttpURLConnection).apply {
                        connectTimeout = CONNECT_TIMEOUT_MS
                        readTimeout = READ_TIMEOUT_MS
                        instanceFollowRedirects = true
                    }
                try {
                    if (conn.responseCode !in 200..299) return@runCatching null
                    val bytes = conn.inputStream.use { it.readBytes() }
                    bytes.takeIf { it.isNotEmpty() && it.size <= MAX_IMAGE_BYTES }
                } finally {
                    conn.disconnect()
                }
            }.getOrNull()
    }
}
