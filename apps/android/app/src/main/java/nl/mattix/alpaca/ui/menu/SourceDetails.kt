// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.menu

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.graphics.drawable.toBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.withContext
import nl.mattix.alpaca.backend.pack.PackDetails
import nl.mattix.alpaca.core.model.TrackInfo
import nl.mattix.alpaca.core.shared.IndexTrack
import nl.mattix.alpaca.mobile.FileInfoSourceVm
import nl.mattix.alpaca.mobile.FileInfoVm
import nl.mattix.alpaca.mobile.TechnicalInfoVm
import nl.mattix.alpaca.mobile.TrackStatsVm
import nl.mattix.alpaca.state.ExtraSource
import nl.mattix.alpaca.state.Libraries
import nl.mattix.alpaca.state.PackSource
import nl.mattix.alpaca.state.TrackRelease
import nl.mattix.alpaca.state.knownReleases
import nl.mattix.alpaca.state.normalizeSourceLocation
import nl.mattix.alpaca.state.releasesFor
import nl.mattix.alpaca.ui.window.AndroidMobileBridge

internal data class SourceDetails(
    val indexed: IndexTrack? = null,
    val pack: PackDetails? = null,
    val icon: ImageBitmap? = null,
    val albums: List<TrackRelease> = emptyList(),
)

private const val ICON_PIXELS = 96

/** Publish the indexed row first. No network or Binder call delays opening the panel. */
@Composable
internal fun rememberSourceDetails(
    context: Context,
    location: String,
    provider: ExtraSource?,
): SourceDetails {
    var details by remember(location, provider) { mutableStateOf(SourceDetails()) }
    LaunchedEffect(location, provider) {
        if (location.isBlank()) return@LaunchedEffect
        val uri = normalizeSourceLocation(location)
        details =
            withContext(Dispatchers.IO) {
                val icon =
                    runCatching {
                        val drawable = provider?.icon(context)
                        drawable?.toBitmap(ICON_PIXELS, ICON_PIXELS)?.asImageBitmap()
                    }.getOrNull()
                val indexed = runCatching { Libraries.phone(context).indexedTrack(uri) }.getOrNull()
                SourceDetails(indexed, icon = icon, albums = knownReleases(context, uri, provider as? PackSource))
            }
        if (provider is PackSource) {
            val pack = withContext(Dispatchers.IO) { runCatching { provider.trackDetails(uri) }.getOrNull() }
            if (pack != null) details = details.copy(pack = pack)
        }
    }
    return details
}

/** Preserve a queue row when the service is offline or does not implement trackInfo. */
internal fun sourceFileInfo(
    info: TrackInfo,
    source: FileInfoSourceVm,
    details: SourceDetails,
): FileInfoVm {
    val index = details.indexed
    val answer = details.pack
    val row = info.track
    val albums = releasesFor(index, details.albums, answer?.tags.orEmpty())
    val tags =
        buildMap {
            put("title", row?.title.orEmpty().ifBlank { info.heading })
            put("artist", row?.artist.orEmpty())
            if (index != null) {
                if (index.title.isNotBlank()) put("title", index.title)
                if (index.artist.isNotBlank()) put("artist", index.artist)
                put("genre", index.genre)
                // The index can contain only the liked subset. Its row position isn't a disc number.
            }
            if (answer != null) {
                if (answer.track.title.isNotBlank()) put("title", answer.track.title)
                if (answer.track.artist.isNotBlank()) put("artist", answer.track.artist)
                putAll(answer.tags)
            }
            albums.firstOrNull()?.let { primary ->
                put("album", primary.title)
                if (primary.year > 0) put("year", primary.year.toString())
            }
            remove("also_on")
            if (albums.size > 1) put("also_on", albums.drop(1).joinToString("\n") { it.title })
        }.filterValues { it.isNotBlank() }
    val durations = listOfNotNull(answer?.track?.durationMs, row?.durationMs, index?.lengthMs?.toLong())
    val duration = durations.firstOrNull { it > 0 } ?: 0L
    return FileInfoVm(
        location = info.location.orEmpty(),
        displayName = info.heading,
        tags = tags,
        source = source,
        technical =
            TechnicalInfoVm(
                lengthMs = duration.coerceIn(0L, Int.MAX_VALUE.toLong()).toInt(),
                bitrateKbps = row?.bitrateKbps ?: answer?.track?.bitrateKbps ?: 0,
                sampleRate = info.sampleRateHz ?: 0,
                channels = info.channels ?: 0,
            ),
        stats = TrackStatsVm(playCount = index?.plays?.toLong() ?: 0L),
    )
}

/** Session ownership follows the panel, including cancellation during a cold open. */
@Composable
internal fun rememberFileInfoBridge(context: Context): AndroidMobileBridge? {
    var bridge by remember(context) { mutableStateOf<AndroidMobileBridge?>(null) }
    LaunchedEffect(context) {
        var opened: AndroidMobileBridge? = null
        try {
            withContext(Dispatchers.IO) {
                opened = runCatching { AndroidMobileBridge.open(context.filesDir, Libraries.musicFile(context)) }.getOrNull()
            }
            bridge = opened
            awaitCancellation()
        } finally {
            opened?.close()
        }
    }
    return bridge
}
