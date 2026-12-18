// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutLinearInEasing
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import nl.mattix.alpaca.core.model.TrackInfo
import nl.mattix.alpaca.mobile.AlpacaMobileTheme
import nl.mattix.alpaca.mobile.InlineRackTheme
import nl.mattix.alpaca.mobile.LocalFileInfoSkin
import nl.mattix.alpaca.mobile.inlinePanel
import nl.mattix.alpaca.state.WinampState
import nl.mattix.alpaca.ui.menu.TrackInfoHost

@Composable
internal fun WalContents(
    parts: WalLayerParts,
    state: WinampState,
    fitted: WalLayout,
    placed: WalPlacement,
    drag: WalDrag,
    browser: @Composable (Modifier, Boolean) -> Unit,
    rack: @Composable (Modifier) -> Unit,
) {
    val slot = fitted.fileInfoRect
    val current = state.trackInfo.takeIf { slot != null }
    var retained by remember(parts.surface) { mutableStateOf<TrackInfo?>(null) }
    var covered by remember(parts.surface) { mutableStateOf(false) }
    val reveal = remember(parts.surface) { Animatable(0f) }
    // Keep the selected row mounted through dismissal. A richer async answer never restarts motion.
    if (current != null) SideEffect { retained = current }
    LaunchedEffect(current != null, slot != null) {
        if (current != null) {
            reveal.animateTo(1f, tween(OPEN_MS, easing = LinearOutSlowInEasing))
            covered = true
        } else {
            covered = false
            if (retained != null) reveal.animateTo(0f, tween(CLOSE_MS, easing = FastOutLinearInEasing))
            retained = null
        }
    }
    if (!covered || current == null) {
        fitted.visRect?.let {
            WalVisualizer(
                parts,
                state,
                placed,
                it.toIntRect(),
                drag.takeUnless { fitted.fixedStack() },
            )
        }
        fitted.scopeRect?.takeUnless { parts.covered() }?.let {
            WalScope(
                tap = parts.audioTap(),
                transport = state.transport,
                track = state.currentTrack?.id,
                palette = checkNotNull(fitted.listPalette),
                modifier = placed.panelBounds(it, animate = retained == null),
            )
        }
        WalPanel(fitted, placed, browser, rack, animate = retained == null)
    }
    val displayed = current ?: retained
    if (slot != null && displayed != null) {
        val palette = checkNotNull(fitted.listPalette)
        AlpacaMobileTheme(darkTheme = palette.window.luminance() < 0.5f, palette = palette) {
            Box(
                placed.panelBounds(slot, animate = false).drawBehind {
                    drawRect(Color.Black.copy(alpha = SCRIM * reveal.value))
                },
            ) {
                Box(
                    Modifier
                        .fillMaxSize()
                        .graphicsLayer {
                            translationY = size.height * (1f - reveal.value)
                        }.imePadding(),
                ) {
                    CompositionLocalProvider(LocalFileInfoSkin provides fitted.fileInfoSkin) {
                        TrackInfoHost(state, parts.onMediaAccessGranted, inline = true, displayed = displayed)
                    }
                }
            }
        }
    }
}

private const val OPEN_MS = 340
private const val CLOSE_MS = 240
private const val SCRIM = 0.48f

@Composable
private fun WalPlacement.panelBounds(
    r: nl.mattix.walkit.Rect,
    animate: Boolean,
): Modifier =
    Modifier.inlinePanel(
        left = stack.left + r.left * skinScale,
        top = stack.top + r.top * skinScale,
        width = r.width * skinScale,
        height = r.height * skinScale,
        animate = animate,
    )

@Composable
private fun WalPanel(
    active: WalLayout,
    placed: WalPlacement,
    browser: @Composable (Modifier, Boolean) -> Unit,
    rack: @Composable (Modifier) -> Unit,
    animate: Boolean,
) {
    val r = active.libraryRect ?: active.queueRect ?: active.rackRect ?: return
    val bounds = placed.panelBounds(r, animate)
    if (active.libraryRect != null || active.queueRect != null) {
        val palette = checkNotNull(active.listPalette)
        AlpacaMobileTheme(darkTheme = palette.window.luminance() < 0.5f, palette = palette) {
            browser(bounds, active.queueRect != null)
        }
    } else {
        InlineRackTheme(skin = active.rackSkin) { rack(bounds) }
    }
}
