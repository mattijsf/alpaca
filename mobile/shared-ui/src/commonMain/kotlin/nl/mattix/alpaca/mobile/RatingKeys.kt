// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp

/** Draw the outline at the display's actual density. */
@Composable
internal fun RatingKeys(rating: Int, onRate: ((Int) -> Unit)?, modifier: Modifier) {
    val p = LocalAlpacaPalette.current
    val current = ((rating + 10) / 20).coerceIn(0, 5)
    val star = remember {
        Path().apply {
            moveTo(12f, 2f)
            lineTo(15.1f, 8.6f)
            lineTo(22f, 9.5f)
            lineTo(17f, 14.6f)
            lineTo(18.3f, 22f)
            lineTo(12f, 18.4f)
            lineTo(5.7f, 22f)
            lineTo(7f, 14.6f)
            lineTo(2f, 9.5f)
            lineTo(9f, 8.6f)
            close()
        }
    }
    Row(modifier.height(44.dp)) {
        for (index in 1..5) {
            val fill by animateFloatAsState(if (index <= current) 1f else 0f, tween(125))
            val clear = index == current
            Box(
                Modifier.weight(1f).height(44.dp).clip(CircleShape)
                    .semantics {
                        contentDescription = if (clear && onRate != null) "Clear rating" else "Rate $index of 5"
                        stateDescription = if (current == 0) "Unrated" else "$current of 5"
                    }
                    .testTag("info.star.$index")
                    .then(if (onRate == null) Modifier else Modifier.clickable(role = Role.Button) {
                        onRate(if (clear) 0 else index * 20)
                    }),
                contentAlignment = Alignment.Center,
            ) {
                Canvas(Modifier.size(29.dp)) {
                    scale(size.minDimension / 24f, pivot = Offset.Zero) {
                        drawPath(star, p.accent, alpha = fill)
                        drawPath(star, if (index <= current) p.accent else p.dim, style = Stroke(1.65f, join = StrokeJoin.Round))
                    }
                }
            }
        }
    }
}
