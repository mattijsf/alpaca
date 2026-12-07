// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import androidx.compose.ui.zIndex
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlin.math.abs
import kotlin.math.roundToInt

/** One named choice inside a [RackParamVm]. */
@Serializable
data class RackChoiceVm(
    val label: String,
    val value: Float,
)

/** One parameter control inside a [RackEffectVm]. */
@Serializable
data class RackParamVm(
    val index: Int,
    val id: String,
    val name: String,
    val kind: String,
    val min: Float,
    val max: Float,
    val default: Float = 0f,
    val value: Float,
    val readout: String,
    val help: String = "",
    val choices: List<RackChoiceVm> = emptyList(),
)

/** One parameter target inside a [RackPresetVm]. */
@Serializable
data class RackPresetValueVm(
    @SerialName("param_index")
    val paramIndex: Int,
    val value: Float,
)

/** One named preset declared by a Lua DSP plugin. */
@Serializable
data class RackPresetVm(
    val index: Int,
    val name: String,
    val values: List<RackPresetValueVm> = emptyList(),
)

/** Declarative UI layout tree node from a Lua DSP plugin's `ui { }` block. */
@Serializable
data class RackUiNodeVm(
    val type: String,
    val param: Int = -1,
    val label: String? = null,
    val help: String? = null,
    val text: String = "",
    val name: String? = null,
    val items: List<RackUiNodeVm> = emptyList(),
    @SerialName("enabled_by")
    val enabledBy: Int? = null,
)

/** One Lua DSP effect exposed by `core/mobile` (`alpaca-dsp`). */
@Serializable
data class RackEffectVm(
    val index: Int,
    val id: String,
    val name: String,
    val about: String,
    val on: Boolean,
    val pinned: Boolean = false,
    @SerialName("has_remembered")
    val hasRemembered: Boolean = false,
    val params: List<RackParamVm> = emptyList(),
    val presets: List<RackPresetVm> = emptyList(),
    val ui: List<RackUiNodeVm> = emptyList(),
)

/** Live output peak-limiter state & gain-reduction reading. */
@Serializable
data class PeakReadingVm(
    @SerialName("limiter_on")
    val limiterOn: Boolean = false,
    @SerialName("holding_db")
    val holdingDb: Float = 0f,
    @SerialName("clipped_recently")
    val clippedRecently: Boolean = false,
)

/** One built-in 10-band Winamp EQ preset from `alpaca-player`. */
@Serializable
data class EqPresetVm(
    val index: Int,
    val name: String,
)

/** One user-saved 10-band EQ curve persisted in `core/mobile`. */
@Serializable
data class SavedEqPresetVm(
    val name: String,
    val preamp: Int = 128,
    val bands: List<Int> = emptyList(),
)

/** One per-track auto-load EQ curve persisted in `core/mobile`. */
@Serializable
data class AutoEqPresetVm(
    val key: String,
    val name: String,
    val preamp: Int = 128,
    val bands: List<Int> = emptyList(),
)

/** Complete Equalizer `PRESETS` menu snapshot matching Android's `EqOps`. */
@Serializable
data class EqPresetMenuStateVm(
    val factory: List<EqPresetVm> = emptyList(),
    val user: List<SavedEqPresetVm> = emptyList(),
    @SerialName("auto_presets") val autoPresets: List<AutoEqPresetVm> = emptyList(),
    @SerialName("has_default") val hasDefault: Boolean = false,
    @SerialName("current_track_key") val currentTrackKey: String? = null,
    @SerialName("current_track_name") val currentTrackName: String? = null,
    @SerialName("has_current_auto") val hasCurrentAuto: Boolean = false,
)

/** Platform-neutral bridge to the shared Rust DSP Effects Rack, Output Limiter, and EQ Presets. */
interface DspRackBridge {
    fun rackEffects(): List<RackEffectVm>

    fun setEffectOn(
        index: Int,
        on: Boolean,
    )

    fun setEffectParam(
        effectIndex: Int,
        paramIndex: Int,
        value: Float,
    )

    fun applyEffectPreset(
        effectIndex: Int,
        presetIndex: Int,
    )

    fun moveEffect(
        fromIndex: Int,
        toIndex: Int,
    )

    fun rememberEffect(effectIndex: Int)

    fun restoreEffect(effectIndex: Int)

    fun applyEffectValues(
        effectIndex: Int,
        values: List<Pair<Int, Float>>,
    )

    fun resetEffect(effectIndex: Int)

    fun setLimiterOn(on: Boolean)

    fun peakReading(): PeakReadingVm

    fun eqPresets(): List<EqPresetVm>

    fun applyEqPreset(index: Int?)

    fun eqPresetMenuState(): EqPresetMenuStateVm = EqPresetMenuStateVm(factory = eqPresets())

    fun eqPresetAction(
        action: String,
        payload: String = "",
    ) {}
}

/**
 * Shared 120 Hz Effects Rack screen in `commonMain`, matching Android's `EffectsPage` +
 * `RackSection` + `RackLayout` + `RackControls` + `LimiterCard` design:
 * - Signal-chain sections: **Input · before all effects**, **Effects** (reorderable by long-press
 *   drag or menu), and **Output · after all effects** (Peak limiter with live gain-reduction readout)
 * - Expandable/collapsible effect cards with numbered circular badges, live parameter digest status
 *   line, per-effect preset chips, nested Lua `ui` groups with gating switches, segmented controls,
 *   per-control `ⓘ` help popups, and Save/Restore/Reset with Undo snackbar.
 */
@Composable
fun AlpacaRackScreen(
    rackBridge: DspRackBridge,
    bottomPadding: Dp,
    modifier: Modifier = Modifier,
    onManagePlugins: (() -> Unit)? = null,
) {
    val palette = LocalAlpacaPalette.current
    var effects by remember(rackBridge) { mutableStateOf<List<RackEffectVm>>(emptyList()) }
    var reading by remember(rackBridge) { mutableStateOf(PeakReadingVm()) }
    val opened = remember { mutableStateMapOf<String, Boolean>() }
    val drag = remember { AlpacaRackDrag() }
    val snackbars = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()

    fun refresh() {
        scope.launch {
            effects = withContext(Dispatchers.Default) { rackBridge.rackEffects() }
        }
    }

    LaunchedEffect(rackBridge) {
        val (initialEffects, initialReading) =
            withContext(Dispatchers.Default) {
                rackBridge.rackEffects() to rackBridge.peakReading()
            }
        effects = initialEffects
        reading = initialReading
        while (true) {
            delay(PEAK_POLL_MS)
            val next = withContext(Dispatchers.Default) { rackBridge.peakReading() }
            if (next != reading) reading = next
        }
    }

    val pinnedEffects = effects.filter { it.pinned }
    val chainEffects = effects.filterNot { it.pinned }

    Box(modifier = modifier.fillMaxSize().background(palette.window)) {
        Column(
            modifier =
                Modifier
                    .fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp)
                    .padding(bottom = bottomPadding + 32.dp),
        ) {
            if (pinnedEffects.isNotEmpty()) {
                RackSectionLabel("Input · before all effects", top = 8.dp)
                pinnedEffects.forEach { effect ->
                    key(effect.id) {
                        RackEffectCard(
                            effect = effect,
                            badge = "In",
                            first = true,
                            last = true,
                            open = opened[effect.id] == true,
                            onOpen = { opened[effect.id] = it },
                            chainEffects = pinnedEffects,
                            drag = drag,
                            rackBridge = rackBridge,
                            snackbars = snackbars,
                            scope = scope,
                            onChanged = ::refresh,
                        )
                    }
                }
            }

            RackSectionLabel("Effects", top = if (pinnedEffects.isNotEmpty()) 20.dp else 8.dp)
            Text(
                text = "Audio flows top to bottom — the order changes the sound.",
                color = palette.dim,
                fontSize = AlpacaTokens.Type.rowSubtitle,
                lineHeight = 19.sp,
            )

            chainEffects.forEachIndexed { pos, effect ->
                key(effect.id) {
                    RackEffectCard(
                        effect = effect,
                        badge = "${pos + 1}",
                        first = pos == 0,
                        last = pos == chainEffects.lastIndex,
                        open = opened[effect.id] == true,
                        onOpen = { opened[effect.id] = it },
                        chainEffects = chainEffects,
                        drag = drag,
                        rackBridge = rackBridge,
                        snackbars = snackbars,
                        scope = scope,
                        onChanged = ::refresh,
                    )
                }
            }

            RackSectionLabel("Output · after all effects", top = 20.dp)
            PeakLimiterCard(
                reading = reading,
                onToggle = { on ->
                    rackBridge.setLimiterOn(on)
                    reading = rackBridge.peakReading().copy(limiterOn = on)
                },
            )

            if (onManagePlugins != null) {
                Spacer(Modifier.height(14.dp))
                AlpacaPrefsGroup {
                    AlpacaPrefsNavRow(
                        title = "Manage plug-ins",
                        summary = "Import custom Lua DSP effects (.lua)",
                        tag = "prefs.plugins.manage",
                        selected = false,
                        onClick = onManagePlugins,
                    )
                }
            }
        }

        AlpacaSnackbarHost(
            hostState = snackbars,
            modifier =
                Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = bottomPadding + 8.dp),
        )
    }
}

@Composable
private fun RackSectionLabel(
    text: String,
    top: Dp,
) {
    val palette = LocalAlpacaPalette.current
    Spacer(Modifier.height(top))
    Text(
        text = text,
        color = palette.dim,
        fontSize = AlpacaTokens.Type.chip,
        fontWeight = FontWeight.Medium,
    )
    Spacer(Modifier.height(4.dp))
}

@Suppress("LongParameterList")
@Composable
private fun RackEffectCard(
    effect: RackEffectVm,
    badge: String,
    first: Boolean,
    last: Boolean,
    open: Boolean,
    onOpen: (Boolean) -> Unit,
    chainEffects: List<RackEffectVm>,
    drag: AlpacaRackDrag,
    rackBridge: DspRackBridge,
    snackbars: SnackbarHostState,
    scope: CoroutineScope,
    onChanged: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val carried = drag.carried == effect.id
    val shape = RoundedCornerShape(AlpacaTokens.Radius.card)
    val tone by animateColorAsState(
        targetValue = if (effect.on) palette.card else palette.window,
        label = "cardTone",
    )
    val borderColor = if (effect.on) palette.accent.copy(alpha = 0.45f) else palette.edge.copy(alpha = 0.7f)

    Column(
        modifier =
            Modifier
                .onSizeChanged { drag.measured(effect.id, it.height) }
                .zIndex(if (carried) 1f else 0f)
                .graphicsLayer { translationY = if (carried) drag.offset else 0f },
    ) {
        Spacer(Modifier.height(12.dp))
        Column(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .shadow(
                        elevation = if (carried) CARRIED_LIFT else 0.dp,
                        shape = shape,
                        clip = false,
                    ).clip(shape)
                    .background(tone)
                    .border(1.dp, borderColor, shape),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .clickable { onOpen(!open) }
                        .testTag("dsp.${effect.id}.expand")
                        .padding(start = 16.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
            ) {
                AlpacaRackNodeBadge(position = badge, enabled = effect.on)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(
                        text = effect.name,
                        color = palette.text,
                        fontSize = AlpacaTokens.Type.rowTitle,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.testTag("dsp.${effect.id}.title"),
                    )
                    val statusLine = effectStatusLine(effect)
                    if (statusLine.isNotBlank()) {
                        Text(
                            text = statusLine,
                            color = palette.dim,
                            fontSize = AlpacaTokens.Type.caption,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                if (effect.pinned) {
                    Spacer(Modifier.size(ACTION_TARGET))
                } else {
                    RackDragHandle(
                        effect = effect,
                        chainEffects = chainEffects,
                        drag = drag,
                        rackBridge = rackBridge,
                        onMoved = onChanged,
                    )
                }
                RackCardMenu(
                    effect = effect,
                    first = first || effect.pinned,
                    last = last || effect.pinned,
                    chainEffects = chainEffects,
                    rackBridge = rackBridge,
                    snackbars = snackbars,
                    scope = scope,
                    onChanged = onChanged,
                )
                AlpacaSwitch(
                    checked = effect.on,
                    onCheckedChange = { on ->
                        rackBridge.setEffectOn(effect.index, on)
                        if (on) onOpen(true)
                        onChanged()
                    },
                    modifier = Modifier.testTag("dsp.${effect.id}.on"),
                )
            }

            AnimatedVisibility(
                visible = open,
                enter = expandVertically() + fadeIn(),
                exit = shrinkVertically() + fadeOut(),
            ) {
                Column(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 16.dp)) {
                    if (effect.about.isNotBlank()) {
                        Text(
                            text = effect.about,
                            color = palette.dim,
                            fontSize = AlpacaTokens.Type.caption,
                            lineHeight = 17.sp,
                        )
                        Spacer(Modifier.height(10.dp))
                    }
                    RackEffectPresets(
                        effect = effect,
                        onApply = { presetIndex ->
                            rackBridge.applyEffectPreset(effect.index, presetIndex)
                            onChanged()
                        },
                    )
                    RackEffectLayout(
                        effect = effect,
                        onParamChange = { paramIndex, value ->
                            rackBridge.setEffectParam(effect.index, paramIndex, value)
                            onChanged()
                        },
                    )
                }
            }
        }
    }
}

/** Circular position badge (`In`, `1`, `2`, ...) shared by Android and iOS effect cards. */
@Composable
fun AlpacaRackNodeBadge(
    position: String,
    enabled: Boolean,
) {
    val palette = LocalAlpacaPalette.current
    Box(
        modifier =
            Modifier
                .size(24.dp)
                .then(
                    if (enabled) {
                        Modifier.background(palette.accent, CircleShape)
                    } else {
                        Modifier.border(1.5.dp, palette.dim.copy(alpha = 0.55f), CircleShape)
                    },
                ),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = position,
            fontSize = 11.sp,
            fontWeight = FontWeight.SemiBold,
            color = if (enabled) palette.onAccent else palette.dim,
        )
    }
}

@Composable
private fun RackDragHandle(
    effect: RackEffectVm,
    chainEffects: List<RackEffectVm>,
    drag: AlpacaRackDrag,
    rackBridge: DspRackBridge,
    onMoved: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val haptics = LocalHapticFeedback.current
    Box(
        contentAlignment = Alignment.Center,
        modifier =
            Modifier
                .size(ACTION_TARGET)
                .testTag("dsp.${effect.id}.drag")
                .pointerInput(effect.id, chainEffects) {
                    detectDragGesturesAfterLongPress(
                        onDragStart = {
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            drag.start(effect.id)
                        },
                        onDragEnd = { drag.stop() },
                        onDragCancel = { drag.stop() },
                        onDrag = { change, dragged ->
                            change.consume()
                            val order = chainEffects.map { it.id }
                            drag.drag(dragged.y, order)?.let { targetPos ->
                                val fromSlot = chainEffects.firstOrNull { it.id == effect.id }?.index
                                val toSlot = chainEffects.getOrNull(targetPos)?.index
                                if (fromSlot != null && toSlot != null && fromSlot != toSlot) {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    rackBridge.moveEffect(fromSlot, toSlot)
                                    onMoved()
                                }
                            }
                        },
                    )
                },
    ) {
        DragHandleGlyph(color = palette.dim)
    }
}

@Suppress("LongParameterList")
@Composable
private fun RackCardMenu(
    effect: RackEffectVm,
    first: Boolean,
    last: Boolean,
    chainEffects: List<RackEffectVm>,
    rackBridge: DspRackBridge,
    snackbars: SnackbarHostState,
    scope: CoroutineScope,
    onChanged: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    var menuOpen by remember { mutableStateOf(false) }

    fun replacing(
        message: String,
        action: () -> Unit,
    ) {
        val before = effect.params.map { it.index to it.value }
        action()
        onChanged()
        menuOpen = false
        scope.launch {
            val result = snackbars.showSnackbar(message = message, actionLabel = "Undo")
            if (result == SnackbarResult.ActionPerformed) {
                rackBridge.applyEffectValues(effect.index, before)
                onChanged()
            }
        }
    }

    Box {
        Box(
            contentAlignment = Alignment.Center,
            modifier =
                Modifier
                    .size(ACTION_TARGET)
                    .clip(CircleShape)
                    .clickable { menuOpen = true }
                    .testTag("dsp.${effect.id}.menu"),
        ) {
            MoreVertGlyph(color = palette.dim)
        }
        AlpacaMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
            AlpacaMenuItem(
                text = "Move up",
                enabled = !first,
                onClick = {
                    val pos = chainEffects.indexOfFirst { it.id == effect.id }
                    val prev = chainEffects.getOrNull(pos - 1)
                    if (prev != null) {
                        rackBridge.moveEffect(effect.index, prev.index)
                        onChanged()
                    }
                    menuOpen = false
                },
                modifier = Modifier.testTag("dsp.${effect.id}.up"),
            )
            AlpacaMenuItem(
                text = "Move down",
                enabled = !last,
                onClick = {
                    val pos = chainEffects.indexOfFirst { it.id == effect.id }
                    val next = chainEffects.getOrNull(pos + 1)
                    if (next != null) {
                        rackBridge.moveEffect(effect.index, next.index)
                        onChanged()
                    }
                    menuOpen = false
                },
                modifier = Modifier.testTag("dsp.${effect.id}.down"),
            )
            AlpacaMenuDivider()
            AlpacaMenuItem(
                text = "Save settings",
                onClick = {
                    rackBridge.rememberEffect(effect.index)
                    onChanged()
                    menuOpen = false
                    scope.launch { snackbars.showSnackbar("${effect.name} settings saved") }
                },
                modifier = Modifier.testTag("dsp.${effect.id}.menu.keep"),
            )
            AlpacaMenuItem(
                text = "Restore saved settings",
                enabled = effect.hasRemembered,
                onClick = {
                    replacing("${effect.name} settings restored") {
                        rackBridge.restoreEffect(effect.index)
                    }
                },
                modifier = Modifier.testTag("dsp.${effect.id}.menu.restore"),
            )
            AlpacaMenuItem(
                text = "Reset to defaults",
                onClick = {
                    replacing("${effect.name} reset to defaults") {
                        rackBridge.resetEffect(effect.index)
                    }
                },
                modifier = Modifier.testTag("dsp.${effect.id}.menu.reset"),
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RackEffectPresets(
    effect: RackEffectVm,
    onApply: (Int) -> Unit,
) {
    if (effect.presets.isEmpty()) return
    FlowRow(
        modifier = Modifier.fillMaxWidth().padding(bottom = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        effect.presets.forEach { preset ->
            AlpacaChip(
                label = preset.name,
                selected = matchesPreset(effect, preset),
                onClick = { onApply(preset.index) },
                modifier = Modifier.testTag("dsp.${effect.id}.preset.${preset.name.lowercase()}"),
            )
        }
    }
}

@Composable
private fun RackEffectLayout(
    effect: RackEffectVm,
    onParamChange: (Int, Float) -> Unit,
) {
    if (effect.ui.isEmpty()) {
        effect.params.forEach { param ->
            RackControl(
                effectId = effect.id,
                param = param,
                enabled = true,
                onChange = { onParamChange(param.index, it) },
            )
        }
        return
    }
    effect.ui.forEach { node ->
        RackUiNode(
            node = node,
            effect = effect,
            enabled = true,
            onParamChange = onParamChange,
        )
    }
}

@Composable
private fun RackUiNode(
    node: RackUiNodeVm,
    effect: RackEffectVm,
    enabled: Boolean,
    onParamChange: (Int, Float) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    when (node.type) {
        "label" -> {
            Text(
                text = node.text,
                color = textInk(enabled, palette.dim),
                fontSize = AlpacaTokens.Type.caption,
                modifier = Modifier.padding(vertical = 4.dp),
            )
        }

        "control" -> {
            val base = effect.params.getOrNull(node.param) ?: return
            val effective =
                base.copy(
                    name = node.label ?: base.name,
                    help = node.help ?: base.help,
                )
            RackControl(
                effectId = effect.id,
                param = effective,
                enabled = enabled,
                onChange = { onParamChange(base.index, it) },
            )
        }

        "group" -> {
            RackGroupCard(
                group = node,
                effect = effect,
                enabled = enabled,
                onParamChange = onParamChange,
            )
        }
    }
}

@Composable
private fun RackGroupCard(
    group: RackUiNodeVm,
    effect: RackEffectVm,
    enabled: Boolean,
    onParamChange: (Int, Float) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val gate = group.enabledBy?.let { effect.params.getOrNull(it) }
    val gateOn = gate == null || gate.value >= HALF
    val shape = RoundedCornerShape(12.dp)
    Spacer(Modifier.height(8.dp))
    Column(
        modifier =
            Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(palette.control)
                .border(1.dp, palette.edge.copy(alpha = 0.55f), shape)
                .padding(12.dp)
                .testTag("dsp.${effect.id}.group.${group.name ?: "untitled"}"),
    ) {
        if (group.name != null || gate != null) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(
                    text = group.name.orEmpty(),
                    color = textInk(enabled, palette.text),
                    fontSize = AlpacaTokens.Type.chip,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.weight(1f),
                )
                if (gate != null) {
                    AlpacaSwitch(
                        checked = gateOn,
                        enabled = enabled,
                        onCheckedChange = { on -> onParamChange(gate.index, if (on) 1f else 0f) },
                        modifier = Modifier.testTag("dsp.${effect.id}.toggle.${gate.id}"),
                    )
                }
                group.help?.takeIf { it.isNotBlank() }?.let { helpText ->
                    HelpMark(
                        title = group.name.orEmpty(),
                        help = helpText,
                        tag = "dsp.${effect.id}.help.${group.name.orEmpty()}",
                    )
                }
            }
            Spacer(Modifier.height(6.dp))
        }
        group.items.forEach { child ->
            RackUiNode(
                node = child,
                effect = effect,
                enabled = enabled && gateOn,
                onParamChange = onParamChange,
            )
        }
    }
}

@Composable
private fun RackControl(
    effectId: String,
    param: RackParamVm,
    enabled: Boolean,
    onChange: (Float) -> Unit,
) {
    when (param.kind) {
        "choice" -> RackChoiceRow(effectId, param, enabled, onChange)
        "toggle" -> RackToggleRow(effectId, param, enabled, onChange)
        else -> RackKnobRow(effectId, param, enabled, onChange)
    }
}

@Composable
private fun RackToggleRow(
    effectId: String,
    param: RackParamVm,
    enabled: Boolean,
    onChange: (Float) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    Row(
        modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = param.name,
            color = textInk(enabled, palette.text),
            fontSize = AlpacaTokens.Type.rowSubtitle,
        )
        if (param.help.isNotBlank()) {
            HelpMark(param.name, param.help, "dsp.$effectId.help.${param.id}")
        }
        Spacer(Modifier.weight(1f))
        AlpacaSwitch(
            checked = param.value >= HALF,
            enabled = enabled,
            onCheckedChange = { onChange(if (it) 1f else 0f) },
            modifier = Modifier.testTag("dsp.$effectId.toggle.${param.id}"),
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RackChoiceRow(
    effectId: String,
    param: RackParamVm,
    enabled: Boolean,
    onChange: (Float) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    Column(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                text = param.name,
                color = textInk(enabled, palette.text),
                fontSize = AlpacaTokens.Type.rowSubtitle,
            )
            if (param.help.isNotBlank()) {
                HelpMark(param.name, param.help, "dsp.$effectId.help.${param.id}")
            }
        }
        Spacer(Modifier.height(6.dp))
        val choices = param.choices
        if (choices.size <= MAX_SEGMENTS && choices.all { it.label.length <= MAX_SEGMENT_CHARS }) {
            AlpacaSegmentedControl(
                options = choices.map { it.label to it.value },
                selectedValue = param.value,
                enabled = enabled,
                tagPrefix = "dsp.$effectId.choice",
                onSelect = onChange,
            )
        } else {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                choices.forEach { choice ->
                    val selected = abs(param.value - choice.value) < 0.01f
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier =
                            Modifier
                                .clip(RoundedCornerShape(8.dp))
                                .selectable(
                                    selected = selected,
                                    enabled = enabled,
                                    role = Role.RadioButton,
                                    onClick = { onChange(choice.value) },
                                ).padding(horizontal = 4.dp, vertical = 4.dp)
                                .testTag("dsp.$effectId.choice.${choice.label.lowercase()}"),
                    ) {
                        RadioDotGlyph(
                            selected = selected,
                            enabled = enabled,
                            accent = palette.accent,
                            dim = palette.dim,
                        )
                        Spacer(Modifier.width(6.dp))
                        Text(
                            text = choice.label,
                            color = textInk(enabled, palette.text),
                            fontSize = AlpacaTokens.Type.rowSubtitle,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun RackKnobRow(
    effectId: String,
    param: RackParamVm,
    enabled: Boolean,
    onChange: (Float) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val touching = remember { BooleanArray(1) }
    Column(Modifier.fillMaxWidth().padding(vertical = 2.dp)) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(
                text = param.name,
                color = textInk(enabled, palette.text),
                fontSize = AlpacaTokens.Type.rowSubtitle,
            )
            if (param.help.isNotBlank()) {
                HelpMark(param.name, param.help, "dsp.$effectId.help.${param.id}")
            }
            Spacer(Modifier.weight(1f))
            Text(
                text = param.readout,
                color = textInk(enabled, palette.text),
                style =
                    TextStyle(
                        fontSize = AlpacaTokens.Type.chip,
                        fontWeight = FontWeight.Medium,
                        fontFeatureSettings = "tnum",
                    ),
            )
        }
        Box(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .pointerInput(Unit) {
                        awaitPointerEventScope {
                            while (true) {
                                val event = awaitPointerEvent(PointerEventPass.Initial)
                                if (event.changes.any { it.pressed }) touching[0] = true
                            }
                        }
                    },
        ) {
            AlpacaSlider(
                value = param.value,
                valueRange = param.min..param.max.coerceAtLeast(param.min + 0.0001f),
                enabled = enabled,
                onValueChange = { raw ->
                    onChange(if (touching[0]) snapToDetent(param, raw) else raw)
                },
                onValueChangeFinished = { touching[0] = false },
                modifier = Modifier.testTag("dsp.$effectId.knob.${param.id}"),
            )
        }
    }
}

@Composable
private fun HelpMark(
    title: String,
    help: String,
    tag: String,
) {
    val palette = LocalAlpacaPalette.current
    var open by remember { mutableStateOf(false) }
    Box {
        Box(
            contentAlignment = Alignment.Center,
            modifier =
                Modifier
                    .size(ACTION_TARGET)
                    .clip(CircleShape)
                    .clickable { open = !open }
                    .testTag(tag),
        ) {
            Box(
                contentAlignment = Alignment.Center,
                modifier =
                    Modifier
                        .size(20.dp)
                        .clip(CircleShape)
                        .background(if (open) palette.accent else Color.Transparent),
            ) {
                InfoGlyph(color = if (open) palette.onAccent else palette.dim)
            }
        }
        if (open) {
            Popup(
                popupPositionProvider = HelpPopupPosition,
                onDismissRequest = { open = false },
                properties = PopupProperties(focusable = true),
            ) {
                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = palette.card,
                    shadowElevation = 6.dp,
                    modifier =
                        Modifier
                            .widthIn(max = 264.dp)
                            .border(1.dp, palette.edge, RoundedCornerShape(10.dp)),
                ) {
                    Column(Modifier.padding(12.dp)) {
                        Text(
                            text = title,
                            color = palette.text,
                            fontSize = AlpacaTokens.Type.chip,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.testTag("$tag.title"),
                        )
                        Spacer(Modifier.height(4.dp))
                        Text(
                            text = help,
                            color = palette.dim,
                            fontSize = AlpacaTokens.Type.caption,
                            lineHeight = 17.sp,
                        )
                    }
                }
            }
        }
    }
}

private object HelpPopupPosition : PopupPositionProvider {
    private const val MARGIN = 96

    override fun calculatePosition(
        anchorBounds: IntRect,
        windowSize: IntSize,
        layoutDirection: LayoutDirection,
        popupContentSize: IntSize,
    ): IntOffset {
        val rightmost = maxOf(MARGIN, windowSize.width - popupContentSize.width - MARGIN)
        val x = (anchorBounds.center.x - popupContentSize.width / 2).coerceIn(minOf(MARGIN, rightmost), rightmost)
        val above = anchorBounds.top - popupContentSize.height
        val below = anchorBounds.bottom
        val y =
            when {
                above >= MARGIN -> above
                below + popupContentSize.height + MARGIN <= windowSize.height -> below
                else -> MARGIN
            }
        return IntOffset(x, y)
    }
}

/** Tone of the shared Output Peak Limiter status line. */
enum class AlpacaLimiterTone { QUIET, HOLDING, CLIPPING }

/** Shared Output Peak Limiter card used by both Android (`LimiterCard.kt`) and iOS. */
@Composable
fun AlpacaPeakLimiterCard(
    title: String,
    statusText: String,
    tone: AlpacaLimiterTone,
    on: Boolean,
    onToggle: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    val statusColor =
        when (tone) {
            AlpacaLimiterTone.CLIPPING -> MaterialTheme.colorScheme.error
            AlpacaLimiterTone.HOLDING -> palette.accent
            AlpacaLimiterTone.QUIET -> palette.dim
        }
    Spacer(Modifier.height(8.dp))
    AlpacaCard(
        highlighted = on,
        modifier = modifier.testTag("dsp.limiter"),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
        ) {
            Column(Modifier.weight(1f).padding(end = 12.dp)) {
                Text(
                    text = title,
                    color = palette.text,
                    fontSize = AlpacaTokens.Type.rowTitle,
                    fontWeight = FontWeight.Medium,
                )
                Text(
                    text = statusText,
                    color = statusColor,
                    fontSize = AlpacaTokens.Type.caption,
                    modifier = Modifier.testTag("dsp.limiter.status"),
                )
            }
            AlpacaSwitch(
                checked = on,
                onCheckedChange = onToggle,
                modifier = Modifier.testTag("dsp.limiter.on"),
            )
        }
    }
}

@Composable
private fun PeakLimiterCard(
    reading: PeakReadingVm,
    onToggle: (Boolean) -> Unit,
) {
    val (statusText, tone) =
        when {
            reading.clippedRecently && reading.limiterOn -> {
                "Peaks cut off just now" to AlpacaLimiterTone.CLIPPING
            }

            reading.clippedRecently -> {
                "Peaks cut off just now · turn on to prevent" to AlpacaLimiterTone.CLIPPING
            }

            reading.limiterOn && reading.holdingDb < -HOLDING_SHOWN_DB -> {
                val tenths = (abs(reading.holdingDb) * 10f).roundToInt()
                val formatted = "−${tenths / 10}.${tenths % 10}"
                "Holding peaks · $formatted dB" to AlpacaLimiterTone.HOLDING
            }

            reading.limiterOn -> {
                "Keeps loud peaks under −1 dB" to AlpacaLimiterTone.QUIET
            }

            else -> {
                "Off · loud peaks are cut off" to AlpacaLimiterTone.QUIET
            }
        }
    AlpacaPeakLimiterCard(
        title = "Peak limiter",
        statusText = statusText,
        tone = tone,
        on = reading.limiterOn,
        onToggle = onToggle,
    )
}

private fun effectStatusLine(effect: RackEffectVm): String {
    if (!effect.on) {
        return effect.about.substringBefore(". ").ifBlank { effect.about }
    }
    effect.presets.firstOrNull { matchesPreset(effect, it) }?.let { return it.name }
    val moved =
        effect.params
            .filter { it.kind != "choice" }
            .filter { abs(it.value - it.default) > DIGEST_EPSILON }
    if (moved.isEmpty()) return "Default settings"
    val shown = moved.take(2).joinToString(" · ") { "${it.name} ${it.readout}" }
    return if (moved.size > 2) "$shown …" else shown
}

private fun matchesPreset(
    effect: RackEffectVm,
    preset: RackPresetVm,
): Boolean =
    preset.values.all { target ->
        val param = effect.params.getOrNull(target.paramIndex) ?: return@all false
        abs(param.value - target.value) <= DIGEST_EPSILON
    }

private fun snapToDetent(
    param: RackParamVm,
    value: Float,
): Float {
    val span = (param.max - param.min).coerceAtLeast(0.0001f)
    val window = span * DETENT_FRACTION
    if (abs(value - param.default) <= window) return param.default
    if (param.min < 0f && param.max > 0f && abs(value) <= window) return 0f
    return value
}

private fun textInk(
    enabled: Boolean,
    color: Color,
): Color = if (enabled) color else color.copy(alpha = DISABLED_ALPHA)

@Composable
private fun DragHandleGlyph(color: Color) {
    Canvas(modifier = Modifier.size(width = 16.dp, height = 10.dp)) {
        val stroke = 2.dp.toPx()
        val r = CornerRadius(stroke / 2f, stroke / 2f)
        drawRoundRect(
            color = color,
            topLeft = Offset(0f, 1.dp.toPx()),
            size = Size(size.width, stroke),
            cornerRadius = r,
        )
        drawRoundRect(
            color = color,
            topLeft = Offset(0f, size.height - stroke - 1.dp.toPx()),
            size = Size(size.width, stroke),
            cornerRadius = r,
        )
    }
}

@Composable
private fun MoreVertGlyph(color: Color) {
    Canvas(modifier = Modifier.size(width = 4.dp, height = 16.dp)) {
        val r = 1.6.dp.toPx()
        val cx = size.width / 2f
        drawCircle(color = color, radius = r, center = Offset(cx, r))
        drawCircle(color = color, radius = r, center = Offset(cx, size.height / 2f))
        drawCircle(color = color, radius = r, center = Offset(cx, size.height - r))
    }
}

@Composable
private fun InfoGlyph(color: Color) {
    Canvas(modifier = Modifier.size(16.dp)) {
        val stroke = 1.5.dp.toPx()
        drawCircle(
            color = color,
            radius = size.minDimension / 2f - stroke / 2f,
            style = Stroke(width = stroke),
        )
        val cx = size.width / 2f
        drawCircle(color = color, radius = 1.dp.toPx(), center = Offset(cx, size.height * 0.30f))
        drawLine(
            color = color,
            start = Offset(cx, size.height * 0.45f),
            end = Offset(cx, size.height * 0.72f),
            strokeWidth = stroke,
        )
    }
}

@Composable
private fun RadioDotGlyph(
    selected: Boolean,
    enabled: Boolean,
    accent: Color,
    dim: Color,
) {
    val ring = if (selected && enabled) accent else dim.copy(alpha = if (enabled) 0.75f else 0.38f)
    Canvas(modifier = Modifier.size(18.dp)) {
        val stroke = 1.8.dp.toPx()
        drawCircle(
            color = ring,
            radius = size.minDimension / 2f - stroke / 2f,
            style = Stroke(width = stroke),
        )
        if (selected) {
            drawCircle(
                color = ring,
                radius = size.minDimension * 0.25f,
            )
        }
    }
}

private const val HALF = 0.5f
private const val DIGEST_EPSILON = 1e-3f
private const val DETENT_FRACTION = 0.03f
private const val MAX_SEGMENTS = 4
private const val MAX_SEGMENT_CHARS = 12
private const val DISABLED_ALPHA = 0.38f
private const val PEAK_POLL_MS = 150L
private const val HOLDING_SHOWN_DB = 0.1f
private val ACTION_TARGET = 36.dp
private val CARRIED_LIFT = 8.dp
