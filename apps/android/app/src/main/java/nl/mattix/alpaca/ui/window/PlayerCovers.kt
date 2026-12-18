// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import nl.mattix.alpaca.core.model.Track
import nl.mattix.walkit.AlbumArt

internal data class CoverRequest(
    val location: String,
    val artworkUri: String?,
)

private fun Track?.cover(): CoverRequest? = this?.uri?.let { CoverRequest(it, artworkUri) }

/**
 * One visible cover and one speculative decode, scoped to the portrait player. Selection
 * and publication run on the UI thread. The loader does all fetching and decoding off it.
 */
internal class PlayerCovers(
    private val scope: CoroutineScope,
    private val load: suspend (CoverRequest, Boolean) -> AlbumArt?,
    private val publish: (AlbumArt?) -> Unit,
) {
    private var current: CoverRequest? = null
    private var showing: Job? = null
    private var next: CoverRequest? = null
    private var prepared: Deferred<AlbumArt?>? = null

    fun update(
        track: Track?,
        following: Track?,
    ) {
        val request = track.cover()
        if (showing == null || request != current) {
            showing?.cancel()
            current = request
            val ready = if (request != null && request == next) prepared else null
            if (ready != null) {
                prepared = null
                next = null
            }
            // A completed preload can replace the art before the next frame.
            showing = scope.launch(start = CoroutineStart.UNDISPATCHED) { display(request, ready) }
        }
        val wanted = following.cover()?.takeIf { request != null && it != request }
        if (wanted == next) return
        prepared?.cancel()
        next = wanted
        prepared = wanted?.let { prepare(it) }
    }

    private fun prepare(request: CoverRequest): Deferred<AlbumArt?> {
        // A skip during the delay starts the lazy load immediately by awaiting it.
        val work = scope.async(start = CoroutineStart.LAZY) { load(request, false) }
        val visible = showing
        scope.launch {
            visible?.join()
            delay(150)
            work.start()
        }
        return work
    }

    private suspend fun display(
        request: CoverRequest?,
        ready: Deferred<AlbumArt?>?,
    ) = coroutineScope {
        if (request == null) {
            publish(null)
            return@coroutineScope
        }
        // Hold the previous image over a normal cache miss, but never leave a different
        // album on screen throughout a network timeout.
        val expiry =
            launch {
                delay(1_500)
                publish(null)
            }
        try {
            val picture = ready?.await() ?: load(request, true)
            ensureActive()
            publish(picture)
        } finally {
            expiry.cancel()
            ready?.cancel()
        }
    }
}
