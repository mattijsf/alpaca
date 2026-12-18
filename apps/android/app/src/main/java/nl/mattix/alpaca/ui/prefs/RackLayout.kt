// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.prefs

import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.model.EffectSpec
import nl.mattix.alpaca.core.model.RackSlot
import nl.mattix.alpaca.mobile.AlpacaEffectControls
import nl.mattix.alpaca.mobile.RackEffectVm
import nl.mattix.alpaca.state.DspOps
import nl.mattix.alpaca.state.rackModel

/**
 * An effect's controls on Android: a thin adapter mapping Android's [EffectSpec] and [RackSlot]
 * into the shared cross-platform [AlpacaEffectControls] renderer in `mobile/shared-ui`.
 */
@Composable
internal fun Layout(
    spec: EffectSpec,
    slot: RackSlot,
    dsp: DspOps,
) {
    val context = LocalContext.current
    val vm = spec.toRackEffectVm(slot)
    AlpacaEffectControls(
        effect = vm,
        onParamChange = { paramIndex, value ->
            spec.params.getOrNull(paramIndex)?.let { param ->
                dsp.setValue(spec.id, param.id, value)
            }
        },
        onApplyPreset = { presetIndex ->
            spec.presets.getOrNull(presetIndex)?.let { preset ->
                dsp.apply(spec.id, preset.values)
            }
        },
        helpContentDescription = { name ->
            context.getString(R.string.prefs_rack_about_control, name)
        },
    )
}

internal fun EffectSpec.toRackEffectVm(slot: RackSlot): RackEffectVm = rackModel(slot)
