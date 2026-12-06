// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.online

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import nl.mattix.alpaca.R
import nl.mattix.alpaca.mobile.AlpacaChip
import nl.mattix.alpaca.mobile.AlpacaSwitch
import nl.mattix.alpaca.mobile.AlpacaTokens
import nl.mattix.alpaca.mobile.LocalAlpacaPalette
import nl.mattix.alpaca.state.online.OnlineSkins
import nl.mattix.alpaca.state.online.SkinOrder

/** The museum's filter sheet: the order of the list, and whether to show only installed skins. */
@Composable
internal fun SkinFilters(online: OnlineSkins) {
    val palette = LocalAlpacaPalette.current
    Column(
        modifier =
            Modifier
                .fillMaxWidth()
                .shadow(LIFT.dp)
                .background(palette.card)
                // it lies over the list, so opening it does not move what the listener was looking at. The
                // sheet consumes every pointer event on it, so a drag across it does not scroll the grid
                // underneath
                .pointerInput(Unit) {
                    awaitPointerEventScope {
                        while (true) {
                            awaitPointerEvent().changes.forEach { it.consume() }
                        }
                    }
                }.testTag("$TAG.filters")
                .padding(GAP.dp),
        verticalArrangement = Arrangement.spacedBy(TIGHT.dp),
    ) {
        Text(
            stringResource(R.string.museum_order),
            color = palette.dim,
            fontSize = AlpacaTokens.Type.caption,
            fontWeight = FontWeight.SemiBold,
        )
        FlowRow(horizontalArrangement = Arrangement.spacedBy(TIGHT.dp)) {
            Sort(online, SkinOrder.MUSEUM, stringResource(R.string.museum_order_museum))
            Sort(online, SkinOrder.SHUFFLED, stringResource(R.string.museum_order_shuffle))
        }
        HorizontalDivider(Modifier.padding(vertical = TIGHT.dp), color = palette.edge.copy(alpha = 0.6f))
        Toggle(stringResource(R.string.museum_only_skins_you_have), online.onlyInstalled, "$TAG.f.installed") {
            online.installedOnly(it)
        }
    }
}

@Composable
private fun Sort(
    online: OnlineSkins,
    order: SkinOrder,
    label: String,
) {
    AlpacaChip(
        label = label,
        selected = online.order == order,
        enabled = online.canSort(order),
        onClick = { online.sortBy(order) },
        modifier = Modifier.testTag("$TAG.sort.${order.name.lowercase()}"),
    )
}

@Composable
private fun Toggle(
    label: String,
    on: Boolean,
    tag: String,
    enabled: Boolean = true,
    onChange: (Boolean) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    Row(
        Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            label,
            fontSize = AlpacaTokens.Type.rowTitle,
            color = if (enabled) palette.text else palette.dim,
        )
        AlpacaSwitch(checked = on, enabled = enabled, onCheckedChange = onChange, modifier = Modifier.testTag(tag))
    }
}

private const val TIGHT = 8

/** How far the sheet floats above the list it covers. */
private const val LIFT = 6
