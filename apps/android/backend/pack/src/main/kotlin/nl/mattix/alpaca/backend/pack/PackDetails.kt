// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.backend.pack

import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.packapi.PackAnswer
import nl.mattix.alpaca.core.packapi.PackQuestion
import nl.mattix.alpaca.core.packapi.toTrack

/** Optional extra metadata. An absent answer leaves the player's queue and library intact. */
data class PackDetails(
    val track: Track,
    val tags: Map<String, String>,
)

suspend fun PackClient.trackDetails(uri: String): PackDetails? =
    ask(PackQuestion(PackQuestion.TRACK_INFO, id = uri, limit = 1))?.detailsFor(uri)

internal fun PackAnswer.detailsFor(uri: String): PackDetails? {
    val row = tracks.singleOrNull() ?: return null
    if (failed || row.uri != uri) return null
    val tags = playlists.filter { it.id.isNotBlank() && it.name.isNotBlank() }.associate { it.id to it.name }
    return PackDetails(row.toTrack(), tags)
}
