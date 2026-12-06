// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** One saved track or internet radio bookmark. */
@Serializable
data class BookmarkVm(
    val title: String,
    val location: String,
)

/** Detailed metadata for the currently playing or selected track. */
@Serializable
data class TrackInfoVm(
    val location: String = "",
    val title: String = "",
    val artist: String = "",
    val album: String = "",
    val genre: String = "",
    val year: String = "",
    val codec: String = "",
    @SerialName("bitrate_kbps") val bitrateKbps: Int = 0,
    @SerialName("sample_rate") val sampleRate: Int = 0,
    val channels: Int = 0,
    @SerialName("length_ms") val lengthMs: Int = 0,
)

/** Platform-neutral bridge for Radio/URL playback, Bookmarks, Track Info, Playlist Tools, and Crossfade. */
interface PlayerToolsBridge {
    fun playUrl(
        url: String,
        title: String?,
    )

    fun playlistAction(op: String)

    fun currentTrackInfo(): TrackInfoVm?

    fun crossfade(): Boolean

    fun setCrossfade(on: Boolean)

    fun stopAfterCurrent(): Boolean

    fun bookmarks(): List<BookmarkVm>

    fun addBookmark(
        title: String,
        location: String,
    ): List<BookmarkVm>

    fun removeBookmark(location: String): List<BookmarkVm>

    fun deleteInstalledSkin(md5: String)
}

/** Shared dialog for opening an HTTP/HTTPS internet radio stream or URL. */
@Composable
fun AlpacaOpenUrlDialog(
    onPlay: (url: String, title: String?) -> Unit,
    onDismiss: () -> Unit,
) {
    var url by remember { mutableStateOf("") }
    var title by remember { mutableStateOf("") }
    Dialog(onDismissRequest = onDismiss) {
        AlpacaDialogCard(
            title = "Open URL / Internet Radio",
            actions = {
                AlpacaSecondaryButton(text = "Cancel", onClick = onDismiss)
                AlpacaPrimaryButton(
                    text = "Play",
                    enabled = url.trim().isNotEmpty(),
                    onClick = {
                        onPlay(url.trim(), title.trim().takeIf { it.isNotEmpty() })
                        onDismiss()
                    },
                )
            },
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                AlpacaTextField(
                    value = url,
                    onValueChange = { url = it },
                    label = "Stream URL",
                    placeholder = "https://stream.example.org/radio.mp3",
                )
                AlpacaTextField(
                    value = title,
                    onValueChange = { title = it },
                    label = "Label (optional)",
                    placeholder = "Radio Station",
                )
            }
        }
    }
}

/** Shared Bookmarks dialog: bookmark the active track/stream, play or delete saved bookmarks. */
@Composable
fun AlpacaBookmarksDialog(
    toolsBridge: PlayerToolsBridge,
    currentTitle: String?,
    currentLocation: String?,
    onDismiss: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    var items by remember(toolsBridge) { mutableStateOf(toolsBridge.bookmarks()) }
    Dialog(onDismissRequest = onDismiss) {
        AlpacaDialogCard(
            title = "Bookmarks",
            actions = {
                if (!currentLocation.isNullOrBlank()) {
                    AlpacaSecondaryButton(
                        text = "Bookmark Current",
                        onClick = {
                            items = toolsBridge.addBookmark(currentTitle ?: currentLocation, currentLocation)
                        },
                    )
                }
                AlpacaPrimaryButton(text = "Done", onClick = onDismiss)
            },
        ) {
            if (items.isEmpty()) {
                Text(
                    text = "No bookmarks saved yet. Play a track or internet radio stream and tap Bookmark Current.",
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.rowSubtitle,
                )
            } else {
                Column(
                    modifier =
                        Modifier
                            .fillMaxWidth()
                            .heightIn(max = 320.dp)
                            .verticalScroll(rememberScrollState())
                            .clip(RoundedCornerShape(AlpacaTokens.Radius.row))
                            .background(palette.window)
                            .border(1.dp, palette.edge.copy(alpha = 0.7f), RoundedCornerShape(AlpacaTokens.Radius.row)),
                ) {
                    items.forEachIndexed { idx, bm ->
                        Row(
                            modifier =
                                Modifier
                                    .fillMaxWidth()
                                    .clickable {
                                        toolsBridge.playUrl(bm.location, bm.title)
                                        onDismiss()
                                    }.padding(horizontal = 12.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
                                Text(
                                    text = bm.title,
                                    color = palette.text,
                                    fontSize = AlpacaTokens.Type.rowTitle,
                                    fontWeight = FontWeight.Medium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = bm.location,
                                    color = palette.dim,
                                    fontSize = AlpacaTokens.Type.caption,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Text(
                                text = "Remove",
                                color = palette.accent,
                                fontSize = AlpacaTokens.Type.caption,
                                fontWeight = FontWeight.SemiBold,
                                modifier =
                                    Modifier
                                        .clickable { items = toolsBridge.removeBookmark(bm.location) }
                                        .padding(horizontal = 6.dp, vertical = 4.dp),
                            )
                        }
                        if (idx < items.lastIndex) {
                            HorizontalDivider(color = palette.edge.copy(alpha = 0.5f))
                        }
                    }
                }
            }
        }
    }
}

/** Shared Track Info dialog displaying live tags & codec/audio specs from `alpaca-player`. */
@Composable
fun AlpacaTrackInfoDialog(
    info: TrackInfoVm?,
    onDismiss: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    Dialog(onDismissRequest = onDismiss) {
        AlpacaDialogCard(
            title = "Track Info",
            actions = {
                AlpacaPrimaryButton(text = "Close", onClick = onDismiss)
            },
        ) {
            if (info == null) {
                Text(
                    text = "No track is currently loaded.",
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.rowSubtitle,
                )
            } else {
                Column(
                    modifier = Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    TrackInfoRow("Title", info.title)
                    if (info.artist.isNotEmpty()) TrackInfoRow("Artist", info.artist)
                    if (info.album.isNotEmpty()) TrackInfoRow("Album", info.album)
                    if (info.genre.isNotEmpty()) TrackInfoRow("Genre", info.genre)
                    if (info.year.isNotEmpty()) TrackInfoRow("Year", info.year)
                    val formatParts =
                        buildList {
                            if (info.codec.isNotEmpty()) add(info.codec.uppercase())
                            if (info.bitrateKbps > 0) add("${info.bitrateKbps} kbps")
                            if (info.sampleRate > 0) add("${info.sampleRate / 1000} kHz")
                            if (info.channels > 0) add(if (info.channels == 1) "Mono" else "Stereo")
                        }
                    if (formatParts.isNotEmpty()) {
                        TrackInfoRow("Format", formatParts.joinToString(" · "))
                    }
                    if (info.lengthMs > 0) {
                        val secs = info.lengthMs / 1000
                        val mm = secs / 60
                        val ss = (secs % 60).toString().padStart(2, '0')
                        TrackInfoRow("Duration", "$mm:$ss")
                    }
                    TrackInfoRow("Location", info.location)
                }
            }
        }
    }
}

@Composable
private fun TrackInfoRow(
    label: String,
    value: String,
) {
    val palette = LocalAlpacaPalette.current
    Column(modifier = Modifier.fillMaxWidth()) {
        Text(
            text = label,
            color = palette.dim,
            fontSize = AlpacaTokens.Type.caption,
            fontWeight = FontWeight.Medium,
        )
        Text(
            text = value,
            color = palette.text,
            fontSize = AlpacaTokens.Type.rowSubtitle,
        )
    }
}

/** Shared Playlist Tools dialog: Sort, Shuffle, Reverse, Deduplicate, Stop After Current, Clear. */
@Composable
fun AlpacaPlaylistToolsDialog(
    toolsBridge: PlayerToolsBridge,
    onDismiss: () -> Unit,
) {
    val stopAfter = remember(toolsBridge) { toolsBridge.stopAfterCurrent() }
    val options =
        listOf(
            "sort_title" to "Sort by Title",
            "randomize" to "Randomize Playlist",
            "reverse" to "Reverse Order",
            "remove_duplicates" to "Remove Duplicates",
            "stop_after_current" to if (stopAfter) "Cancel Stop After Current" else "Stop After Current Track",
            "clear" to "Clear Playlist",
        )
    AlpacaChoiceDialog(
        title = "Playlist Tools",
        options = options,
        onSelect = { op -> toolsBridge.playlistAction(op) },
        onDismiss = onDismiss,
    )
}

/** Shared About Alpaca dialog. */
@Composable
fun AlpacaAboutDialog(onDismiss: () -> Unit) {
    val palette = LocalAlpacaPalette.current
    Dialog(onDismissRequest = onDismiss) {
        AlpacaDialogCard(
            title = "About Alpaca",
            actions = {
                AlpacaPrimaryButton(text = "Close", onClick = onDismiss)
            },
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "Alpaca is a cross-platform Winamp-compatible music player with Classic (.wsz) and Modern (.wal) skin support.",
                    color = palette.text,
                    fontSize = AlpacaTokens.Type.rowSubtitle,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    text = "Powered by shared Rust core (walkit, alpaca-player, alpaca-dsp, alpaca-library, alpaca-tags) and 120 Hz Compose Multiplatform UI.",
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.caption,
                )
                Text(
                    text = "License: GPL-3.0-or-later",
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.caption,
                )
            }
        }
    }
}
