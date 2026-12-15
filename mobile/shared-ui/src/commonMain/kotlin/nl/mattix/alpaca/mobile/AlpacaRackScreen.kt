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
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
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
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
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
    val unit: String = "",
    val taper: String = "linear",
    val help: String = "",
    val choices: List<RackChoiceVm> = emptyList(),
    val snap: List<Float> = emptyList(),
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
    val collapsed: Boolean = false,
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
                    AlpacaEffectControls(
                        effect = effect,
                        onParamChange = { paramIndex, value ->
                            rackBridge.setEffectParam(effect.index, paramIndex, value)
                            onChanged()
                        },
                        onApplyPreset = { presetIndex ->
                            rackBridge.applyEffectPreset(effect.index, presetIndex)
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
    effect.presets.firstOrNull { matchesRackPreset(effect, it) }?.let { return it.name }
    val moved =
        effect.params
            .filter { it.kind != "choice" }
            .filter { abs(it.value - it.default) > RACK_DIGEST_EPSILON }
    if (moved.isEmpty()) return "Default settings"
    val shown = moved.take(2).joinToString(" · ") { "${it.name} ${it.readout}" }
    return if (moved.size > 2) "$shown …" else shown
}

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

private const val PEAK_POLL_MS = 150L
private const val HOLDING_SHOWN_DB = 0.1f
private val ACTION_TARGET = 36.dp
private val CARRIED_LIFT = 8.dp
