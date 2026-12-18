// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.ScrollableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext

/**
 * Bounded LRU GPU [ImageBitmap] cache shared across album grids, headers, and track rows.
 *
 * Each cache uses one decode size. The library shares 320 px textures across screens,
 * while a dedicated queue can request smaller thumbnails.
 */
class CoverCache(
    private val loader: CoverLoader,
    private val maxEntries: Int = 180,
    private val decodeSizePx: Int = 320,
) {
    private val cache = LinkedHashMap<String, ImageBitmap?>()

    fun peek(location: String): ImageBitmap? {
        if (!cache.containsKey(location)) return null
        val value = cache.remove(location)
        cache[location] = value
        return value
    }

    fun hasEntry(location: String): Boolean = cache.containsKey(location)

    suspend fun getOrLoad(
        location: String,
        sizePx: Int = decodeSizePx,
    ): ImageBitmap? {
        if (cache.containsKey(location)) return peek(location)
        val loaded =
            withContext(Dispatchers.Default) {
                runCatching { loader.load(location, sizePx) }.getOrNull()
            }
        cache[location] = loaded
        if (cache.size > maxEntries) {
            val oldest = cache.entries.iterator().next().key
            cache.remove(oldest)
        }
        return loaded
    }
}

/**
 * Deterministic, tasteful placeholder gradient + smooth fade-in GPU cover image.
 */
@Composable
fun CoverArt(
    location: String?,
    tintSeed: String,
    cornerRadius: Dp,
    cache: CoverCache,
    palette: AlpacaPalette,
    modifier: Modifier = Modifier,
    scroll: ScrollableState? = null,
) {
    val shape = RoundedCornerShape(cornerRadius)
    val initial = remember(location) { location?.let { cache.peek(it) } }
    var bitmap by remember(location) { mutableStateOf(initial) }

    LaunchedEffect(location, cache, scroll) {
        if (location == null) {
            bitmap = null
        } else if (!cache.hasEntry(location)) {
            // Items that leave the viewport cancel this wait before any network or bitmap work.
            if (scroll != null && scroll.isScrollInProgress) {
                snapshotFlow { scroll.isScrollInProgress }.first { !it }
            }
            bitmap = cache.getOrLoad(location)
        } else {
            bitmap = cache.peek(location)
        }
    }

    val imageAlpha by animateFloatAsState(
        targetValue = if (bitmap != null) 1f else 0f,
        animationSpec = tween(durationMillis = 160),
        label = "coverFade",
    )

    val placeholderBrush = remember(tintSeed, palette) { placeholderGradient(tintSeed, palette) }

    Box(
        modifier =
            modifier
                .clip(shape)
                .background(placeholderBrush),
    ) {
        val loaded = bitmap
        if (loaded != null) {
            Image(
                bitmap = loaded,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier =
                    Modifier
                        .fillMaxSize()
                        .graphicsLayer { alpha = imageAlpha },
            )
        }
    }
}

private fun placeholderGradient(
    seed: String,
    palette: AlpacaPalette,
): Brush {
    var hash = 2166136261L
    for (ch in seed) {
        hash = (hash xor ch.code.toLong()) * 16777619L
    }
    val hue = ((hash and 0x7FFF_FFFFL) % 360L).toFloat()
    val dark = palette.window.red < 0.5f
    val top = Color.hsv(hue, if (dark) 0.28f else 0.18f, if (dark) 0.24f else 0.88f)
    val bottom = Color.hsv((hue + 28f) % 360f, if (dark) 0.34f else 0.22f, if (dark) 0.16f else 0.80f)
    return Brush.linearGradient(listOf(top, bottom))
}
