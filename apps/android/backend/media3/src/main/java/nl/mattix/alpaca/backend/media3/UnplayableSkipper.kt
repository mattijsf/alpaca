// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.backend.media3

import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.common.Timeline

/**
 * Tracks consecutive playback failures so [Media3Backend] skips past missing or unreadable
 * tracks (matching Winamp) instead of stopping dead on the first broken entry, while never
 * looping forever on a wholly unplayable playlist.
 */
internal class UnplayableSkipper {
    /** Indices that already failed in the current continuous skip chain. */
    private val failedIndices = HashSet<Int>()

    /** Weighted consecutive failure count (streams cost more than local files). */
    private var budgetUsed = 0

    /** Whether at least one track opened cleanly since playback was last started. */
    private var heardSinceStart = false

    /** Clears failure memory when a track starts playing cleanly. */
    fun markReady() {
        heardSinceStart = true
        failedIndices.clear()
        budgetUsed = 0
    }

    /** Resets all state on an explicit transport or queue action. */
    fun reset() {
        failedIndices.clear()
        budgetUsed = 0
        heardSinceStart = false
    }

    /**
     * Records a failure at [failedAt] and returns the next candidate index to try, or null
     * when playback should stop.
     */
    fun nextAfter(
        failedAt: Int,
        queueSize: Int,
        isStream: Boolean,
        player: Player,
    ): Int? {
        if (queueSize <= 1) return null
        failedIndices += failedAt
        budgetUsed += if (isStream) STREAM_WEIGHT else 1
        if (budgetUsed >= MAX_BUDGET) return null
        val wrap = player.repeatMode != Player.REPEAT_MODE_OFF || !heardSinceStart
        val candidate = nextIndex(failedAt, queueSize, wrap, player.shuffleModeEnabled, player.currentTimeline)
        return candidate?.takeIf { it !in failedIndices }
    }

    private fun nextIndex(
        failedAt: Int,
        queueSize: Int,
        wrap: Boolean,
        shuffle: Boolean,
        timeline: Timeline,
    ): Int? =
        if (shuffle && !timeline.isEmpty) {
            val to = timeline.getNextWindowIndex(failedAt, Player.REPEAT_MODE_OFF, true)
            when {
                to != C.INDEX_UNSET -> to
                wrap -> timeline.getFirstWindowIndex(true).takeIf { it != C.INDEX_UNSET }
                else -> null
            }
        } else {
            when {
                failedAt + 1 < queueSize -> failedAt + 1
                wrap -> 0
                else -> null
            }
        }

    private companion object {
        /** Up to 100 consecutive dead local files or 5 consecutive failed streams before giving up. */
        const val MAX_BUDGET = 100
        const val STREAM_WEIGHT = 20
    }
}
