// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.menu

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.model.TrackInfo
import nl.mattix.alpaca.mobile.AlpacaMobileTheme
import nl.mattix.alpaca.mobile.AlpacaTrackInfoBody

/**
 * Winamp's Alt+3, delegating to shared [AlpacaTrackInfoBody] in `mobile/shared-ui`.
 */
@Composable
fun TrackInfoDialog(
    info: TrackInfo,
    onDismiss: () -> Unit,
) {
    AmpDialog(onDismiss) { TrackInfoBody(info, onDismiss) }
}

/** The dialog's contents, separate so a test can drive them. */
@Composable
fun TrackInfoBody(
    info: TrackInfo,
    onDismiss: () -> Unit,
) {
    AlpacaMobileTheme(darkTheme = isSystemInDarkTheme()) {
        AlpacaTrackInfoBody(
            heading = info.heading,
            lines = info.lines.map { it.label to it.value },
            closeLabel = stringResource(R.string.menu_close),
            onDismiss = onDismiss,
        )
    }
}
