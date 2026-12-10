// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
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

/**
 * Full-screen animated overlay hosting [AlpacaAboutBody] with smooth scrim fade and spring
 * scale/slide enter & exit transitions (so closing animates out cleanly as well).
 */
@Composable
fun AlpacaAboutOverlay(
    visible: Boolean,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
) {
    AnimatedVisibility(
        visible = visible,
        enter = fadeIn(animationSpec = tween(durationMillis = 220)),
        exit = fadeOut(animationSpec = tween(durationMillis = 170)),
        modifier = modifier.fillMaxSize(),
    ) {
        val scrimInteraction = remember { MutableInteractionSource() }
        val cardInteraction = remember { MutableInteractionSource() }
        Box(
            contentAlignment = Alignment.Center,
            modifier =
                Modifier
                    .fillMaxSize()
                    .background(Color.Black.copy(alpha = 0.62f))
                    .clickable(
                        interactionSource = scrimInteraction,
                        indication = null,
                        onClick = onDismiss,
                    )
                    .padding(horizontal = 24.dp),
        ) {
            Box(
                modifier =
                    Modifier
                        .animateEnterExit(
                            enter =
                                scaleIn(
                                    initialScale = 0.90f,
                                    animationSpec =
                                        spring(
                                            dampingRatio = Spring.DampingRatioNoBouncy,
                                            stiffness = Spring.StiffnessMediumLow,
                                        ),
                                ) + slideInVertically(initialOffsetY = { it / 16 }) + fadeIn(tween(220)),
                            exit =
                                scaleOut(
                                    targetScale = 0.94f,
                                    animationSpec = tween(durationMillis = 160),
                                ) + fadeOut(tween(150)),
                        )
                        .clickable(
                            interactionSource = cardInteraction,
                            indication = null,
                            onClick = {},
                        ),
            ) {
                AlpacaAboutBody(onClose = onDismiss)
            }
        }
    }
}

/** One row inside [AlpacaPresetPickerDialog], mirroring Android's `PresetEntry`. */
data class AlpacaPresetEntry(
    val key: String,
    val label: String,
    val badge: String? = null,
)

/** Specification for [AlpacaPresetPickerDialog], matching Android's `PresetPicker`. */
data class AlpacaPresetPickerSpec(
    val title: String,
    val entries: List<AlpacaPresetEntry>,
    val confirmLabel: String,
    val multiSelect: Boolean = false,
    val destructive: Boolean = false,
    val emptyMessage: String = "Nothing saved yet.",
    val onConfirm: (List<String>) -> Unit,
)

/** Specification for [AlpacaNamePromptDialog], matching Android's `NamePrompt`. */
data class AlpacaNamePromptSpec(
    val title: String,
    val initial: String = "",
    val placeholder: String = "Preset name",
    val confirmLabel: String = "Save",
    val onConfirm: (String) -> Unit,
)

/**
 * Searchable single/multi-select preset picker dialog matching Android's `PresetPickerSheet`
 * (Load EQ Preset, Delete EQ Presets, Delete Auto-load Presets).
 */
@Composable
fun AlpacaPresetPickerDialog(
    spec: AlpacaPresetPickerSpec,
    onDismiss: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    var query by remember(spec) { mutableStateOf("") }
    var selected by remember(spec) { mutableStateOf(setOf<String>()) }
    val needle = query.trim().lowercase()
    val rows =
        remember(spec.entries, needle) {
            if (needle.isEmpty()) {
                spec.entries
            } else {
                spec.entries.filter {
                    it.label.lowercase().contains(needle) || (it.badge?.lowercase()?.contains(needle) == true)
                }
            }
        }
    val countText =
        when {
            spec.multiSelect && selected.isNotEmpty() -> "${selected.size} of ${spec.entries.size} selected"
            spec.entries.size == 1 -> "1 preset"
            else -> "${spec.entries.size} presets"
        }
    val confirmText =
        if (spec.multiSelect && selected.size > 1) "${spec.confirmLabel} (${selected.size})" else spec.confirmLabel

    Dialog(onDismissRequest = onDismiss) {
        AlpacaDialogCard(
            title = spec.title,
            modifier = Modifier.testTag("eq.preset.picker"),
            actions = {
                AlpacaSecondaryButton(text = "Cancel", onClick = onDismiss)
                Spacer(Modifier.width(8.dp))
                AlpacaPrimaryButton(
                    text = confirmText,
                    enabled = selected.isNotEmpty(),
                    onClick = {
                        val ordered = spec.entries.map { it.key }.filter { it in selected }
                        spec.onConfirm(ordered)
                        onDismiss()
                    },
                    modifier = Modifier.testTag("eq.preset.picker.confirm"),
                )
            },
        ) {
            if (spec.entries.isNotEmpty()) {
                Text(
                    text = countText,
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.rowSubtitle,
                    lineHeight = 18.sp,
                    modifier = Modifier.padding(bottom = 10.dp),
                )
                AlpacaTextField(
                    value = query,
                    onValueChange = { query = it },
                    label = "",
                    placeholder = "Search",
                    inputTag = "eq.preset.picker.search",
                    modifier = Modifier.padding(bottom = 10.dp),
                )
            }
            if (rows.isEmpty()) {
                Text(
                    text =
                        if (spec.entries.isEmpty()) {
                            spec.emptyMessage
                        } else {
                            "Nothing matches \"${query.trim()}\"."
                        },
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.rowSubtitle,
                    lineHeight = 19.sp,
                    modifier = Modifier.padding(vertical = 10.dp),
                )
            } else {
                LazyColumn(
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier.heightIn(max = 320.dp),
                ) {
                    items(rows, key = { it.key }) { entry ->
                        val picked = entry.key in selected
                        val shape = RoundedCornerShape(AlpacaTokens.Radius.row)
                        val container by animateColorAsState(
                            targetValue = if (picked) palette.accentSoft else palette.control,
                            animationSpec = AlpacaTokens.Motion.chipSpring(),
                            label = "presetRowBg",
                        )
                        val borderColor =
                            if (picked) palette.accent.copy(alpha = 0.65f) else palette.edge.copy(alpha = 0.6f)
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier =
                                Modifier
                                    .fillMaxWidth()
                                    .clip(shape)
                                    .background(container, shape)
                                    .border(1.dp, borderColor, shape)
                                    .toggleable(value = picked) { next ->
                                        selected =
                                            when {
                                                !spec.multiSelect -> if (next) setOf(entry.key) else emptySet()
                                                next -> selected + entry.key
                                                else -> selected - entry.key
                                            }
                                    }
                                    .padding(horizontal = 10.dp, vertical = 6.dp),
                        ) {
                            if (spec.multiSelect) {
                                Checkbox(checked = picked, onCheckedChange = null)
                            } else {
                                RadioButton(selected = picked, onClick = null)
                            }
                            Spacer(Modifier.width(8.dp))
                            Text(
                                text = entry.label,
                                color = palette.text,
                                fontSize = AlpacaTokens.Type.rowTitle,
                                fontWeight = if (picked) FontWeight.SemiBold else FontWeight.Medium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            entry.badge?.let { kind ->
                                Spacer(Modifier.width(8.dp))
                                Text(
                                    text = kind,
                                    color = palette.dim,
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.Medium,
                                    modifier =
                                        Modifier
                                            .background(palette.control, RoundedCornerShape(999.dp))
                                            .border(1.dp, palette.edge.copy(alpha = 0.6f), RoundedCornerShape(999.dp))
                                            .padding(horizontal = 8.dp, vertical = 2.dp),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

/** One entry in the active Winamp playlist, shown in [AlpacaJumpToFileDialog]. */
@Serializable
data class PlaylistEntryVm(
    val index: Int = 0,
    val title: String = "",
    val duration: String = "",
)

/**
 * Winamp "Jump to File" (`J`) search dialog: live substring filter over the active playlist
 * entries; tapping a row jumps straight to that track.
 */
@Composable
fun AlpacaJumpToFileDialog(
    entries: List<PlaylistEntryVm>,
    currentIndex: Int,
    onJump: (Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    var query by remember { mutableStateOf("") }
    val filtered =
        remember(entries, query) {
            val words = query.trim().lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }
            if (words.isEmpty()) {
                entries
            } else {
                entries.filter { row ->
                    val hay = row.title.lowercase()
                    words.all { it in hay }
                }
            }
        }

    Dialog(onDismissRequest = onDismiss) {
        AlpacaDialogCard(
            title = "Jump to File",
            modifier = Modifier.testTag("dialog.jump_to_file"),
            actions = {
                AlpacaSecondaryButton(text = "Close", onClick = onDismiss)
            },
        ) {
            AlpacaTextField(
                value = query,
                onValueChange = { query = it },
                label = "",
                placeholder = "Search playlist…",
                inputTag = "dialog.jump_to_file.search",
                modifier = Modifier.padding(bottom = 10.dp),
            )
            if (filtered.isEmpty()) {
                Text(
                    text = if (entries.isEmpty()) "Playlist is empty." else "No matching tracks.",
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.rowSubtitle,
                    modifier = Modifier.padding(vertical = 10.dp),
                )
            } else {
                LazyColumn(
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier.heightIn(max = 320.dp),
                ) {
                    items(filtered, key = { it.index }) { entry ->
                        val active = entry.index == currentIndex
                        val shape = RoundedCornerShape(AlpacaTokens.Radius.row)
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier =
                                Modifier
                                    .fillMaxWidth()
                                    .clip(shape)
                                    .background(if (active) palette.accentSoft else palette.control, shape)
                                    .border(
                                        1.dp,
                                        if (active) palette.accent.copy(alpha = 0.65f) else palette.edge.copy(alpha = 0.5f),
                                        shape,
                                    )
                                    .clickable {
                                        onJump(entry.index)
                                        onDismiss()
                                    }
                                    .padding(horizontal = 12.dp, vertical = 10.dp),
                        ) {
                            Text(
                                text = "${entry.index + 1}.",
                                color = palette.dim,
                                fontSize = AlpacaTokens.Type.caption,
                                modifier = Modifier.padding(end = 8.dp),
                            )
                            Text(
                                text = entry.title.ifBlank { "Track ${entry.index + 1}" },
                                color = if (active) palette.accent else palette.text,
                                fontSize = AlpacaTokens.Type.rowTitle,
                                fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            if (entry.duration.isNotBlank()) {
                                Text(
                                    text = entry.duration,
                                    color = palette.dim,
                                    fontSize = AlpacaTokens.Type.caption,
                                    modifier = Modifier.padding(start = 8.dp),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * Winamp "Jump to Time" (`Ctrl+J`) dialog: parses `m:ss`, `h:mm:ss`, or plain seconds and seeks
 * the active track.
 */
@Composable
fun AlpacaJumpToTimeDialog(
    durationMs: Int,
    onJumpMs: (Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    var input by remember { mutableStateOf("") }
    val parsedMs = remember(input) { parseJumpTimeMs(input) }
    val lengthLabel =
        if (durationMs > 0) {
            val s = durationMs / 1000
            "Track length: ${s / 60}:${(s % 60).toString().padStart(2, '0')}"
        } else {
            "Enter time as mm:ss or seconds"
        }

    Dialog(onDismissRequest = onDismiss) {
        AlpacaDialogCard(
            title = "Jump to Time",
            modifier = Modifier.testTag("dialog.jump_to_time"),
            actions = {
                AlpacaSecondaryButton(text = "Cancel", onClick = onDismiss)
                Spacer(Modifier.width(8.dp))
                AlpacaPrimaryButton(
                    text = "Jump",
                    enabled = parsedMs != null,
                    onClick = {
                        parsedMs?.let { target ->
                            onJumpMs(target)
                            onDismiss()
                        }
                    },
                    modifier = Modifier.testTag("dialog.jump_to_time.confirm"),
                )
            },
        ) {
            Text(
                text = lengthLabel,
                color = palette.dim,
                fontSize = AlpacaTokens.Type.rowSubtitle,
                modifier = Modifier.padding(bottom = 10.dp),
            )
            AlpacaTextField(
                value = input,
                onValueChange = { input = it },
                label = "Time (e.g. 1:30)",
                placeholder = "0:00",
                inputTag = "dialog.jump_to_time.input",
            )
        }
    }
}

private fun parseJumpTimeMs(raw: String): Int? {
    val t = raw.trim()
    if (t.isEmpty()) return null
    val parts = t.split(":")
    return when (parts.size) {
        1 -> parts[0].toIntOrNull()?.takeIf { it >= 0 }?.times(1000)
        2 -> {
            val m = parts[0].toIntOrNull() ?: return null
            val s = parts[1].toIntOrNull() ?: return null
            if (m < 0 || s < 0 || s >= 60) null else (m * 60 + s) * 1000
        }

        3 -> {
            val h = parts[0].toIntOrNull() ?: return null
            val m = parts[1].toIntOrNull() ?: return null
            val s = parts[2].toIntOrNull() ?: return null
            if (h < 0 || m < 0 || m >= 60 || s < 0 || s >= 60) null else (h * 3600 + m * 60 + s) * 1000
        }

        else -> null
    }
}

/** Single-field name prompt dialog matching Android's `NamePromptDialog` (Save EQ Preset). */
@Composable
fun AlpacaNamePromptDialog(
    spec: AlpacaNamePromptSpec,
    onDismiss: () -> Unit,
) {
    var value by remember(spec) { mutableStateOf(spec.initial) }
    val trimmed = value.trim()

    Dialog(onDismissRequest = onDismiss) {
        AlpacaDialogCard(
            title = spec.title,
            modifier = Modifier.testTag("eq.preset.prompt"),
            actions = {
                AlpacaSecondaryButton(text = "Cancel", onClick = onDismiss)
                Spacer(Modifier.width(8.dp))
                AlpacaPrimaryButton(
                    text = spec.confirmLabel,
                    enabled = trimmed.isNotEmpty(),
                    onClick = {
                        spec.onConfirm(trimmed)
                        onDismiss()
                    },
                    modifier = Modifier.testTag("eq.preset.prompt.confirm"),
                )
            },
        ) {
            AlpacaTextField(
                value = value,
                onValueChange = { value = it },
                label = "",
                placeholder = spec.placeholder,
                inputTag = "eq.preset.prompt.input",
            )
        }
    }
}
