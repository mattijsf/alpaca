// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.player.PlayerFacade
import nl.mattix.alpaca.core.shared.ScreenTrack

/** What the library the core draws asks of the player: songs of the phone to play or to add to the playlist. */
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

    private fun trackOf(track: ScreenTrack) = PhoneRows.track(track.location, track.artist, track.title, track.lengthMs)
}
