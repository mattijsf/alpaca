// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import androidx.compose.foundation.lazy.LazyListState
import kotlin.math.abs

/** Never compose the intervening tracks on a long jump. Keep the one-row lead when it fits. */
internal suspend fun LazyListState.showCurrent(current: Int) {
    val visible = layoutInfo.visibleItemsInfo.size
    val target = (current - if (visible > 1) 1 else 0).coerceAtLeast(0)
    if (abs(firstVisibleItemIndex - target) < visible) {
        animateScrollToItem(target)
    } else {
        scrollToItem(target)
    }
}

/** A list keeps its place across tab switches, scoped to the worn skin. */
internal class QueuePosition {
    private var saved: LazyListState? = null

    fun at(current: Int): LazyListState = saved ?: LazyListState((current - 1).coerceAtLeast(0)).also { saved = it }
}
