// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.prefs

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material3.Icon
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.model.Transport
import nl.mattix.alpaca.core.playback.PeakReading
import nl.mattix.alpaca.mobile.AlpacaEffectControls
import nl.mattix.alpaca.mobile.AlpacaSnackbarHost
import nl.mattix.alpaca.mobile.LocalRackSkin
import nl.mattix.alpaca.mobile.RackCommand
import nl.mattix.alpaca.mobile.RackEffectVm
import nl.mattix.alpaca.mobile.RackPort
import nl.mattix.alpaca.state.AndroidRackPort
import nl.mattix.alpaca.state.WinampViewModel
import kotlin.math.roundToInt

/** The host supplies its existing save/restore menu and limiter readout. */
@Composable
internal fun InlineRack(
    vm: WinampViewModel,
    modifier: Modifier = Modifier,
) {
    val dsp = vm.dspOps
    val port = remember(dsp) { AndroidRackPort(dsp) }
    val snackbars = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val skin = checkNotNull(LocalRackSkin.current)
    Box(modifier.background(skin.palette.window)) {
        if (dsp.available) {
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(4.dp)) {
                RackModules(port) { effect, first, last ->
                    val spec = dsp.specFor(effect.id)
                    val slot = dsp.rack[effect.id]
                    if (spec != null && slot != null) CardMenu(spec, slot, dsp, first, last, snackbars, scope)
                }
                LimiterCard(
                    on = port.limiterOn,
                    onChange = { port.dispatch(RackCommand.Limiter(it)) },
                    peaks = { vm.audioTap?.peaks ?: PeakReading.NONE },
                    monitor = vm.state.transport == Transport.Playing,
                )
            }
        } else {
            Text(stringResource(R.string.prefs_effects_unavailable), Modifier.padding(12.dp))
        }
        AlpacaSnackbarHost(snackbars, Modifier.align(Alignment.BottomCenter))
    }
}

@Composable
internal fun RackModules(
    port: RackPort,
    menu: @Composable (RackEffectVm, Boolean, Boolean) -> Unit,
) {
    val opened = remember(port) { mutableStateMapOf<String, Boolean>() }
    val drag = remember(port) { RackDrag() }
    val effects = port.rackEffects()
    val first = effects.indexOfFirst { !it.pinned }
    effects.forEachIndexed { index, effect ->
        key(effect.id) {
            val carried = drag.carried == effect.id
            Column(
                Modifier
                    .onSizeChanged { drag.measured(effect.id, it.height) }
                    .zIndex(if (carried) 1f else 0f)
                    .graphicsLayer { translationY = if (carried) drag.offset else 0f },
            ) {
                val expanded = opened[effect.id] == true
                ModuleFace(
                    effect,
                    expanded,
                    number = index - first + 1,
                    onExpand = { opened[effect.id] = !expanded },
                    onPower = {
                        if (port.dispatch(RackCommand.Enable(effect.id, it)) && it) opened[effect.id] = true
                    },
                ) {
                    if (!effect.pinned) MoveGrip(effect, port, drag)
                    menu(effect, index <= first, effect.pinned || index == effects.lastIndex)
                }
                AnimatedVisibility(expanded) {
                    AlpacaEffectControls(
                        effect = effect,
                        onParamChange = { i, value ->
                            port.dispatch(RackCommand.Set(effect.id, effect.params[i].id, value))
                        },
                        onApplyPreset = { i -> port.dispatch(RackCommand.Preset(effect.id, effect.presets[i].name)) },
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun MoveGrip(
    effect: RackEffectVm,
    port: RackPort,
    drag: RackDrag,
) {
    Icon(
        Icons.Filled.DragHandle,
        contentDescription = stringResource(R.string.prefs_rack_drag_to_move, effect.name),
        tint = checkNotNull(LocalRackSkin.current).palette.dim,
        modifier =
            Modifier
                .size(40.dp)
                .pointerInput(effect.id) {
                    detectDragGesturesAfterLongPress(
                        onDragStart = { drag.start(effect.id) },
                        onDragEnd = drag::stop,
                        onDragCancel = drag::stop,
                        onDrag = { change, amount ->
                            change.consume()
                            val order = port.rackEffects().map { it.id }
                            drag.drag(amount.y, order)?.let { port.dispatch(RackCommand.Move(effect.id, order[it])) }
                        },
                    )
                }.padding(9.dp),
    )
}

@Composable
private fun ModuleFace(
    effect: RackEffectVm,
    expanded: Boolean,
    number: Int,
    onExpand: () -> Unit,
    onPower: (Boolean) -> Unit,
    accessories: @Composable () -> Unit,
) {
    val skin = checkNotNull(LocalRackSkin.current)
    val colors = skin.palette
    val height = skin.rowHeight.dp
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier =
            Modifier
                .fillMaxWidth()
                .height(height)
                .background(if (expanded) colors.control else colors.card)
                .drawBehind {
                    skin.face?.let { drawImage(it, dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt())) }
                },
    ) {
        RackPower(effect.name, effect.on, onPower, Modifier.testTag("dsp.${effect.id}.on"))
        Text(
            text = if (effect.pinned) "IN" else number.toString().padStart(2, '0'),
            fontFamily = FontFamily.Monospace,
            fontSize = 11.sp,
            color = if (effect.on) colors.accent else colors.dim,
            modifier = Modifier.width(26.dp),
        )
        Text(
            text = effect.name,
            fontFamily = if (skin.mono) FontFamily.Monospace else FontFamily.SansSerif,
            fontSize = 14.sp,
            fontWeight = FontWeight.SemiBold,
            color = if (expanded) colors.accent else colors.text,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier =
                Modifier
                    .weight(1f)
                    .clickable(onClick = onExpand)
                    .testTag("dsp.${effect.id}.expand")
                    .padding(vertical = 10.dp),
        )
        accessories()
    }
}

@Composable
internal fun RackPower(
    label: String,
    on: Boolean,
    change: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    val skin = checkNotNull(LocalRackSkin.current)
    val image = if (on) skin.power else skin.bypass
    Box(
        modifier = modifier.size(42.dp).toggleable(value = on, role = Role.Switch, onValueChange = change),
        contentAlignment = Alignment.Center,
    ) {
        if (image != null) {
            Image(image, label, Modifier.size(28.dp))
        } else {
            Text("⏻", fontSize = 20.sp, color = if (on) skin.palette.accent else skin.palette.dim)
        }
    }
}
