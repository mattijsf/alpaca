// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class QueuePositionTest {
    @get:Rule val compose = createComposeRule()

    @Test
    fun fromTheLastPageOnlyComposeTheDestinationPage() {
        val list = LazyListState(589)
        val rows = mutableSetOf<Int>()
        lateinit var scope: CoroutineScope
        compose.setContent {
            scope = rememberCoroutineScope()
            LazyColumn(Modifier.height(290.dp), state = list) {
                items(590) { index ->
                    SideEffect { rows.add(index) }
                    Box(Modifier.height(58.dp))
                }
            }
        }

        fun jump(index: Int) {
            compose.runOnIdle {
                rows.clear()
                scope.launch { list.showCurrent(index) }
            }
            compose.waitForIdle()
        }

        compose.runOnIdle {
            assertEquals(
                589,
                list.layoutInfo.visibleItemsInfo
                    .last()
                    .index,
            )
        }
        jump(12)
        compose.runOnIdle {
            assertEquals(11, list.firstVisibleItemIndex)
            assertTrue(rows.toString(), rows.size <= 8 && 12 in rows && rows.none { it in 20..580 })
        }
        jump(14)
        compose.runOnIdle { assertEquals(13, list.firstVisibleItemIndex) }
        jump(0)
        compose.runOnIdle { assertEquals(0, list.firstVisibleItemIndex) }
        jump(589)
        compose.runOnIdle {
            assertEquals(
                589,
                list.layoutInfo.visibleItemsInfo
                    .last()
                    .index,
            )
        }
    }
}
