// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.prefs

import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.model.EffectSpec
import nl.mattix.alpaca.core.model.ParamSpec
import nl.mattix.alpaca.core.model.RackSlot
import nl.mattix.alpaca.core.model.UiNode
import nl.mattix.alpaca.mobile.AlpacaEffectControls
import nl.mattix.alpaca.mobile.RackChoiceVm
import nl.mattix.alpaca.mobile.RackEffectVm
import nl.mattix.alpaca.mobile.RackParamVm
import nl.mattix.alpaca.mobile.RackPresetValueVm
import nl.mattix.alpaca.mobile.RackPresetVm
import nl.mattix.alpaca.mobile.RackUiNodeVm
import nl.mattix.alpaca.state.DspOps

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

/** Converts an Android [EffectSpec] + live [RackSlot] state to the shared mobile [RackEffectVm]. */
internal fun EffectSpec.toRackEffectVm(slot: RackSlot): RackEffectVm {
    val indexById = params.withIndex().associate { (i, p) -> p.id to i }
    val paramVms =
        params.mapIndexed { index, param ->
            val current = slot.params[param.id, param.default]
            val kind =
                when {
                    param.isChoice -> "choice"
                    param.toggle -> "toggle"
                    else -> "number"
                }
            RackParamVm(
                index = index,
                id = param.id,
                name = param.name,
                kind = kind,
                min = param.min,
                max = param.max,
                default = param.default,
                value = current,
                readout = display(param, current),
                unit = param.unit,
                taper = if (param.taper == ParamSpec.Taper.LOG) "log" else "linear",
                help = param.help,
                choices =
                    param.choices
                        .orEmpty()
                        .entries
                        .map { (label, choiceValue) -> RackChoiceVm(label = label, value = choiceValue) },
                snap = param.snap,
            )
        }
    val presetVms =
        presets.mapIndexed { index, preset ->
            RackPresetVm(
                index = index,
                name = preset.name,
                values =
                    preset.values.entries.mapNotNull { (paramId, target) ->
                        val paramIndex = indexById[paramId] ?: return@mapNotNull null
                        RackPresetValueVm(paramIndex = paramIndex, value = target)
                    },
            )
        }
    return RackEffectVm(
        index = 0,
        id = id,
        name = name,
        about = description,
        on = slot.enabled,
        params = paramVms,
        presets = presetVms,
        ui = ui.map(UiNode::toRackUiNodeVm),
    )
}

private fun UiNode.toRackUiNodeVm(): RackUiNodeVm =
    when (this) {
        is UiNode.Label -> {
            RackUiNodeVm(type = "label", text = text)
        }

        is UiNode.Control -> {
            RackUiNodeVm(
                type = if (kind == UiNode.Kind.FADER) "fader" else "control",
                param = param,
                label = label,
                help = help,
            )
        }

        is UiNode.Row -> {
            RackUiNodeVm(
                type = "row",
                items = items.map(UiNode::toRackUiNodeVm),
                help = help,
            )
        }

        is UiNode.Group -> {
            RackUiNodeVm(
                type = "group",
                name = name,
                items = items.map(UiNode::toRackUiNodeVm),
                enabledBy = enabledBy,
                help = help,
                collapsed = collapsed,
            )
        }
    }
