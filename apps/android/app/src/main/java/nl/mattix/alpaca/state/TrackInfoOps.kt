// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.model.TrackInfo
import nl.mattix.alpaca.core.model.displayName
import nl.mattix.alpaca.core.model.durationSec
import nl.mattix.alpaca.core.player.TrackInfoSource

/**
 * Winamp's Alt+3: asks a source to describe a track and shows the answer.
 *
 * The reading happens off the main thread. What a source cannot add, the queue's own row
 * supplies, so the box is never empty.
 */
class TrackInfoOps(
    private val state: WinampState,
    private val source: TrackInfoSource,
    private val scope: CoroutineScope,
    private val words: Words,
    private val tapRate: () -> Int? = { null },
) {
    /** The track a playlist menu entry acts on: the first selected row, else [row]. */
    fun trackFor(row: Int): Track? {
        val chosen = state.selectedRows.minOrNull() ?: row
        return state.playlist.getOrNull(chosen)
    }

    /**
     * Opens the box for [track] with what the queue knows (title, artist, length), then
     * replaces it with the source's fuller answer when there is one.
     */
    fun show(track: Track?) {
        if (track == null) return
        // the queue's own row is shown at once, because reading a file takes a moment; the
        // fuller answer replaces it in place
        val current = track == state.currentTrack
        val khz = if (current) state.sampleRateKhz else track.sampleRateKhz
        val rate =
            if (current && !state.connecting && state.transport != nl.mattix.alpaca.core.model.Transport.Stopped) {
                tapRate()?.takeIf { it / HZ_PER_KHZ == khz }
            } else {
                null
            }
        val row = if (current) track.copy(bitrateKbps = state.bitrateKbps) else track
        val channels = state.streamChannels.takeIf { current }

        fun TrackInfo.snapshot() = copy(track = row, sampleRateHz = rate ?: khz?.times(HZ_PER_KHZ), channels = channels)
        val opened = fallback(track)?.snapshot()
        state.trackInfo = opened
        scope.launch {
            val full =
                if (track.isStream) {
                    // a station has no file to ask
                    stationInfo(track) ?: fallback(track)
                } else {
                    source.describe(track) ?: fallback(track)
                }
            // only into the box this call opened: the listener may have closed it or opened
            // another one meanwhile
            if (state.trackInfo === opened) state.trackInfo = full?.snapshot()
        }
    }

    /**
     * What there is to say about a station: its name, genre and website from the stream's
     * headers, what it says it is playing, its address, and the bitrate and sample rate.
     */
    private fun stationInfo(track: Track): TrackInfo? {
        val headers = state.station
        return TrackInfo.of(
            // the broadcaster's own name where it gave one, else the name the listener typed
            heading = headers?.name ?: track.defaultName?.takeIf { it.isNotEmpty() } ?: track.title,
            lines =
                listOf(
                    words.get(R.string.info_station) to (headers?.name ?: track.defaultName?.takeIf { it.isNotEmpty() }),
                    words.get(R.string.info_genre) to headers?.genre,
                    // blank until the stream sends metadata
                    words.get(R.string.info_now_playing) to nowPlaying(track),
                    words.get(R.string.info_url) to track.uri,
                    words.get(R.string.info_website) to headers?.url,
                    // the track's value where there is one, else the header's
                    words.get(R.string.info_bitrate) to (track.bitrateKbps ?: headers?.bitrateKbps)?.let { "$it kbps" },
                    words.get(R.string.info_sample_rate) to
                        (state.liveSampleRateKhz(track) ?: track.sampleRateKhz)?.let { "$it kHz" },
                ),
            location = track.uri,
        )
    }

    /** Artist and title as the stream gave them, or nothing while it has not. */
    private fun nowPlaying(track: Track): String? {
        val song = track.displayName.takeIf { it.isNotBlank() } ?: return null
        // before any metadata arrives the row shows the station's own name, which is not
        // repeated under "Now playing"
        return song.takeIf { it != track.defaultName }
    }

    private fun fallback(track: Track) =
        TrackInfo.of(
            heading = track.title,
            lines =
                listOf(
                    words.get(R.string.info_title) to track.title,
                    words.get(R.string.info_artist) to track.artist,
                    // durationSec is 0 for a station, which leaves the line blank
                    words.get(R.string.info_length) to
                        track.durationSec.takeIf { it > 0 }?.let { seconds ->
                            "%d:%02d".format(seconds / SECONDS_PER_MINUTE, seconds % SECONDS_PER_MINUTE)
                        },
                    words.get(R.string.info_bitrate) to track.bitrateKbps?.let { "$it kbps" },
                    words.get(R.string.info_sample_rate) to
                        (state.liveSampleRateKhz(track) ?: track.sampleRateKhz)?.let { "$it kHz" },
                ),
            location = track.uri,
        )

    private companion object {
        const val HZ_PER_KHZ = 1000
        const val SECONDS_PER_MINUTE = 60
    }
}
