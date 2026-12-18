// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Shared mobile design tokens synced from `design/tokens.json`.
 *
 * One palette, spacing, radii, typography, and 120 Hz motion contract shared across
 * Android and iOS.
 */
@Immutable
data class AlpacaPalette(
    val window: Color,
    val card: Color,
    val control: Color,
    val controlLit: Color,
    val edge: Color,
    val text: Color,
    val dim: Color,
    val accent: Color,
    val accentSoft: Color,
    val onAccent: Color,
    val playingTint: Color,
)

object AlpacaTokens {
    val Dark =
        AlpacaPalette(
            window = Color(0xFF18191C),
            card = Color(0xFF23252A),
            control = Color(0xFF2C2E35),
            controlLit = Color(0xFF383B44),
            edge = Color(0xFF32353D),
            text = Color(0xFFF2F4F8),
            dim = Color(0xFF9BA1AE),
            accent = Color(0xFF3B82F6),
            accentSoft = Color(0xFF1E3A5F),
            onAccent = Color(0xFFFFFFFF),
            playingTint = Color(0xFF1E293B),
        )

    /** Fallback colors when an embedded panel has no palette of its own. */
    internal val Inline =
        AlpacaPalette(
            window = Color(0xFF101012),
            card = Color(0xFF19191D),
            control = Color(0xFF26262B),
            controlLit = Color(0xFF333338),
            edge = Color(0xFF303034),
            text = Color(0xFFF7F7F9),
            dim = Color(0xFFA6A6AF),
            accent = Color(0xFFFF8048),
            accentSoft = Color(0xFF503023),
            onAccent = Color(0xFF19191D),
            playingTint = Color(0xFF302421),
        )

    val Light =
        AlpacaPalette(
            window = Color(0xFFF7F8FA),
            card = Color(0xFFFFFFFF),
            control = Color(0xFFECEEF2),
            controlLit = Color(0xFFDFE3EA),
            edge = Color(0xFFD8DDE6),
            text = Color(0xFF14161A),
            dim = Color(0xFF636B7A),
            accent = Color(0xFF2563EB),
            accentSoft = Color(0xFFDBEAFE),
            onAccent = Color(0xFFFFFFFF),
            playingTint = Color(0xFFEFF6FF),
        )

    fun palette(dark: Boolean): AlpacaPalette = if (dark) Dark else Light

    object Spacing {
        val screenHorizontal: Dp = 16.dp
        val gridGap: Dp = 12.dp
        val chipGap: Dp = 8.dp
        val sectionGap: Dp = 16.dp
        val rowHorizontal: Dp = 16.dp
        val rowVertical: Dp = 7.dp
        val navBarHeight: Dp = 54.dp
        val chipBarHeight: Dp = 44.dp
        val searchBarHeight: Dp = 48.dp
        val trackRowHeight: Dp = 60.dp
        val albumHeaderCover: Dp = 84.dp
        val trackThumb: Dp = 46.dp
    }

    object Radius {
        val albumCover: Dp = 12.dp
        val trackThumb: Dp = 6.dp
        val card: Dp = 14.dp
        val menu: Dp = 14.dp
        val row: Dp = 10.dp
        val pill: Dp = 999.dp
    }

    object Type {
        val rootTitle: TextUnit = 20.sp
        val subTitle: TextUnit = 17.sp
        val albumHeaderTitle: TextUnit = 18.sp
        val rowTitle: TextUnit = 15.5.sp
        val rowSubtitle: TextUnit = 13.sp
        val chip: TextUnit = 13.5.sp
        val caption: TextUnit = 12.sp
    }

    object Motion {
        const val SCREEN_ENTER_MS = 260
        const val SCREEN_EXIT_MS = 200
        const val TAB_SLIDE_MS = 220
        const val SEARCH_CROSSFADE_MS = 190
        const val MENU_ENTER_MS = 170
        const val MENU_EXIT_MS = 130

        fun <T> chipSpring() =
            spring<T>(
                dampingRatio = 0.85f,
                stiffness = 480f,
            )

        fun <T> snappySpring() =
            spring<T>(
                dampingRatio = Spring.DampingRatioNoBouncy,
                stiffness = 520f,
            )
    }
}
