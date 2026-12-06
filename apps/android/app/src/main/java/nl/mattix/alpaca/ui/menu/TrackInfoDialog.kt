// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.menu

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.model.TrackInfo
import nl.mattix.alpaca.mobile.AlpacaDialogCard
import nl.mattix.alpaca.mobile.AlpacaMobileTheme
import nl.mattix.alpaca.mobile.AlpacaSecondaryButton
import nl.mattix.alpaca.mobile.AlpacaTokens
import nl.mattix.alpaca.mobile.LocalAlpacaPalette

/**
 * Winamp's Alt+3, rendered with shared `AlpacaTokens` dialog components (`mobile/shared-ui`).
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
        val palette = LocalAlpacaPalette.current
        AlpacaDialogCard(
            title = info.heading,
            modifier = Modifier.testTag("info.heading"),
            actions = {
                AlpacaSecondaryButton(
                    text = stringResource(R.string.menu_close),
                    onClick = onDismiss,
                )
            },
        ) {
            LazyColumn(
                Modifier.heightIn(max = LIST_MAX),
                verticalArrangement = Arrangement.spacedBy(ROW_GAP),
            ) {
                items(info.lines) { line ->
                    Row(Modifier.fillMaxWidth().testTag("info.${line.label}")) {
                        Text(
                            text = line.label,
                            color = palette.dim,
                            fontSize = AlpacaTokens.Type.rowSubtitle,
                            lineHeight = 18.sp,
                            modifier = Modifier.widthIn(min = LABEL_W, max = LABEL_W),
                        )
                        Text(
                            text = line.value,
                            color = palette.text,
                            fontSize = AlpacaTokens.Type.rowSubtitle,
                            lineHeight = 18.sp,
                            textAlign = TextAlign.Start,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
            }
        }
    }
}

private val ROW_GAP = 8.dp
private val LABEL_W = 104.dp
private val LIST_MAX = 420.dp
