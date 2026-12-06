// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.menu

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import nl.mattix.alpaca.R
import nl.mattix.alpaca.mobile.AlpacaMenu
import nl.mattix.alpaca.mobile.AlpacaMobileTheme
import nl.mattix.alpaca.mobile.AlpacaTokens
import nl.mattix.alpaca.mobile.AlpacaValueTextField
import nl.mattix.alpaca.mobile.LocalAlpacaPalette
import nl.mattix.alpaca.state.AmpMenu
import nl.mattix.alpaca.state.AmpMenuItem
import nl.mattix.alpaca.state.AmpPrompt
import nl.mattix.alpaca.state.MenuAnchor
import nl.mattix.alpaca.state.ModernSkinOffer
import nl.mattix.alpaca.state.NamePrompt
import nl.mattix.alpaca.state.SourceMark
import nl.mattix.alpaca.state.WinampState
import nl.mattix.alpaca.ui.about.AboutDialog
import nl.mattix.alpaca.ui.window.MarkInk
import kotlin.math.roundToInt

/**
 * Renders whatever modal the state asks for (context menu, pickers, prompts) in a Material theme.
 *
 * [anchorBounds] maps a menu's [MenuAnchor] to device-pixel bounds inside the composable hosting
 * AmpModals; the popup opens from that rectangle.
 */
@Composable
@Suppress("UNUSED_PARAMETER")
fun AmpModals(
    s: WinampState,
    anchorBounds: (MenuAnchor?) -> IntRect,
    modifier: Modifier = Modifier,
    /** Kept for call-site compatibility; modals render in [AlpacaMobileTheme]. */
    skin: nl.mattix.alpaca.skin.Skin? = null,
    /** Called after the listener took the offer to add a modern skin; see [WinampState.modernOffer]. */
    onModernOfferTaken: () -> Unit = {},
) {
    AlpacaMobileTheme(darkTheme = isSystemInDarkTheme()) {
        s.activeMenu?.let { menu ->
            // clear only the menu this popup showed: another may have been put up in its place
            AmpContextMenu(menu, anchorBounds(menu.anchor), modifier) { if (s.activeMenu === menu) s.activeMenu = null }
        }
        AmpInfoDialogs(s)
        // a permission prompt raised from the player (the clutter bar's A) and a backend's notice
        // are drawn here
        AmpPromptHost(s)
        // the offer waits while a prompt shows
        s.modernOffer?.takeIf { s.prompt == null }?.let { offer ->
            ModernSkinOfferDialog(
                offer,
                onAccept = {
                    offer.accept()
                    onModernOfferTaken()
                },
            ) { if (s.modernOffer === offer) offer.decline() }
        }
        s.namePrompt?.let { prompt ->
            // clear only the prompt this dialog showed: an onSubmit may chain a
            // follow-up prompt (radio's url-then-name), and the dialog's own
            // dismissal must not tear that one down
            NamePromptDialog(prompt) { if (s.namePrompt === prompt) s.namePrompt = null }
        }
    }
}

/** The pickers, sheets and boxes that each show one thing of [s] and clear it when closed. */
@Composable
private fun AmpInfoDialogs(s: WinampState) {
    s.presetPicker?.let { picker ->
        PresetPickerDialog(picker) { if (s.presetPicker === picker) s.presetPicker = null }
    }
    s.trackInfo?.let { info ->
        TrackInfoDialog(info) { if (s.trackInfo === info) s.trackInfo = null }
    }
    s.choiceSheet?.let { sheet ->
        ChoiceSheetDialog(sheet) { if (s.choiceSheet === sheet) s.choiceSheet = null }
    }
    // drawn here so it also shows on the floating window, which has no screens
    if (s.aboutOpen) AboutDialog { s.aboutOpen = false }
    s.skinSettings?.let { look ->
        SkinSettingsDialog(look) { if (s.skinSettings === look) s.skinSettings = null }
    }
    s.bookmarkSheet?.let { sheet ->
        BookmarkSheetDialog(sheet) { if (s.bookmarkSheet === sheet) s.bookmarkSheet = null }
    }
}

/**
 * [menu] as a popup from [anchor]. [onDismiss] closes it after a pick, and after Back or a tap
 * outside, which first call [AmpMenu.onDismiss].
 */
@Composable
internal fun AmpContextMenu(
    menu: AmpMenu,
    anchor: IntRect,
    modifier: Modifier = Modifier,
    onDismiss: () -> Unit,
) {
    // submenu navigation happens in place, like Winamp's cascades collapsed into one panel
    var path by remember(menu) { mutableStateOf(listOf<AmpMenuItem.Submenu>()) }
    val density = LocalDensity.current
    // an empty box standing in for the opening widget; DropdownMenu anchors to
    // it and handles screen-edge flipping
    Box(
        modifier
            .offset { IntOffset(anchor.left, anchor.top) }
            .size(with(density) { anchor.width.toDp() }, with(density) { anchor.height.toDp() })
            .testTag("menu.anchor"),
    ) {
        AlpacaMenu(
            expanded = true,
            onDismissRequest = {
                menu.onDismiss?.invoke()
                onDismiss()
            },
        ) {
            val palette = LocalAlpacaPalette.current
            val open = path.lastOrNull()
            if (open != null) {
                MenuRow(open.label, leading = "‹", emphasized = true) { path = path.dropLast(1) }
                HorizontalDivider(color = palette.edge.copy(alpha = 0.6f))
            }
            val items = open?.items ?: menu.items
            // the sources' marks in this list, so each takes the room of the widest
            val marks = items.mapNotNull { (it as? AmpMenuItem.Action)?.mark }
            items.forEach { item ->
                when (item) {
                    is AmpMenuItem.Action -> {
                        MenuRow(
                            item.label,
                            enabled = item.enabled,
                            leading = if (item.checked) "\u2713" else null,
                            checked = item.checked,
                            mark = item.mark,
                            marks = marks,
                        ) {
                            item.onClick()
                            onDismiss()
                        }
                    }

                    is AmpMenuItem.Submenu -> {
                        MenuRow(item.label, enabled = item.enabled, trailing = "›") { path = path + item }
                    }

                    AmpMenuItem.Divider -> {
                        HorizontalDivider(Modifier.padding(vertical = 4.dp), color = palette.edge.copy(alpha = 0.6f))
                    }
                }
            }
        }
    }
}

@Composable
private fun MenuRow(
    label: String,
    enabled: Boolean = true,
    leading: String? = null,
    trailing: String? = null,
    emphasized: Boolean = false,
    checked: Boolean = false,
    /** A source's mark before the label, in a cell as wide as the widest of [marks]. */
    mark: SourceMark? = null,
    marks: List<SourceMark> = emptyList(),
    onClick: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    Row(
        Modifier
            .fillMaxWidth()
            .widthIn(min = MIN_WIDTH.dp)
            .heightIn(min = ROW_HEIGHT.dp)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val color =
            when {
                !enabled -> palette.dim.copy(alpha = 0.45f)
                checked -> palette.accent
                else -> palette.text
            }
        val weight = if (emphasized || checked) FontWeight.SemiBold else FontWeight.Normal
        if (leading != null) {
            Text(
                leading,
                color = color,
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.padding(end = 10.dp),
            )
        }
        if (mark != null) MenuMark(mark, marks, color, AlpacaTokens.Type.rowTitle)
        Text(
            label,
            color = color,
            fontSize = AlpacaTokens.Type.rowTitle,
            fontWeight = weight,
            modifier = Modifier.weight(1f),
        )
        if (trailing != null) {
            Text(trailing, color = palette.dim, fontSize = 16.sp, fontWeight = FontWeight.Medium)
        }
    }
}

/**
 * A titled message; see [AmpPrompt].
 *
 * Its own composable because it has two hosts: the player draws it through [AmpModals], and the
 * modern screens draw it themselves. Only one of those is on screen at a time, so the message is
 * drawn once.
 */
@Composable
fun AmpPromptHost(state: WinampState) {
    state.prompt?.let { prompt ->
        AmpPromptDialog(prompt) { if (state.prompt === prompt) state.prompt = null }
    }
}

@Composable
private fun AmpPromptDialog(
    prompt: AmpPrompt,
    onDismiss: () -> Unit,
) {
    AmpAlert(
        title = prompt.title,
        onDismiss = onDismiss,
        confirmLabel = prompt.confirmLabel,
        onConfirm = prompt.onConfirm,
        dismissLabel = prompt.dismissLabel,
        confirmTag = "prompt.confirm",
    ) { Text(prompt.body) }
}

/** Turn on and add, or Not now; Back and a tap outside count as Not now. */
@Composable
private fun ModernSkinOfferDialog(
    offer: ModernSkinOffer,
    onAccept: () -> Unit,
    onDismiss: () -> Unit,
) {
    AmpAlert(
        title = stringResource(R.string.skin_modern_offer_title),
        onDismiss = onDismiss,
        confirmLabel = stringResource(R.string.skin_modern_offer_accept),
        onConfirm = onAccept,
        dismissLabel = stringResource(R.string.prompt_not_now),
        confirmTag = "modern.offer.accept",
    ) { Text(stringResource(R.string.skin_modern_offer_body, offer.name)) }
}

@Composable
private fun NamePromptDialog(
    prompt: NamePrompt,
    onDismiss: () -> Unit,
) {
    // the suggested name is selected, so typing replaces it and a tap keeps it
    var field by remember(prompt) { mutableStateOf(TextFieldValue(prompt.initial, TextRange(0, prompt.initial.length))) }
    val text = field.text
    AmpAlert(
        title = prompt.title,
        onDismiss = onDismiss,
        confirmLabel = prompt.confirmLabel,
        onConfirm = { prompt.onSubmit(text.trim()) },
        dismissLabel = stringResource(R.string.menu_cancel),
        confirmEnabled = text.isNotBlank(),
    ) {
        // the keyboard's own key submits too: on a phone held sideways the keyboard can
        // cover the buttons under the field
        AlpacaValueTextField(
            value = field,
            onValueChange = { field = it },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { if (text.isNotBlank()) prompt.onSubmit(text.trim()) }),
        )
    }
}

private const val ROW_HEIGHT = 42
private const val MIN_WIDTH = 190

/** A source's mark drawn as its rows draw it in the outline font, as tall as the menu's letters. */
@Composable
private fun MenuMark(
    mark: SourceMark,
    peers: List<SourceMark>,
    color: Color,
    fontSize: TextUnit,
) {
    val density = LocalDensity.current
    val paint =
        remember(fontSize, density) {
            android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply { textSize = with(density) { fontSize.toPx() } }
        }
    paint.color = color.toArgb()
    val width = MarkInk.outlineWidth(listOf(mark), paint, peers)
    val height = paint.fontSpacing
    Canvas(
        Modifier
            .padding(end = 8.dp)
            .size(with(density) { width.toDp() }, with(density) { height.toDp() }),
    ) {
        drawIntoCanvas { MarkInk.outline(listOf(mark), 0f, 0f, height.roundToInt(), it.nativeCanvas, paint, peers) }
    }
}
