// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import kotlin.math.roundToInt

/** Prepared paint resources for an embedded rack. Null outside the skin. */
class RackSkin(
    val palette: AlpacaPalette,
    val face: ImageBitmap?,
    val power: ImageBitmap?,
    val bypass: ImageBitmap?,
    val thumb: ImageBitmap?,
    val cap: ImageBitmap?,
    val channel: ImageBitmap?,
    val mono: Boolean,
    val rowHeight: Int,
)

val LocalRackSkin = staticCompositionLocalOf<RackSkin?> { null }

internal fun DrawScope.rackThumb(
    image: ImageBitmap,
    center: Offset,
    width: Float,
) {
    val height = width * image.height / image.width
    drawImage(
        image,
        dstOffset = IntOffset((center.x - width / 2).roundToInt(), (center.y - height / 2).roundToInt()),
        dstSize = IntSize(width.roundToInt(), height.roundToInt().coerceAtLeast(1)),
    )
}
