// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.content.Context
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.util.LruCache
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import nl.mattix.alpaca.backend.pack.PackDetails
import nl.mattix.alpaca.core.shared.IndexTrack

/** A release is associated with an exact source URI, never inferred from the artist or cover. */
internal data class TrackRelease(
    val title: String,
    val year: Int = 0,
)

/** A pack's recent album pages and individual track answers. The pack may lack trackInfo. */
internal class PackReleases(
    private val request: suspend (String) -> PackDetails?,
) {
    private val pages = LruCache<String, List<TrackRelease>>(1024)
    private val details = LruCache<String, PackDetails>(32)
    private val gate = Mutex()

    @Synchronized
    fun remember(
        uri: String,
        release: TrackRelease,
    ) {
        if (release.title.isBlank()) return
        val existing = pages.get(uri).orEmpty().filterNot { it.title == release.title }
        pages.put(uri, (listOf(release) + existing).take(8))
    }

    fun albums(uri: String): List<TrackRelease> = pages.get(uri).orEmpty()

    /** Concurrent artwork, player and File Info reads can reuse a successful answer. */
    suspend fun lookup(
        uri: String,
        refresh: Boolean = false,
    ): PackDetails? {
        val known = details.get(uri)
        if (!refresh && known != null) return known
        return gate.withLock {
            val shared = details.get(uri)
            if (shared != null && shared !== known) return@withLock shared
            request(uri)?.also { details.put(uri, it) }
        }
    }
}

/** Keep all verified album memberships. Source details describe the actual release being played. */
internal fun releasesFor(
    indexed: IndexTrack?,
    albums: List<TrackRelease>,
    tags: Map<String, String> = emptyMap(),
): List<TrackRelease> =
    buildList {
        val title = tags["album"].orEmpty()
        if (title.isNotBlank()) add(TrackRelease(title, tags["year"]?.toIntOrNull() ?: 0))
        addAll(albums)
        if (indexed != null && indexed.album.isNotBlank()) add(TrackRelease(indexed.album, indexed.year))
        tags["also_on"]?.lineSequence()?.filter(String::isNotBlank)?.forEach { add(TrackRelease(it)) }
    }.groupBy { it.title.trim().lowercase() }
        .values
        .map { same -> same.firstOrNull { it.year > 0 } ?: same.first() }

/** On IO. An album page also works with a pack that predates the trackInfo question. */
internal fun knownReleases(
    app: Context,
    uri: String,
    pack: PackSource?,
): List<TrackRelease> {
    val pages = pack?.releases?.albums(uri).orEmpty()
    val stored = runCatching { Libraries.index(app).releases(uri) }.getOrDefault(emptyList())
    return pages + stored
}

/** A file picked outside the library can still have an embedded album tag. */
internal fun embeddedRelease(
    app: Context,
    uri: String,
): TrackRelease? {
    if (!uri.startsWith("content:") && !uri.startsWith("file:")) return null
    val album =
        runCatching {
            val reader = MediaMetadataRetriever()
            try {
                reader.setDataSource(app, Uri.parse(ReadableUri(app).of(uri)))
                reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ALBUM)
            } finally {
                reader.release()
            }
        }.getOrNull()?.takeIf(String::isNotBlank) ?: return null
    return TrackRelease(album)
}
