// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.prefs

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.mobile.AlpacaTokens
import nl.mattix.alpaca.mobile.LocalAlpacaPalette
import nl.mattix.alpaca.state.Libraries
import nl.mattix.alpaca.state.ListFont
import nl.mattix.alpaca.state.ListStyleStore
import nl.mattix.alpaca.state.MarkPlace
import nl.mattix.alpaca.state.RowFormat
import nl.mattix.alpaca.state.RowHeight
import nl.mattix.alpaca.state.TrackField
import nl.mattix.alpaca.state.TrackInfo
import nl.mattix.alpaca.state.WinampViewModel

/** How the lists look: the font of the playlist and the library, how tall a row is, and how a row writes a song. */
data class ListPrefs(
    /** Mirrors [ListStyleStore.font]. */
    val font: ListFont = ListStyleStore.DEFAULT_FONT,
    val onFont: (ListFont) -> Unit = {},
    /** Mirrors [ListStyleStore.rowHeight]. */
    val rowHeight: RowHeight = ListStyleStore.DEFAULT_ROW_HEIGHT,
    val onRowHeight: (RowHeight) -> Unit = {},
    /** Mirrors [ListStyleStore.marks]. */
    val marks: MarkPlace = MarkPlace.OFF,
    val onMarks: (MarkPlace) -> Unit = {},
    /** Whether there is more than one source to tell apart, so the choice of [marks] is offered. */
    val marksOffered: Boolean = false,
    /** Mirrors [ListStyleStore.rowFormat]. */
    val rowFormat: RowFormat = RowFormat.DEFAULT,
    val onRowFormat: (RowFormat) -> Unit = {},
    /** The fields the library has for at least one song; see [Libraries.knownFields]. */
    val knownFields: suspend () -> Set<TrackField> = { TrackField.entries.filter { it.onTrack }.toSet() },
    /** The song playing, with what the library's index knows of it, for the preview; null when there is none. */
    val playing: suspend () -> Pair<Track, TrackInfo?>? = { null },
    /** Mirrors [ListStyleStore.coreLibrary]. */
    val coreLibrary: Boolean = false,
    val onCoreLibrary: (Boolean) -> Unit = {},
)

/** The choices as [vm] has them: they show the render state, and a change goes to the store that state follows. */
internal fun listPrefsOf(vm: WinampViewModel) =
    ListPrefs(
        font = vm.state.listFont,
        onFont = { vm.listStyleStore.font = it },
        rowHeight = vm.state.rowHeight,
        onRowHeight = { vm.listStyleStore.rowHeight = it },
        marks = vm.state.listMarks,
        onMarks = { vm.listStyleStore.marks = it },
        marksOffered = vm.librarySources.usable.size > 1,
        // the store's own, not the windows' copy, which waits for the typing to stop
        rowFormat = vm.listStyleStore.rowFormat,
        onRowFormat = { vm.listStyleStore.rowFormat = it },
        knownFields = { withContext(Dispatchers.IO) { Libraries.knownFields(vm.getApplication()) } },
        playing = {
            vm.state.playlist.getOrNull(vm.state.currentIndex)?.let { track ->
                val uri = track.uri
                track to uri?.let { withContext(Dispatchers.IO) { Libraries.infoOf(vm.getApplication(), listOf(it))[it] } }
            }
        },
        coreLibrary = vm.listStyleStore.coreLibrary,
        onCoreLibrary = { vm.listStyleStore.coreLibrary = it },
    )

@Composable
fun ListFontRow(prefs: ListPrefs) = ListFontChoice(prefs.font, prefs.onFont, tag = "prefs.lists.font")

/** A choice of the font the lists are written in, [font] now; the phone's, or the one in Android Auto. */
@Composable
internal fun ListFontChoice(
    font: ListFont,
    onFont: (ListFont) -> Unit,
    tag: String,
) {
    ChoiceRow(
        title = stringResource(R.string.prefs_lists_font_title),
        about =
            stringResource(
                when (font) {
                    ListFont.SKIN -> R.string.prefs_lists_font_skin_about
                    ListFont.REGULAR -> R.string.prefs_lists_font_regular_about
                },
            ),
        choices = ListFont.entries,
        chosen = font,
        onChoose = onFont,
        tag = tag,
        label = { if (it == ListFont.SKIN) R.string.prefs_lists_font_skin else R.string.prefs_lists_font_regular },
    )
}

@Composable
fun RowHeightRow(prefs: ListPrefs) {
    ChoiceRow(
        title = stringResource(R.string.prefs_lists_row_height_title),
        about =
            stringResource(
                when (prefs.rowHeight) {
                    RowHeight.CLASSIC -> R.string.prefs_lists_row_height_classic_about
                    else -> R.string.prefs_lists_row_height_taller_about
                },
            ),
        choices = RowHeight.entries,
        chosen = prefs.rowHeight,
        onChoose = prefs.onRowHeight,
        tag = "prefs.lists.rows",
        label = {
            when (it) {
                RowHeight.CLASSIC -> R.string.prefs_lists_row_classic
                RowHeight.ROOMY -> R.string.prefs_lists_row_roomy
                RowHeight.LARGE -> R.string.prefs_lists_row_large
            }
        },
    )
}

/**
 * A setting with a few named values: its title, the values side by side, and what the chosen one does.
 * [label] gives the string resource that names a value.
 */
@Suppress("LongParameterList") // a row's words, its values and where a pick goes
@Composable
private fun <T : Enum<T>> ChoiceRow(
    title: String,
    about: String,
    choices: List<T>,
    chosen: T,
    onChoose: (T) -> Unit,
    tag: String,
    label: (T) -> Int,
) {
    val palette = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(AlpacaTokens.Radius.row)
    Column(Modifier.prefsRow().padding(horizontal = 16.dp, vertical = 12.dp)) {
        Text(title, style = MaterialTheme.typography.bodyLarge)
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .padding(vertical = 6.dp)
                    .clip(shape)
                    .background(palette.control)
                    .border(1.dp, palette.edge.copy(alpha = 0.7f), shape)
                    .padding(3.dp),
            horizontalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            choices.forEach { choice ->
                val selected = choice == chosen
                val bg by animateColorAsState(
                    targetValue = if (selected) palette.accent else Color.Transparent,
                    animationSpec = AlpacaTokens.Motion.chipSpring(),
                    label = "choiceBg",
                )
                Box(
                    modifier =
                        Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(8.dp))
                            .background(bg)
                            .selectable(
                                selected = selected,
                                role = Role.RadioButton,
                                onClick = { onChoose(choice) },
                            ).testTag("$tag.${choice.name.lowercase()}")
                            .padding(vertical = 8.dp, horizontal = 6.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = stringResource(label(choice)),
                        color = if (selected) palette.onAccent else palette.text,
                        fontSize = AlpacaTokens.Type.chip,
                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
        Text(about, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Whether the library opens as the shared core draws it; see [ListStyleStore.coreLibrary]. */
@Composable
fun CoreLibraryRow(prefs: ListPrefs) =
    SwitchRow(
        title = stringResource(R.string.prefs_lists_core_library_title),
        summary = stringResource(R.string.prefs_lists_core_library_about),
        checked = prefs.coreLibrary,
        tag = "prefs.lists.corelibrary",
        onChange = prefs.onCoreLibrary,
    )

/** Where the playlist's rows show their source's mark, offered once there is more than one source. */
@Composable
fun SourceMarksRow(prefs: ListPrefs) {
    ChoiceRow(
        title = stringResource(R.string.prefs_lists_marks_title),
        about =
            stringResource(
                when (prefs.marks) {
                    MarkPlace.OFF -> R.string.prefs_lists_marks_off_about
                    MarkPlace.BEFORE -> R.string.prefs_lists_marks_before_about
                    MarkPlace.AFTER -> R.string.prefs_lists_marks_after_about
                },
            ),
        choices = MarkPlace.entries,
        chosen = prefs.marks,
        onChoose = prefs.onMarks,
        tag = "prefs.lists.marks",
        label = {
            when (it) {
                MarkPlace.OFF -> R.string.prefs_lists_marks_off
                MarkPlace.BEFORE -> R.string.prefs_lists_marks_before
                MarkPlace.AFTER -> R.string.prefs_lists_marks_after
            }
        },
    )
}
