// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.prefs

import nl.mattix.alpaca.core.model.ParamSpec
import nl.mattix.alpaca.mobile.AlpacaHelpPopupPosition
import java.util.Locale
import kotlin.math.roundToInt

/**
 * The value at or above which a toggle reads as on; a smoothed toggle passes through the values in
 * between.
 */
internal const val HALF = 0.5f

/** Shared help popup position provider from `mobile/shared-ui`, exposed for unit tests. */
internal val AboveAnchor = AlpacaHelpPopupPosition

/**
 * What a control reads as. A control with a 0..1 range and no unit, or the percent unit, reads as a
 * percentage, which is what Winamp showed. One that declares a range past 1, another unit or a
 * display scale reads in its own units, with the unit's symbol spelled as it is written
 * (docs/dsp-plugin-spec.md section 2).
 */
internal fun display(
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
