// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.MyLocation
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.model.Transport
import nl.mattix.alpaca.core.model.displayName
import nl.mattix.alpaca.core.model.durationSec
import nl.mattix.alpaca.mobile.CoverArt
import nl.mattix.alpaca.mobile.CoverCache
import nl.mattix.alpaca.mobile.EqualizerBars
import nl.mattix.alpaca.mobile.LocalAlpacaPalette
import nl.mattix.alpaca.state.WinampViewModel

internal fun queueMatches(
    tracks: List<Track>,
    query: String,
): List<Int>? {
    val term = query.trim()
    if (term.isEmpty()) return null
    return tracks.indices.filter { tracks[it].displayName.contains(term, ignoreCase = true) }
}

/** Move an existing entry immediately after the current track, accounting for its removal first. */
internal fun afterCurrent(
    index: Int,
    current: Int,
): Int = if (index <= current) current else current + 1

@Composable
internal fun InlineQueue(
    vm: WinampViewModel,
    actions: PlaylistMenuActions,
    covers: CoverCache,
    position: QueuePosition,
    modifier: Modifier = Modifier,
) {
    val colors = LocalAlpacaPalette.current
    val tracks = vm.state.playlist
    val current = vm.state.currentIndex
    val list = position.at(current)
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf<String?>(null) }
    val matches = remember(tracks, query) { queueMatches(tracks, query.orEmpty()) }
    val count = matches?.size ?: tracks.size
    val filtered = rememberLazyListState()
    val shown = if (matches == null) list else filtered
    val editable = vm.playlistOps.editable
    BackHandler(enabled = query != null) { query = null }
    LaunchedEffect(query) { if (matches != null) filtered.scrollToItem(0) }

    Column(modifier.fillMaxSize().background(colors.window).testTag("skin.queue")) {
        Row(
            Modifier
                .fillMaxWidth()
                .background(colors.card)
                .heightIn(min = 56.dp)
                .padding(start = 16.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val search = query
            if (search == null) {
                QueueTitle(tracks, Modifier.weight(1f))
                if (tracks.isNotEmpty()) {
                    IconButton(onClick = { scope.launch { list.showCurrent(vm.state.currentIndex) } }) {
                        Icon(Icons.Default.MyLocation, stringResource(R.string.info_now_playing), tint = colors.accent)
                    }
                    IconButton(onClick = { query = "" }) {
                        Icon(Icons.Default.Search, stringResource(R.string.queue_search), tint = colors.text)
                    }
                }
                if (editable) QueueActions(actions) { vm.playlistOps.promptAddUrl() }
            } else {
                QueueSearch(search, { query = it }, Modifier.weight(1f))
                IconButton(onClick = { query = null }) {
                    Icon(Icons.Default.Close, stringResource(R.string.menu_close), tint = colors.text)
                }
            }
        }
        HorizontalDivider(color = colors.edge)
        if (count == 0) {
            val empty = if (matches == null) R.string.jump_to_file_empty else R.string.queue_empty_search
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(stringResource(empty), color = colors.dim)
            }
        } else {
            QueueRows(vm, tracks, matches, shown, covers, editable && matches == null && count > 1)
        }
    }
}

@Composable
private fun QueueTitle(
    tracks: List<Track>,
    modifier: Modifier,
) {
    val colors = LocalAlpacaPalette.current
    val total = remember(tracks) { tracks.sumOf { it.durationSec.toLong() }.coerceAtMost(Int.MAX_VALUE.toLong()).toInt() }
    val count = pluralStringResource(R.plurals.library_count_tracks, tracks.size, tracks.size)
    Column(modifier) {
        Text(
            stringResource(R.string.queue_title),
            fontSize = 17.sp,
            fontWeight = FontWeight.SemiBold,
            color = colors.text,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            if (total > 0) "$count  ·  ${formatTime(total)}" else count,
            fontFamily = FontFamily.Monospace,
            color = colors.dim,
            fontSize = 11.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun QueueSearch(
    query: String,
    onChange: (String) -> Unit,
    modifier: Modifier,
) {
    val colors = LocalAlpacaPalette.current
    val focus = remember { FocusRequester() }
    BasicTextField(
        value = query,
        onValueChange = onChange,
        modifier = modifier.focusRequester(focus),
        singleLine = true,
        textStyle = TextStyle(color = colors.text, fontSize = 16.sp),
        cursorBrush = SolidColor(colors.accent),
        decorationBox = { field ->
            Box {
                if (query.isEmpty()) Text(stringResource(R.string.queue_search), color = colors.dim)
                field()
            }
        },
    )
    LaunchedEffect(focus) { focus.requestFocus() }
}

@Composable
private fun QueueActions(
    actions: PlaylistMenuActions,
    addUrl: () -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    val colors = LocalAlpacaPalette.current
    Box {
        IconButton(onClick = { open = true }) {
            Icon(Icons.Default.Add, stringResource(R.string.queue_options), tint = colors.accent)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }, containerColor = colors.card) {
            QueueItem(R.string.queue_file) {
                open = false
                actions.addFile()
            }
            QueueItem(R.string.queue_folder) {
                open = false
                actions.addDir()
            }
            QueueItem(R.string.playlist_add_url_title) {
                open = false
                addUrl()
            }
            HorizontalDivider(color = colors.edge)
            QueueItem(R.string.playlist_load_title) {
                open = false
                actions.loadList()
            }
            QueueItem(R.string.playlist_save_title) {
                open = false
                actions.saveList()
            }
        }
    }
}

@Composable
private fun QueueItem(
    label: Int,
    action: () -> Unit,
) {
    DropdownMenuItem(text = { Text(stringResource(label), color = LocalAlpacaPalette.current.text) }, onClick = action)
}

@Composable
private fun QueueRows(
    vm: WinampViewModel,
    tracks: List<Track>,
    matches: List<Int>?,
    list: LazyListState,
    covers: CoverCache,
    editable: Boolean,
) {
    var drag by remember(tracks, list, editable) { mutableStateOf<QueueDrag?>(null) }
    val lifted = drag
    val handles =
        if (editable) {
            Modifier.queueHandles(list, tracks, LocalLayoutDirection.current, { drag = it }) { from, to ->
                vm.playlistOps.moveTrack(from, tracks[from].id, to)
            }
        } else {
            Modifier
        }
    Box(Modifier.fillMaxSize().clipToBounds().then(handles)) {
        LazyColumn(state = list, modifier = Modifier.fillMaxSize()) {
            items(matches?.size ?: tracks.size) { row ->
                val index = matches?.get(row) ?: row
                val shift =
                    if (lifted == null) {
                        Modifier
                    } else {
                        Modifier.graphicsLayer {
                            alpha = if (index == lifted.from) 0f else 1f
                            translationY = lifted.shift(index)
                        }
                    }
                Box(shift) { QueueRow(vm, tracks[index], index, covers, list, editable, false) }
            }
        }
        if (lifted != null) {
            if (lifted.edge != 0) LaunchedEffect(lifted, lifted.edge) { lifted.followEdge() }
            Box(
                Modifier
                    .graphicsLayer { translationY = lifted.top }
                    .shadow(6.dp)
                    .clearAndSetSemantics {},
            ) {
                QueueRow(vm, tracks[lifted.from], lifted.from, covers, list, true, true)
            }
        }
    }
}

@Composable
private fun QueueRow(
    vm: WinampViewModel,
    track: Track,
    index: Int,
    covers: CoverCache,
    list: LazyListState,
    grip: Boolean,
    target: Boolean,
) {
    val colors = LocalAlpacaPalette.current
    val current = index == vm.state.currentIndex
    val playing = current && vm.state.transport == Transport.Playing
    val tint =
        when {
            target -> colors.accentSoft
            current -> colors.playingTint
            else -> colors.window
        }
    val title = track.title.ifBlank { track.displayName }
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 58.dp)
            .background(tint)
            .drawBehind {
                if (current) drawRect(colors.accent, size = Size(3.dp.toPx(), size.height))
                drawLine(
                    colors.edge.copy(alpha = 0.6f),
                    Offset(QUEUE_GRIP_WIDTH.toPx(), size.height - 1f),
                    Offset(size.width, size.height - 1f),
                    1f,
                )
            }.testTag("skin.queue.$index")
            .semantics { selected = current }
            .clickable(onClickLabel = stringResource(R.string.menu_play)) { vm.playTrack(index) },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            Modifier.width(QUEUE_GRIP_WIDTH).heightIn(min = 52.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            when {
                playing -> EqualizerBars(active = true, color = colors.accent)
                current -> Icon(Icons.Default.PlayArrow, null, Modifier.size(18.dp), tint = colors.accent)
                else -> Text((index + 1).toString(), fontFamily = FontFamily.Monospace, fontSize = 11.sp, color = colors.dim)
            }
            if (grip) {
                Icon(
                    Icons.Default.DragHandle,
                    stringResource(R.string.prefs_rack_drag_to_move, title),
                    Modifier.size(17.dp),
                    tint = colors.dim,
                )
            }
        }
        CoverArt(track.uri, title, 3.dp, covers, colors, Modifier.size(40.dp), scroll = list)
        Column(Modifier.weight(1f).padding(horizontal = 10.dp, vertical = 5.dp)) {
            Text(
                title,
                color = if (current) colors.accent else colors.text,
                fontWeight = FontWeight.Medium,
                fontSize = 15.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (track.artist.isNotBlank()) {
                Text(
                    track.artist,
                    color = colors.dim,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (track.durationSec > 0) {
            Text(
                formatTime(track.durationSec),
                fontSize = 12.sp,
                fontFamily = FontFamily.Monospace,
                color = if (current) colors.accent else colors.dim,
            )
        }
        TrackActions(vm, track, index)
    }
}

@Composable
private fun TrackActions(
    vm: WinampViewModel,
    track: Track,
    index: Int,
) {
    val colors = LocalAlpacaPalette.current
    var open by remember(track.id, index) { mutableStateOf(false) }
    val ops = vm.playlistOps
    Box {
        IconButton(onClick = { open = true }) {
            Icon(
                Icons.Default.MoreVert,
                stringResource(R.string.prefs_rack_more_for, track.displayName),
                Modifier.size(20.dp),
                tint = colors.dim,
            )
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }, containerColor = colors.card) {
            val next = afterCurrent(index, vm.state.currentIndex)
            if (ops.editable && index != next) {
                QueueItem(R.string.queue_next) {
                    open = false
                    ops.moveTrack(index, track.id, next)
                }
            }
            QueueItem(R.string.menu_file_info) {
                open = false
                vm.trackInfoOps.show(track)
            }
            if (ops.editable) {
                if (index > 0) {
                    QueueItem(R.string.prefs_rack_move_up) {
                        open = false
                        ops.moveTrack(index, track.id, index - 1)
                    }
                }
                if (index < vm.state.playlist.lastIndex) {
                    QueueItem(R.string.prefs_rack_move_down) {
                        open = false
                        ops.moveTrack(index, track.id, index + 1)
                    }
                }
                QueueItem(R.string.menu_remove) {
                    open = false
                    ops.removeTrack(index, track.id)
                }
            }
        }
    }
}
