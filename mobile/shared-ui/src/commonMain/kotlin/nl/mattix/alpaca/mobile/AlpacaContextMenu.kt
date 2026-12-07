// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** Live Winamp menu & window state returned by Rust `AlpacaSkinSession.menu_state_json`. */
@Serializable
data class SkinMenuStateVm(
    val classic: Boolean = true,
    @SerialName("pl_open") val plOpen: Boolean = true,
    @SerialName("eq_open") val eqOpen: Boolean = true,
    @SerialName("vis_open") val visOpen: Boolean = false,
    val repeat: Boolean = false,
    val shuffle: Boolean = false,
    val crossfade: Boolean = false,
    @SerialName("stop_after_current") val stopAfterCurrent: Boolean = false,
    @SerialName("time_remaining") val timeRemaining: Boolean = false,
    @SerialName("vis_mode") val visMode: String = "analyzer",
    @SerialName("has_track") val hasTrack: Boolean = false,
    @SerialName("track_count") val trackCount: Int = 0,
    @SerialName("current_index") val currentIndex: Int = 0,
    @SerialName("color_themes") val colorThemes: List<String> = emptyList(),
    @SerialName("active_theme") val activeTheme: String? = null,
)

/** One entry in a shared hierarchical Winamp context menu (mirrors Android `AmpMenuItem`). */
sealed interface AlpacaMenuNode {
    data class Action(
        val label: String,
        val enabled: Boolean = true,
        val checked: Boolean = false,
        val leadingContent: (@Composable (Color) -> Unit)? = null,
        val onClick: () -> Unit,
    ) : AlpacaMenuNode

    data class Submenu(
        val label: String,
        val items: List<AlpacaMenuNode>,
        val enabled: Boolean = true,
    ) : AlpacaMenuNode

    data object Divider : AlpacaMenuNode
}

/** A complete context menu popup anchored at [anchorPx] with optional widget [anchorSize]. */
data class AlpacaPopupMenu(
    val title: String,
    val items: List<AlpacaMenuNode>,
    val anchorPx: IntOffset,
    val anchorSize: IntSize = IntSize(1, 1),
)

/**
 * Shared hierarchical Winamp context menu used by both Android (`AmpContextMenu`) and iOS:
 * - In-place cascading submenus with `‹ Title` back header
 * - Blue `✓` checkmarks and semi-bold labels for active toggles
 * - Proper dimmed disabled rows
 * - `›` right-aligned submenu chevrons and hairline dividers
 * - Anchored directly at the button/touch that opened it
 */
@Composable
fun AlpacaContextMenuPopup(
    menu: AlpacaPopupMenu,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
    onCancel: () -> Unit = {},
) {
    var path by remember(menu) { mutableStateOf(emptyList<AlpacaMenuNode.Submenu>()) }
    val density = LocalDensity.current
    Box(
        modifier =
            modifier
                .offset { menu.anchorPx }
                .size(
                    with(density) { menu.anchorSize.width.toDp() },
                    with(density) { menu.anchorSize.height.toDp() },
                ).testTag("menu.anchor"),
    ) {
        AlpacaMenu(
            expanded = true,
            onDismissRequest = {
                onCancel()
                onDismiss()
            },
        ) {
            val palette = LocalAlpacaPalette.current
            AnimatedContent(
                targetState = path,
                contentKey = { stack -> stack.joinToString("/") { it.label } },
                transitionSpec = {
                    val forward = targetState.size >= initialState.size
                    val enter =
                        slideInHorizontally(
                            animationSpec = tween(durationMillis = 220, easing = FastOutSlowInEasing),
                            initialOffsetX = { fullWidth -> if (forward) (fullWidth * 0.45f).toInt() else -(fullWidth * 0.30f).toInt() },
                        ) + fadeIn(animationSpec = tween(durationMillis = 190, easing = FastOutSlowInEasing))
                    val exit =
                        slideOutHorizontally(
                            animationSpec = tween(durationMillis = 180, easing = FastOutSlowInEasing),
                            targetOffsetX = { fullWidth -> if (forward) -(fullWidth * 0.30f).toInt() else (fullWidth * 0.45f).toInt() },
                        ) + fadeOut(animationSpec = tween(durationMillis = 140, easing = FastOutSlowInEasing))
                    (enter togetherWith exit).using(
                        SizeTransform(clip = true) { _, _ ->
                            spring(
                                dampingRatio = Spring.DampingRatioNoBouncy,
                                stiffness = Spring.StiffnessMediumLow,
                            )
                        },
                    )
                },
                label = "contextMenuSubmenu",
            ) { stack ->
                val open = stack.lastOrNull()
                Column(modifier = Modifier.widthIn(min = 190.dp)) {
                    if (open != null) {
                        ContextMenuRow(
                            label = open.label,
                            leading = "‹",
                            emphasized = true,
                            onClick = { path = path.dropLast(1) },
                        )
                        HorizontalDivider(color = palette.edge.copy(alpha = 0.6f))
                    }
                    val items = open?.items ?: menu.items
                    items.forEach { item ->
                        when (item) {
                            is AlpacaMenuNode.Action -> {
                                ContextMenuRow(
                                    label = item.label,
                                    enabled = item.enabled,
                                    leading = if (item.checked) "\u2713" else null,
                                    checked = item.checked,
                                    leadingContent = item.leadingContent,
                                    onClick = {
                                        item.onClick()
                                        onDismiss()
                                    },
                                )
                            }

                            is AlpacaMenuNode.Submenu -> {
                                ContextMenuRow(
                                    label = item.label,
                                    enabled = item.enabled,
                                    trailing = "›",
                                    onClick = { path = path + item },
                                )
                            }

                            AlpacaMenuNode.Divider -> {
                                HorizontalDivider(
                                    modifier = Modifier.padding(vertical = 4.dp),
                                    color = palette.edge.copy(alpha = 0.6f),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ContextMenuRow(
    label: String,
    enabled: Boolean = true,
    leading: String? = null,
    trailing: String? = null,
    emphasized: Boolean = false,
    checked: Boolean = false,
    leadingContent: (@Composable (Color) -> Unit)? = null,
    onClick: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val color =
        when {
            !enabled -> palette.dim.copy(alpha = 0.45f)
            checked -> palette.accent
            else -> palette.text
        }
    val weight = if (emphasized || checked) FontWeight.SemiBold else FontWeight.Normal
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .widthIn(min = 190.dp)
                .heightIn(min = 42.dp)
                .clickable(enabled = enabled, onClick = onClick)
                .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leading != null) {
            Text(
                text = leading,
                color = color,
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.padding(end = 10.dp),
            )
        }
        leadingContent?.invoke(color)
        Text(
            text = label,
            color = color,
            fontSize = AlpacaTokens.Type.rowTitle,
            fontWeight = weight,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (trailing != null) {
            Spacer(Modifier.padding(start = 6.dp))
            Text(
                text = trailing,
                color = palette.dim,
                fontSize = 16.sp,
                fontWeight = FontWeight.Medium,
            )
        }
    }
}

/** Callbacks backing the authentic Winamp / Alpaca Android hierarchical main menu. */
interface MainMenuActions {
    fun openFiles()

    fun openUrl()

    fun openTrackInfo()

    fun openBookmarks()

    fun addCurrentBookmark()

    fun playBookmark(
        url: String,
        title: String,
    )

    fun toggleWindow(container: String)

    fun toggleLibrary()

    fun openPreferences()

    fun openEffects()

    fun openMuseum()

    fun importSkinFile()

    fun selectSkin(id: String)

    fun selectColorTheme(name: String)

    fun setTimeRemaining(on: Boolean)

    fun setVisMode(mode: String)

    fun toggleMilkdropWindow() {}

    fun openMilkdrop() {}

    fun openMilkdropPresets() {}

    fun setRepeat(on: Boolean)

    fun setShuffle(on: Boolean)

    fun previous()

    fun play()

    fun pause()

    fun stop()

    fun next()

    fun toggleStopAfterCurrent()

    fun seekBySeconds(deltaS: Int)

    fun playIndex(index: Int)

    fun openJumpToFile() {}

    fun openJumpToTime() {}

    fun openAbout()
}

/**
 * Builds the exact Winamp / Alpaca Android Main Menu hierarchy (`MainMenu.kt`), or one section
 * (`"wa5:options"` / `"wa5:play"`) when invoked from a modern skin menu bar.
 */
fun buildAlpacaMainMenu(
    state: SkinMenuStateVm,
    currentSkin: String,
    installedSkins: List<InstalledSkinVm>,
    bookmarks: List<BookmarkVm>,
    libraryOpen: Boolean,
    section: String?,
    anchorPx: IntOffset,
    actions: MainMenuActions,
): AlpacaPopupMenu {
    val skins = buildSkinsSubmenuItems(state, currentSkin, installedSkins, actions)
    val options = buildOptionsSubmenuItems(state, skins, actions)
    val playback = buildPlaybackSubmenuItems(state, actions)
    val vis = buildVisSubmenuItems(state, actions)

    when (section?.lowercase()) {
        "wa5:options", "options" -> return AlpacaPopupMenu("Options", options, anchorPx)
        "wa5:play", "playback" -> return AlpacaPopupMenu("Playback", playback, anchorPx)
    }

    val bookmarkPlayItems =
        if (bookmarks.isEmpty()) {
            listOf(AlpacaMenuNode.Action("No bookmarks yet", enabled = false) {})
        } else {
            bookmarks.map { bm ->
                AlpacaMenuNode.Action(bm.title) { actions.playBookmark(bm.location, bm.title) }
            }
        }

    val bookmarksMenu =
        buildList {
            add(
                AlpacaMenuNode.Action(
                    label = "Add current as bookmark",
                    enabled = state.hasTrack,
                    onClick = actions::addCurrentBookmark,
                ),
            )
            add(AlpacaMenuNode.Action("Edit bookmarks…", onClick = actions::openBookmarks))
            if (bookmarks.isNotEmpty()) {
                add(AlpacaMenuNode.Divider)
                addAll(bookmarkPlayItems)
            }
        }

    val playMenu =
        listOf(
            AlpacaMenuNode.Action("File / Folder…", onClick = actions::openFiles),
            AlpacaMenuNode.Action("URL…", onClick = actions::openUrl),
            AlpacaMenuNode.Divider,
            AlpacaMenuNode.Submenu("Bookmark", bookmarkPlayItems),
        )

    val root =
        listOf(
            AlpacaMenuNode.Submenu("Play", playMenu),
            AlpacaMenuNode.Action("View file info", enabled = state.hasTrack, onClick = actions::openTrackInfo),
            AlpacaMenuNode.Submenu("Bookmarks", bookmarksMenu),
            AlpacaMenuNode.Divider,
            AlpacaMenuNode.Action(
                label = "Playlist Editor",
                enabled = state.classic,
                checked = state.classic && state.plOpen,
                onClick = { actions.toggleWindow("pledit") },
            ),
            AlpacaMenuNode.Action(
                label = "Equalizer",
                enabled = state.classic,
                checked = state.classic && state.eqOpen,
                onClick = { actions.toggleWindow("equalizer") },
            ),
            AlpacaMenuNode.Action(
                label = "Media Library",
                checked = libraryOpen,
                onClick = actions::toggleLibrary,
            ),
            AlpacaMenuNode.Divider,
            AlpacaMenuNode.Submenu("Options", options),
            AlpacaMenuNode.Submenu("Playback", playback),
            AlpacaMenuNode.Submenu("Visualization", vis),
            AlpacaMenuNode.Submenu("Skins", skins),
            AlpacaMenuNode.Divider,
            AlpacaMenuNode.Action("About Alpaca…", onClick = actions::openAbout),
        )

    return AlpacaPopupMenu("Alpaca", root, anchorPx)
}

fun buildVisSubmenuItems(
    state: SkinMenuStateVm,
    actions: MainMenuActions,
): List<AlpacaMenuNode> =
    listOf(
        AlpacaMenuNode.Action(
            label = "Spectrum Analyzer",
            enabled = state.classic,
            checked = state.classic && state.visMode == "analyzer",
            onClick = { actions.setVisMode("analyzer") },
        ),
        AlpacaMenuNode.Action(
            label = "Oscilloscope",
            enabled = state.classic,
            checked = state.classic && state.visMode == "scope",
            onClick = { actions.setVisMode("scope") },
        ),
        AlpacaMenuNode.Action(
            label = "Off",
            enabled = state.classic,
            checked = state.classic && state.visMode == "off",
            onClick = { actions.setVisMode("off") },
        ),
        AlpacaMenuNode.Divider,
        AlpacaMenuNode.Action(
            label = "Milkdrop Window",
            checked = state.visOpen,
            onClick = actions::toggleMilkdropWindow,
        ),
        AlpacaMenuNode.Action(
            label = "Milkdrop Fullscreen",
            onClick = actions::openMilkdrop,
        ),
        AlpacaMenuNode.Action(
            label = "Milkdrop Presets…",
            onClick = actions::openMilkdropPresets,
        ),
    )

private fun buildSkinsSubmenuItems(
    state: SkinMenuStateVm,
    currentSkin: String,
    installedSkins: List<InstalledSkinVm>,
    actions: MainMenuActions,
): List<AlpacaMenuNode> =
    buildList {
        add(AlpacaMenuNode.Action("Load skin…", onClick = actions::importSkinFile))
        if (state.colorThemes.size >= 2) {
            add(
                AlpacaMenuNode.Submenu(
                    label = "Color Themes",
                    items =
                        state.colorThemes.map { name ->
                            AlpacaMenuNode.Action(
                                label = name.take(128),
                                checked = name.equals(state.activeTheme, ignoreCase = true),
                                onClick = { actions.selectColorTheme(name) },
                            )
                        },
                ),
            )
        }
        add(AlpacaMenuNode.Divider)
        add(
            AlpacaMenuNode.Action(
                label = "Walkit Classic",
                checked = currentSkin == "classic",
                onClick = { actions.selectSkin("classic") },
            ),
        )
        add(
            AlpacaMenuNode.Action(
                label = "Walkit Modern",
                checked = currentSkin == "modern",
                onClick = { actions.selectSkin("modern") },
            ),
        )
        add(AlpacaMenuNode.Action("Get more skins…", onClick = actions::openMuseum))
        if (installedSkins.isNotEmpty()) {
            add(AlpacaMenuNode.Divider)
            installedSkins.forEach { skin ->
                add(
                    AlpacaMenuNode.Action(
                        label = skin.name,
                        checked = currentSkin == skin.id,
                        onClick = { actions.selectSkin(skin.id) },
                    ),
                )
            }
        }
    }

private fun buildOptionsSubmenuItems(
    state: SkinMenuStateVm,
    skins: List<AlpacaMenuNode>,
    actions: MainMenuActions,
): List<AlpacaMenuNode> =
    listOf(
        AlpacaMenuNode.Action("Preferences…", onClick = actions::openPreferences),
        AlpacaMenuNode.Action("Effects…", onClick = actions::openEffects),
        AlpacaMenuNode.Submenu("Skins", skins),
        AlpacaMenuNode.Divider,
        AlpacaMenuNode.Action(
            label = "Time elapsed",
            enabled = state.classic,
            checked = state.classic && !state.timeRemaining,
            onClick = { actions.setTimeRemaining(false) },
        ),
        AlpacaMenuNode.Action(
            label = "Time remaining",
            enabled = state.classic,
            checked = state.classic && state.timeRemaining,
            onClick = { actions.setTimeRemaining(true) },
        ),
        AlpacaMenuNode.Divider,
        AlpacaMenuNode.Action("Repeat", checked = state.repeat, onClick = { actions.setRepeat(!state.repeat) }),
        AlpacaMenuNode.Action("Shuffle", checked = state.shuffle, onClick = { actions.setShuffle(!state.shuffle) }),
    )

private fun buildPlaybackSubmenuItems(
    state: SkinMenuStateVm,
    actions: MainMenuActions,
): List<AlpacaMenuNode> =
    listOf(
        AlpacaMenuNode.Action("Previous", onClick = actions::previous),
        AlpacaMenuNode.Action("Play", onClick = actions::play),
        AlpacaMenuNode.Action("Pause", onClick = actions::pause),
        AlpacaMenuNode.Action("Stop", onClick = actions::stop),
        AlpacaMenuNode.Action("Next", onClick = actions::next),
        AlpacaMenuNode.Divider,
        AlpacaMenuNode.Action(
            label = "Stop after current",
            checked = state.stopAfterCurrent,
            onClick = actions::toggleStopAfterCurrent,
        ),
        AlpacaMenuNode.Divider,
        AlpacaMenuNode.Action("Back 5 seconds", enabled = state.hasTrack) { actions.seekBySeconds(-5) },
        AlpacaMenuNode.Action("Fwd 5 seconds", enabled = state.hasTrack) { actions.seekBySeconds(5) },
        AlpacaMenuNode.Divider,
        AlpacaMenuNode.Action("Jump to file…", enabled = state.trackCount > 0, onClick = actions::openJumpToFile),
        AlpacaMenuNode.Action("Jump to time…", enabled = state.hasTrack, onClick = actions::openJumpToTime),
        AlpacaMenuNode.Divider,
        AlpacaMenuNode.Action("Start of list", enabled = state.trackCount > 0) { actions.playIndex(0) },
        AlpacaMenuNode.Action("10 tracks back", enabled = state.trackCount > 0) {
            actions.playIndex((state.currentIndex - 10).coerceAtLeast(0))
        },
    )

/** Callbacks for the Equalizer `PRESETS` cascading menu, matching Android's `EqOps.presetsMenu`. */
interface EqPresetsMenuActions {
    fun openLoadPreset()

    fun loadAutoPreset()

    fun loadDefaultPreset()

    fun openSavePreset()

    fun openSaveAutoPreset()

    fun saveDefaultPreset()

    fun openDeletePresets()

    fun openDeleteAutoPresets()
}

/**
 * Builds the Equalizer `PRESETS` button popup menu (`Load` / `Save` / `Delete`, per the Winamp 2.x
 * manual and Android's `EqOps.presetsMenu`), anchored at [anchorPx].
 */
fun buildEqPresetsMenu(
    state: EqPresetMenuStateVm,
    anchorPx: IntOffset,
    actions: EqPresetsMenuActions,
): AlpacaPopupMenu =
    AlpacaPopupMenu(
        title = "Presets",
        items =
            listOf(
                AlpacaMenuNode.Submenu(
                    label = "Load",
                    items =
                        listOf(
                            AlpacaMenuNode.Action("Preset…", onClick = actions::openLoadPreset),
                            AlpacaMenuNode.Action(
                                label = "Auto-load preset",
                                enabled = state.hasCurrentAuto,
                                onClick = actions::loadAutoPreset,
                            ),
                            AlpacaMenuNode.Action("Default", onClick = actions::loadDefaultPreset),
                        ),
                ),
                AlpacaMenuNode.Submenu(
                    label = "Save",
                    items =
                        listOf(
                            AlpacaMenuNode.Action("Preset…", onClick = actions::openSavePreset),
                            AlpacaMenuNode.Action(
                                label = "Auto-load preset",
                                enabled = state.currentTrackKey != null,
                                onClick = actions::openSaveAutoPreset,
                            ),
                            AlpacaMenuNode.Action("Default", onClick = actions::saveDefaultPreset),
                        ),
                ),
                AlpacaMenuNode.Submenu(
                    label = "Delete",
                    items =
                        listOf(
                            AlpacaMenuNode.Action("Preset…", onClick = actions::openDeletePresets),
                            AlpacaMenuNode.Action("Auto-load preset…", onClick = actions::openDeleteAutoPresets),
                        ),
                ),
            ),
        anchorPx = anchorPx,
    )

/** Builds the Playlist `MISC -> Sort list` popup menu anchored at [anchorPx]. */
fun buildPlaylistSortMenu(
    anchorPx: IntOffset,
    onOp: (String) -> Unit,
): AlpacaPopupMenu =
    AlpacaPopupMenu(
        title = "Sort List",
        items =
            listOf(
                AlpacaMenuNode.Action("Sort list by title") { onOp("sort_title") },
                AlpacaMenuNode.Divider,
                AlpacaMenuNode.Action("Reverse list") { onOp("reverse") },
                AlpacaMenuNode.Action("Randomize list") { onOp("randomize") },
                AlpacaMenuNode.Divider,
                AlpacaMenuNode.Action("Remove duplicate entries") { onOp("remove_duplicates") },
            ),
        anchorPx = anchorPx,
    )
