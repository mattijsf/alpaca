// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.compose.ui.unit.dp
import nl.mattix.alpaca.mobile.AlpacaTokens
import nl.mattix.alpaca.mobile.CoverCache
import nl.mattix.alpaca.mobile.CoverLoader
import nl.mattix.alpaca.wal.FakeWalSurface
import nl.mattix.alpaca.wal.WalLayer
import nl.mattix.alpaca.wal.partsFor
import nl.mattix.alpaca.wal.stackOf
import nl.mattix.walkit.Rect
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = BIG_WINDOW)
class QueueDragTest {
    @get:Rule val compose = createComposeRule()

    private val vm by lazy { testViewModel() }
    private val position = QueuePosition()
    private val covers = CoverCache(CoverLoader { _, _ -> null })
    private val actions = PlaylistMenuActions()

    private fun show() {
        compose.setContent {
            InlineQueue(vm, actions, covers, position, Modifier.height(400.dp))
        }
        compose.waitForIdle()
    }

    private fun ids() = vm.state.playlist.map { it.id }

    private fun row(index: Int) = compose.onNodeWithTag("skin.queue.$index")

    @Test
    fun queueGripOwnsTheGestureInsideTheSkin() {
        val surface = FakeWalSurface()
        surface.layoutFor = { fit ->
            stackOf(450, 799, 2f)(fit).copy(
                portrait = true,
                queueRect = Rect(0, 60, 450, 620),
                listPalette = AlpacaTokens.Light,
            )
        }
        val parts = partsFor(surface, vm.state)
        compose.mainClock.autoAdvance = false
        compose.setContent {
            WalLayer(parts, vm.state, SCALE, Modifier.fillMaxSize(), browser = { bounds, queue ->
                if (queue) InlineQueue(vm, actions, covers, position, bounds)
            }) {}
        }
        compose.mainClock.advanceTimeBy(500)
        val expected = ids().toMutableList().apply { add(3, removeAt(1)) }
        row(1).performTouchInput {
            down(Offset(24f, height * 0.7f))
            moveBy(Offset(0f, height * 2f))
            up()
        }
        compose.mainClock.advanceTimeBy(100)
        assertEquals(expected, ids())
        assertTrue(surface.pointerCalls.isEmpty())
    }

    @Test
    fun anImmediateDragMovesOnlyOnRelease() {
        show()
        val before = ids()
        row(1).performTouchInput {
            down(Offset(24f, height * 0.7f))
            moveBy(Offset(0f, height.toFloat()))
            moveBy(Offset(0f, height.toFloat()))
        }
        compose.runOnIdle { assertEquals(before, ids()) }
        compose.onNodeWithTag("skin.queue").performTouchInput { up() }
        val expected = before.toMutableList().apply { add(3, removeAt(1)) }
        compose.waitForIdle()
        compose.runOnIdle { assertEquals(expected, ids()) }
    }

    @Test
    fun aHeldGripCanMoveUpTheQueue() {
        show()
        val before = ids()
        row(3).performTouchInput {
            down(Offset(24f, height * 0.7f))
            advanceEventTime(750)
            moveBy(Offset(0f, -height.toFloat()))
            moveBy(Offset(0f, -height.toFloat()))
            up()
        }
        val expected = before.toMutableList().apply { add(1, removeAt(3)) }
        compose.waitForIdle()
        compose.runOnIdle { assertEquals(expected, ids()) }
    }

    @Test
    fun holdingTheHandleAtTheBottomReachesTheLastTrack() {
        show()
        val before = ids()
        row(1).performTouchInput {
            down(Offset(24f, height * 0.7f))
            moveBy(Offset(0f, height * 3f))
        }
        compose.waitForIdle()
        assertTrue(position.at(0).firstVisibleItemIndex > 0)
        compose.onNodeWithTag("skin.queue").performTouchInput { up() }
        val expected = before.toMutableList().apply { add(removeAt(1)) }
        compose.runOnIdle { assertEquals(expected, ids()) }
    }

    @Test
    fun cancellingADragKeepsTheOriginalQueue() {
        show()
        val before = ids()
        row(1).performTouchInput {
            down(Offset(24f, height * 0.7f))
            moveBy(Offset(0f, height * 2f))
            cancel()
        }
        compose.runOnIdle { assertEquals(before, ids()) }
    }

    @Test
    fun tappingTheHandleDoesNotStartTheTrack() {
        show()
        val current = vm.state.currentIndex
        val before = ids()
        row(2).performTouchInput {
            down(Offset(24f, height * 0.7f))
            up()
        }
        compose.runOnIdle {
            assertEquals(current, vm.state.currentIndex)
            assertEquals(before, ids())
        }
    }

    @Test
    fun aSwipeOverTheTitleScrollsWithoutReordering() {
        show()
        val before = ids()
        row(3).performTouchInput { swipe(center, center - Offset(0f, height * 2f), 150) }
        compose.runOnIdle {
            assertTrue(position.at(0).firstVisibleItemIndex > 0)
            assertEquals(before, ids())
        }
    }
}
