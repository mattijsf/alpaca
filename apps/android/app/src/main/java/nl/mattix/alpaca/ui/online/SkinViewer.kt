// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.online

import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import nl.mattix.alpaca.R
import nl.mattix.alpaca.mobile.AlpacaPrimaryButton
import nl.mattix.alpaca.mobile.AlpacaSecondaryButton
import nl.mattix.alpaca.state.online.OnlineSkin
import nl.mattix.alpaca.ui.BackPull

/**
 * One skin, large: its name, whether it is installed, and the button that changes that. The
 * screenshot is 275x348 and is shown whole, not cropped to fill the screen.
 *
 * A screen that is taller than it is wide has the skin on top and the rest under it ([Upright]). A
 * screen that is wider than it is tall has them side by side ([Sideways]), because a skin's picture
 * is taller than it is wide: beside the rest it can use the screen's whole height, under a column
 * of text it would have to shrink to leave the text its room.
 *
 * Either way the skin is as large as whole pixels allow in the room it is given; see
 * [wholePlayerWidth].
 */
@Composable
@Suppress("LongParameterList") // one skin, and everything that can be done with it
internal fun SkinViewer(
    /** The back gesture the browser holds; the viewer follows its progress. */
    pull: BackPull,
    /** Whether the skin has arrived and stopped moving; false during the transition. */
    settled: Boolean,
    skin: OnlineSkin,
    live: nl.mattix.alpaca.state.online.SkinPreview?,
    installed: Boolean,
    busy: Boolean,
    onInstall: () -> Unit,
    onUninstall: () -> Unit,
    onClose: () -> Unit,
) {
    // not a dialog: a dialog is its own window, and a shared element cannot cross windows

    // everything but the skin fades with the back gesture: the wash, the name, the buttons and the
    // note
    val leaving = Modifier.graphicsLayer { alpha = 1f - pull.progress }
    run {
        Box(
            Modifier
                .fillMaxSize()
                .testTag("$TAG.viewer"),
        ) {
            // read from the window and not measured here: measuring the page before composing it
            // would put the skin's flight from its tile inside a second pass
            val wide = LocalWindowInfo.current.containerSize.let { it.width > it.height }
            // the wash takes the tap that closes, on its own node: a clickable around everything
            // would merge the semantics of what is inside it
            Box(
                Modifier
                    .matchParentSize()
                    .then(leaving)
                    .background(MaterialTheme.colorScheme.scrim.copy(alpha = SCRIM_ALPHA))
                    .clickable(
                        indication = null,
                        interactionSource = remember { MutableInteractionSource() },
                        onClick = onClose,
                    ),
            )
            val stage: @Composable () -> Unit = {
                SkinStage(
                    skin,
                    live,
                    // beside the skin a sideways page keeps nothing free: the half it stands in is
                    // already the room it has
                    kept = if (wide) 0 else BESIDE,
                    flying = !settled,
                    carried = pull.progress > 0f,
                    modifier = Modifier.flyingHome(pull),
                )
            }
            val facts: @Composable (Alignment.Horizontal) -> Unit = { side ->
                SkinFacts(skin, installed, busy, side, leaving, onInstall, onUninstall)
            }
            val note: @Composable (Boolean) -> Unit = { scrollable ->
                live?.readme?.let { Readme(it, scrollable = scrollable) }
            }
            if (wide) Sideways(stage, facts, note, leaving) else Upright(stage, facts, note, leaving)
            IconButton(
                onClick = onClose,
                modifier =
                    Modifier
                        .align(Alignment.TopStart)
                        .statusBarsPadding()
                        .padding(GAP.dp)
                        .background(Color.Black.copy(alpha = READ_WASH), CircleShape)
                        .then(leaving)
                        .testTag("$TAG.close"),
            ) {
                Icon(
                    Icons.Filled.Close,
                    contentDescription = stringResource(R.string.museum_back_to_the_grid),
                    tint = Color.White,
                )
            }
        }
    }
}

/**
 * The page on a screen taller than it is wide: the skin, and under it its name, the buttons and the
 * note. The whole page scrolls vertically as one surface so long readmes are easy to read and clear
 * the bottom gesture bar.
 */
@Composable
private fun Upright(
    stage: @Composable () -> Unit,
    facts: @Composable (Alignment.Horizontal) -> Unit,
    note: @Composable (Boolean) -> Unit,
    leaving: Modifier,
) {
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(top = CLOSE_BAND.dp, bottom = 32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(GAP.dp),
    ) {
        stage()
        facts(Alignment.CenterHorizontally)
        Box(
            Modifier.fillMaxWidth().padding(top = 4.dp).then(leaving),
            contentAlignment = Alignment.TopCenter,
        ) { note(false) }
    }
}

/**
 * The page on a screen wider than it is tall: the skin in the left half, as tall as the screen
 * lets it be, and its name, the buttons and the note in the right half, read from the left.
 */
@Composable
private fun Sideways(
    stage: @Composable () -> Unit,
    facts: @Composable (Alignment.Horizontal) -> Unit,
    note: @Composable (Boolean) -> Unit,
    leaving: Modifier,
) {
    Row(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        // under the button that closes the page, which sits in this half's corner
        Box(
            Modifier.weight(1f).fillMaxHeight().padding(top = CLOSE_BAND.dp, bottom = GAP.dp),
            contentAlignment = Alignment.Center,
        ) { stage() }
        // the name's place is set by the space above it and the note gets what is left
        // underneath, as on an upright screen, so a note arriving moves nothing
        Column(Modifier.weight(1f).fillMaxHeight().padding(horizontal = GAP.dp)) {
            Spacer(Modifier.weight(ABOVE))
            facts(Alignment.Start)
            Box(
                Modifier.weight(BELOW).padding(vertical = GAP.dp).then(leaving),
                contentAlignment = Alignment.TopStart,
            ) { note(true) }
        }
    }
}

/**
 * What is said about the skin, and done with it: its name, its number, and the buttons that install
 * it, uninstall it and open its page in the museum. Lined up on [side].
 */
@Composable
@Suppress("LongParameterList") // one skin, and everything that can be done with it
private fun SkinFacts(
    skin: OnlineSkin,
    installed: Boolean,
    busy: Boolean,
    side: Alignment.Horizontal,
    /** Fades these with the back gesture; see [SkinViewer]. */
    leaving: Modifier,
    onInstall: () -> Unit,
    onUninstall: () -> Unit,
) {
    val context = LocalContext.current
    Column(
        Modifier.padding(horizontal = GAP.dp),
        horizontalAlignment = side,
        verticalArrangement = Arrangement.spacedBy(GAP.dp),
    ) {
        Text(
            skin.filename.asSkinName(),
            modifier = leaving,
            style = MaterialTheme.typography.titleMedium,
            color = Color.White,
            textAlign = if (side == Alignment.Start) TextAlign.Start else TextAlign.Center,
        )
        Text(
            skin.md5,
            modifier = leaving,
            style = MaterialTheme.typography.bodySmall,
            color = Color.White.copy(alpha = FADED),
        )
        Row(
            leaving,
            horizontalArrangement = Arrangement.spacedBy(GAP.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (installed) {
                AlpacaSecondaryButton(
                    text = stringResource(R.string.museum_uninstall),
                    onClick = onUninstall,
                    modifier = Modifier.testTag("$TAG.uninstall.${skin.md5}"),
                )
            } else {
                AlpacaPrimaryButton(
                    text = stringResource(if (busy) R.string.museum_installing else R.string.museum_install),
                    enabled = !busy,
                    onClick = onInstall,
                    modifier = Modifier.testTag("$TAG.install.${skin.md5}"),
                )
            }
            skin.museumUrl?.let { url ->
                TextButton(
                    onClick = {
                        // the museum's page has what this screen does not: who made the skin and
                        // when
                        runCatching {
                            context.startActivity(Intent(Intent.ACTION_VIEW, url.toUri()))
                        }.onFailure { if (it !is ActivityNotFoundException) throw it }
                    },
                    modifier = Modifier.testTag("$TAG.museum"),
                ) { Text(stringResource(R.string.museum_in_the_museum)) }
            }
        }
    }
}

/**
 * The note the artist packed with the skin. It fills the space left under the skin and scrolls
 * inside it, so its length does not move the skin.
 */
@Composable
private fun Readme(
    text: String,
    scrollable: Boolean,
) {
    Surface(
        color = Color.Black.copy(alpha = READ_WASH),
        shape = RoundedCornerShape(GAP.dp),
        modifier = Modifier.fillMaxWidth().padding(horizontal = GAP.dp).testTag("$TAG.readme"),
    ) {
        Text(
            text,
            style = MaterialTheme.typography.bodySmall,
            fontFamily = FontFamily.Monospace,
            color = Color.White.copy(alpha = FADED),
            modifier =
                Modifier
                    .then(if (scrollable) Modifier.verticalScroll(rememberScrollState()) else Modifier)
                    .padding(GAP.dp),
        )
    }
}

/**
 * The skin at the size it is drawn: the museum's picture holds the space until the skin itself
 * arrives, and then the live player takes over. Both use the same whole pixels; see
 * [wholePlayerWidth].
 *
 * The picture also takes over while the skin is in transition between here and its tile. The player
 * draws in whole virtual pixels and a transition scales continuously; the picture is a bitmap that
 * scales to anything, and it is what the tile shows at the other end.
 */
@Composable
private fun SkinStage(
    skin: OnlineSkin,
    live: nl.mattix.alpaca.state.online.SkinPreview?,
    /** The height to keep free of the skin, in dp, out of what this is given; see [wholePlayerWidth]. */
    kept: Int,
    flying: Boolean,
    /** Whether a back gesture is moving the skin; the shared element is then switched off. */
    carried: Boolean,
    modifier: Modifier = Modifier,
) {
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val across =
            with(LocalDensity.current) {
                // a page that scrolls has no height to go by, and then the width decides alone
                val room = if (constraints.hasBoundedHeight) constraints.maxHeight - kept.dp.roundToPx() else Int.MAX_VALUE
                wholePlayerWidth(constraints.maxWidth, room).toDp()
            }
        Box(
            Modifier
                .width(across)
                .align(Alignment.Center)
                .aspectRatio(SHOT_RATIO)
                // a gesture moves the skin with a graphics-layer transform, so the shared element
                // must not move it as well: it would start from the layout rectangle, which the
                // transform does not change
                .then(if (carried) Modifier else Modifier.skinHero(skin.md5))
                .testTag("$TAG.enlarged"),
        ) {
            AnimatedVisibility(
                visible = live == null || flying,
                // no crossfade into a transition: the player would be drawn scaled through
                // fractions under the picture
                enter = if (flying) EnterTransition.None else fadeIn(tween(FADE_MS)),
                exit = fadeOut(tween(FADE_MS)),
                modifier = Modifier.fillMaxSize(),
            ) {
                SkinShot(
                    url = skin.screenshotUrl,
                    describedAs = skin.filename,
                    contentScale = ContentScale.Fit,
                    modifier = Modifier.fillMaxSize(),
                )
            }
            // an if, not a visibility: the player has to be gone the moment a transition starts,
            // without an exit animation
            if (!flying) {
                AnimatedVisibility(
                    visible = live != null,
                    enter = fadeIn(tween(FADE_MS)),
                    exit = fadeOut(),
                    modifier = Modifier.fillMaxSize(),
                ) {
                    live?.let { SkinPreviewCanvas(it.file, Modifier.fillMaxSize().testTag("$TAG.live")) }
                }
            }
        }
    }
}

/** How dark the wash over the museum is. */
private const val SCRIM_ALPHA = 0.62f
private const val FADE_MS = 400
private const val FADED = 0.6f

/**
 * The height kept free of the skin on an upright screen, in dp: its name, its number and the row of
 * buttons under it, the gaps between them, and some air above and below so the skin does not touch
 * the screen's edges or the button that closes the page.
 */
private const val BESIDE = 208

/** The height of the band the closing button sits in, in dp: the button and the gap on each side of it. */
private const val CLOSE_BAND = 48 + 2 * GAP

/** The weights of the space above and below the skin. */
private const val ABOVE = 1f

private const val BELOW = 1.6f

private const val READ_WASH = 0.35f

/**
 * Moves this back toward the tile it came from as the back gesture is pulled. Only the picture
 * travels; see [SkinStage].
 *
 * With no tile to go to (scrolled out of the grid, or a viewer on its own) it shrinks in place.
 */
@Composable
private fun Modifier.flyingHome(pull: BackPull): Modifier {
    val home = LocalSkinHome.current?.value
    var mine by remember { mutableStateOf(Rect.Zero) }
    return this
        .onGloballyPositioned { mine = it.boundsInWindow() }
        .graphicsLayer {
            val flown = pull.progress
            if (flown <= 0f || mine.isEmpty) return@graphicsLayer
            val to = home ?: Rect(mine.center, mine.width * ADRIFT / 2f)
            val shrink = 1f - flown * (1f - to.width / mine.width)
            scaleX = shrink
            scaleY = shrink
            translationX = (to.center.x - mine.center.x) * flown
            translationY = (to.center.y - mine.center.y) * flown
            transformOrigin = TransformOrigin(HALF, HALF)
        }
}

/** The scale a skin with no tile to return to shrinks to. */
private const val ADRIFT = 0.9f

private const val HALF = 0.5f
