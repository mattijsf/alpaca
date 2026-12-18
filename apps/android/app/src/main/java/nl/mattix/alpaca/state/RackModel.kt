// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.model.EffectSpec
import nl.mattix.alpaca.core.model.ParamSpec
import nl.mattix.alpaca.core.model.RackSlot
import nl.mattix.alpaca.core.model.UiNode
import nl.mattix.alpaca.mobile.RackChoiceVm
import nl.mattix.alpaca.mobile.RackEffectVm
import nl.mattix.alpaca.mobile.RackParamVm
import nl.mattix.alpaca.mobile.RackPresetValueVm
import nl.mattix.alpaca.mobile.RackPresetVm
import nl.mattix.alpaca.mobile.RackUiNodeVm
import java.util.Locale
import kotlin.math.roundToInt

/** Converts an Android [EffectSpec] + live [RackSlot] state to the shared mobile [RackEffectVm]. */
internal fun EffectSpec.rackModel(slot: RackSlot): RackEffectVm {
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
                readout = rackReadout(param, current),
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

/**
 * What a control reads as. A control with a 0..1 range and no unit, or the percent unit, reads as a
 * percentage, which is what Winamp showed. One that declares a range past 1, another unit or a
 * display scale reads in its own units, with the unit's symbol spelled as it is written
 * (docs/dsp-plugin-spec.md section 2).
 */
internal fun rackReadout(
    param: ParamSpec,
    value: Float,
): String {
    // a control may name its bottom value, such as "off"
    if (param.displayZero.isNotBlank() && value <= param.min) return param.displayZero
    val scaled = value * param.displayScale
    // a declared scale means the plug-in has already said what the number reads as, so it is not
    // also turned into a percentage
    val fraction =
        param.displayScale == 1f && (param.unit == "pc" || (param.unit.isEmpty() && param.max <= 1f))
    if (fraction) return "${(value * PERCENT).roundToInt()}"
    val decimals =
        if (param.displayDecimals >= 0) {
            param.displayDecimals
        } else if ((param.max - param.min) * param.displayScale <= FINE_RANGE) {
            1
        } else {
            0
        }
    val number = String.format(Locale.US, "%.${decimals}f", scaled)
    return if (param.unit.isEmpty()) number else "$number ${unitLabel(param.unit)}"
}

private fun unitLabel(unit: String): String =
    when (unit) {
        "hz" -> "Hz"
        "khz" -> "kHz"
        "ms" -> "ms"
        "s" -> "s"
        "db" -> "dB"
        "pc" -> "%"
        "semitone12TET" -> "st"
        "degree" -> "\u00b0"
        "coef" -> ""
        else -> unit
    }

private const val PERCENT = 100

/**
 * A displayed range at or below this gets one decimal: 4.5 Hz and 4 Hz are audibly different, 1000
 * Hz and 1001 Hz are not.
 */
private const val FINE_RANGE = 50f
