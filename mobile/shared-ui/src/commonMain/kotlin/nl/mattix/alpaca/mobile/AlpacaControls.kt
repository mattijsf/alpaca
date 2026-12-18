// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.ln
import kotlin.math.pow

/**
 * Custom-rendered rounded card (`14dp` radius, `1dp` hairline border) replacing stock Material3
 * `Card` across Android and iOS.
 */
@Composable
fun AlpacaCard(
    modifier: Modifier = Modifier,
    highlighted: Boolean = false,
    onClick: (() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(AlpacaTokens.Radius.card)
    val borderColor = if (highlighted) palette.accent.copy(alpha = 0.55f) else palette.edge.copy(alpha = 0.7f)
    Column(
        modifier =
            modifier
                .fillMaxWidth()
                .clip(shape)
                .background(palette.card)
                .border(1.dp, borderColor, shape)
                .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier),
        content = content,
    )
}

/**
 * Custom-rendered `14dp` rounded popover menu with hairline border, replacing stock Material3
 * `DropdownMenu` across Library, Preferences, and Effects on both Android and iOS.
 */
@Composable
fun AlpacaMenu(
    expanded: Boolean,
    onDismissRequest: () -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    DropdownMenu(
        expanded = expanded,
        onDismissRequest = onDismissRequest,
        shape = RoundedCornerShape(AlpacaTokens.Radius.menu),
        containerColor = palette.card,
        tonalElevation = 0.dp,
        shadowElevation = 10.dp,
        border = BorderStroke(1.dp, palette.edge),
        modifier = modifier,
        content = content,
    )
}

/** One item inside an [AlpacaMenu]. */
@Composable
fun AlpacaMenuItem(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    selected: Boolean = false,
) {
    val palette = LocalAlpacaPalette.current
    val textColor =
        when {
            !enabled -> palette.dim.copy(alpha = 0.48f)
            selected -> palette.accent
            else -> palette.text
        }
    Row(
        modifier =
            modifier
                .fillMaxWidth()
                .clickable(enabled = enabled, onClick = onClick)
                .semantics { if (!enabled) disabled() }
                .padding(horizontal = 16.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = text,
            color = textColor,
            fontSize = AlpacaTokens.Type.rowTitle,
            lineHeight = 20.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** Hairline divider inside an [AlpacaMenu]. */
@Composable
fun AlpacaMenuDivider() {
    val palette = LocalAlpacaPalette.current
    HorizontalDivider(
        color = palette.edge.copy(alpha = 0.65f),
        modifier = Modifier.padding(vertical = 4.dp),
    )
}

/**
 * Custom 120 Hz precision audio slider (sleek `6dp` rounded track + elevated `18dp` white thumb)
 * replacing stock Material3 `Slider` across DSP effects and audio controls.
 */
@Composable
fun AlpacaSlider(
    value: Float,
    onValueChange: (Float) -> Unit,
    valueRange: ClosedFloatingPointRange<Float> = 0f..1f,
    enabled: Boolean = true,
    logarithmic: Boolean = false,
    onValueChangeFinished: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    val rack = LocalRackSkin.current
    var dragging by remember { mutableStateOf(false) }
    val thumbRadius by animateDpAsState(
        targetValue = if (dragging) 10.5.dp else 9.dp,
        animationSpec = AlpacaTokens.Motion.chipSpring(),
        label = "sliderThumb",
    )

    val useLog = logarithmic && valueRange.start > 0f && valueRange.endInclusive > valueRange.start
    val span = (valueRange.endInclusive - valueRange.start).takeIf { it > 0f } ?: 1f
    val fraction =
        if (useLog) {
            val clamped = value.coerceIn(valueRange.start, valueRange.endInclusive)
            (ln(clamped / valueRange.start) / ln(valueRange.endInclusive / valueRange.start)).coerceIn(0f, 1f)
        } else {
            ((value - valueRange.start) / span).coerceIn(0f, 1f)
        }
    val trackInactive = palette.controlLit
    val trackActive = if (enabled) palette.accent else palette.dim.copy(alpha = 0.45f)
    val thumbFill = if (enabled) Color.White else palette.dim
    val thumbRing = if (enabled) palette.accent.copy(alpha = if (dragging) 0.35f else 0.18f) else Color.Transparent

    Box(
        modifier =
            modifier
                .fillMaxWidth()
                .height(36.dp)
                .semantics(mergeDescendants = true) {
                    if (!enabled) disabled()
                    progressBarRangeInfo = ProgressBarRangeInfo(value, valueRange)
                    setProgress { target ->
                        if (!enabled) return@setProgress false
                        val clamped = target.coerceIn(valueRange.start, valueRange.endInclusive)
                        onValueChange(clamped)
                        onValueChangeFinished?.invoke()
                        true
                    }
                }.pointerInput(enabled, valueRange, useLog) {
                    if (!enabled) return@pointerInput
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        dragging = true
                        val pad = 10.dp.toPx()
                        val usable = (size.width - pad * 2f).coerceAtLeast(1f)

                        fun valueFor(x: Float): Float {
                            val f = ((x - pad) / usable).coerceIn(0f, 1f)
                            return if (useLog) {
                                valueRange.start * (valueRange.endInclusive / valueRange.start).pow(f)
                            } else {
                                valueRange.start + f * span
                            }
                        }
                        onValueChange(valueFor(down.position.x))
                        while (true) {
                            val event = awaitPointerEvent()
                            val change = event.changes.firstOrNull { it.id == down.id } ?: break
                            if (!change.pressed) {
                                break
                            }
                            change.consume()
                            onValueChange(valueFor(change.position.x))
                        }
                        dragging = false
                        onValueChangeFinished?.invoke()
                    }
                },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(modifier = Modifier.fillMaxWidth().height(28.dp)) {
            val pad = 10.dp.toPx()
            val trackH = 5.dp.toPx()
            val cy = size.height / 2f
            val trackW = (size.width - pad * 2f).coerceAtLeast(1f)
            val corner = CornerRadius(trackH / 2f, trackH / 2f)

            drawRoundRect(
                color = trackInactive,
                topLeft = Offset(pad, cy - trackH / 2f),
                size = Size(trackW, trackH),
                cornerRadius = corner,
            )
            val activeW = (trackW * fraction).coerceAtLeast(0f)
            if (activeW > 0f) {
                drawRoundRect(
                    color = trackActive,
                    topLeft = Offset(pad, cy - trackH / 2f),
                    size = Size(activeW, trackH),
                    cornerRadius = corner,
                )
            }
            val cx = pad + activeW
            rack?.thumb?.let {
                rackThumb(it, Offset(cx, cy), 21.dp.toPx())
                return@Canvas
            }
            val r = thumbRadius.toPx()
            drawCircle(color = thumbRing, radius = r + 3.dp.toPx(), center = Offset(cx, cy))
            drawCircle(color = thumbFill, radius = r, center = Offset(cx, cy))
        }
    }
}

/**
 * Custom pill segmented picker replacing Material3 `SingleChoiceSegmentedButtonRow`.
 */
@Composable
fun AlpacaSegmentedControl(
    options: List<Pair<String, Float>>,
    selectedValue: Float,
    enabled: Boolean,
    tagPrefix: String,
    onSelect: (Float) -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(AlpacaTokens.Radius.row)
    Row(
        modifier =
            modifier
                .fillMaxWidth()
                .clip(shape)
                .background(palette.control)
                .border(1.dp, palette.edge.copy(alpha = 0.7f), shape)
                .padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        options.forEach { (label, choiceValue) ->
            val selected = selectedValue == choiceValue
            val bg by animateColorAsState(
                targetValue =
                    when {
                        selected && enabled -> palette.accent
                        selected -> palette.controlLit
                        else -> Color.Transparent
                    },
                animationSpec = AlpacaTokens.Motion.chipSpring(),
                label = "segBg",
            )
            val fg =
                when {
                    !enabled -> palette.dim.copy(alpha = 0.5f)
                    selected -> palette.onAccent
                    else -> palette.text
                }
            Box(
                modifier =
                    Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(8.dp))
                        .background(bg)
                        .selectable(
                            selected = selected,
                            enabled = enabled,
                            role = Role.RadioButton,
                            onClick = { onSelect(choiceValue) },
                        ).testTag("$tagPrefix.${label.lowercase()}")
                        .padding(vertical = 8.dp, horizontal = 6.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = label,
                    color = fg,
                    fontSize = AlpacaTokens.Type.chip,
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * Custom dark/light floating snackbar host matching [AlpacaTokens] instead of stock white Material3
 * snackbars.
 */
@Composable
fun AlpacaSnackbarHost(
    hostState: SnackbarHostState,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(AlpacaTokens.Radius.card)
    SnackbarHost(hostState = hostState, modifier = modifier) { data ->
        Row(
            modifier =
                Modifier
                    .padding(horizontal = 16.dp, vertical = 12.dp)
                    .fillMaxWidth()
                    .shadow(elevation = 8.dp, shape = shape)
                    .clip(shape)
                    .background(palette.card)
                    .border(1.dp, palette.edge, shape)
                    .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = data.visuals.message,
                color = palette.text,
                fontSize = AlpacaTokens.Type.rowSubtitle,
                lineHeight = 19.sp,
                modifier = Modifier.weight(1f),
            )
            data.visuals.actionLabel?.let { label ->
                Spacer(Modifier.width(12.dp))
                Text(
                    text = label,
                    color = palette.accent,
                    fontSize = AlpacaTokens.Type.chip,
                    fontWeight = FontWeight.SemiBold,
                    modifier =
                        Modifier
                            .clip(RoundedCornerShape(AlpacaTokens.Radius.pill))
                            .clickable { data.performAction() }
                            .padding(horizontal = 8.dp, vertical = 4.dp),
                )
            }
        }
    }
}

/** Custom tactile primary pill button with 120 Hz spring press feedback. */
@Composable
fun AlpacaPrimaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    contentPadding: PaddingValues = PaddingValues(horizontal = 20.dp, vertical = 10.dp),
) {
    val palette = LocalAlpacaPalette.current
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 0.96f else 1f,
        animationSpec = AlpacaTokens.Motion.chipSpring(),
        label = "btnScale",
    )
    Box(
        modifier =
            modifier
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }.clip(RoundedCornerShape(AlpacaTokens.Radius.pill))
                .background(if (enabled) palette.accent else palette.accent.copy(alpha = 0.45f))
                .clickable(
                    interactionSource = interaction,
                    indication = null,
                    enabled = enabled,
                    onClick = onClick,
                ).padding(contentPadding),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            color = palette.onAccent,
            fontSize = AlpacaTokens.Type.chip,
            fontWeight = FontWeight.SemiBold,
        )
    }
}

/** Custom tactile secondary pill button with hairline border and 120 Hz spring press feedback. */
@Composable
fun AlpacaSecondaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    contentPadding: PaddingValues = PaddingValues(horizontal = 18.dp, vertical = 10.dp),
) {
    val palette = LocalAlpacaPalette.current
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 0.96f else 1f,
        animationSpec = AlpacaTokens.Motion.chipSpring(),
        label = "btnScale",
    )
    val shape = RoundedCornerShape(AlpacaTokens.Radius.pill)
    Box(
        modifier =
            modifier
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }.clip(shape)
                .background(palette.control)
                .border(1.dp, palette.edge, shape)
                .clickable(
                    interactionSource = interaction,
                    indication = null,
                    enabled = enabled,
                    onClick = onClick,
                ).padding(contentPadding),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            color = if (enabled) palette.text else palette.dim,
            fontSize = AlpacaTokens.Type.chip,
            fontWeight = FontWeight.Medium,
        )
    }
}

/**
 * Custom-rendered rounded pill filter chip using [AlpacaTokens] with 120 Hz spring press feedback.
 * Uses `selectable` semantics so accessibility and UI tests report selection state accurately.
 */
@Composable
fun AlpacaChip(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    leading: (@Composable () -> Unit)? = null,
) {
    val palette = LocalAlpacaPalette.current
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 0.96f else 1f,
        animationSpec = AlpacaTokens.Motion.chipSpring(),
        label = "chipScale",
    )
    val bg by animateColorAsState(
        targetValue =
            when {
                selected -> palette.accent
                else -> palette.control
            },
        animationSpec = AlpacaTokens.Motion.chipSpring(),
        label = "chipBg",
    )
    val border by animateColorAsState(
        targetValue = if (selected) palette.accent else palette.edge,
        animationSpec = AlpacaTokens.Motion.chipSpring(),
        label = "chipBorder",
    )
    val textColor =
        when {
            !enabled -> palette.dim.copy(alpha = 0.5f)
            selected -> palette.onAccent
            else -> palette.text
        }
    val shape = RoundedCornerShape(AlpacaTokens.Radius.pill)
    Row(
        modifier =
            modifier
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }.defaultMinSize(minWidth = 44.dp, minHeight = 34.dp)
                .clip(shape)
                .background(if (enabled) bg else palette.control.copy(alpha = 0.5f))
                .border(1.dp, if (enabled) border else palette.edge.copy(alpha = 0.5f), shape)
                .selectable(
                    selected = selected,
                    enabled = enabled,
                    interactionSource = interaction,
                    indication = null,
                    role = Role.Checkbox,
                    onClick = onClick,
                ).padding(horizontal = 13.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
    ) {
        if (leading != null) {
            leading()
        }
        Text(
            text = label,
            color = textColor,
            fontSize = AlpacaTokens.Type.chip,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
