// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.lazy.LazyListItemInfo
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass.Initial
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import nl.mattix.alpaca.core.model.Track
import kotlin.math.abs
import kotlin.math.sign

internal val QUEUE_GRIP_WIDTH = 48.dp

/** Preview one move in list coordinates. No queue edits while the finger is down. */
internal class QueueDrag(
    private val list: LazyListState,
    item: LazyListItemInfo,
    private val downY: Float,
) {
    val from = item.index
    private val start = item.offset
    private val height = item.size
    private var finger = downY
    private var speed = 0f
    var edge by mutableIntStateOf(0)
        private set
    var top by mutableFloatStateOf(start.toFloat())
        private set
    var to by mutableIntStateOf(from)
        private set

    fun move(y: Float) {
        finger = y
        val layout = list.layoutInfo
        val rows = layout.visibleItemsInfo
        val last = rows.lastOrNull() ?: return
        val bottom = minOf(layout.viewportEndOffset, last.offset + last.size)
        top = (start + y - downY).coerceIn(0f, (bottom - height).coerceAtLeast(0).toFloat())
        val center = top + height / 2f
        to = rows.firstOrNull { center < it.offset + it.size }?.index ?: last.index
        val band = minOf(height * 0.35f, layout.viewportEndOffset / 8f).coerceAtLeast(1f)
        val inside = y.coerceIn(band, maxOf(band, layout.viewportEndOffset - band))
        speed = ((y - inside) / band).coerceIn(-1f, 1f) * height * 8f
        edge = speed.sign.toInt()
    }

    /** The other rows make a gap exactly as tall as the lifted row. */
    fun shift(index: Int): Float =
        when {
            index > from && index <= to -> -height.toFloat()
            index < from && index >= to -> height.toFloat()
            else -> 0f
        }

    /** Scroll up to eight rows per second at the edges, independently of display refresh rate. */
    suspend fun followEdge() {
        var last = withFrameNanos { it }
        while (edge != 0) {
            val now = withFrameNanos { it }
            val seconds = ((now - last) / 1_000_000_000f).coerceAtMost(0.05f)
            if (list.scrollBy(speed * seconds) == 0f) break
            move(finger)
            last = now
        }
    }
}

/**
 * Own only the grip column. Track the gesture on the list so scrolling the original row out
 * of composition cannot cancel the drag. The rest of the row keeps normal scrolling and taps.
 */
internal fun Modifier.queueHandles(
    list: LazyListState,
    tracks: List<Track>,
    direction: LayoutDirection,
    preview: (QueueDrag?) -> Unit,
    commit: (Int, Int) -> Unit,
): Modifier =
    pointerInput(list, tracks, direction) {
        val width = QUEUE_GRIP_WIDTH.toPx()
        awaitEachGesture {
            val down = awaitFirstDown(pass = Initial)
            val x = if (direction == LayoutDirection.Ltr) down.position.x else size.width - down.position.x
            if (x > width) return@awaitEachGesture
            val y = down.position.y
            val item =
                list.layoutInfo.visibleItemsInfo.firstOrNull { y >= it.offset && y < it.offset + it.size }
                    ?: return@awaitEachGesture
            if (item.index !in tracks.indices) return@awaitEachGesture
            down.consume()
            val drag = QueueDrag(list, item, y)
            var moving = false
            try {
                while (true) {
                    val change = awaitPointerEvent(Initial).changes.singleOrNull() ?: break
                    if (change.id != down.id || change.isConsumed) break
                    change.consume()
                    if (!moving && abs(change.position.y - y) > viewConfiguration.touchSlop) {
                        moving = true
                        preview(drag)
                    }
                    if (moving) drag.move(change.position.y)
                    if (!change.pressed) {
                        if (moving && drag.from != drag.to) commit(drag.from, drag.to)
                        break
                    }
                }
            } finally {
                preview(null)
            }
        }
    }
