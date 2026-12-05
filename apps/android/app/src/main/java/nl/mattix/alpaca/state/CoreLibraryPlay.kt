// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.player.PlayerFacade
import nl.mattix.alpaca.core.shared.ScreenTrack

/** What the library the core draws asks of the player: songs of the phone or connected sources to play or enqueue. */
class CoreLibraryPlay internal constructor(
    private val facade: PlayerFacade,
) {
    /** Plays [tracks] in place of the playlist, from the one at [from], or from the first for null. */
    fun play(
        tracks: List<ScreenTrack>,
        from: Int?,
    ) = facade.playQueue(tracks.map(::trackOf), from ?: 0)

    /** Adds [tracks] after what the playlist has. */
    fun enqueue(tracks: List<ScreenTrack>) = facade.enqueue(tracks.map(::trackOf))

    private fun trackOf(track: ScreenTrack): Track {
        val extra = BuiltinSourceRegistry.added.firstOrNull { track.location.startsWith("${it.scheme}:") }
        if (extra != null) {
            return Track(
                id = track.location,
                artist = track.artist,
                title = track.title,
                durationMs = track.lengthMs.toLong(),
                uri = track.location,
            )
        }
        return PhoneRows.track(track.location, track.artist, track.title, track.lengthMs)
    }
}
