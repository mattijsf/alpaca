// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.unit.sp
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** One installed Milkdrop preset pack on disk. */
@Serializable
data class MilkdropPackVm(
    val name: String = "",
    @SerialName("preset_count") val presetCount: Int = 0,
    @SerialName("texture_dirs") val textureDirs: List<String> = emptyList(),
    @SerialName("built_in") val builtIn: Boolean = false,
)

/** One `.milk` preset item inside the active Milkdrop source. */
@Serializable
data class MilkdropPresetVm(
    val path: String = "",
    val title: String = "",
    val place: String? = null,
    val favorite: Boolean = false,
)

/** Complete Milkdrop preset catalog, active selection, favorites, and settings snapshot. */
@Serializable
data class MilkdropStateVm(
    @SerialName("active_pack") val activePack: String? = null,
    @SerialName("favorites_on") val favoritesOn: Boolean = false,
    @SerialName("favorite_count") val favoriteCount: Int = 0,
    val shuffle: Boolean = false,
    val locked: Boolean = false,
    @SerialName("auto_cycle_seconds") val autoCycleSeconds: Int = 25,
    @SerialName("current_path") val currentPath: String? = null,
    @SerialName("current_name") val currentName: String = "Built-in Idle",
    @SerialName("current_place") val currentPlace: String? = null,
    @SerialName("current_favorite") val currentFavorite: Boolean = false,
    @SerialName("current_texture_dirs") val currentTextureDirs: List<String> = emptyList(),
    val packs: List<MilkdropPackVm> = emptyList(),
    val presets: List<MilkdropPresetVm> = emptyList(),
)

/** Platform-neutral bridge to Rust `MilkdropStore` (`core/mobile/src/milkdrop.rs`). */
interface MilkdropBridge {
    fun state(): MilkdropStateVm

    fun selectPreset(path: String): MilkdropStateVm

    fun nextPreset(): MilkdropStateVm

    fun previousPreset(): MilkdropStateVm

    fun selectPack(packName: String?): MilkdropStateVm

    fun selectFavorites(): MilkdropStateVm

    fun toggleFavorite(path: String): MilkdropStateVm

    fun setShuffle(on: Boolean): MilkdropStateVm

    fun setLocked(locked: Boolean): MilkdropStateVm

    fun setAutoCycleSeconds(seconds: Int): MilkdropStateVm

    fun deletePack(name: String): MilkdropStateVm

    fun importPack()

    fun supportsAvs(): Boolean = false

    fun activeEngine(): String = "milkdrop"

    fun setEngine(engine: String): MilkdropStateVm = state()
}

private const val TAB_PRESETS = 0
private const val TAB_SETTINGS = 1
private val AUTO_CYCLE_OPTIONS =
    listOf(
        "10s" to 10f,
        "25s" to 25f,
        "45s" to 45f,
        "60s" to 60f,
        "Off" to 0f,
    )

/**
 * Shared Milkdrop preset selector and settings screen in `commonMain`, matching Android's
 * `MilkdropScreen.kt` + `PresetListTop.kt` + `VisualizerPrefs.kt`:
 * - Live Metal/GL preview slot at the top (reporting screen-dp bounds via [onPreviewBoundsDp])
 * - Now Showing bar with Previous, Next, Shuffle, Hold/Lock, Favorite Star, and Fullscreen buttons
 * - Presets tab with live search, source chips (Favorites, Built-in Idle, Packs), and lazy list
 * - Settings tab with pack import (`.zip` / `.milk`), pack radio list with remove, shuffle, and
 *   auto-cycle duration controls.
 */
@Composable
fun AlpacaMilkdropScreen(
    bridge: MilkdropBridge,
    topPadding: Dp,
    bottomPadding: Dp,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
    showTopBar: Boolean = true,
    revision: Int = 0,
    onOpenFullscreen: (() -> Unit)? = null,
    onPreviewBoundsDp: ((Float, Float, Float, Float) -> Unit)? = null,
) {
    val palette = LocalAlpacaPalette.current
    val density = LocalDensity.current
    var engine by remember(bridge, revision) { mutableStateOf(bridge.activeEngine()) }
    var state by remember(bridge, revision) { mutableStateOf(bridge.state()) }
    var tab by remember { mutableIntStateOf(TAB_PRESETS) }
    var query by remember { mutableStateOf("") }

    Column(
        modifier =
            modifier
                .fillMaxSize()
                .background(palette.window)
                .padding(bottom = bottomPadding),
    ) {
        if (showTopBar) {
            AlpacaPrefsTopBar(
                title = if (engine == "avs") "AVS" else "Milkdrop",
                deeper = true,
                backDescription = "Back",
                topPadding = topPadding,
                onBack = onClose,
                onClose = onClose,
                backTag = "milkdrop.close",
            )
        }

        BoxWithConstraints(modifier = Modifier.weight(1f).fillMaxWidth()) {
            val previewHeight = min(192.dp, maxHeight * 0.28f)
            Column(modifier = Modifier.fillMaxSize()) {
                if (onPreviewBoundsDp != null) {
                    Box(
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .height(previewHeight)
                                .background(Color.Black)
                                .onGloballyPositioned { coords ->
                                    val pos = coords.positionInRoot()
                                    with(density) {
                                        onPreviewBoundsDp(
                                            pos.x.toDp().value,
                                            pos.y.toDp().value,
                                            coords.size.width.toDp().value,
                                            coords.size.height.toDp().value,
                                        )
                                    }
                                }.clickable { state = bridge.nextPreset() }
                                .testTag("milkdrop.preview"),
                    ) {
                        if (onOpenFullscreen != null) {
                            Box(
                                modifier =
                                    Modifier
                                        .align(Alignment.BottomEnd)
                                        .padding(10.dp)
                                        .clip(RoundedCornerShape(999.dp))
                                        .background(Color.Black.copy(alpha = 0.65f))
                                        .border(1.dp, Color.White.copy(alpha = 0.22f), RoundedCornerShape(999.dp))
                                        .clickable(onClick = onOpenFullscreen)
                                        .padding(horizontal = 10.dp, vertical = 5.dp),
                            ) {
                                Text(
                                    text = "Fullscreen",
                                    color = Color.White,
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                    }
                }

                if (bridge.supportsAvs()) {
                    Row(
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 12.dp, vertical = 8.dp)
                                .selectableGroup(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        listOf("avs" to "AVS", "milkdrop" to "Milkdrop").forEach { (id, label) ->
                            val selected = engine == id
                            val bg by animateColorAsState(
                                targetValue = if (selected) palette.accent else palette.control,
                                label = "visEngineBg",
                            )
                            val fg = if (selected) palette.window else palette.text
                            Box(
                                modifier =
                                    Modifier
                                        .weight(1f)
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(bg)
                                        .border(1.dp, palette.control, RoundedCornerShape(8.dp))
                                        .selectable(
                                            selected = selected,
                                            role = Role.Tab,
                                            onClick = {
                                                if (!selected) {
                                                    engine = id
                                                    state = bridge.setEngine(id)
                                                }
                                            },
                                        ).padding(vertical = 7.dp)
                                        .testTag("vis.engine.$id"),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text(
                                    text = label,
                                    color = fg,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                    }
                }

                MilkdropNowShowing(
                    state = state,
                    onPrevious = { state = bridge.previousPreset() },
                    onNext = { state = bridge.nextPreset() },
                    onToggleShuffle = { state = bridge.setShuffle(!state.shuffle) },
                    onToggleLocked = { state = bridge.setLocked(!state.locked) },
                    onToggleFavorite = {
                        state.currentPath?.let { path ->
                            state = bridge.toggleFavorite(path)
                        }
                    },
                    onOpenFullscreen = if (onPreviewBoundsDp == null) onOpenFullscreen else null,
                )

                MilkdropTabBar(tab = tab, onTab = { tab = it })

                when (tab) {
                    TAB_PRESETS -> {
                        MilkdropPresetList(
                            state = state,
                            query = query,
                            onQuery = { query = it },
                            onSelectFavorites = { state = bridge.selectFavorites() },
                            onSelectPack = { pack -> state = bridge.selectPack(pack) },
                            onSelectPreset = { path -> state = bridge.selectPreset(path) },
                            onToggleFavorite = { path -> state = bridge.toggleFavorite(path) },
                        )
                    }

                    else -> {
                        MilkdropSettingsTab(
                            state = state,
                            onImportPack = bridge::importPack,
                            onSelectPack = { pack -> state = bridge.selectPack(pack) },
                            onSelectFavorites = { state = bridge.selectFavorites() },
                            onDeletePack = { name -> state = bridge.deletePack(name) },
                            onSetShuffle = { on -> state = bridge.setShuffle(on) },
                            onSetLocked = { on -> state = bridge.setLocked(on) },
                            onSetAutoCycleSeconds = { sec -> state = bridge.setAutoCycleSeconds(sec) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun MilkdropNowShowing(
    state: MilkdropStateVm,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
    onToggleShuffle: () -> Unit,
    onToggleLocked: () -> Unit,
    onToggleFavorite: () -> Unit,
    onOpenFullscreen: (() -> Unit)?,
) {
    val palette = LocalAlpacaPalette.current
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier =
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 10.dp),
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = state.currentName,
                color = palette.text,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.testTag("milkdrop.current"),
            )
            state.currentPlace?.let { place ->
                Text(
                    text = place,
                    color = palette.dim,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Spacer(Modifier.width(8.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
            MilkdropSkipPill(forward = false, tag = "milkdrop.previous", onClick = onPrevious)
            MilkdropSkipPill(forward = true, tag = "milkdrop.next", onClick = onNext)
            MilkdropIconPill("⇄", active = state.shuffle, tag = "milkdrop.shuffle", onClick = onToggleShuffle)
            MilkdropIconPill(
                if (state.locked) "●" else "○",
                active = state.locked,
                tag = "milkdrop.lock",
                onClick = onToggleLocked,
            )
            MilkdropIconPill(
                if (state.currentFavorite) "★" else "☆",
                active = state.currentFavorite,
                enabled = state.currentPath != null,
                tag = "milkdrop.current.favorite",
                onClick = onToggleFavorite,
            )
            if (onOpenFullscreen != null) {
                MilkdropIconPill("⛶", active = false, tag = "milkdrop.fullscreen", onClick = onOpenFullscreen)
            }
        }
    }
}

@Composable
private fun MilkdropSkipPill(
    forward: Boolean,
    tag: String,
    onClick: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    Box(
        modifier =
            Modifier
                .size(34.dp)
                .clip(CircleShape)
                .background(palette.control)
                .border(1.dp, palette.edge.copy(alpha = 0.7f), CircleShape)
                .clickable(onClick = onClick)
                .testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(modifier = Modifier.size(12.dp)) {
            val w = size.width
            val h = size.height
            val barW = w * 0.18f
            val fg = palette.text
            if (forward) {
                val tri =
                    Path().apply {
                        moveTo(w * 0.12f, h * 0.12f)
                        lineTo(w * 0.74f, h * 0.5f)
                        lineTo(w * 0.12f, h * 0.88f)
                        close()
                    }
                drawPath(tri, color = fg)
                drawRect(color = fg, topLeft = Offset(w * 0.76f, h * 0.14f), size = Size(barW, h * 0.72f))
            } else {
                drawRect(color = fg, topLeft = Offset(w * 0.06f, h * 0.14f), size = Size(barW, h * 0.72f))
                val tri =
                    Path().apply {
                        moveTo(w * 0.88f, h * 0.12f)
                        lineTo(w * 0.26f, h * 0.5f)
                        lineTo(w * 0.88f, h * 0.88f)
                        close()
                    }
                drawPath(tri, color = fg)
            }
        }
    }
}

@Composable
private fun MilkdropIconPill(
    glyph: String,
    active: Boolean,
    tag: String,
    onClick: () -> Unit,
    enabled: Boolean = true,
) {
    val palette = LocalAlpacaPalette.current
    val bg =
        when {
            !enabled -> palette.control.copy(alpha = 0.4f)
            active -> palette.accent
            else -> palette.control
        }
    val fg =
        when {
            !enabled -> palette.dim.copy(alpha = 0.4f)
            active -> palette.onAccent
            else -> palette.text
        }
    Box(
        modifier =
            Modifier
                .size(34.dp)
                .clip(CircleShape)
                .background(bg)
                .border(1.dp, if (active) palette.accent else palette.edge.copy(alpha = 0.7f), CircleShape)
                .clickable(enabled = enabled, onClick = onClick)
                .testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = glyph,
            color = fg,
            fontSize = 14.sp,
            fontWeight = FontWeight.SemiBold,
        )
    }
}

@Composable
private fun MilkdropTabBar(
    tab: Int,
    onTab: (Int) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(AlpacaTokens.Radius.row)
    val tabs =
        listOf(
            Triple(TAB_PRESETS, "Presets", "milkdrop.tab.presets"),
            Triple(TAB_SETTINGS, "Settings", "milkdrop.tab.settings"),
        )
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 4.dp)
                .clip(shape)
                .background(palette.control)
                .border(1.dp, palette.edge.copy(alpha = 0.7f), shape)
                .padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        tabs.forEach { (index, label, tag) ->
            val selected = tab == index
            val bg by animateColorAsState(
                targetValue = if (selected) palette.accent else Color.Transparent,
                animationSpec = AlpacaTokens.Motion.chipSpring(),
                label = "milkdropTabBg",
            )
            Box(
                modifier =
                    Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(8.dp))
                        .background(bg)
                        .selectable(
                            selected = selected,
                            role = Role.Tab,
                            onClick = { onTab(index) },
                        ).testTag(tag)
                        .padding(vertical = 8.dp, horizontal = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = label,
                    color = if (selected) palette.onAccent else palette.text,
                    fontSize = AlpacaTokens.Type.chip,
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                    maxLines = 1,
                )
            }
        }
    }
}

@Composable
private fun MilkdropPresetList(
    state: MilkdropStateVm,
    query: String,
    onQuery: (String) -> Unit,
    onSelectFavorites: () -> Unit,
    onSelectPack: (String?) -> Unit,
    onSelectPreset: (String) -> Unit,
    onToggleFavorite: (String) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val listState = rememberLazyListState()
    val words =
        remember(query) {
            query
                .trim()
                .lowercase()
                .split(' ')
                .filter { it.isNotEmpty() }
        }
    val filtered =
        remember(state.presets, words) {
            if (words.isEmpty()) {
                state.presets
            } else {
                state.presets.filter { preset ->
                    val hay = "${preset.title} ${preset.place.orEmpty()}".lowercase()
                    words.all { hay.contains(it) }
                }
            }
        }

    LaunchedEffect(state.currentPath, filtered) {
        val idx = filtered.indexOfFirst { it.path == state.currentPath }
        if (idx >= 0) {
            val target = idx + 2
            val visible = listState.layoutInfo.visibleItemsInfo
            if (visible.none { it.index == target }) {
                listState.scrollToItem(target)
            }
        }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        if (state.presets.size > 1) {
            AlpacaTextField(
                value = query,
                onValueChange = onQuery,
                label = "",
                placeholder = "Search presets…",
                inputTag = "milkdrop.search",
                trailing =
                    if (query.isNotEmpty()) {
                        {
                            Box(
                                modifier =
                                    Modifier
                                        .size(26.dp)
                                        .clip(CircleShape)
                                        .clickable { onQuery("") }
                                        .testTag("milkdrop.search.clear"),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text("✕", color = palette.dim, fontSize = 13.sp)
                            }
                        }
                    } else {
                        null
                    },
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
            )
        }

        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize().testTag("milkdrop.presets"),
        ) {
            item(key = "sources") {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier =
                        Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = 16.dp, vertical = 8.dp),
                ) {
                    AlpacaChip(
                        label = "★ Favorites (${state.favoriteCount})",
                        selected = state.favoritesOn,
                        enabled = state.favoriteCount > 0,
                        onClick = onSelectFavorites,
                        modifier = Modifier.testTag("milkdrop.source.favorites"),
                    )
                    AlpacaChip(
                        label = "Built-in Idle",
                        selected = !state.favoritesOn && state.activePack == null,
                        onClick = { onSelectPack(null) },
                        modifier = Modifier.testTag("milkdrop.source.idle"),
                    )
                    state.packs.forEach { pack ->
                        AlpacaChip(
                            label = pack.name,
                            selected = !state.favoritesOn && state.activePack == pack.name,
                            onClick = { onSelectPack(pack.name) },
                            modifier = Modifier.testTag("milkdrop.source.${pack.name}"),
                        )
                    }
                }
            }

            item(key = "header") {
                val summary =
                    when {
                        words.isNotEmpty() && filtered.isEmpty() -> {
                            "No presets matching \"${query.trim()}\""
                        }

                        words.isNotEmpty() -> {
                            "${filtered.size} of ${state.presets.size} presets"
                        }

                        state.favoritesOn -> {
                            "${state.presets.size} favorite preset(s)"
                        }

                        state.activePack == null -> {
                            "Playing projectM's built-in idle preset. Pick a pack above or import a .zip of .milk presets."
                        }

                        else -> {
                            "${state.presets.size} presets in ${state.activePack}"
                        }
                    }
                Text(
                    text = summary,
                    color = palette.dim,
                    fontSize = 12.sp,
                    modifier =
                        Modifier
                            .padding(horizontal = 16.dp, vertical = 4.dp)
                            .testTag("milkdrop.list.header"),
                )
            }

            items(filtered, key = { it.path }) { preset ->
                val playing = preset.path == state.currentPath
                val rowBg = if (playing) palette.accent.copy(alpha = 0.16f) else Color.Transparent
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier =
                        Modifier
                            .fillMaxWidth()
                            .background(rowBg)
                            .selectable(selected = playing, role = Role.Button, onClick = { onSelectPreset(preset.path) })
                            .testTag("milkdrop.preset.${preset.title}")
                            .padding(start = 16.dp, end = 12.dp, top = 10.dp, bottom = 10.dp),
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = preset.title,
                            color = if (playing) palette.accent else palette.text,
                            fontSize = 14.sp,
                            fontWeight = if (playing) FontWeight.SemiBold else FontWeight.Normal,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        preset.place?.let { place ->
                            Text(
                                text = place,
                                color = palette.dim,
                                fontSize = 12.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                    Spacer(Modifier.width(8.dp))
                    Box(
                        modifier =
                            Modifier
                                .size(34.dp)
                                .clip(CircleShape)
                                .clickable { onToggleFavorite(preset.path) }
                                .testTag("milkdrop.preset.${preset.title}.favorite"),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = if (preset.favorite) "★" else "☆",
                            color = if (preset.favorite) palette.accent else palette.dim,
                            fontSize = 17.sp,
                        )
                    }
                }
                HorizontalDivider(
                    color = palette.edge.copy(alpha = 0.35f),
                    modifier = Modifier.padding(start = 16.dp),
                )
            }

            item(key = "bottomSpacer") {
                Spacer(Modifier.height(28.dp))
            }
        }
    }
}

@Composable
private fun MilkdropSettingsTab(
    state: MilkdropStateVm,
    onImportPack: () -> Unit,
    onSelectPack: (String?) -> Unit,
    onSelectFavorites: () -> Unit,
    onDeletePack: (String) -> Unit,
    onSetShuffle: (Boolean) -> Unit,
    onSetLocked: (Boolean) -> Unit,
    onSetAutoCycleSeconds: (Int) -> Unit,
) {
    Column(
        modifier =
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp)
                .padding(bottom = 28.dp)
                .testTag("milkdrop.settings"),
    ) {
        AlpacaPrefsSection("Preset packs")
        AlpacaPrefsNote(
            "Import a .zip archive of Milkdrop (.milk) presets or an individual .milk file. " +
                "Pack textures in a textures/ folder are loaded automatically.",
        )
        AlpacaPrimaryButton(
            text = "Import .zip or .milk…",
            onClick = onImportPack,
            modifier = Modifier.padding(vertical = 6.dp).testTag("prefs.vis.import"),
        )

        Spacer(Modifier.height(10.dp))
        AlpacaPrefsGroup(modifier = Modifier.selectableGroup()) {
            AlpacaPrefsRadioRow(
                title = "Built-in Idle",
                summary = "projectM's built-in geometric feedback preset",
                selected = !state.favoritesOn && state.activePack == null,
                tag = "prefs.vis.pack.idle",
                onSelect = { onSelectPack(null) },
            )
            AlpacaPrefsRadioRow(
                title = "Favorites",
                summary =
                    if (state.favoriteCount == 0) {
                        "Star presets to collect them here"
                    } else {
                        "${state.favoriteCount} starred preset(s) across all packs"
                    },
                selected = state.favoritesOn,
                enabled = state.favoriteCount > 0,
                tag = "prefs.vis.pack.favorites",
                onSelect = onSelectFavorites,
            )
            state.packs.forEach { pack ->
                AlpacaPrefsRadioRow(
                    title = pack.name,
                    summary = "${pack.presetCount} preset(s)" + if (pack.builtIn) " · bundled" else "",
                    selected = !state.favoritesOn && state.activePack == pack.name,
                    tag = "prefs.vis.pack.${pack.name}",
                    onSelect = { onSelectPack(pack.name) },
                    trailing =
                        if (!pack.builtIn) {
                            {
                                AlpacaSecondaryButton(
                                    text = "Remove",
                                    onClick = { onDeletePack(pack.name) },
                                    modifier = Modifier.testTag("prefs.vis.pack.${pack.name}.delete"),
                                )
                            }
                        } else {
                            null
                        },
                )
            }
        }

        Spacer(Modifier.height(14.dp))
        AlpacaPrefsSection("Playback")
        AlpacaPrefsGroup {
            AlpacaPrefsSwitchRow(
                title = "Shuffle presets",
                summary = "Pick the next preset at random within the active pack",
                checked = state.shuffle,
                tag = "prefs.vis.shuffle",
                onChange = onSetShuffle,
            )
            AlpacaPrefsSwitchRow(
                title = "Hold current preset",
                summary = "Stay on the current preset instead of cycling automatically",
                checked = state.locked,
                tag = "prefs.vis.lock",
                onChange = onSetLocked,
            )
            Column(modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp)) {
                Text(
                    text = "Cycle interval",
                    color = LocalAlpacaPalette.current.text,
                    fontSize = AlpacaTokens.Type.rowTitle,
                    fontWeight = FontWeight.Medium,
                )
                Spacer(Modifier.height(8.dp))
                AlpacaSegmentedControl(
                    options = AUTO_CYCLE_OPTIONS,
                    selectedValue = state.autoCycleSeconds.toFloat(),
                    enabled = !state.locked,
                    tagPrefix = "prefs.vis.cycle",
                    onSelect = { sec -> onSetAutoCycleSeconds(sec.toInt()) },
                )
            }
        }
    }
}
