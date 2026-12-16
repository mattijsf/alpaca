// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog

/**
 * Custom-rendered dialog surface (`14dp` rounded `palette.card` + `1dp` hairline border),
 * shared across Android and iOS.
 */
@Composable
fun AlpacaDialogCard(
    title: String,
    modifier: Modifier = Modifier,
    actions: @Composable RowScope.() -> Unit = {},
    body: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(18.dp)
    Column(
        modifier =
            modifier
                .widthIn(min = 280.dp, max = 380.dp)
                .shadow(elevation = 16.dp, shape = shape)
                .clip(shape)
                .background(palette.card)
                .border(1.dp, palette.edge.copy(alpha = 0.85f), shape)
                .padding(22.dp),
    ) {
        Text(
            text = title,
            color = palette.text,
            fontSize = AlpacaTokens.Type.albumHeaderTitle,
            lineHeight = 24.sp,
            fontWeight = FontWeight.Bold,
        )
        Spacer(Modifier.height(10.dp))
        CompositionLocalProvider(
            LocalContentColor provides palette.dim,
            LocalTextStyle provides
                TextStyle(
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.rowTitle,
                    lineHeight = 21.sp,
                ),
        ) {
            body()
        }
        Spacer(Modifier.height(20.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.End,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            actions()
        }
    }
}

/**
 * Custom-rendered choice picker dialog replacing stock Material3 `AlertDialog` across Android and iOS.
 */
@Composable
fun AlpacaChoiceDialog(
    title: String,
    options: List<Pair<String, String>>,
    selectedId: String? = null,
    cancelLabel: String = "Cancel",
    optionTagPrefix: String? = null,
    onSelect: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    Dialog(onDismissRequest = onDismiss) {
        AlpacaDialogCard(
            title = title,
            actions = {
                AlpacaSecondaryButton(text = cancelLabel, onClick = onDismiss)
            },
        ) {
            Column(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(AlpacaTokens.Radius.row))
                        .background(palette.window)
                        .border(1.dp, palette.edge.copy(alpha = 0.7f), RoundedCornerShape(AlpacaTokens.Radius.row)),
            ) {
                options.forEachIndexed { idx, (id, label) ->
                    val chosen = id == selectedId
                    Row(
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .background(if (chosen) palette.accentSoft else palette.window)
                                .clickable {
                                    onDismiss()
                                    onSelect(id)
                                }.then(if (optionTagPrefix != null) Modifier.testTag("$optionTagPrefix.$id") else Modifier)
                                .padding(horizontal = 14.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = label,
                            color = if (chosen) palette.accent else palette.text,
                            fontSize = AlpacaTokens.Type.rowTitle,
                            lineHeight = 20.sp,
                            fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Normal,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        if (chosen) {
                            Spacer(Modifier.width(8.dp))
                            Text(
                                text = "✓",
                                color = palette.accent,
                                fontSize = AlpacaTokens.Type.rowTitle,
                                fontWeight = FontWeight.Bold,
                            )
                        }
                    }
                    if (idx < options.lastIndex) {
                        HorizontalDivider(color = palette.edge.copy(alpha = 0.45f))
                    }
                }
            }
        }
    }
}

/**
 * Custom-rendered text input (`10dp` rounded `palette.control` field with accent focus ring)
 * replacing stock Material3 `OutlinedTextField` across Android and iOS.
 */
@Composable
fun AlpacaTextField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    placeholder: String = "",
    secret: Boolean = false,
    enabled: Boolean = true,
    inputTag: String? = null,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    keyboardActions: KeyboardActions = KeyboardActions.Default,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    var focused by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(AlpacaTokens.Radius.row)
    val borderColor = if (focused) palette.accent else palette.edge

    Column(modifier = modifier.fillMaxWidth()) {
        if (label.isNotEmpty()) {
            Text(
                text = label,
                color = if (focused) palette.accent else palette.dim,
                fontSize = AlpacaTokens.Type.caption,
                lineHeight = 16.sp,
                fontWeight = FontWeight.Medium,
                modifier = Modifier.padding(bottom = 5.dp),
            )
        }
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .clip(shape)
                    .background(palette.control)
                    .border(if (focused) 1.5.dp else 1.dp, borderColor, shape)
                    .padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (leading != null) {
                leading()
            }
            Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                if (value.isEmpty() && placeholder.isNotEmpty()) {
                    Text(
                        text = placeholder,
                        color = palette.dim.copy(alpha = 0.7f),
                        fontSize = AlpacaTokens.Type.rowTitle,
                        lineHeight = 20.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                BasicTextField(
                    value = value,
                    onValueChange = onValueChange,
                    enabled = enabled,
                    singleLine = true,
                    keyboardOptions = keyboardOptions,
                    keyboardActions = keyboardActions,
                    visualTransformation =
                        if (secret) PasswordVisualTransformation() else VisualTransformation.None,
                    textStyle =
                        TextStyle(
                            color = if (enabled) palette.text else palette.dim,
                            fontSize = AlpacaTokens.Type.rowTitle,
                            lineHeight = 20.sp,
                        ),
                    cursorBrush = SolidColor(palette.accent),
                    modifier =
                        Modifier
                            .fillMaxWidth()
                            .then(if (inputTag != null) Modifier.testTag(inputTag) else Modifier)
                            .onFocusChanged { focused = it.isFocused },
                )
            }
            if (trailing != null) {
                trailing()
            }
        }
    }
}

/**
 * Custom-rendered single-line text input accepting a [TextFieldValue] (for pre-selected initial
 * text in prompts like Save Preset or Rename).
 */
@Composable
fun AlpacaValueTextField(
    value: TextFieldValue,
    onValueChange: (TextFieldValue) -> Unit,
    label: String = "",
    placeholder: String = "",
    enabled: Boolean = true,
    inputTag: String? = null,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    keyboardActions: KeyboardActions = KeyboardActions.Default,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    var focused by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(AlpacaTokens.Radius.row)
    val borderColor = if (focused) palette.accent else palette.edge

    Column(modifier = modifier.fillMaxWidth()) {
        if (label.isNotEmpty()) {
            Text(
                text = label,
                color = if (focused) palette.accent else palette.dim,
                fontSize = AlpacaTokens.Type.caption,
                lineHeight = 16.sp,
                fontWeight = FontWeight.Medium,
                modifier = Modifier.padding(bottom = 5.dp),
            )
        }
        Box(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .clip(shape)
                    .background(palette.control)
                    .border(if (focused) 1.5.dp else 1.dp, borderColor, shape)
                    .padding(horizontal = 14.dp, vertical = 12.dp),
            contentAlignment = Alignment.CenterStart,
        ) {
            if (value.text.isEmpty() && placeholder.isNotEmpty()) {
                Text(
                    text = placeholder,
                    color = palette.dim.copy(alpha = 0.7f),
                    fontSize = AlpacaTokens.Type.rowTitle,
                    lineHeight = 20.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                enabled = enabled,
                singleLine = true,
                keyboardOptions = keyboardOptions,
                keyboardActions = keyboardActions,
                textStyle =
                    TextStyle(
                        color = if (enabled) palette.text else palette.dim,
                        fontSize = AlpacaTokens.Type.rowTitle,
                        lineHeight = 20.sp,
                    ),
                cursorBrush = SolidColor(palette.accent),
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .then(if (inputTag != null) Modifier.testTag(inputTag) else Modifier)
                        .onFocusChanged { focused = it.isFocused },
            )
        }
    }
}

/**
 * Custom alert card body with confirm/dismiss buttons, used by both Android (`AmpAlert`) and iOS.
 */
@Composable
fun AlpacaAlertCard(
    title: String,
    confirmLabel: String,
    onConfirm: () -> Unit,
    dismissLabel: String?,
    onDismiss: () -> Unit,
    confirmEnabled: Boolean = true,
    confirmTag: String? = null,
    body: @Composable ColumnScope.() -> Unit,
) {
    AlpacaDialogCard(
        title = title,
        actions = {
            if (dismissLabel != null) {
                AlpacaSecondaryButton(text = dismissLabel, onClick = onDismiss)
                Spacer(Modifier.width(10.dp))
            }
            AlpacaPrimaryButton(
                text = confirmLabel,
                enabled = confirmEnabled,
                onClick = {
                    onConfirm()
                    onDismiss()
                },
                modifier = confirmTag?.let { Modifier.testTag(it) } ?: Modifier,
            )
        },
        body = body,
    )
}
