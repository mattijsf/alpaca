// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** One rendered window from `alpaca-skin` (`walkit`). */
data class SkinWindowVm(
    val id: Int,
    val x: Int,
    val y: Int,
    val width: Int,
    val height: Int,
    val generation: Long,
    val bgra: ByteArray?,
)

/** Action emitted by a button or menu inside the Winamp skin. */
data class SkinActionVm(
    val name: String,
    val param: String?,
)

/** Embedded visualizer slot rectangle in screen dp coordinates. */
data class VisBoundsDp(
    val x: Float,
    val y: Float,
    val width: Float,
    val height: Float,
)

/** Embedded visualizer slot rectangle in skin layout coordinates. */
data class SkinVisAreaVm(
    val x: Int,
    val y: Int,
    val width: Int,
    val height: Int,
)

/** Snapshot returned by [SkinBridge.step]. */
data class SkinStepVm(
    val windows: List<SkinWindowVm>,
    val nextDueMs: Long,
    val actions: List<SkinActionVm>,
    val visArea: SkinVisAreaVm? = null,
    val libraryArea: SkinVisAreaVm? = null,
    val rackArea: SkinVisAreaVm? = null,
    val rackAccent: Int = -1,
)

/** Platform-neutral bridge to Rust `AlpacaSkinSession` (UniFFI on Android and iOS). */
interface SkinBridge {
    fun setViewport(
        width: Int,
        height: Int,
    )

    fun selectSkin(name: String)

    fun pointerDown(
        x: Int,
        y: Int,
    )

    fun pointerMove(
        x: Int,
        y: Int,
    )

    fun pointerUp(
        x: Int,
        y: Int,
    )

    fun step(
        knownIds: List<Int>,
        knownGenerations: List<Long>,
    ): SkinStepVm

    /** Lightweight playback-only poll used while full-screen overlays cover the skin. */
    fun pollNowPlaying() {}
}

private data class CachedWindow(
    val id: Int,
    val x: Int,
    val y: Int,
    val width: Int,
    val height: Int,
    val generation: Long,
    val bitmap: ImageBitmap,
)

/**
 * Shared 120 Hz GPU Winamp skin player rendered from `walkit` (`alpaca-skin`) onto a Compose
 * `Canvas` with crisp nearest-neighbor scaling (`FilterQuality.None`).
 *
 * Mirrors Android's full-screen double-size docked stack: pure black safe-area backdrop,
 * full phone width, and Playlist stretched vertically from below Equalizer down to the bottom
 * safe area. Reports the exact pixel anchor of the touch that triggered each [SkinActionVm].
 */
@Composable
fun AlpacaSkinPlayerScreen(
    skinBridge: SkinBridge,
    topPadding: Dp,
    bottomPadding: Dp,
    onAction: (SkinActionVm, IntOffset) -> Unit,
    modifier: Modifier = Modifier,
    leftPadding: Dp = 0.dp,
    rightPadding: Dp = 0.dp,
    paused: Boolean = false,
    hidden: Boolean = false,
    onVisBoundsDp: (VisBoundsDp?) -> Unit = {},
    library: @Composable (Modifier) -> Unit = {},
    rack: @Composable (Modifier) -> Unit = {},
) {
    val density = LocalDensity.current
    val cache = remember(skinBridge) { LinkedHashMap<Int, CachedWindow>() }
    var windows by remember(skinBridge) { mutableStateOf<List<CachedWindow>>(emptyList()) }
    var libraryArea by remember(skinBridge) { mutableStateOf<SkinVisAreaVm?>(null) }
    var rackArea by remember(skinBridge) { mutableStateOf<SkinVisAreaVm?>(null) }
    var rackAccent by remember(skinBridge) { mutableIntStateOf(-1) }
    var visArea by remember(skinBridge) { mutableStateOf<SkinVisAreaVm?>(null) }
    var pulse by remember(skinBridge) { mutableIntStateOf(0) }
    var lastTouchPx by remember { mutableStateOf(IntOffset(24, 120)) }

    fun pollOnce(): Long {
        val knownIds = ArrayList<Int>(cache.size)
        val knownGens = ArrayList<Long>(cache.size)
        cache.forEach { (id, win) ->
            knownIds.add(id)
            knownGens.add(win.generation)
        }
        val res = skinBridge.step(knownIds, knownGens)
        val nextList = ArrayList<CachedWindow>(res.windows.size)
        for (w in res.windows) {
            val prev = cache[w.id]
            val bmp =
                if (w.bgra != null) {
                    bgraToImageBitmap(w.bgra, w.width, w.height) ?: prev?.bitmap
                } else {
                    prev?.bitmap
                }
            if (bmp != null) {
                val entry = CachedWindow(w.id, w.x, w.y, w.width, w.height, w.generation, bmp)
                cache[w.id] = entry
                nextList.add(entry)
            }
        }
        windows = nextList
        visArea = res.visArea
        libraryArea = res.libraryArea
        rackArea = res.rackArea
        rackAccent = res.rackAccent
        res.actions.forEach { action -> onAction(action, lastTouchPx) }
        return res.nextDueMs
    }

    LaunchedEffect(skinBridge, pulse, paused) {
        if (paused) {
            // Let the overlay enter animation finish completely without touching the skin or Skia,
            // then poll playback state only at 2 Hz (zero walkit stepping, zero BGRA buffers) so
            // track transitions and playback started from Media Library keep the audio engine synced.
            delay(350L)
            while (true) {
                skinBridge.pollNowPlaying()
                delay(500L)
            }
        }
        while (true) {
            val due = pollOnce()
            when {
                due < 0L -> delay(250L)
                due <= 16L -> withFrameMillis {}
                else -> delay(min(due, 250L))
            }
        }
    }

    BoxWithConstraints(modifier = modifier.fillMaxSize().background(Color.Black)) {
        val leftPx = with(density) { leftPadding.toPx() }
        val rightPx = with(density) { rightPadding.toPx() }
        val topPx = with(density) { topPadding.toPx() }
        val bottomPx = with(density) { bottomPadding.toPx() }
        val availW = (with(density) { maxWidth.toPx() } - leftPx - rightPx).coerceAtLeast(1f)
        val availH = (with(density) { maxHeight.toPx() } - topPx - bottomPx).coerceAtLeast(1f)
        val minSideDp = min(maxWidth.value, maxHeight.value)
        val isTablet = minSideDp >= 600f
        val isLandscapePhone = !isTablet && availW > availH

        val (minX, minY, contentW, contentH) =
            if (windows.isEmpty()) {
                if (isLandscapePhone) Quad(0, 0, 550, 232) else Quad(0, 0, 275, 348)
            } else {
                var x0 = Int.MAX_VALUE
                var y0 = Int.MAX_VALUE
                var x1 = Int.MIN_VALUE
                var y1 = Int.MIN_VALUE
                for (w in windows) {
                    if (w.x < x0) x0 = w.x
                    if (w.y < y0) y0 = w.y
                    if (w.x + w.width > x1) x1 = w.x + w.width
                    if (w.y + w.height > y1) y1 = w.y + w.height
                }
                Quad(x0, y0, max(1, x1 - x0), max(1, y1 - y0))
            }

        val widthScale = (availW / contentW.toFloat()).coerceAtLeast(0.5f)
        val scale =
            if (isTablet) {
                (availW / 600f).coerceIn(1.25f, 2.5f)
            } else if (contentH * widthScale > availH + 2f) {
                (availH / contentH.toFloat()).coerceAtLeast(0.5f)
            } else {
                widthScale
            }
        val originX =
            if (isTablet) {
                leftPx
            } else {
                leftPx + (availW - contentW * scale) / 2f - minX * scale
            }
        val originY =
            if (isTablet) {
                topPx
            } else if (isLandscapePhone) {
                topPx + ((availH - contentH * scale) / 2f).coerceAtLeast(0f) - minY * scale
            } else {
                topPx - minY * scale
            }

        LaunchedEffect(visArea, originX, originY, scale, density) {
            val v = visArea
            if (v != null && v.width > 0 && v.height > 0) {
                with(density) {
                    val xDp = (originX + v.x * scale).toDp().value
                    val yDp = (originY + v.y * scale).toDp().value
                    val wDp = (v.width * scale).toDp().value
                    val hDp = (v.height * scale).toDp().value
                    onVisBoundsDp(VisBoundsDp(xDp, yDp, wDp, hDp))
                }
            } else {
                onVisBoundsDp(null)
            }
        }

        LaunchedEffect(availW, availH, isTablet, isLandscapePhone) {
            if (isTablet) {
                val fitScale = (availW / 600f).coerceIn(1.25f, 2.5f)
                val vpW = max(550, floor(availW / fitScale).toInt())
                val vpH = max(360, floor(availH / fitScale).toInt())
                skinBridge.setViewport(vpW, vpH)
            } else if (isLandscapePhone) {
                val fitScale = (availW / 550f).coerceAtLeast(0.5f)
                val vpH = max(232, floor(availH / fitScale).toInt())
                skinBridge.setViewport(550, vpH)
            } else {
                val fitScale = (availW / 275f).coerceAtLeast(1f)
                val vpH = max(348, floor(availH / fitScale).toInt())
                skinBridge.setViewport(275, vpH)
            }
            pulse++
        }

        val latestScale by rememberUpdatedState(scale)
        val latestOriginX by rememberUpdatedState(originX)
        val latestOriginY by rememberUpdatedState(originY)

        Box(
            modifier =
                Modifier
                    .fillMaxSize()
                    .pointerInput(skinBridge) {
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            val dragScale = latestScale
                            val dragOriginX = latestOriginX
                            val dragOriginY = latestOriginY
                            lastTouchPx = IntOffset(down.position.x.roundToInt(), down.position.y.roundToInt())
                            val downX = ((down.position.x - dragOriginX) / dragScale).roundToInt()
                            val downY = ((down.position.y - dragOriginY) / dragScale).roundToInt()
                            skinBridge.pointerDown(downX, downY)
                            pollOnce()
                            var lastX = downX
                            var lastY = downY
                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull() ?: break
                                lastX = ((change.position.x - dragOriginX) / dragScale).roundToInt()
                                lastY = ((change.position.y - dragOriginY) / dragScale).roundToInt()
                                if (event.type == PointerEventType.Move) {
                                    skinBridge.pointerMove(lastX, lastY)
                                    pollOnce()
                                }
                                if (!change.pressed) {
                                    lastTouchPx = IntOffset(change.position.x.roundToInt(), change.position.y.roundToInt())
                                    skinBridge.pointerUp(lastX, lastY)
                                    pollOnce()
                                    break
                                }
                            }
                        }
                    },
        ) {
            if (!hidden) {
                Canvas(modifier = Modifier.fillMaxSize()) {
                    for (w in windows) {
                        val dstX = (originX + w.x * scale).roundToInt()
                        val dstY = (originY + w.y * scale).roundToInt()
                        val dstW = (w.width * scale).roundToInt().coerceAtLeast(1)
                        val dstH = (w.height * scale).roundToInt().coerceAtLeast(1)
                        drawImage(
                            image = w.bitmap,
                            dstOffset = IntOffset(dstX, dstY),
                            dstSize = IntSize(dstW, dstH),
                            filterQuality = FilterQuality.None,
                        )
                    }
                }
            }
        }

        // A sibling of the gesture surface. Swiping an album grid must never
        // seek, move a window, or press a control in the skin underneath.
        if (!hidden && !paused) {
            (libraryArea ?: rackArea)?.let { r ->
                val bounds =
                    Modifier.inlinePanel(
                        left = originX + r.x * scale,
                        top = originY + r.y * scale,
                        width = r.width * scale,
                        height = r.height * scale,
                    )
                if (libraryArea != null) {
                    library(bounds)
                } else {
                    InlineRackTheme(rackAccent) { rack(bounds) }
                }
            }
        }
    }
}

/** Place a native panel inside the live skin, rounding both edges like the player. */
@Composable
fun Modifier.inlinePanel(
    left: Float,
    top: Float,
    width: Float,
    height: Float,
    animate: Boolean = true,
): Modifier {
    val reveal = remember { Animatable(if (animate) 0f else 1f) }
    LaunchedEffect(Unit) { if (animate) reveal.animateTo(1f, tween(210)) }
    val x = left.roundToInt()
    val y = top.roundToInt()
    return with(LocalDensity.current) {
        offset { IntOffset(x, y) }
            .size(((left + width).roundToInt() - x).toDp(), ((top + height).roundToInt() - y).toDp())
            .clipToBounds()
            .graphicsLayer {
                alpha = reveal.value
                translationY = 12.dp.toPx() * (1f - reveal.value)
            }
            // Hit test even the gaps between albums, without consuming child gestures.
            .pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent() } }
    }
}

private data class Quad(
    val a: Int,
    val b: Int,
    val c: Int,
    val d: Int,
)
