// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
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
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.ln
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.TimeMark
import kotlin.time.TimeSource

/**
 * Shared cross-platform Rackkit controls and layout renderer used by both iOS
 * ([AlpacaRackScreen]) and Android (`RackLayout` / `RackControls`).
 *
 * Renders an effect's presets, flat parameters, or declarative Rackkit `ui { }` tree:
 * - Vertical studio console fader banks (`row({ fader(...), ... })`) with pinned dB scale gutter,
 *   bipolar boost/cut fill, direction-locked touch dragging, double-tap reset, and horizontal scrub
 *   bar for dense layouts like the 24-band EQ.
 * - Responsive horizontal rows (`row({ group(...), group(...) })`) that sit side-by-side on wide
 *   tablets/landscape and stack cleanly on narrow phones.
 * - Collapsible group cards with chevron toggle, header `enabledBy` switch (auto-expanding when
 *   switched on; dimming children when switched off), and help popups.
 * - Logarithmic & linear sliders with detent snap and double-tap reset, segmented/wrapped/stacked
 *   choice pickers, switches, and labels.
 */
@Composable
fun AlpacaEffectControls(
    effect: RackEffectVm,
    onParamChange: (paramIndex: Int, value: Float) -> Unit,
    onApplyPreset: ((presetIndex: Int) -> Unit)? = null,
    helpContentDescription: (paramName: String) -> String = { "About $it" },
    modifier: Modifier = Modifier,
) {
    Column(modifier = modifier.fillMaxWidth()) {
        if (onApplyPreset != null && effect.presets.isNotEmpty()) {
            RackEffectPresets(
                effect = effect,
                onApply = onApplyPreset,
            )
        }
        if (effect.ui.isEmpty()) {
            effect.params.forEach { param ->
                RackControl(
                    effectId = effect.id,
                    param = param,
                    enabled = true,
                    helpContentDescription = helpContentDescription,
                    onChange = { onParamChange(param.index, it) },
                )
            }
        } else {
            effect.ui.forEachIndexed { idx, node ->
                RackUiNode(
                    node = node,
                    keyPrefix = "$idx",
                    effect = effect,
                    enabled = true,
                    helpContentDescription = helpContentDescription,
                    onParamChange = onParamChange,
                )
            }
        }
    }
}

/** Whether [effect]'s current parameter values match [preset] within [RACK_DIGEST_EPSILON]. */
fun matchesRackPreset(
    effect: RackEffectVm,
    preset: RackPresetVm,
): Boolean =
    preset.values.all { target ->
        val param = effect.params.getOrNull(target.paramIndex) ?: return@all false
        abs(param.value - target.value) <= RACK_DIGEST_EPSILON
    }

/** Maps a parameter's value in `[min, max]` to normalized `[0, 1]`, honoring logarithmic taper. */
fun rackParamToNorm(
    param: RackParamVm,
    value: Float,
): Float {
    val span = param.max - param.min
    if (span <= 0f) return 0f
    val clamped = value.coerceIn(param.min, param.max)
    return if (param.taper == "log" && param.min > 0f && param.max > param.min) {
        (ln(clamped / param.min) / ln(param.max / param.min)).coerceIn(0f, 1f)
    } else {
        ((clamped - param.min) / span).coerceIn(0f, 1f)
    }
}

/** Maps a normalized `[0, 1]` travel position into `[param.min, param.max]`. */
fun rackNormToParam(
    param: RackParamVm,
    norm: Float,
): Float {
    val n = norm.coerceIn(0f, 1f)
    return if (param.taper == "log" && param.min > 0f && param.max > param.min) {
        (param.min * (param.max / param.min).pow(n)).coerceIn(param.min, param.max)
    } else {
        (param.min + (param.max - param.min) * n).coerceIn(param.min, param.max)
    }
}

/**
 * Snaps [value] onto an explicit [RackParamVm.snap] detent (when declared) or onto 0 for bipolar
 * controls when a finger lands within reach.
 */
fun rackSnapToDetent(
    param: RackParamVm,
    value: Float,
): Float {
    val span = (param.max - param.min).coerceAtLeast(EPSILON_SPAN)
    if (param.snap.isNotEmpty()) {
        val reach = span * SNAP_REACH
        val nearest = param.snap.minByOrNull { abs(it - value) } ?: return value
        return if (abs(nearest - value) <= reach) nearest.coerceIn(param.min, param.max) else value
    }
    if (param.min < 0f && param.max > 0f && abs(value) <= span * BIPOLAR_DETENT_REACH) {
        return 0f
    }
    return value
}

/** Compact top readout for vertical fader columns (omits `"dB"` so dense 24-band EQs stay crisp). */
fun rackFaderCompactReadout(
    param: RackParamVm,
    value: Float,
): String {
    if (param.unit == "db") {
        val tenths = (abs(value) * 10f).roundToInt()
        if (tenths == 0) return "0.0"
        val sign = if (value > 0f) "+" else "-"
        return "$sign${tenths / 10}.${tenths % 10}"
    }
    return param.readout
}

/** Scale gutter ticks `(normalizedPosition, label)` for a fader bank sharing [param]'s range. */
fun rackFaderScaleTicks(param: RackParamVm): List<Pair<Float, String>> =
    if (param.min < 0f && param.max > 0f) {
        listOf(
            1f to formatSignedWhole(param.max),
            0.75f to formatSignedWhole(param.max * 0.5f),
            0.5f to "0",
            0.25f to formatSignedWhole(param.min * 0.5f),
            0f to formatSignedWhole(param.min),
        )
    } else {
        listOf(
            1f to param.max.roundToInt().toString(),
            0.5f to ((param.min + param.max) * 0.5f).roundToInt().toString(),
            0f to param.min.roundToInt().toString(),
        )
    }

private fun formatSignedWhole(v: Float): String {
    val whole = v.roundToInt()
    return when {
        whole > 0 -> "+$whole"
        else -> whole.toString()
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RackEffectPresets(
    effect: RackEffectVm,
    onApply: (Int) -> Unit,
) {
    FlowRow(
        modifier = Modifier.fillMaxWidth().padding(bottom = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        effect.presets.forEach { preset ->
            AlpacaChip(
                label = preset.name,
                selected = matchesRackPreset(effect, preset),
                onClick = { onApply(preset.index) },
                modifier = Modifier.testTag("dsp.${effect.id}.preset.${preset.name.lowercase()}"),
            )
        }
    }
}

@Composable
private fun RackUiNode(
    node: RackUiNodeVm,
    keyPrefix: String,
    effect: RackEffectVm,
    enabled: Boolean,
    helpContentDescription: (String) -> String,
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
                helpContentDescription = helpContentDescription,
                onChange = { onParamChange(base.index, it) },
            )
        }

        "fader" -> {
            val base = effect.params.getOrNull(node.param) ?: return
            val effective =
                base.copy(
                    name = node.label ?: base.name,
                    help = node.help ?: base.help,
                )
            AlpacaFaderBank(
                effectId = effect.id,
                faders = listOf(effective),
                enabled = enabled,
                help = effective.help.takeIf { it.isNotBlank() },
                helpContentDescription = helpContentDescription,
                onParamChange = onParamChange,
            )
        }

        "row" -> {
            RackRowLayout(
                row = node,
                keyPrefix = keyPrefix,
                effect = effect,
                enabled = enabled,
                helpContentDescription = helpContentDescription,
                onParamChange = onParamChange,
            )
        }

        "group" -> {
            RackGroupCard(
                group = node,
                groupKey = keyPrefix,
                effect = effect,
                enabled = enabled,
                helpContentDescription = helpContentDescription,
                onParamChange = onParamChange,
            )
        }
    }
}

@Composable
private fun RackRowLayout(
    row: RackUiNodeVm,
    keyPrefix: String,
    effect: RackEffectVm,
    enabled: Boolean,
    helpContentDescription: (String) -> String,
    onParamChange: (Int, Float) -> Unit,
) {
    if (row.items.isEmpty()) return

    // Pure vertical fader row -> studio console fader bank with pinned scale & horizontal scroll.
    if (row.items.all { it.type == "fader" }) {
        val faders =
            row.items.mapNotNull { item ->
                val base = effect.params.getOrNull(item.param) ?: return@mapNotNull null
                base.copy(
                    name = item.label ?: base.name,
                    help = item.help ?: base.help,
                )
            }
        if (faders.isNotEmpty()) {
            AlpacaFaderBank(
                effectId = effect.id,
                faders = faders,
                enabled = enabled,
                help = row.help,
                helpContentDescription = helpContentDescription,
                onParamChange = onParamChange,
            )
        }
        return
    }

    // Side-by-side groups (e.g. Low-Cut + High-Cut) share equal columns on wide screens,
    // and stack full-width vertically on narrow phones.
    if (row.items.all { it.type == "group" }) {
        BoxWithConstraints(modifier = Modifier.fillMaxWidth()) {
            if (maxWidth >= SIDE_BY_SIDE_GROUP_MIN_W && row.items.size >= 2) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    row.items.forEachIndexed { idx, child ->
                        Box(modifier = Modifier.weight(1f)) {
                            RackUiNode(
                                node = child,
                                keyPrefix = "$keyPrefix.$idx",
                                effect = effect,
                                enabled = enabled,
                                helpContentDescription = helpContentDescription,
                                onParamChange = onParamChange,
                            )
                        }
                    }
                }
            } else {
                Column(modifier = Modifier.fillMaxWidth()) {
                    row.items.forEachIndexed { idx, child ->
                        RackUiNode(
                            node = child,
                            keyPrefix = "$keyPrefix.$idx",
                            effect = effect,
                            enabled = enabled,
                            helpContentDescription = helpContentDescription,
                            onParamChange = onParamChange,
                        )
                    }
                }
            }
        }
        return
    }

    // General mixed horizontal row: side-by-side when compact and wide enough, stacked otherwise.
    BoxWithConstraints(modifier = Modifier.fillMaxWidth()) {
        if (maxWidth >= SIDE_BY_SIDE_CTRL_MIN_W && row.items.size in 2..3) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                row.items.forEachIndexed { idx, child ->
                    Box(modifier = Modifier.weight(1f)) {
                        RackUiNode(
                            node = child,
                            keyPrefix = "$keyPrefix.$idx",
                            effect = effect,
                            enabled = enabled,
                            helpContentDescription = helpContentDescription,
                            onParamChange = onParamChange,
                        )
                    }
                }
            }
        } else {
            Column(modifier = Modifier.fillMaxWidth()) {
                row.items.forEachIndexed { idx, child ->
                    RackUiNode(
                        node = child,
                        keyPrefix = "$keyPrefix.$idx",
                        effect = effect,
                        enabled = enabled,
                        helpContentDescription = helpContentDescription,
                        onParamChange = onParamChange,
                    )
                }
            }
        }
    }
}

@Composable
private fun RackGroupCard(
    group: RackUiNodeVm,
    groupKey: String,
    effect: RackEffectVm,
    enabled: Boolean,
    helpContentDescription: (String) -> String,
    onParamChange: (Int, Float) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val gate = group.enabledBy?.let { effect.params.getOrNull(it) }
    val gateOn = gate == null || gate.value >= HALF
    val hasHeader = group.name != null || gate != null
    var expanded by remember(effect.id, groupKey) { mutableStateOf(!group.collapsed) }
    val embedded = LocalRackSkin.current != null
    val shape = RoundedCornerShape(if (embedded) 3.dp else 12.dp)
    val groupName = group.name ?: "untitled"

    Spacer(Modifier.height(8.dp))
    Column(
        modifier =
            Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(palette.control)
                .border(1.dp, palette.edge.copy(alpha = 0.55f), shape)
                .padding(if (embedded) 6.dp else 12.dp)
                .testTag("dsp.${effect.id}.group.$groupName"),
    ) {
        if (hasHeader) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier =
                        Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(6.dp))
                            .clickable { expanded = !expanded }
                            .padding(vertical = 2.dp)
                            .testTag("dsp.${effect.id}.group.$groupName.collapse"),
                ) {
                    ChevronGlyph(
                        expanded = expanded,
                        color = textInk(enabled, palette.dim),
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        text = group.name ?: gate?.name.orEmpty(),
                        color = textInk(enabled, palette.text),
                        fontSize = AlpacaTokens.Type.chip,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                if (gate != null) {
                    AlpacaSwitch(
                        checked = gateOn,
                        enabled = enabled,
                        onCheckedChange = { on ->
                            onParamChange(gate.index, if (on) 1f else 0f)
                            if (on && !expanded) expanded = true
                        },
                        modifier = Modifier.testTag("dsp.${effect.id}.toggle.${gate.id}"),
                    )
                }
                val headerHelp = group.help?.takeIf { it.isNotBlank() } ?: gate?.help?.takeIf { it.isNotBlank() }
                if (headerHelp != null) {
                    val helpTitle = group.name ?: gate?.name.orEmpty()
                    HelpMark(
                        title = helpTitle,
                        help = headerHelp,
                        tag = "dsp.${effect.id}.help.$helpTitle",
                        contentDesc = helpContentDescription(helpTitle),
                    )
                }
            }
        }
        AnimatedVisibility(
            visible = !hasHeader || expanded,
            enter = expandVertically() + fadeIn(),
            exit = shrinkVertically() + fadeOut(),
        ) {
            Column(modifier = Modifier.fillMaxWidth()) {
                if (hasHeader) {
                    Spacer(Modifier.height(6.dp))
                }
                group.items.forEachIndexed { idx, child ->
                    RackUiNode(
                        node = child,
                        keyPrefix = "$groupKey.$idx",
                        effect = effect,
                        enabled = enabled && gateOn,
                        helpContentDescription = helpContentDescription,
                        onParamChange = onParamChange,
                    )
                }
            }
        }
    }
}

/**
 * Studio console vertical fader bank shared across iOS and Android.
 *
 * Keeps the dB scale gutter pinned on the left while horizontally scrolling across dense bands
 * (such as 24-band EQ). Direction-locked touch gestures distinguish vertical fader drags from
 * horizontal bank swipes so neither the page scroll nor the bank scroll fights the user's thumb.
 */
@Composable
fun AlpacaFaderBank(
    effectId: String,
    faders: List<RackParamVm>,
    enabled: Boolean,
    help: String? = null,
    helpContentDescription: (String) -> String = { "About $it" },
    onParamChange: (paramIndex: Int, value: Float) -> Unit,
    modifier: Modifier = Modifier,
) {
    if (faders.isEmpty()) return
    val palette = LocalAlpacaPalette.current
    val scrollState = rememberScrollState()
    val scope = rememberCoroutineScope()
    val showScale = faders.size >= 4
    val ticks = remember(faders.firstOrNull()?.min, faders.firstOrNull()?.max) {
        faders.firstOrNull()?.let(::rackFaderScaleTicks).orEmpty()
    }
    val shape = RoundedCornerShape(10.dp)
    val isLight = palette.window.red > 0.5f
    val rack = LocalRackSkin.current
    val trayBg = rack?.palette?.window ?: if (isLight) palette.window else Color(0xFF15171C)
    val cutColor = rack?.palette?.accent ?: if (isLight) Color(0xFF0E8A7E) else Color(0xFF38C4B0)
    val slotBg = rack?.palette?.window ?: if (isLight) Color(0xFFD6D8DF) else Color(0xFF0D0F13)

    Column(
        modifier =
            modifier
                .fillMaxWidth()
                .padding(vertical = 4.dp)
                .clip(shape)
                .background(trayBg)
                .border(1.dp, palette.edge.copy(alpha = 0.65f), shape)
                .padding(horizontal = 8.dp, vertical = 8.dp)
                .testTag("dsp.$effectId.fader_bank"),
    ) {
        // Keep the entire graphic EQ visible even when the 24 fader strip scrolls.
        if (rack != null && showScale && faders.all { it.unit == "db" && it.min < 0 && it.max > 0 }) {
            BandOverview(faders, palette)
        }
        BoxWithConstraints(modifier = Modifier.fillMaxWidth()) {
            val gutterW = if (showScale) FADER_SCALE_W + 4.dp else 0.dp
            val availStripW = (maxWidth - gutterW).coerceAtLeast(FADER_MIN_COL_W)
            val gapTotal = FADER_COL_GAP * (faders.size - 1).coerceAtLeast(0)
            val minWidth = if (rack != null && faders.size == 10) 30.dp else FADER_MIN_COL_W
            val colW = ((availStripW - gapTotal) / faders.size).coerceIn(minWidth, FADER_MAX_COL_W)

            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.Top,
            ) {
                if (showScale && ticks.isNotEmpty()) {
                    FaderScaleGutter(
                        ticks = ticks,
                        color = textInk(enabled, palette.dim),
                        modifier = Modifier.width(FADER_SCALE_W),
                    )
                    Spacer(Modifier.width(4.dp))
                }
                Row(
                    modifier =
                        Modifier
                            .weight(1f)
                            .horizontalScroll(scrollState),
                    horizontalArrangement = Arrangement.spacedBy(FADER_COL_GAP),
                ) {
                    faders.forEach { param ->
                        FaderColumn(
                            effectId = effectId,
                            param = param,
                            enabled = enabled,
                            width = colW,
                            isLight = isLight,
                            cutColor = cutColor,
                            slotBg = slotBg,
                            onChange = { onParamChange(param.index, it) },
                        )
                    }
                }
            }
        }

        // Interactive horizontal scrub/scroll bar whenever faders overflow horizontally.
        if (scrollState.maxValue > 0) {
            Spacer(Modifier.height(6.dp))
            FaderBankScrubBar(
                scrollState = scrollState,
                accent = palette.accent,
                track = palette.controlLit,
                dim = palette.dim,
                onScrub = { targetPx ->
                    scope.launch { scrollState.scrollTo(targetPx) }
                },
            )
        }

        if (!help.isNullOrBlank()) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = if (help == "Drag vertically (Shift = fine), scroll to nudge, double-click any band to reset.") {
                        "Drag up or down to adjust. Double-tap a band to reset."
                    } else help,
                    color = textInk(enabled, palette.dim),
                    fontSize = 11.sp,
                    lineHeight = 14.sp,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}

/** A graphic of actual band settings, redrawn only when values, bounds or colors change. */
@Composable
private fun BandOverview(faders: List<RackParamVm>, palette: AlpacaPalette) {
    Canvas(Modifier.fillMaxWidth().height(62.dp).padding(horizontal = 4.dp, vertical = 6.dp)) {
        for (row in 0..4) {
            val y = size.height * row / 4f
            drawLine(palette.edge, Offset(0f, y), Offset(size.width, y), if (row == 2) 1.dp.toPx() else 1f)
        }
        var previous = Offset.Zero
        faders.forEachIndexed { index, band ->
            val x = size.width * index / faders.lastIndex
            val point = Offset(x, size.height * (1f - rackParamToNorm(band, band.value)))
            drawLine(palette.edge, Offset(x, 0f), Offset(x, size.height), 1f)
            if (index > 0) drawLine(palette.accent, previous, point, 1.4.dp.toPx(), StrokeCap.Round)
            drawCircle(palette.accent, 2.dp.toPx(), point)
            previous = point
        }
    }
}

@Composable
private fun FaderScaleGutter(
    ticks: List<Pair<Float, String>>,
    color: Color,
    modifier: Modifier = Modifier,
) {
    val totalH = FADER_TOP_H + FADER_TRACK_H + FADER_BOT_H
    Box(modifier = modifier.height(totalH)) {
        ticks.forEach { (norm, label) ->
            val trackUsable = FADER_TRACK_H - FADER_TRACK_INSET * 2
            val yCenter = FADER_TOP_H + FADER_TRACK_INSET + trackUsable * (1f - norm)
            Box(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .padding(top = (yCenter - 6.dp).coerceAtLeast(0.dp)),
                contentAlignment = Alignment.CenterEnd,
            ) {
                Text(
                    text = label,
                    color = color,
                    fontSize = 9.sp,
                    lineHeight = 11.sp,
                    maxLines = 1,
                    style = TextStyle(fontFeatureSettings = "tnum"),
                )
            }
        }
    }
}

@Suppress("LongParameterList")
@Composable
private fun FaderColumn(
    effectId: String,
    param: RackParamVm,
    enabled: Boolean,
    width: Dp,
    isLight: Boolean,
    cutColor: Color,
    slotBg: Color,
    onChange: (Float) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val haptics = LocalHapticFeedback.current
    var dragging by remember { mutableStateOf(false) }
    val lastTap = remember { arrayOf<TimeMark?>(null) }
    val rack = LocalRackSkin.current
    val snappedZero = remember { BooleanArray(1) }

    val bipolar = param.min < 0f && param.max > 0f
    val modified = abs(param.value - param.default) > RACK_DIGEST_EPSILON
    val isCut = bipolar && param.value < -RACK_DIGEST_EPSILON
    val activeColor = if (isCut) cutColor else palette.accent
    val valueRange = param.min..param.max.coerceAtLeast(param.min + EPSILON_SPAN)

    Column(
        modifier = Modifier.width(width),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        // Top live numeric readout.
        Box(
            modifier = Modifier.fillMaxWidth().height(FADER_TOP_H),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = rackFaderCompactReadout(param, param.value),
                color = textInk(enabled, if (dragging || modified) activeColor else palette.dim),
                fontSize = 9.5.sp,
                fontWeight = if (dragging || modified) FontWeight.SemiBold else FontWeight.Normal,
                maxLines = 1,
                textAlign = TextAlign.Center,
                style = TextStyle(fontFeatureSettings = "tnum"),
            )
        }

        // Interactive vertical fader track with direction-locked gesture handling.
        Box(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .height(FADER_TRACK_H)
                    .semantics(mergeDescendants = true) {
                        if (!enabled) disabled()
                        progressBarRangeInfo = ProgressBarRangeInfo(param.value, valueRange)
                        setProgress { target ->
                            if (!enabled) return@setProgress false
                            onChange(target.coerceIn(valueRange.start, valueRange.endInclusive))
                            true
                        }
                    }.testTag("dsp.$effectId.fader.${param.id}")
                    .pointerInput(enabled, param.id, param.min, param.max, param.taper, param.default) {
                        if (!enabled) return@pointerInput
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            val insetPx = FADER_TRACK_INSET.toPx()
                            val trackTop = insetPx
                            val trackBottom = (size.height - insetPx).coerceAtLeast(trackTop + 1f)
                            val trackH = (trackBottom - trackTop).coerceAtLeast(1f)
                            val slop = viewConfiguration.touchSlop

                            fun valueAtY(y: Float): Float {
                                val norm = ((trackBottom - y) / trackH).coerceIn(0f, 1f)
                                val raw = rackNormToParam(param, norm)
                                val snapped = rackSnapToDetent(param, raw)
                                val hitZero = bipolar && snapped == 0f
                                if (hitZero && !snappedZero[0]) {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                }
                                snappedZero[0] = hitZero
                                return snapped
                            }

                            var totalDx = 0f
                            var totalDy = 0f
                            var lockedVertical = false
                            var handedOffHorizontal = false
                            var lastY = down.position.y

                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) {
                                    if (!lockedVertical && !handedOffHorizontal) {
                                        // Tap or double-tap (reset to default).
                                        val now = TimeSource.Monotonic.markNow()
                                        val prev = lastTap[0]
                                        if (prev != null && prev.elapsedNow() <= DOUBLE_TAP_WINDOW) {
                                            lastTap[0] = null
                                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                            onChange(param.default)
                                        } else {
                                            lastTap[0] = now
                                            onChange(valueAtY(lastY))
                                        }
                                    }
                                    break
                                }
                                val delta = change.position - change.previousPosition
                                totalDx += delta.x
                                totalDy += delta.y
                                lastY = change.position.y

                                if (!lockedVertical && !handedOffHorizontal) {
                                    if (abs(totalDy) >= slop || abs(totalDx) >= slop) {
                                        if (abs(totalDy) >= abs(totalDx)) {
                                            lockedVertical = true
                                            dragging = true
                                            change.consume()
                                            onChange(valueAtY(change.position.y))
                                        } else {
                                            // Horizontal intent: let horizontalScroll take over smoothly.
                                            handedOffHorizontal = true
                                            break
                                        }
                                    }
                                } else if (lockedVertical) {
                                    change.consume()
                                    onChange(valueAtY(change.position.y))
                                }
                            }
                            dragging = false
                            snappedZero[0] = false
                        }
                    },
        ) {
            val gridMinor = if (isLight) Color.Black.copy(alpha = 0.08f) else Color.White.copy(alpha = 0.07f)
            val gridZero = if (isLight) Color.Black.copy(alpha = 0.22f) else Color.White.copy(alpha = 0.22f)
            val slotBorder = palette.edge.copy(alpha = 0.6f)
            val capFill =
                when {
                    !enabled -> palette.control.copy(alpha = 0.5f)
                    dragging -> palette.controlLit
                    isLight -> palette.card
                    modified -> Color(0xFF3A4452)
                    else -> palette.control
                }
            val capStroke =
                when {
                    !enabled -> palette.dim.copy(alpha = 0.35f)
                    dragging || modified -> activeColor
                    isLight -> Color.Black.copy(alpha = 0.25f)
                    else -> Color.White.copy(alpha = 0.28f)
                }

            Canvas(modifier = Modifier.fillMaxWidth().height(FADER_TRACK_H)) {
                val insetPx = FADER_TRACK_INSET.toPx()
                val top = insetPx
                val bottom = size.height - insetPx
                val cx = size.width / 2f

                if (rack?.channel != null && rack.cap != null) {
                    val width = size.width.roundToInt()
                    drawImage(
                        rack.channel,
                        dstOffset = IntOffset(0, top.roundToInt()),
                        dstSize = IntSize(width, (bottom - top).roundToInt()),
                    )
                    val y = bottom + (top - bottom) * rackParamToNorm(param, param.value)
                    rackThumb(rack.cap, Offset(cx, y), minOf(size.width * .78f, 20.dp.toPx()))
                    return@Canvas
                }

                // Horizontal grid ticks across the column.
                val gridNorms = if (bipolar) floatArrayOf(0f, 0.25f, 0.5f, 0.75f, 1f) else floatArrayOf(0f, 0.5f, 1f)
                for (tn in gridNorms) {
                    val ty = bottom + (top - bottom) * tn
                    val isZero = bipolar && abs(tn - 0.5f) < 0.01f
                    drawLine(
                        color = if (isZero) gridZero else gridMinor,
                        start = Offset(0f, ty),
                        end = Offset(size.width, ty),
                        strokeWidth = if (isZero) 1.2.dp.toPx() else 0.75.dp.toPx(),
                    )
                }

                // Recessed fader slot.
                val slotW = 5.dp.toPx()
                val slotCorner = CornerRadius(slotW / 2f, slotW / 2f)
                drawRoundRect(
                    color = slotBg,
                    topLeft = Offset(cx - slotW / 2f, top),
                    size = Size(slotW, bottom - top),
                    cornerRadius = slotCorner,
                )
                drawRoundRect(
                    color = slotBorder,
                    topLeft = Offset(cx - slotW / 2f, top),
                    size = Size(slotW, bottom - top),
                    cornerRadius = slotCorner,
                    style = Stroke(width = 0.8.dp.toPx()),
                )

                // Value fill bar (from 0-dB center when bipolar, or bottom when unipolar).
                val valNorm = rackParamToNorm(param, param.value)
                val valY = bottom + (top - bottom) * valNorm
                val originY =
                    if (bipolar) {
                        bottom + (top - bottom) * rackParamToNorm(param, 0f)
                    } else {
                        bottom
                    }
                val fillTop = minOf(valY, originY)
                val fillH = abs(valY - originY)
                if (fillH > 0.5f) {
                    val fillW = 4.dp.toPx()
                    drawRoundRect(
                        color = textInk(enabled, activeColor),
                        topLeft = Offset(cx - fillW / 2f, fillTop),
                        size = Size(fillW, fillH),
                        cornerRadius = CornerRadius(fillW / 2f, fillW / 2f),
                    )
                }

                // Hardware fader cap with center notch bar.
                val capW = (size.width - 8.dp.toPx()).coerceIn(18.dp.toPx(), 28.dp.toPx())
                val capH = 12.dp.toPx()
                val capLeft = cx - capW / 2f
                val capTop = valY - capH / 2f
                val capCorner = CornerRadius(3.dp.toPx(), 3.dp.toPx())
                drawRoundRect(
                    color = capFill,
                    topLeft = Offset(capLeft, capTop),
                    size = Size(capW, capH),
                    cornerRadius = capCorner,
                )
                drawRoundRect(
                    color = capStroke,
                    topLeft = Offset(capLeft, capTop),
                    size = Size(capW, capH),
                    cornerRadius = capCorner,
                    style = Stroke(width = 1.2.dp.toPx()),
                )
                drawLine(
                    color = capStroke,
                    start = Offset(capLeft + 4.dp.toPx(), valY),
                    end = Offset(capLeft + capW - 4.dp.toPx(), valY),
                    strokeWidth = 1.5.dp.toPx(),
                    cap = StrokeCap.Round,
                )
            }
        }

        // Bottom band label (e.g. "25", "1.0k", "18k").
        Box(
            modifier = Modifier.fillMaxWidth().height(FADER_BOT_H),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = param.name,
                color = textInk(enabled, if (dragging || modified) palette.text else palette.dim),
                fontSize = 10.sp,
                fontWeight = if (dragging || modified) FontWeight.SemiBold else FontWeight.Normal,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center,
            )
        }
    }
}

@Composable
private fun FaderBankScrubBar(
    scrollState: ScrollState,
    accent: Color,
    track: Color,
    dim: Color,
    onScrub: (Int) -> Unit,
) {
    var scrubbing by remember { mutableStateOf(false) }
    val maxScroll = scrollState.maxValue.coerceAtLeast(1)
    val viewport = scrollState.viewportSize.coerceAtLeast(1)
    val total = (viewport + maxScroll).toFloat()
    val thumbRatio = (viewport / total).coerceIn(0.12f, 1f)
    val frac = (scrollState.value.toFloat() / maxScroll.toFloat()).coerceIn(0f, 1f)

    Box(
        modifier =
            Modifier
                .fillMaxWidth()
                .height(16.dp)
                .pointerInput(maxScroll, thumbRatio) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        scrubbing = true
                        val thumbW = (size.width * thumbRatio).coerceAtLeast(28.dp.toPx())
                        val travel = (size.width - thumbW).coerceAtLeast(1f)

                        fun scrollAt(x: Float) {
                            val f = ((x - thumbW / 2f) / travel).coerceIn(0f, 1f)
                            onScrub((f * maxScroll).roundToInt())
                        }
                        scrollAt(down.position.x)
                        while (true) {
                            val event = awaitPointerEvent()
                            val change = event.changes.firstOrNull { it.id == down.id } ?: break
                            if (!change.pressed) break
                            change.consume()
                            scrollAt(change.position.x)
                        }
                        scrubbing = false
                    }
                },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(modifier = Modifier.fillMaxWidth().height(6.dp)) {
            val corner = CornerRadius(size.height / 2f, size.height / 2f)
            drawRoundRect(color = track, size = size, cornerRadius = corner)
            val thumbW = (size.width * thumbRatio).coerceIn(28.dp.toPx(), size.width)
            val thumbX = (size.width - thumbW) * frac
            drawRoundRect(
                color = if (scrubbing) accent else dim.copy(alpha = 0.65f),
                topLeft = Offset(thumbX, 0f),
                size = Size(thumbW, size.height),
                cornerRadius = corner,
            )
        }
    }
}

@Composable
private fun RackControl(
    effectId: String,
    param: RackParamVm,
    enabled: Boolean,
    helpContentDescription: (String) -> String,
    onChange: (Float) -> Unit,
) {
    when (param.kind) {
        "choice" -> RackChoiceRow(effectId, param, enabled, helpContentDescription, onChange)
        "toggle" -> RackToggleRow(effectId, param, enabled, helpContentDescription, onChange)
        else -> RackKnobRow(effectId, param, enabled, helpContentDescription, onChange)
    }
}

@Composable
private fun RackToggleRow(
    effectId: String,
    param: RackParamVm,
    enabled: Boolean,
    helpContentDescription: (String) -> String,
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
            HelpMark(param.name, param.help, "dsp.$effectId.help.${param.id}", helpContentDescription(param.name))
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
    helpContentDescription: (String) -> String,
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
                HelpMark(param.name, param.help, "dsp.$effectId.help.${param.id}", helpContentDescription(param.name))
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
        } else if (choices.any { it.label.length > LONG_OPTION_CHARS }) {
            // Long descriptive option names (e.g. EQ voicing modes) stack full-width cleanly
            // so nothing clips horizontally on compact phone screens.
            Column(
                modifier = Modifier.fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                choices.forEach { choice ->
                    val selected = abs(param.value - choice.value) < 0.01f
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .selectable(
                                    selected = selected,
                                    enabled = enabled,
                                    role = Role.RadioButton,
                                    onClick = { onChange(choice.value) },
                                ).padding(horizontal = 4.dp, vertical = 6.dp)
                                .testTag("dsp.$effectId.choice.${choice.label.lowercase()}"),
                    ) {
                        RadioDotGlyph(
                            selected = selected,
                            enabled = enabled,
                            accent = palette.accent,
                            dim = palette.dim,
                        )
                        Spacer(Modifier.width(8.dp))
                        Text(
                            text = choice.label,
                            color = textInk(enabled, palette.text),
                            fontSize = AlpacaTokens.Type.rowSubtitle,
                        )
                    }
                }
            }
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
    helpContentDescription: (String) -> String,
    onChange: (Float) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val haptics = LocalHapticFeedback.current
    val touching = remember { BooleanArray(1) }
    val modified = abs(param.value - param.default) > RACK_DIGEST_EPSILON

    Column(Modifier.fillMaxWidth().padding(vertical = 2.dp)) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier =
                Modifier
                    .fillMaxWidth()
                    .pointerInput(enabled, param.id, param.default) {
                        if (!enabled) return@pointerInput
                        detectTapGestures(
                            onDoubleTap = {
                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                onChange(param.default)
                            },
                        )
                    },
        ) {
            Text(
                text = param.name,
                color = textInk(enabled, palette.text),
                fontSize = AlpacaTokens.Type.rowSubtitle,
            )
            if (param.help.isNotBlank()) {
                HelpMark(param.name, param.help, "dsp.$effectId.help.${param.id}", helpContentDescription(param.name))
            }
            Spacer(Modifier.weight(1f))
            Text(
                text = param.readout,
                color = textInk(enabled, if (modified) palette.accent else palette.text),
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
                valueRange = param.min..param.max.coerceAtLeast(param.min + EPSILON_SPAN),
                enabled = enabled,
                logarithmic = param.taper == "log",
                onValueChange = { raw ->
                    onChange(if (touching[0]) rackSnapToDetent(param, raw) else raw)
                },
                onValueChangeFinished = { touching[0] = false },
                modifier = Modifier.testTag("dsp.$effectId.knob.${param.id}"),
            )
        }
    }
}

@Composable
internal fun HelpMark(
    title: String,
    help: String,
    tag: String,
    contentDesc: String = "About $title",
) {
    val palette = LocalAlpacaPalette.current
    var open by remember { mutableStateOf(false) }
    Box {
        Box(
            contentAlignment = Alignment.Center,
            modifier =
                Modifier
                    .size(CONTROL_ACTION_TARGET)
                    .clip(CircleShape)
                    .clickable { open = !open }
                    .semantics { contentDescription = contentDesc }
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
                popupPositionProvider = AlpacaHelpPopupPosition,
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

/**
 * Positions a control's help popup above its anchor mark, centered on it, and clear of every
 * window edge. Shared by Android (`AboveAnchor`) and iOS.
 */
object AlpacaHelpPopupPosition : PopupPositionProvider {
    /** Minimum margin in pixels from every window edge (clears status bar / rounded corners). */
    const val MARGIN = 96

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

@Composable
private fun ChevronGlyph(
    expanded: Boolean,
    color: Color,
) {
    Canvas(modifier = Modifier.size(14.dp)) {
        val cx = size.width / 2f
        val cy = size.height / 2f
        val r = 3.5.dp.toPx()
        val stroke = 1.6.dp.toPx()
        if (expanded) {
            drawLine(color, Offset(cx - r, cy - r * 0.45f), Offset(cx, cy + r * 0.55f), stroke, StrokeCap.Round)
            drawLine(color, Offset(cx, cy + r * 0.55f), Offset(cx + r, cy - r * 0.45f), stroke, StrokeCap.Round)
        } else {
            drawLine(color, Offset(cx - r * 0.45f, cy - r), Offset(cx + r * 0.55f, cy), stroke, StrokeCap.Round)
            drawLine(color, Offset(cx + r * 0.55f, cy), Offset(cx - r * 0.45f, cy + r), stroke, StrokeCap.Round)
        }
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

private fun textInk(
    enabled: Boolean,
    color: Color,
): Color = if (enabled) color else color.copy(alpha = CONTROL_DISABLED_ALPHA)

internal const val RACK_DIGEST_EPSILON = 1e-3f
private const val HALF = 0.5f
private const val EPSILON_SPAN = 0.0001f
private const val SNAP_REACH = 0.03f
private const val BIPOLAR_DETENT_REACH = 0.02f
private const val MAX_SEGMENTS = 4
private const val MAX_SEGMENT_CHARS = 12
private const val LONG_OPTION_CHARS = 14
private const val CONTROL_DISABLED_ALPHA = 0.38f
private val DOUBLE_TAP_WINDOW = 320.milliseconds
private val CONTROL_ACTION_TARGET = 36.dp
private val SIDE_BY_SIDE_GROUP_MIN_W = 520.dp
private val SIDE_BY_SIDE_CTRL_MIN_W = 420.dp
private val FADER_SCALE_W = 28.dp
private val FADER_COL_GAP = 2.dp
private val FADER_MIN_COL_W = 40.dp
private val FADER_MAX_COL_W = 54.dp
private val FADER_TOP_H = 18.dp
private val FADER_TRACK_H = 152.dp
private val FADER_TRACK_INSET = 8.dp
private val FADER_BOT_H = 20.dp
