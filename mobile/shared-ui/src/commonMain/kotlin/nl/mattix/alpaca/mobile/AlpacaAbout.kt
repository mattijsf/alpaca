// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp

/**
 * Shared About Alpaca box used by both Android (`AboutDialog.kt`) and iOS (`AlpacaAboutDialog`).
 *
 * Renders the Winamp-style warped Alpaca ↔ mattix.nl logo panel (tap to trigger a burst),
 * version badge, blurb, hard-shadow lime link stamps (`alpaca.fm`, `mattix.nl`), and Close button.
 */
@Composable
fun AlpacaAboutBody(
    appName: String = "Alpaca",
    versionLine: String = "v0.1.0",
    blurb: String = "A music player in the spirit of Winamp, with Classic and Modern skins.",
    closeLabel: String = LocalAlpacaStrings.current.commonClose,
    onClose: () -> Unit,
    onOpenUrl: ((String) -> Unit)? = null,
    customPictures: List<IntArray>? = null,
) {
    val palette = LocalAlpacaPalette.current
    val uriHandler = LocalUriHandler.current
    val openUrl: (String) -> Unit =
        onOpenUrl ?: { url ->
            runCatching { uriHandler.openUri(url) }
        }
    Surface(
        shape = RoundedCornerShape(CORNER),
        color = palette.card,
        tonalElevation = 0.dp,
        modifier = Modifier.widthIn(max = WIDTH).border(1.dp, palette.edge, RoundedCornerShape(CORNER)),
    ) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(20.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            AlpacaAboutLogoPanel(customPictures = customPictures)
            Spacer(Modifier.height(20.dp))
            Text(
                text = appName,
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
                color = palette.text,
            )
            Text(
                text = versionLine,
                style = MaterialTheme.typography.labelLarge,
                fontFamily = FontFamily.Monospace,
                textAlign = TextAlign.Center,
                color = palette.dim,
            )
            Spacer(Modifier.height(12.dp))
            Text(
                text = blurb,
                style = MaterialTheme.typography.bodySmall,
                textAlign = TextAlign.Center,
                color = palette.dim,
            )
            Spacer(Modifier.height(16.dp))
            AboutStamp(
                label = "alpaca.fm",
                url = "https://alpaca.fm",
                tag = "about.site",
                onOpenUrl = openUrl,
            )
            Spacer(Modifier.height(SHADOW + 8.dp))
            AboutStamp(
                label = "mattix.nl",
                url = "https://mattix.nl",
                tag = "about.maker",
                onOpenUrl = openUrl,
            )
            Spacer(Modifier.height(12.dp))
            AlpacaSecondaryButton(
                text = closeLabel,
                onClick = onClose,
                modifier = Modifier.testTag("about.close"),
            )
        }
    }
}

@Composable
private fun AboutStamp(
    label: String,
    url: String,
    tag: String,
    onOpenUrl: (String) -> Unit,
) {
    Box {
        Box(
            Modifier
                .matchParentSize()
                .offset(SHADOW, SHADOW)
                .background(INK),
        )
        Box(
            Modifier
                .background(LIME)
                .border(BORDER, INK)
                .clickable { onOpenUrl(url) }
                .testTag(tag)
                .padding(horizontal = 18.dp, vertical = 10.dp),
        ) {
            Text(
                text = label,
                color = INK,
                style = MaterialTheme.typography.labelLarge,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}

@Composable
private fun AlpacaAboutLogoPanel(customPictures: List<IntArray>?) {
    val pictures = remember(customPictures) { customPictures ?: defaultAboutPictures() }
    val animation = remember(pictures) { AlpacaAboutAnimation(ABOUT_PANEL_W, ABOUT_PANEL_H, pictures) }
    var image by remember(animation) {
        mutableStateOf(argbToImageBitmap(animation.pixels, ABOUT_PANEL_W, ABOUT_PANEL_H))
    }
    var frame by remember { mutableIntStateOf(0) }

    LaunchedEffect(animation) {
        var last = 0L
        while (true) {
            withFrameMillis { now ->
                val delta = if (last == 0L) 0L else (now - last).coerceAtMost(SLOWEST)
                last = now
                animation.advance(delta)
                image = argbToImageBitmap(animation.pixels, ABOUT_PANEL_W, ABOUT_PANEL_H)
                frame++
            }
        }
    }

    Box {
        Box(
            Modifier
                .offset(SHADOW, SHADOW)
                .fillMaxWidth()
                .aspectRatio(ABOUT_PANEL_W.toFloat() / ABOUT_PANEL_H)
                .background(INK),
        )
        Canvas(
            Modifier
                .fillMaxWidth()
                .aspectRatio(ABOUT_PANEL_W.toFloat() / ABOUT_PANEL_H)
                .border(BORDER, INK)
                .clickable { animation.poke() }
                .testTag("about.logo"),
        ) {
            frame
            val bmp = image ?: return@Canvas
            drawImage(
                image = bmp,
                srcOffset = IntOffset.Zero,
                srcSize = IntSize(ABOUT_PANEL_W, ABOUT_PANEL_H),
                dstOffset = IntOffset.Zero,
                dstSize = IntSize(size.width.toInt(), size.height.toInt()),
                filterQuality = FilterQuality.None,
            )
        }
    }
}

private fun defaultAboutPictures(): List<IntArray> = listOf(alpacaAppMark(), mattixMakerMark())

/** Pure-Compose rendering of Alpaca's launcher icon vector (`108x108` viewport). */
private fun alpacaAppMark(): IntArray {
    val image = ImageBitmap(ABOUT_PANEL_W, ABOUT_PANEL_H)
    val bandPath = PathParser().parsePathString(ALPACA_BAND).toPath()
    val cupLeftInner = PathParser().parsePathString(ALPACA_CUP_LEFT_INNER).toPath()
    val cupRightInner = PathParser().parsePathString(ALPACA_CUP_RIGHT_INNER).toPath()
    val cupLeftOuter = PathParser().parsePathString(ALPACA_CUP_LEFT_OUTER).toPath()
    val cupRightOuter = PathParser().parsePathString(ALPACA_CUP_RIGHT_OUTER).toPath()
    val headPath = PathParser().parsePathString(ALPACA_HEAD).toPath()
    val earLeft = PathParser().parsePathString(ALPACA_EAR_LEFT).toPath()
    val earRight = PathParser().parsePathString(ALPACA_EAR_RIGHT).toPath()
    val brow = PathParser().parsePathString(ALPACA_BROW).toPath()
    val muzzle = PathParser().parsePathString(ALPACA_MUZZLE).toPath()
    val eyeLeft = PathParser().parsePathString(ALPACA_EYE_LEFT).toPath()
    val eyeRight = PathParser().parsePathString(ALPACA_EYE_RIGHT).toPath()
    val nose = PathParser().parsePathString(ALPACA_NOSE).toPath()

    CanvasDrawScope().draw(
        Density(1f),
        LayoutDirection.Ltr,
        Canvas(image),
        Size(ABOUT_PANEL_W.toFloat(), ABOUT_PANEL_H.toFloat()),
    ) {
        drawRect(
            brush =
                Brush.verticalGradient(
                    colors = listOf(Color(0xFF265B56), Color(0xFF112A26)),
                    startY = 0f,
                    endY = ABOUT_PANEL_H.toFloat(),
                ),
        )
        val side = ABOUT_PANEL_H * ICON_SCALE
        val scaleFactor = side / 108f
        translate((ABOUT_PANEL_W - side) / 2f, (ABOUT_PANEL_H - side) / 2f) {
            scale(scaleFactor, scaleFactor, pivot = Offset.Zero) {
                drawPath(
                    bandPath,
                    Brush.verticalGradient(
                        colors = listOf(Color(0xFFE8852F), Color(0xFFC6561E)),
                        startY = 26.25f,
                        endY = 48.45f,
                    ),
                )
                drawPath(cupLeftInner, Color(0xFF1E282D))
                drawPath(cupRightInner, Color(0xFF1E282D))
                val cupBrush =
                    Brush.verticalGradient(
                        colors = listOf(Color(0xFFE8832F), Color(0xFFC2561E)),
                        startY = 49.78f,
                        endY = 67.36f,
                    )
                drawPath(cupLeftOuter, cupBrush)
                drawPath(cupRightOuter, cupBrush)
                drawPath(
                    headPath,
                    Brush.verticalGradient(
                        colors = listOf(Color(0xFFF9F3E3), Color(0xFFF2EAD6)),
                        startY = 34.69f,
                        endY = 81.75f,
                    ),
                )
                val earBrush =
                    Brush.verticalGradient(
                        colors = listOf(Color(0xFFE2C9A4), Color(0xFFDCC19B)),
                        startY = 30.25f,
                        endY = 42.68f,
                    )
                drawPath(earLeft, earBrush)
                drawPath(earRight, earBrush)
                drawPath(brow, Color(0xFFE6D3B2))
                drawPath(
                    muzzle,
                    Brush.verticalGradient(
                        colors = listOf(Color(0xFFE0C7A3), Color(0xFFD9BE98)),
                        startY = 57.77f,
                        endY = 72.87f,
                    ),
                )
                drawPath(eyeLeft, Color(0xFF1B2429))
                drawPath(eyeRight, Color(0xFF1B2429))
                drawPath(nose, Color(0xFF1B2429))
            }
        }
    }
    return image.toPixelMap().buffer
}

/** mattix's mark (`mattix.nl/logo.svg`, `viewBox="0 0 96 96"`) on pink + lime. */
internal fun mattixMakerMark(): IntArray {
    val image = ImageBitmap(ABOUT_PANEL_W, ABOUT_PANEL_H)
    val mark = PathParser().parsePathString(MAKER_LOGO).toPath()
    CanvasDrawScope().draw(
        Density(1f),
        LayoutDirection.Ltr,
        Canvas(image),
        Size(ABOUT_PANEL_W.toFloat(), ABOUT_PANEL_H.toFloat()),
    ) {
        drawRect(PINK)
        drawRect(
            LIME,
            topLeft = Offset(0f, ABOUT_PANEL_H * BAND_TOP),
            size = Size(ABOUT_PANEL_W.toFloat(), ABOUT_PANEL_H * BAND_HEIGHT),
        )
        val factor = ABOUT_PANEL_H * MARK_SCALE / LOGO_SIDE
        translate(ABOUT_PANEL_W / 2f - LOGO_SIDE * factor / 2f, ABOUT_PANEL_H / 2f - LOGO_SIDE * factor / 2f) {
            scale(factor, factor, pivot = Offset.Zero) { drawPath(mark, INK) }
        }
    }
    return image.toPixelMap().buffer
}

const val ABOUT_PANEL_W = 220
const val ABOUT_PANEL_H = 143

private const val MAKER_LOGO =
    "M6 12 H30 L48 48 L66 12 H90 V84 H80 L65 54 H51 L66 84 H30 L45 54 H31 L16 84 H6 Z"
private const val ALPACA_BAND =
    "M29.25,54.22 A24.95,24.95 0 1 1 78.75,54.22 L76.78,54.22 A23,23 0 1 0 31.22,54.22 Z"
private const val ALPACA_CUP_LEFT_INNER =
    "M35.48,47.21 L46.76,47.21 L46.76,69.23 L35.48,69.23 A1.95,1.95 0 0 1 33.53,67.28 L33.53,49.16 A1.95,1.95 0 0 1 35.48,47.21 Z"
private const val ALPACA_CUP_RIGHT_INNER =
    "M61.24,47.21 L72.52,47.21 A1.95,1.95 0 0 1 74.47,49.16 L74.47,67.28 A1.95,1.95 0 0 1 72.52,69.23 L61.24,69.23 L61.24,47.21 Z"
private const val ALPACA_CUP_LEFT_OUTER =
    "M30.6,48.98 L31.4,48.98 A0.71,0.71 0 0 1 32.11,49.69 L32.11,66.57 A0.71,0.71 0 0 1 31.4,67.28 L30.42,67.28 A5.33,5.33 0 0 1 25.09,61.95 L25.09,54.49 A5.51,5.51 0 0 1 30.6,48.98 Z"
private const val ALPACA_CUP_RIGHT_OUTER =
    "M76.6,48.98 L77.4,48.98 A5.51,5.51 0 0 1 82.91,54.49 L82.91,61.95 A5.33,5.33 0 0 1 77.58,67.28 L76.6,67.28 A0.71,0.71 0 0 1 75.89,66.57 L75.89,49.69 A0.71,0.71 0 0 1 76.6,48.98 Z"
private const val ALPACA_HEAD =
    "M54.67,82.11 L53.51,82.12 L52.27,82.02 L50.85,81.76 L49.6,81.4 L48.27,80.88 L47.21,80.35 L46.05,79.64 L45.08,78.91 L43.39,77.25 L42.23,75.71 L41.06,73.58 L40.39,71.81 L38.59,70.65 L37.7,69.8 L37.15,69.14 L36.37,67.81 L35.91,66.57 L35.66,65.23 L35.64,63.81 L35.75,62.92 L36.08,61.68 L36.64,60.47 L37.24,59.55 L37.97,58.71 L39.02,57.77 L38.76,56 L38.69,54.49 L38.75,52.8 L38.92,51.2 L37.89,50.4 L37.16,49.52 L36.62,48.45 L36.35,47.47 L36.27,46.58 L36.35,45.61 L36.61,44.63 L36.93,43.92 L36.36,42.06 L36.01,40.46 L35.83,38.86 L35.78,37.17 L35.89,35.66 L36.07,34.51 L36.33,33.26 L36.71,32.02 L37.32,30.33 L38.15,28.48 L38.42,28.07 L38.81,27.85 L39.13,27.84 L39.48,28 L39.85,28.56 L43.48,38.34 L44.1,37.88 L44.81,37.5 L45.7,37.24 L46.41,37.16 L47.83,37.34 L48.54,37.61 L49.34,38.07 L50.23,36.82 L51.2,36.02 L51.91,35.64 L52.62,35.39 L53.96,35.21 L55.38,35.39 L56.09,35.64 L56.8,36.02 L57.77,36.82 L58.66,38.07 L59.46,37.61 L60.17,37.34 L61.59,37.16 L62.3,37.24 L63.19,37.5 L63.9,37.88 L64.52,38.34 L68.15,28.56 L68.43,28.09 L68.87,27.84 L69.41,27.93 L69.76,28.3 L70.85,30.78 L71.67,33.26 L72.01,34.95 L72.19,36.37 L72.18,38.68 L72,40.37 L71.82,41.35 L71.07,43.92 L71.39,44.63 L71.63,45.52 L71.72,46.94 L71.47,48.18 L71.01,49.25 L70.66,49.78 L70.11,50.4 L69.08,51.2 L69.25,52.8 L69.31,54.49 L69.24,56 L68.98,57.77 L70.07,58.75 L70.83,59.64 L71.54,60.81 L72,61.95 L72.27,63.01 L72.37,64.61 L72.25,65.86 L71.89,67.16 L71.2,68.61 L70.3,69.8 L69.14,70.86 L67.61,71.81 L66.94,73.58 L65.77,75.71 L64.61,77.25 L63.01,78.83 L61.42,79.99 L60.32,80.6 L59.11,81.14 L56.71,81.86 Z"
private const val ALPACA_EAR_LEFT =
    "M38.24,42.33 L37.93,41.26 L37.67,39.75 L37.54,38.15 L37.57,36.55 L37.69,35.48 L38.03,33.8 L38.49,32.2 L38.95,31.1 L39.17,31.58 L42.21,40.19 L41.98,41.08 L41.88,41.15 L40.72,41.22 L39.92,41.42 L39.13,41.77 Z"
private const val ALPACA_EAR_RIGHT =
    "M68.87,41.77 L68.08,41.42 L67.28,41.22 L66.12,41.15 L66.02,41.08 L65.79,40.19 L68.83,31.58 L69.05,31.1 L69.51,32.2 L69.97,33.8 L70.31,35.48 L70.43,36.55 L70.46,38.15 L70.33,39.75 L70.07,41.26 L69.76,42.33 Z"
private const val ALPACA_BROW =
    "M54.84,53.61 L53.6,53.64 L52.53,53.53 L51.47,53.25 L50.4,52.82 L49.52,52.28 L48.6,51.56 L47.87,50.76 L47.21,49.85 L46.41,50.84 L45.96,51.25 L45.16,51.84 L44.1,52.37 L43.48,52.57 L42.68,52.73 L41.79,52.78 L40.72,52.69 L40.1,52.55 L39.57,52.36 L39.04,52.12 L38.95,52.01 L38.86,52.03 L38.77,52.81 L38.71,52.36 L38.7,51.2 L38.77,51.05 L39.01,51.29 L38.95,51.37 L38.95,51.98 L38.96,51.38 L39.04,51.32 L40.19,51.77 L41.35,52 L42.23,52.02 L43.21,51.86 L43.57,51.74 L44.54,51.33 L45.25,50.86 L45.66,50.49 L46.16,49.96 L46.5,49.52 L46.89,48.81 L47.21,48.06 L47.3,48.01 L47.63,48.89 L48.05,49.69 L48.63,50.45 L49.52,51.32 L50.4,51.93 L51.11,52.29 L52.09,52.65 L52.98,52.82 L54.22,52.89 L55.47,52.75 L55.91,52.65 L56.89,52.29 L57.86,51.77 L58.48,51.32 L59,50.85 L59.77,49.96 L60.21,49.25 L60.7,48.01 L60.79,48.06 L61.11,48.81 L61.5,49.52 L61.84,49.96 L62.34,50.49 L62.75,50.86 L63.46,51.33 L64.43,51.74 L64.79,51.86 L65.77,52.02 L66.65,52 L67.81,51.77 L68.96,51.32 L69.04,51.38 L69.05,51.98 L69.05,51.37 L68.99,51.29 L69.23,51.05 L69.3,51.2 L69.29,52.36 L69.23,52.81 L69.14,52.03 L69.05,52.01 L68.96,52.12 L68.43,52.36 L67.9,52.55 L67.28,52.69 L66.21,52.78 L65.32,52.73 L64.52,52.57 L63.9,52.37 L62.84,51.84 L62.04,51.25 L61.59,50.84 L60.79,49.85 L59.76,51.2 L59.02,51.89 L58.22,52.46 L57.6,52.82 L56.97,53.09 L56.18,53.36 L55.47,53.53 Z"
private const val ALPACA_MUZZLE =
    "M54.49,72.79 L52.89,72.72 L51.74,72.47 L50.49,71.93 L49.52,71.29 L48.45,70.27 L47.79,69.32 L47.26,67.99 L47.08,66.92 L47.1,65.5 L47.52,63.55 L48.16,61.95 L49.13,60.35 L50.14,59.21 L51.38,58.28 L52.71,57.74 L53.87,57.58 L55.29,57.74 L56.44,58.18 L57.51,58.89 L58.57,59.95 L59.4,61.15 L60.19,62.75 L60.74,64.52 L60.93,65.94 L60.91,67.1 L60.64,68.34 L60.1,69.5 L59.28,70.56 L58.22,71.49 L57.24,72.07 L56,72.55 Z"
private const val ALPACA_EYE_LEFT =
    "M42.77,57.19 A2.15,2.15 0 1 1 47.07,57.19 A2.15,2.15 0 1 1 42.77,57.19 Z"
private const val ALPACA_EYE_RIGHT =
    "M60.93,57.19 A2.15,2.15 0 1 1 65.23,57.19 A2.15,2.15 0 1 1 60.93,57.19 Z"
private const val ALPACA_NOSE =
    "M54.22,68.2 L53.78,68.2 L53.6,68.1 L53.41,67.9 L53.33,67.54 L53.32,64.61 L51.74,63.23 L51.18,62.66 L51.1,62.39 L51.18,62.04 L51.47,61.76 L51.74,61.71 L52,61.75 L53.96,63.42 L54.04,63.42 L54.31,63.21 L56,61.75 L56.44,61.73 L56.67,61.86 L56.82,62.04 L56.9,62.39 L56.76,62.75 L54.68,64.61 L54.66,67.63 L54.52,67.99 Z"

private const val ICON_SCALE = 1.24f
private const val LOGO_SIDE = 96f
private const val MARK_SCALE = 0.62f
private const val BAND_TOP = 0.60f
private const val BAND_HEIGHT = 0.12f
private const val SLOWEST = 50L

private val INK = Color(0xFF17130F)
private val PINK = Color(0xFFFF5FA2)
private val LIME = Color(0xFFCCFF00)
private val CORNER = 16.dp
private val WIDTH = 360.dp
private val SHADOW = 6.dp
private val BORDER = 3.dp
