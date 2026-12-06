// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.serialization.Serializable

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
    val value: Float,
    val readout: String,
    val choices: List<RackChoiceVm> = emptyList(),
)

/** One Lua DSP effect exposed by `core/mobile` (`alpaca-dsp`). */
@Serializable
data class RackEffectVm(
    val index: Int,
    val id: String,
    val name: String,
    val about: String,
    val on: Boolean,
    val params: List<RackParamVm> = emptyList(),
)

/** One built-in 10-band Winamp EQ preset from `alpaca-player`. */
@Serializable
data class EqPresetVm(
    val index: Int,
    val name: String,
)

/** Platform-neutral bridge to the shared Rust DSP Effects Rack and EQ Presets. */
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

    fun resetEffect(effectIndex: Int)

    fun eqPresets(): List<EqPresetVm>

    fun applyEqPreset(index: Int?)
}

/**
 * Shared 120 Hz Effects Rack & EQ Presets screen in `commonMain`, backed by Rust `alpaca-dsp`
 * and `alpaca-player` (all 11 Lua effects + 18 EQ presets). Runs identically on iOS and Android.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AlpacaRackScreen(
    rackBridge: DspRackBridge,
    bottomPadding: Dp,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    var effects by remember(rackBridge) { mutableStateOf(rackBridge.rackEffects()) }
    val presets = remember(rackBridge) { rackBridge.eqPresets() }
    var activePreset by remember { mutableStateOf<Int?>(null) }

    fun refresh() {
        effects = rackBridge.rackEffects()
    }

    Column(
        modifier =
            modifier
                .fillMaxSize()
                .background(palette.window)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 10.dp)
                .padding(bottom = bottomPadding + 28.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (presets.isNotEmpty()) {
            AlpacaPrefsSection("10-Band EQ Presets")
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.fillMaxWidth(),
            ) {
                AlpacaChip(
                    label = "Flat",
                    selected = activePreset == null,
                    onClick = {
                        activePreset = null
                        rackBridge.applyEqPreset(null)
                    },
                )
                presets.forEach { preset ->
                    AlpacaChip(
                        label = preset.name,
                        selected = activePreset == preset.index,
                        onClick = {
                            activePreset = preset.index
                            rackBridge.applyEqPreset(preset.index)
                        },
                    )
                }
            }
        }

        AlpacaPrefsSection("Effects Rack")
        effects.forEach { effect ->
            AlpacaCard(highlighted = effect.on) {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                            Text(
                                text = effect.name,
                                color = palette.text,
                                fontSize = AlpacaTokens.Type.rowTitle,
                                fontWeight = FontWeight.SemiBold,
                            )
                            if (effect.about.isNotEmpty()) {
                                Text(
                                    text = effect.about,
                                    color = palette.dim,
                                    fontSize = AlpacaTokens.Type.caption,
                                )
                            }
                        }
                        AlpacaSwitch(
                            checked = effect.on,
                            onCheckedChange = { on ->
                                rackBridge.setEffectOn(effect.index, on)
                                refresh()
                            },
                        )
                    }

                    if (effect.on && effect.params.isNotEmpty()) {
                        Spacer(Modifier.height(2.dp))
                        effect.params.forEach { param ->
                            when (param.kind) {
                                "toggle" -> {
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.SpaceBetween,
                                    ) {
                                        Text(
                                            text = param.name,
                                            color = palette.text,
                                            fontSize = AlpacaTokens.Type.rowSubtitle,
                                        )
                                        AlpacaSwitch(
                                            checked = param.value >= 0.5f,
                                            onCheckedChange = { on ->
                                                rackBridge.setEffectParam(effect.index, param.index, if (on) 1f else 0f)
                                                refresh()
                                            },
                                        )
                                    }
                                }

                                "choice" -> {
                                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                        Text(
                                            text = param.name,
                                            color = palette.dim,
                                            fontSize = AlpacaTokens.Type.caption,
                                        )
                                        FlowRow(
                                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                                            verticalArrangement = Arrangement.spacedBy(6.dp),
                                        ) {
                                            param.choices.forEach { choice ->
                                                AlpacaChip(
                                                    label = choice.label,
                                                    selected = kotlin.math.abs(param.value - choice.value) < 0.01f,
                                                    onClick = {
                                                        rackBridge.setEffectParam(effect.index, param.index, choice.value)
                                                        refresh()
                                                    },
                                                )
                                            }
                                        }
                                    }
                                }

                                else -> {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Row(
                                            modifier = Modifier.fillMaxWidth(),
                                            horizontalArrangement = Arrangement.SpaceBetween,
                                        ) {
                                            Text(
                                                text = param.name,
                                                color = palette.text,
                                                fontSize = AlpacaTokens.Type.rowSubtitle,
                                            )
                                            Text(
                                                text = param.readout,
                                                color = palette.accent,
                                                fontSize = AlpacaTokens.Type.caption,
                                                fontWeight = FontWeight.Medium,
                                            )
                                        }
                                        val span = (param.max - param.min).coerceAtLeast(0.0001f)
                                        val norm = ((param.value - param.min) / span).coerceIn(0f, 1f)
                                        AlpacaSlider(
                                            value = norm,
                                            onValueChange = { fraction ->
                                                val next = param.min + fraction * span
                                                rackBridge.setEffectParam(effect.index, param.index, next)
                                                refresh()
                                            },
                                        )
                                    }
                                }
                            }
                        }

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.End,
                        ) {
                            AlpacaSecondaryButton(
                                text = "Reset",
                                onClick = {
                                    rackBridge.resetEffect(effect.index)
                                    refresh()
                                },
                            )
                        }
                    }
                }
            }
        }
    }
}
