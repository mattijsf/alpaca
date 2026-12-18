// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.prefs

import nl.mattix.alpaca.core.model.ParamSpec
import nl.mattix.alpaca.mobile.AlpacaHelpPopupPosition
import nl.mattix.alpaca.state.rackReadout

/**
 * The value at or above which a toggle reads as on; a smoothed toggle passes through the values in
 * between.
 */
internal const val HALF = 0.5f

/** Shared help popup position provider from `mobile/shared-ui`, exposed for unit tests. */
internal val AboveAnchor = AlpacaHelpPopupPosition

internal fun display(
    param: ParamSpec,
    value: Float,
): String = rackReadout(param, value)
