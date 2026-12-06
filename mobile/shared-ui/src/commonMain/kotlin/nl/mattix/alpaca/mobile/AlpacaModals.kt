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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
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

/** Persisted Player display & touch presentation preferences (`walkit::Presentation`). */
@Serializable
data class PlayerPrefsVm(
    @SerialName("skin_list_font") val skinListFont: Boolean = false,
    @SerialName("row_height") val rowHeight: String = "roomy",
    @SerialName("tap_assist") val tapAssist: Boolean = true,
)

/** One user-installed `.lua` DSP effect plugin stored under `<data_dir>/plugins/`. */
@Serializable
data class UserPluginVm(
    val id: String,
    val name: String,
    val version: String = "",
    val author: String = "",
    val about: String = "",
)

/** Platform-neutral bridge for Radio/URL playback, Bookmarks, Track Info, Playlist Tools, Plug-ins, and Player prefs. */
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

    fun userPlugins(): List<UserPluginVm> = emptyList()

    fun removeUserPlugin(id: String): Boolean = false

    fun playerPrefs(): PlayerPrefsVm = PlayerPrefsVm()

    fun setPlayerPrefs(prefs: PlayerPrefsVm) {}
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

/**
 * Shared Track Info card body used by both Android (`TrackInfoDialog.kt`) and iOS
 * ([AlpacaTrackInfoDialog]).
 */
@Composable
fun AlpacaTrackInfoBody(
    heading: String,
    lines: List<Pair<String, String>>,
    closeLabel: String = "Close",
    onDismiss: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    AlpacaDialogCard(
        title = heading,
        modifier = Modifier.testTag("info.heading"),
        actions = {
            AlpacaSecondaryButton(
                text = closeLabel,
                onClick = onDismiss,
            )
        },
    ) {
        if (lines.isEmpty()) {
            Text(
                text = "No track is currently loaded.",
                color = palette.dim,
                fontSize = AlpacaTokens.Type.rowSubtitle,
            )
        } else {
            LazyColumn(
                Modifier.heightIn(max = 420.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(lines) { (label, value) ->
                    Row(Modifier.fillMaxWidth().testTag("info.$label")) {
                        Text(
                            text = label,
                            color = palette.dim,
                            fontSize = AlpacaTokens.Type.rowSubtitle,
                            lineHeight = 18.sp,
                            modifier = Modifier.widthIn(min = 104.dp, max = 104.dp),
                        )
                        Text(
                            text = value,
                            color = palette.text,
                            fontSize = AlpacaTokens.Type.rowSubtitle,
                            lineHeight = 18.sp,
                            textAlign = TextAlign.Start,
                            modifier = Modifier.fillMaxWidth(),
                        )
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
    val lines =
        remember(info) {
            if (info == null) {
                emptyList()
            } else {
                buildList {
                    add("Title" to info.title)
                    if (info.artist.isNotEmpty()) add("Artist" to info.artist)
                    if (info.album.isNotEmpty()) add("Album" to info.album)
                    if (info.genre.isNotEmpty()) add("Genre" to info.genre)
                    if (info.year.isNotEmpty()) add("Year" to info.year)
                    val formatParts =
                        buildList {
                            if (info.codec.isNotEmpty()) add(info.codec.uppercase())
                            if (info.bitrateKbps > 0) add("${info.bitrateKbps} kbps")
                            if (info.sampleRate > 0) add("${info.sampleRate / 1000} kHz")
                            if (info.channels > 0) add(if (info.channels == 1) "Mono" else "Stereo")
                        }
                    if (formatParts.isNotEmpty()) {
                        add("Format" to formatParts.joinToString(" · "))
                    }
                    if (info.lengthMs > 0) {
                        val secs = info.lengthMs / 1000
                        val mm = secs / 60
                        val ss = (secs % 60).toString().padStart(2, '0')
                        add("Duration" to "$mm:$ss")
                    }
                    add("Location" to info.location)
                }
            }
        }
    Dialog(onDismissRequest = onDismiss) {
        AlpacaTrackInfoBody(
            heading = info?.title?.ifEmpty { "Track Info" } ?: "Track Info",
            lines = lines,
            onDismiss = onDismiss,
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

/** Shared animated About Alpaca dialog (Winamp-warped logo + link stamps). */
@Composable
fun AlpacaAboutDialog(onDismiss: () -> Unit) {
    Dialog(onDismissRequest = onDismiss) {
        AlpacaAboutBody(onClose = onDismiss)
    }
}
